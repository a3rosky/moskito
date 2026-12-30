//! Client RDP : connexion (TCP + TLS + NLA) et boucle d'événements.
//!
//! Le moteur s'appuie sur la famille de crates **IronRDP** :
//! `ironrdp-connector` (séquence de connexion), `ironrdp-session` (session
//! active, décodage des ordres de dessin), `ironrdp-graphics` (format des
//! pixels), `ironrdp-tls` (upgrade TLS via rustls), `ironrdp-tokio` (I/O
//! asynchrones tokio) et `ironrdp-displaycontrol`/`ironrdp-dvc` (résolution
//! dynamique par canal d'affichage).
//!
//! Architecture : [`RdpClient::connect`] détache une **tâche tokio** qui
//! réalise la séquence de connexion puis la boucle d'événements ; les entrées
//! (souris, clavier, redimensionnement) y arrivent par un canal interne
//! ([`Commande`]), les mises à jour d'écran remontent par le canal
//! [`RdpEvent`](crate::RdpEvent) (rectangles RGBA agrégés à ~30 im/s — voir
//! [`crate::frame::CollecteurMaj`]).
//!
//! Limitations documentées (voir `docs/rust.md`) : entrées envoyées en
//! fast-path uniquement, presse-papier et redirection de disques non câblés
//! (`ironrdp-cliprdr`, `ironrdp-rdpdr` « plus tard »), Kerberos par proxy KDC
//! non géré (NTLM oui), redirections de serveur refusées avec un message
//! explicite. Si le canal de contrôle d'affichage du serveur n'est pas
//! disponible, un changement de résolution provoque une **reconnexion
//! transparente** avec la nouvelle taille, après un court délai (le canal est
//! annoncé peu après l'ouverture). Une taille inchangée ne fait rien.

use std::fmt;
use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use crate::redim::{Redimension, Suite};
use crate::redirections;
use ironrdp_cliprdr::backend::ClipboardMessage;
use ironrdp_cliprdr::CliprdrClient;
use ironrdp_rdpdr::Rdpdr;
use ironrdp_connector::connection_activation::ConnectionActivationState;
use ironrdp_connector::sspi::generator::NetworkRequest;
use ironrdp_connector::{
    BitmapConfig, ClientConnector, ConnectionOutcome, ConnectorResult, Credentials, DesktopSize, ServerName,
};
use ironrdp_core::WriteBuf;
use ironrdp_displaycontrol::client::DisplayControlClient;
use ironrdp_dvc::DrdynvcClient;
use ironrdp_graphics::image_processing::PixelFormat;
use ironrdp_mstsgu::{GwClient, GwConnectTarget};
use ironrdp_pdu::gcc;
use ironrdp_pdu::input::fast_path::{FastPathInputEvent, KeyboardFlags};
use ironrdp_pdu::input::mouse::{MousePdu, PointerFlags};
use ironrdp_pdu::input::mouse_x::{MouseXPdu, PointerXFlags};
use ironrdp_pdu::rdp::capability_sets::{BitmapCodecs, MajorPlatformType, RailSupportLevel};
use ironrdp_pdu::rdp::client_info::{CompressionType, PerformanceFlags, TimezoneInfo};
use ironrdp_session::image::DecodedImage;
use ironrdp_session::{
    ActiveStageBuilder, ActiveStageOutput, GracefulDisconnectReason, fast_path,
};
use ironrdp_tokio::{
    FramedWrite, NetworkClient, TokioFramed, connect_begin, connect_finalize, mark_as_upgraded,
    single_sequence_step_read, split_tokio_framed,
};
use ironrdp_tls::CertificateValidation;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::sync::mpsc;

use crate::error::ErreurRdp;
use crate::frame::{self, CollecteurMaj, Rectangle};
use crate::RdpConfig;
use crate::Experience;
use crate::RdpEvent;

/// Délai maximal d'établissement d'une connexion (TCP + TLS + NLA).
pub const DUREE_CONNEXION: Duration = Duration::from_secs(10);

/// Intervalle de l'activité de maintien : sans aucune entrée client pendant
/// ~30 s, le serveur Windows coupe la session (constaté). Un déplacement de
/// pointeur d'un pixel dans le coin de l'écran distant suffit.
pub const INTERVALLE_MAINTIEN: Duration = Duration::from_secs(10);

/// Boutons de souris transmis par [`RdpClient::send_mouse`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    /// Bouton gauche.
    Left,
    /// Bouton droit.
    Right,
    /// Bouton central (molette).
    Middle,
    /// Bouton latéral 1 (« retour »).
    X1,
    /// Bouton latéral 2 (« avant »).
    X2,
}

// ----- Construction des événements d'entrée (testable sans serveur) -----

/// Construit l'événement clavier RDP (fast-path) pour un scancode.
///
/// Le scancode RDP tient sur **8 bits** ; les touches étendues (flèches,
/// Suppr…) passent par `etendue` (drapeau `EXTENDED`). Au-delà de 255, seuls
/// les 8 bits faibles sont conservés. `presse = false` produit la libération
/// (`RELEASE`), convention de l'implémentation IronRDP.
pub fn evenement_touche(scancode: u16, presse: bool, etendue: bool) -> FastPathInputEvent {
    let mut drapeaux = KeyboardFlags::empty();
    if !presse {
        drapeaux |= KeyboardFlags::RELEASE;
    }
    if etendue {
        drapeaux |= KeyboardFlags::EXTENDED;
    }
    FastPathInputEvent::KeyboardEvent(drapeaux, (scancode & 0x00FF) as u8)
}

/// Construit les événements souris pour un clic ou un relâchement aux
/// coordonnées bureau.
///
/// Deux événements distincts, comme mstsc/FreeRDP : d'abord un déplacement
/// (`MOVE`) qui garantit la position courante côté serveur, puis l'événement
/// de bouton **sans** le drapeau `MOVE`. Un bouton transmis avec `MOVE` est
/// traité par certains serveurs comme un simple déplacement : le survol
/// fonctionne alors, mais plus aucun clic n'a d'effet. Le drapeau `DOWN`
/// marque l'appui ; au relâchement seul le bouton est nommé ([MS-RDPBCGR]
/// 2.2.8.1.1.3.1.1.3).
pub fn evenements_souris(x: u16, y: u16, bouton: MouseButton, presse: bool) -> Vec<FastPathInputEvent> {
    let bouton_event = match bouton {
        MouseButton::Left => evenement_bouton(x, y, PointerFlags::LEFT_BUTTON, presse),
        MouseButton::Right => evenement_bouton(x, y, PointerFlags::RIGHT_BUTTON, presse),
        MouseButton::Middle => evenement_bouton(x, y, PointerFlags::MIDDLE_BUTTON_OR_WHEEL, presse),
        MouseButton::X1 => evenement_bouton_x(x, y, PointerXFlags::BUTTON1, presse),
        MouseButton::X2 => evenement_bouton_x(x, y, PointerXFlags::BUTTON2, presse),
    };
    vec![evenement_deplacement(x, y), bouton_event]
}

/// Construit un déplacement de pointeur sans bouton (position seule).
pub fn evenement_deplacement(x: u16, y: u16) -> FastPathInputEvent {
    FastPathInputEvent::MouseEvent(MousePdu {
        flags: PointerFlags::MOVE,
        number_of_wheel_rotation_units: 0,
        x_position: x,
        y_position: y,
    })
}

/// Construit l'événement de molette verticale (extension de l'API, pour
/// l'UI). `delta` est borné à la plage RDP −256…255.
pub fn evenement_molette(x: u16, y: u16, delta: i16) -> FastPathInputEvent {
    FastPathInputEvent::MouseEvent(MousePdu {
        flags: PointerFlags::MOVE | PointerFlags::VERTICAL_WHEEL,
        number_of_wheel_rotation_units: delta
            .clamp(*MousePdu::WHEEL_ROTATION_RANGE.start(), *MousePdu::WHEEL_ROTATION_RANGE.end()),
        x_position: x,
        y_position: y,
    })
}

/// Construit les événements Unicode (BMP) : appui puis relâchement, comme une
/// frappe de touche physique.
pub fn evenements_unicode(codepoint: u16) -> Vec<FastPathInputEvent> {
    vec![
        FastPathInputEvent::UnicodeKeyboardEvent(KeyboardFlags::empty(), codepoint),
        FastPathInputEvent::UnicodeKeyboardEvent(KeyboardFlags::RELEASE, codepoint),
    ]
}

fn evenement_bouton(x: u16, y: u16, bouton: PointerFlags, presse: bool) -> FastPathInputEvent {
    // Pas de drapeau `MOVE` : le déplacement est envoyé à part (voir
    // [`evenements_souris`]) — un bouton combiné à `MOVE` est ignoré par
    // certains serveurs (survol OK, clics sans effet).
    let mut drapeaux = bouton;
    if presse {
        drapeaux |= PointerFlags::DOWN;
    }
    FastPathInputEvent::MouseEvent(MousePdu {
        flags: drapeaux,
        number_of_wheel_rotation_units: 0,
        x_position: x,
        y_position: y,
    })
}

fn evenement_bouton_x(x: u16, y: u16, bouton: PointerXFlags, presse: bool) -> FastPathInputEvent {
    let mut drapeaux = bouton;
    if presse {
        drapeaux |= PointerXFlags::DOWN;
    }
    FastPathInputEvent::MouseEventEx(MouseXPdu {
        flags: drapeaux,
        x_position: x,
        y_position: y,
    })
}

// ----- Poignée client -----

/// Commandes de l'application vers la tâche de session (interne).
#[derive(Debug)]
enum Commande {
    /// Événements d'entrée (souris, clavier) à envoyer au serveur.
    Saisie(Vec<FastPathInputEvent>),
    /// Nouvelle taille du bureau (résolution dynamique).
    Redimensionnement { largeur: u16, hauteur: u16 },
    /// Déconnexion demandée par l'utilisateur.
    Deconnexion,
}

/// Poignée d'une session RDP : entrées clavier/souris, redimensionnement,
/// déconnexion. Les méthodes sont **non bloquantes** : la saisie part vers la
/// tâche de session en arrière-plan.
///
/// Voir [`RdpClient::connect`] pour l'ouverture.
pub struct RdpClient {
    commandes: mpsc::UnboundedSender<Commande>,
}

impl RdpClient {
    /// Lance la connexion (non bloquante) et renvoie la poignée et le canal
    /// d'événements. La connexion s'établit en arrière-plan :
    /// [`RdpEvent::Connected`] à la réussite, [`RdpEvent::Error`] puis
    /// [`RdpEvent::Disconnected`] à l'échec. Doit être appelé dans un runtime
    /// tokio, sinon les événements d'erreur partent immédiatement.
    #[allow(clippy::type_complexity)] // contrat imposé : (poignée, récepteur)
    pub fn connect(config: RdpConfig) -> (RdpClient, mpsc::Receiver<RdpEvent>) {
        let (canal_commandes, commandes) = mpsc::unbounded_channel();
        let (evenements, reception) = mpsc::channel(256);
        let poignee = RdpClient {
            commandes: canal_commandes,
        };

        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                runtime.spawn(async move {
                    tache_rdp(config, commandes, evenements).await;
                });
                (poignee, reception)
            }
            Err(_) => {
                // Pas de runtime tokio : la session ne peut pas démarrer.
                let _ = evenements.try_send(RdpEvent::Error(
                    "aucun runtime tokio actif : impossible de démarrer la session RDP".to_string(),
                ));
                let _ = evenements.try_send(RdpEvent::Disconnected {
                    reason: "session non démarrée".to_string(),
                });
                (poignee, reception)
            }
        }
    }

    /// Envoie un événement souris (x, y = coordonnées bureau).
    pub fn send_mouse(&mut self, x: u16, y: u16, button: MouseButton, pressed: bool) {
        self.envoyer(Commande::Saisie(evenements_souris(x, y, button, pressed)));
    }

    /// Envoie une frappe de touche (scancode RDP 8 bits, voir
    /// [`evenement_touche`] ; `extended = true` pour les touches étendues).
    pub fn send_key(&mut self, scancode: u16, pressed: bool, extended: bool) {
        self.envoyer(Commande::Saisie(vec![evenement_touche(scancode, pressed, extended)]));
    }

    /// Envoie un caractère Unicode (plan de base, U+0000…U+FFFF).
    pub fn send_unicode(&mut self, codepoint: u16) {
        self.envoyer(Commande::Saisie(evenements_unicode(codepoint)));
    }

    /// Demande un redimensionnement du bureau distant (résolution dynamique).
    ///
    /// Le serveur décide de la résolution effective : la taille réelle est
    /// confirmée par [`RdpEvent::Resized`]. Si le canal de contrôle
    /// d'affichage n'est pas disponible, la session est **reconnectée**
    /// automatiquement avec la nouvelle taille.
    pub fn resize(&mut self, width: u16, height: u16) {
        self.envoyer(Commande::Redimensionnement {
            largeur: width,
            hauteur: height,
        });
    }

    /// Demande la déconnexion (propre : « déconnexion demandée par
    /// l'utilisateur »).
    pub fn disconnect(&mut self) {
        self.envoyer(Commande::Deconnexion);
    }

    /// Déplace le pointeur distant (sans bouton) aux coordonnées bureau.
    pub fn send_move(&mut self, x: u16, y: u16) {
        self.envoyer(Commande::Saisie(vec![evenement_deplacement(x, y)]));
    }

    /// Envoie la molette verticale (extension de l'API — voir
    /// [`evenement_molette`]).
    pub fn send_wheel(&mut self, x: u16, y: u16, delta: i16) {
        self.envoyer(Commande::Saisie(vec![evenement_molette(x, y, delta)]));
    }

    fn envoyer(&self, commande: Commande) {
        let _ = self.commandes.send(commande);
    }
}

// ----- Tâche de session -----

/// Issue d'une session ouverte : fin définitive ou reconnexion avec une autre
/// résolution (résolution dynamique sans canal d'affichage).
enum Reprise {
    /// Session terminée (déconnexion ou erreur déjà signalée).
    Termine,
    /// Rouvrir la connexion avec cette résolution.
    Reconnexion { largeur: u16, hauteur: u16 },
}

/// Attente d'une connexion directe avant de se rabattre sur la passerelle.
const ESSAI_DIRECT: std::time::Duration = std::time::Duration::from_secs(3);

/// Flux tokio une fois TLS établi (transport de la session active).
type FluxSsl = ironrdp_tls::TlsStream<FluxBrut>;
/// Transport sous TLS : socket TCP, ou canal ouvert par la passerelle.
pub(crate) enum FluxBrut {
    Direct(TcpStream),
    Passerelle(Box<GwClient>),
}

impl AsyncRead for FluxBrut {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        tampon: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            FluxBrut::Direct(f) => Pin::new(f).poll_read(cx, tampon),
            FluxBrut::Passerelle(f) => Pin::new(f.as_mut()).poll_read(cx, tampon),
        }
    }
}

impl AsyncWrite for FluxBrut {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        octets: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            FluxBrut::Direct(f) => Pin::new(f).poll_write(cx, octets),
            FluxBrut::Passerelle(f) => Pin::new(f.as_mut()).poll_write(cx, octets),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            FluxBrut::Direct(f) => Pin::new(f).poll_flush(cx),
            FluxBrut::Passerelle(f) => Pin::new(f.as_mut()).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            FluxBrut::Direct(f) => Pin::new(f).poll_shutdown(cx),
            FluxBrut::Passerelle(f) => Pin::new(f.as_mut()).poll_shutdown(cx),
        }
    }
}
type FluxEncadre = TokioFramed<FluxSsl>;

/// Tâche de fond : connexion, boucle d'événements, reconnexions (résolution
/// dynamique) jusqu'à la déconnexion.
async fn tache_rdp(
    cfg: RdpConfig,
    mut commandes: mpsc::UnboundedReceiver<Commande>,
    evenements: mpsc::Sender<RdpEvent>,
) {
    let mut largeur = cfg.width;
    let mut hauteur = cfg.height;
    loop {
        match ouvrir_session(&cfg, largeur, hauteur, &mut commandes, &evenements).await {
            Ok(Reprise::Termine) => return,
            Ok(Reprise::Reconnexion {
                largeur: nouvelle_largeur,
                hauteur: nouvelle_hauteur,
            }) => {
                largeur = nouvelle_largeur;
                hauteur = nouvelle_hauteur;
            }
            Err(Echec::CertificatInconnu(empreinte)) => {
                emettre(&evenements, RdpEvent::CertificatInconnu { empreinte }).await;
                let reason = "certificat du serveur non accepté".to_string();
                emettre(&evenements, RdpEvent::Disconnected { reason }).await;
                return;
            }
            Err(Echec::Erreur(erreur)) => {
                let message = erreur.message();
                emettre(&evenements, RdpEvent::Error(message.clone())).await;
                emettre(&evenements, RdpEvent::Disconnected { reason: message }).await;
                return;
            }
        }
    }
}

/// Ouvre la connexion puis anime la session jusqu'à sa fin.
async fn ouvrir_session(
    cfg: &RdpConfig,
    largeur: u16,
    hauteur: u16,
    commandes: &mut mpsc::UnboundedReceiver<Commande>,
    evenements: &mpsc::Sender<RdpEvent>,
) -> Result<Reprise, Echec> {
    let (encadre, resultat, suivi, avertissements) = tokio::time::timeout(
        DUREE_CONNEXION,
        connecter(cfg, largeur, hauteur, evenements),
    )
    .await
    .map_err(|_| ErreurRdp::Injoignable {
        hote: cfg.host.clone(),
        port: cfg.port_ou_defaut(),
        cause: format!("délai de connexion dépassé ({} s)", DUREE_CONNEXION.as_secs()),
    })??;

    for message in avertissements {
        emettre(evenements, RdpEvent::Avertissement(message)).await;
    }
    Ok(session_active(encadre, resultat, suivi, commandes, evenements).await?)
}

/// Échec d'une ouverture de session.
enum Echec {
    Erreur(ErreurRdp),
    CertificatInconnu(String),
}

impl From<ErreurRdp> for Echec {
    fn from(erreur: ErreurRdp) -> Self {
        Echec::Erreur(erreur)
    }
}

/// Empreinte SHA-256 d'un certificat (« AB:CD:… »).
pub fn empreinte_certificat(der: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let octets: Vec<String> = Sha256::digest(der).iter().map(|o| format!("{o:02X}")).collect();
    octets.join(":")
}

type Ouverture = (
    FluxEncadre,
    ironrdp_connector::ConnectionResult,
    Option<redirections::Suivi>,
    Vec<String>,
);

type Tls = (ironrdp_tls::TlsStream<FluxBrut>, Vec<u8>, Option<String>);

/// Passe en TLS en appliquant la politique de certificat de la connexion.
async fn passer_en_tls(cfg: &RdpConfig, flux: FluxBrut) -> Result<Tls, Echec> {
    use crate::Certificat as C;
    // Empreinte d'un certificat que la vérification normale a rejeté.
    let rejete = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
    let resultat = if cfg.certificat == C::Accepter {
        // Comme `xfreerdp /cert:ignore` : les serveurs RDP sont le plus souvent
        // auto-signés.
        ironrdp_tls::upgrade(flux, &cfg.host).await
    } else {
        let (politique, acceptees) = (cfg.certificat, cfg.empreintes_acceptees.clone());
        let memoire = std::sync::Arc::clone(&rejete);
        let decision: ironrdp_tls::CertificateValidationCallback =
            std::sync::Arc::new(move |der: &[u8], _: &str, _: &str| {
                let empreinte = empreinte_certificat(der);
                let admis = match politique {
                    C::Accepter | C::AccepterEtAvertir => true,
                    C::Demander => acceptees.contains(&empreinte),
                    C::Refuser => false,
                };
                if let Ok(mut memoire) = memoire.lock() {
                    *memoire = Some(empreinte);
                }
                admis
            });
        ironrdp_tls::upgrade_with_certificate_validation_callback(flux, &cfg.host, decision).await
    };
    let rejete = rejete.lock().ok().and_then(|m| m.clone());
    match resultat {
        Ok((flux, certificat)) => {
            let cle = ironrdp_tls::extract_tls_server_public_key(&certificat)
                .ok_or_else(|| ErreurRdp::Tls("clé publique du serveur illisible".to_string()))?
                .to_owned();
            let avertissement = rejete.filter(|_| cfg.certificat == C::AccepterEtAvertir).map(|e| {
                format!("Certificat du serveur non vérifiable (empreinte SHA-256 {e})")
            });
            Ok((flux, cle, avertissement))
        }
        Err(erreur) => match rejete {
            Some(empreinte) if cfg.certificat == C::Demander => {
                Err(Echec::CertificatInconnu(empreinte))
            }
            Some(empreinte) => Err(ErreurRdp::Tls(format!(
                "certificat du serveur non vérifiable, refusé (empreinte SHA-256 {empreinte})"
            ))
            .into()),
            None => Err(ErreurRdp::depuis_tls(erreur).into()),
        },
    }
}

/// Séquence de connexion RDP : TCP, négociation X.224, upgrade TLS, CredSSP
/// (NLA), activation de connexion.
async fn connecter(
    cfg: &RdpConfig,
    largeur: u16,
    hauteur: u16,
    evenements: &mpsc::Sender<RdpEvent>,
) -> Result<Ouverture, Echec> {
    // Avant tout échange TLS, passerelle comprise. Sans effet si déjà fait.
    let _ = rustls::crypto::ring::default_provider().install_default();

    let port = cfg.port_ou_defaut();
    let (socket, adresse_locale) = ouvrir_transport(cfg).await?;

    // Canal DRDYNVC + contrôle d'affichage (résolution dynamique).
    // Canal Echo (MS-RDPEECO) : sans réponse, le serveur Windows coupe la session
    // vers 30 s (constaté). Même configuration que RustConn.
    let canaux = DrdynvcClient::new()
        .with_dynamic_channel(DisplayControlClient::new(|_| Ok(Vec::new())))
        .with_dynamic_channel(ironrdp_echo::client::EchoClient::new());
    // Le canal graphique impose une session en 32 bits.
    let canaux = if cfg.couleurs >= 32 {
        canaux
        // Canal graphique EGFX : le serveur Windows y envoie le bureau
        // (décodé par ironrdp-egfx, peint par ironrdp-session dans l'image de
        // session). Sans annonce, un hôte Windows peut figer l'affichage.
        .with_dynamic_channel(ironrdp_egfx::client::GraphicsPipelineClient::new(
            Box::new(crate::gfx::GestionnaireGfx::default()),
            None,
        ))
    } else {
        canaux
    };
    let mut config = config_ironrdp(cfg, largeur, hauteur);
    config.enable_audio_playback = cfg.redirections.son;
    let mut connecteur =
        ClientConnector::new(config, adresse_locale).with_static_channel(canaux);
    let (statiques, suivi, mut avertissements) =
        redirections::preparer(&cfg.redirections, evenements);
    if let Some(canal) = statiques.presse_papiers {
        connecteur = connecteur.with_static_channel(canal);
    }
    if let Some(canal) = statiques.son {
        connecteur = connecteur.with_static_channel(canal);
    }
    if let Some(canal) = statiques.peripheriques {
        connecteur = connecteur.with_static_channel(canal);
    }

    let mut encadre = TokioFramed::new(socket);

    // Négociation X.224 jusqu'au point de mise à niveau de sécurité.
    let a_mettre_a_niveau = connect_begin(&mut encadre, &mut connecteur)
        .await
        .map_err(|e| ErreurRdp::depuis_connecteur(&cfg.host, port, &e))?;

    let (flux_brut, restant) = encadre.into_inner();
    let (flux_tls, cle_publique, avertissement) = passer_en_tls(cfg, flux_brut).await?;
    let mis_a_niveau = mark_as_upgraded(a_mettre_a_niveau, &mut connecteur);

    let mut encadre: FluxEncadre = TokioFramed::new_with_leftover(flux_tls, restant);

    // CredSSP (NLA) puis finalisation de la connexion.
    let mut reseau = ClientReseau;
    let resultat = connect_finalize(
        mis_a_niveau,
        connecteur,
        &mut encadre,
        &mut reseau,
        ServerName::new(&cfg.host),
        cle_publique,
        None,
    )
    .await
    .map_err(|e| ErreurRdp::depuis_connecteur(&cfg.host, port, &e))?;

    match resultat {
        ConnectionOutcome::Connected(resultat) => {
            avertissements.extend(avertissement);
            Ok((encadre, resultat, suivi, avertissements))
        }
        ConnectionOutcome::Redirected(_) => Err(ErreurRdp::Session(
            "le serveur a demandé une redirection de session — non prise en charge".to_string(),
        )
        .into()),
    }
}

/// Connexion TCP au serveur, ou à l'entrée locale du tunnel. Arguments
/// possédés : un futur qui emprunte la configuration n'est pas `Send` ici.
async fn ouvrir_direct(
    adresse: Option<SocketAddr>,
    hote: String,
    port: u16,
) -> std::io::Result<(FluxBrut, SocketAddr)> {
    let socket = match adresse {
        Some(adresse) => TcpStream::connect(adresse).await,
        None => TcpStream::connect((hote, port)).await,
    }?;
    let _ = socket.set_nodelay(true);
    let locale = socket.local_addr()?;
    Ok((FluxBrut::Direct(socket), locale))
}

/// Ouvre le transport vers le serveur : direct (ou par le tunnel), ou par la
/// passerelle RD Gateway.
async fn ouvrir_transport(cfg: &RdpConfig) -> Result<(FluxBrut, SocketAddr), ErreurRdp> {
    let port = cfg.port_ou_defaut();
    let direct = ouvrir_direct(cfg.adresse, cfg.host.clone(), port);

    let Some(passerelle) = &cfg.passerelle else {
        return direct
            .await
            .map_err(|e| ErreurRdp::depuis_tcp(&cfg.host, port, &e));
    };
    if passerelle.seulement_si_necessaire {
        if let Ok(Ok(ouvert)) = tokio::time::timeout(ESSAI_DIRECT, direct).await {
            return Ok(ouvert);
        }
    }
    let cible = GwConnectTarget {
        gw_endpoint: passerelle.serveur.clone(),
        gw_user: passerelle.utilisateur.clone(),
        gw_pass: passerelle.mot_de_passe.clone(),
        smart_card: None,
        server: cfg.host.clone(),
    };
    // La bibliothèque de passerelle produit un futur que `tokio::spawn` refuse :
    // l'ouverture est menée sur un fil bloquant, le canal obtenu revient ici.
    let nom = passerelle.serveur.clone();
    let runtime = tokio::runtime::Handle::current();
    let (canal, locale) = tokio::task::spawn_blocking(move || {
        // Certificat vérifié : les identifiants de la passerelle traversent Internet.
        runtime.block_on(GwClient::connect_with_port_and_certificate_validation(
            &cible,
            "Moskito",
            port,
            CertificateValidation::Strict,
            None,
        ))
    })
    .await
    .map_err(|e| ErreurRdp::Session(format!("passerelle RDP {nom} : {e}")))?
    .map_err(|e| ErreurRdp::Session(format!("passerelle RDP {nom} : {}", chaine_des_causes(&e))))?;
    Ok((FluxBrut::Passerelle(Box::new(canal)), locale))
}

/// Une erreur et ses causes, sur une ligne.
fn chaine_des_causes(erreur: &dyn std::error::Error) -> String {
    let mut texte = erreur.to_string();
    let mut cause = erreur.source();
    while let Some(c) = cause {
        texte.push_str(&format!(" : {c}"));
        cause = c.source();
    }
    texte
}

/// Options de performance annoncées au serveur.
fn drapeaux(experience: &Experience) -> PerformanceFlags {
    let choix = [
        (!experience.fond, PerformanceFlags::DISABLE_WALLPAPER),
        (!experience.themes, PerformanceFlags::DISABLE_THEMING),
        (experience.lissage_polices, PerformanceFlags::ENABLE_FONT_SMOOTHING),
        (experience.composition, PerformanceFlags::ENABLE_DESKTOP_COMPOSITION),
        (!experience.animations_menus, PerformanceFlags::DISABLE_MENUANIMATIONS),
        (!experience.contenu_pendant_deplacement, PerformanceFlags::DISABLE_FULLWINDOWDRAG),
        (!experience.ombre_curseur, PerformanceFlags::DISABLE_CURSOR_SHADOW),
    ];
    choix
        .into_iter()
        .filter(|(actif, _)| *actif)
        .fold(PerformanceFlags::empty(), |tous, (_, d)| tous | d)
}

/// Boucle d'événements de la session active : trames serveur, entrées
/// utilisateur, émissions de mise à jour d'écran (~30 im/s).
#[allow(clippy::too_many_arguments)] // interne : la session pilote tout en parallèle
/// Prochaine demande du canal presse-papiers (jamais, s'il n'est pas partagé).
async fn message_presse(suivi: &mut Option<redirections::Suivi>) -> ClipboardMessage {
    if let Some(suivi) = suivi {
        if let Some(message) = suivi.messages.recv().await {
            return message;
        }
    }
    std::future::pending().await
}

/// Transforme une demande du presse-papiers en trame à envoyer. Un refus du
/// canal ne coupe pas la session.
fn trame_presse(
    actif: &mut ironrdp_session::ActiveStage,
    message: ClipboardMessage,
) -> Result<Vec<ActiveStageOutput>, ErreurRdp> {
    let Some(canal) = actif.get_svc_processor_mut::<CliprdrClient>() else {
        return Ok(Vec::new());
    };
    let Some(messages) = redirections::appliquer(canal, message) else {
        return Ok(Vec::new());
    };
    let trame = actif
        .process_svc_processor_messages(messages)
        .map_err(ErreurRdp::depuis_session)?;
    Ok(vec![ActiveStageOutput::ResponseFrame(trame)])
}

/// Réponses différées des lecteurs et des ports.
fn trame_peripheriques(
    actif: &mut ironrdp_session::ActiveStage,
) -> Result<Vec<ActiveStageOutput>, ErreurRdp> {
    let Some(canal) = actif.get_svc_processor_mut::<Rdpdr>() else {
        return Ok(Vec::new());
    };
    let messages = canal.poll_deferred_messages().unwrap_or_default();
    if messages.is_empty() {
        return Ok(Vec::new());
    }
    let trame = actif
        .process_svc_processor_messages(ironrdp_svc::SvcProcessorMessages::<Rdpdr>::from(messages))
        .map_err(ErreurRdp::depuis_session)?;
    Ok(vec![ActiveStageOutput::ResponseFrame(trame)])
}

async fn session_active(
    encadre: FluxEncadre,
    resultat: ironrdp_connector::ConnectionResult,
    mut suivi_presse: Option<redirections::Suivi>,
    commandes: &mut mpsc::UnboundedReceiver<Commande>,
    evenements: &mpsc::Sender<RdpEvent>,
) -> Result<Reprise, ErreurRdp> {
    let (mut lecteur, mut ecrivain) = split_tokio_framed(encadre);
    let taille = resultat.desktop_size;
    let mut image = DecodedImage::new(PixelFormat::RgbA32, taille.width, taille.height);
    let usine_activation = resultat.activation_factory;

    let mut actif = ActiveStageBuilder {
        static_channels: resultat.static_channels,
        user_channel_id: resultat.user_channel_id,
        io_channel_id: resultat.io_channel_id,
        message_channel_id: resultat.message_channel_id,
        share_id: resultat.share_id,
        compression_type: resultat.compression_type,
        enable_server_pointer: resultat.enable_server_pointer,
        pointer_software_rendering: resultat.pointer_software_rendering,
    }
    .build();

    emettre(evenements, RdpEvent::Connected).await;
    // Toujours annoncée, même égale à la demande : après une reconnexion,
    // l'appelant a encore le tampon de la session précédente.
    let mut suivi = SuiviTaille::default();
    if let Some(annonce) = suivi.changement(taille.width, taille.height) {
        emettre(evenements, annonce).await;
    }

    let mut collecteur = CollecteurMaj::default();
    let mut redim = Redimension::default();
    let mut maintien = tokio::time::interval_at(
        tokio::time::Instant::now() + INTERVALLE_MAINTIEN,
        INTERVALLE_MAINTIEN,
    );
    let mut bascule = false;
    // Presse-papiers local et demandes différées des périphériques.
    let mut ronde = tokio::time::interval(std::time::Duration::from_millis(500));
    ronde.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let raison = 'boucle: loop {
        let echeance = collecteur.echeance(std::time::Instant::now());
        let sorties = tokio::select! {
            trame = lecteur.read_pdu() => {
                let (action, donnees) = trame
                    .map_err(|e| ErreurRdp::depuis_session(format!("le serveur a coupé la connexion ({e})")))?;
                let recu_a = lecteur.last_read_at();
                actif
                    .process(&mut image, action, &donnees, recu_a)
                    .map_err(ErreurRdp::depuis_session)?
            }
            commande = commandes.recv() => {
                match commande {
                    None | Some(Commande::Deconnexion) => {
                        // Fermeture propre : la poignée est droppée ou l'utilisateur
                        // a demandé la déconnexion.
                        actif.graceful_shutdown().map_err(ErreurRdp::depuis_session)?
                    }
                    Some(Commande::Saisie(evenements_input)) => {
                        actif
                            .process_fastpath_input(&mut image, &evenements_input)
                            .map_err(ErreurRdp::depuis_session)?
                    }
                    Some(Commande::Redimensionnement { largeur, hauteur }) => {
                        redim.demander(largeur, hauteur, std::time::Instant::now());
                        Vec::new()
                    }
                }
            }
            message = message_presse(&mut suivi_presse) => {
                trame_presse(&mut actif, message)?
            }
            _ = ronde.tick() => {
                let mut sorties = Vec::new();
                let change = suivi_presse
                    .as_ref()
                    .is_some_and(|s| s.partage.lock().is_ok_and(|mut p| p.a_change()));
                if change {
                    let copie = ClipboardMessage::SendInitiateCopy(redirections::formats_texte());
                    sorties.extend(trame_presse(&mut actif, copie)?);
                }
                sorties.extend(trame_peripheriques(&mut actif)?);
                sorties
            }
            _ = maintien.tick() => {
                bascule = !bascule;
                let decalage = if bascule { 2 } else { 1 };
                let x = image.width().saturating_sub(decalage);
                let y = image.height().saturating_sub(1);
                actif
                    .process_fastpath_input(&mut image, &[evenement_deplacement(x, y)])
                    .map_err(ErreurRdp::depuis_session)?
            }
            _ = tokio::time::sleep_until(tokio::time::Instant::from_std(echeance)), if !collecteur.est_vide() => {
                let mut plein = false;
                for rect in collecteur.vider(std::time::Instant::now()) {
                    // Ne jamais bloquer ici : si l'interface ne suit pas, la boucle
                    // cesserait de lire le socket et le serveur couperait la session
                    // (~30 s). La zone est remise dans le collecteur et relue plus
                    // tard depuis l'image du moteur (rien n'est perdu).
                    if !emettre_mise_a_jour(&image, rect, evenements) {
                        collecteur.ajouter(rect);
                        plein = true;
                    }
                }
                if plein {
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
                Vec::new()
            }
        };

        // Le canal graphique (`ResetGraphics`) change la taille de l'image
        // sans désactivation-réactivation : l'annoncer avant ses pixels, sinon
        // l'appelant les rejette comme hors tampon et le bureau reste noir.
        if let Some(annonce) = suivi.changement(image.width(), image.height()) {
            collecteur.vider_sans_delai();
            emettre(evenements, annonce).await;
            collecteur.ajouter(Rectangle::new(0, 0, image.width(), image.height()));
        }

        // Relu à chaque tour : le canal d'affichage est annoncé après
        // l'ouverture, et la ronde garantit un passage à l'échéance.
        let pret = actif.display_control_capabilities().is_some();
        match redim.suite((image.width(), image.height()), pret, std::time::Instant::now()) {
            Suite::Rien => {}
            Suite::Envoyer(largeur, hauteur) => {
                if let Some(trame) = actif.encode_resize(u32::from(largeur), u32::from(hauteur), None, None) {
                    let trame = trame.map_err(ErreurRdp::depuis_session)?;
                    ecrivain
                        .write_all(&trame)
                        .await
                        .map_err(|e| ErreurRdp::depuis_session(format!("envoi du redimensionnement ({e})")))?;
                }
            }
            // Pas de canal de contrôle d'affichage : reconnexion avec la
            // nouvelle résolution (comme mstsc).
            Suite::Reconnecter(largeur, hauteur) => {
                return Ok(Reprise::Reconnexion { largeur, hauteur });
            }
        }

        for sortie in sorties {
            match sortie {
                ActiveStageOutput::ResponseFrame(trame) => {
                    ecrivain
                        .write_all(&trame)
                        .await
                        .map_err(|e| ErreurRdp::depuis_session(format!("envoi vers le serveur ({e})")))?;
                }
                ActiveStageOutput::GraphicsUpdate(rect) => {
                    collecteur.ajouter(Rectangle::inclusif(rect.left, rect.top, rect.right, rect.bottom));
                }
                ActiveStageOutput::DeactivateAll => {
                    // Séquence Désactivation-Réactivation : le serveur renégocie
                    // la session (changement de résolution, réinitialisation…).
                    let mut activation = usine_activation.create();
                    let mut buf = WriteBuf::new();
                    let nouvelle_taille = loop {
                        let ecrit = single_sequence_step_read(&mut lecteur, &mut activation, &mut buf)
                            .await
                            .map_err(ErreurRdp::depuis_session)?;
                        if ecrit.size().is_some() {
                            ecrivain.write_all(buf.filled()).await.map_err(|e| {
                                ErreurRdp::depuis_session(format!("réactivation de la session ({e})"))
                            })?;
                        }
                        if let ConnectionActivationState::Finalized {
                            desktop_size,
                            share_id,
                            enable_server_pointer,
                            pointer_software_rendering,
                            ..
                        } = activation.connection_activation_state()
                        {
                            image = DecodedImage::new(PixelFormat::RgbA32, desktop_size.width, desktop_size.height);
                            actif.set_fastpath_processor(
                                fast_path::ProcessorBuilder {
                                    io_channel_id: activation.io_channel_id(),
                                    user_channel_id: activation.user_channel_id(),
                                    share_id,
                                    enable_server_pointer,
                                    pointer_software_rendering,
                                }
                                .build(),
                            );
                            actif.set_share_id(share_id);
                            actif.set_enable_server_pointer(enable_server_pointer);
                            break (desktop_size.width, desktop_size.height);
                        }
                    };
                    {
                        // Le contenu du tampon a changé : tout repeindre.
                        let (largeur, hauteur) = nouvelle_taille;
                        collecteur.vider_sans_delai();
                        if let Some(annonce) = suivi.changement(largeur, hauteur) {
                            emettre(evenements, annonce).await;
                        }
                        collecteur.ajouter(Rectangle::new(0, 0, largeur, hauteur));
                    }
                }
                ActiveStageOutput::Terminate(raison) => break 'boucle raison,
                ActiveStageOutput::ServerRedirection(_) => {
                    return Err(ErreurRdp::Session(
                        "le serveur a demandé une redirection de session — non prise en charge".to_string(),
                    ));
                }
                // Curseur, notifications de session, UDP multitransport, auto-
                // détection : sans effet pour le rendu embarqué.
                ActiveStageOutput::PointerDefault
                | ActiveStageOutput::PointerHidden
                | ActiveStageOutput::PointerPosition { .. }
                | ActiveStageOutput::PointerBitmap(_)
                | ActiveStageOutput::MonitorLayout(_)
                | ActiveStageOutput::WindowingOrders(_)
                | ActiveStageOutput::WindowSurfaceUpdates(_)
                | ActiveStageOutput::SaveSessionInfo { .. }
                | ActiveStageOutput::SessionId(_)
                | ActiveStageOutput::MultitransportRequest(_)
                | ActiveStageOutput::AutoDetect(_)
                | ActiveStageOutput::AutoReconnectCookie(_)
                | ActiveStageOutput::LogonErrors(_)
                | ActiveStageOutput::AutoReconnectFailed => {}
            }
        }
    };

    emettre(
        evenements,
        RdpEvent::Disconnected {
            reason: raison_deconnexion(&raison),
        },
    )
    .await;
    Ok(Reprise::Termine)
}

/// Dernière taille de bureau annoncée à l'appelant.
#[derive(Debug, Default)]
struct SuiviTaille(Option<(u16, u16)>);

impl SuiviTaille {
    /// [`RdpEvent::Resized`] à émettre si l'image a une taille non annoncée.
    fn changement(&mut self, width: u16, height: u16) -> Option<RdpEvent> {
        if self.0.replace((width, height)) == Some((width, height)) {
            return None;
        }
        Some(RdpEvent::Resized { width, height })
    }
}

/// Envoie une mise à jour d'écran (rectangle RGBA compact extrait du décodeur)
/// sans attendre. Faux si le canal est plein (la zone
/// doit être renvoyée plus tard) ; vrai si envoyée ou sans objet.
fn emettre_mise_a_jour(image: &DecodedImage, rect: Rectangle, evenements: &mpsc::Sender<RdpEvent>) -> bool {
    if let Some(pixels) = frame::extraire_rgba(image.data(), image.stride(), &rect) {
        let envoi = evenements.try_send(RdpEvent::FrameUpdate {
            x: rect.x,
            y: rect.y,
            width: rect.largeur,
            height: rect.hauteur,
            pixels,
        });
        return !matches!(envoi, Err(mpsc::error::TrySendError::Full(_)));
    }
    true
}

async fn emettre(evenements: &mpsc::Sender<RdpEvent>, evenement: RdpEvent) {
    let _ = evenements.send(evenement).await;
}

/// Raison de déconnexion affichable en français.
fn raison_deconnexion(raison: &GracefulDisconnectReason) -> String {
    match raison {
        GracefulDisconnectReason::UserInitiated => "déconnexion demandée par l'utilisateur".to_string(),
        GracefulDisconnectReason::ServerInitiated => "déconnexion demandée par le serveur".to_string(),
        GracefulDisconnectReason::Other(description) => description.clone(),
    }
}

// ----- Réseau CredSSP -----

/// Client réseau pour la séquence CredSSP.
///
/// NTLM ne nécessite aucun échange réseau supplémentaire ; les requêtes Kerberos
/// par proxy KDC ne sont pas prises en charge (limitation documentée) et
/// échouent avec un message explicite.
struct ClientReseau;

impl NetworkClient for ClientReseau {
    fn send(&mut self, _requete: &NetworkRequest) -> impl Future<Output = ConnectorResult<Vec<u8>>> {
        std::future::ready(Err(ironrdp_connector::general_err!(
            "authentification Kerberos par proxy KDC non prise en charge (utilisez NTLM)"
        )))
    }
}

// ----- Configuration de la connexion IronRDP -----

/// Construit la configuration du connecteur IronRDP à partir de la
/// configuration Moskito (testable : la construction est pure).
fn config_ironrdp(cfg: &RdpConfig, largeur: u16, hauteur: u16) -> ironrdp_connector::Config {
    ironrdp_connector::Config {
        desktop_size: DesktopSize {
            width: largeur,
            height: hauteur,
        },
        monitor_layout: None,
        // Échelle 100 % (comme RustConn, `scale_factor` par défaut).
        desktop_scale_factor: 100,
        desktop_physical_size: None,
        desktop_orientation: None,
        device_scale_factor: None,
        monitor_extended_layout: None,
        relative_mouse_input: false,
        enable_tls: cfg.securite != crate::Securite::Nla,
        enable_credssp: cfg.securite != crate::Securite::Tls,
        enable_standard_rdp_security: false,
        credentials: Credentials::UsernamePassword {
            username: cfg.username.clone(),
            password: cfg.password.clone().unwrap_or_default(),
        },
        domain: cfg.domain.clone(),
        client_build: 0,
        client_name: "Moskito".to_string(),
        keyboard_type: gcc::KeyboardType::IBM_ENHANCED,
        keyboard_subtype: 0,
        keyboard_functional_keys_count: 12,
        keyboard_layout: 0,
        connection_type: gcc::ConnectionType::Lan,
        ime_file_name: String::new(),
        bitmap: Some(BitmapConfig {
            lossy_compression: false,
            color_depth: cfg.couleurs,
            codecs: BitmapCodecs(Vec::new()),
        }),
        dig_product_id: String::new(),
        client_dir: String::new(),
        alternate_shell: String::new(),
        work_dir: String::new(),
        remote_application_mode: false,
        rail_support_level: RailSupportLevel::empty(),
        platform: MajorPlatformType::UNIX,
        hardware_id: None,
        request_data: None,
        // Le nom d'utilisateur/mot de passe passés sont transmis au serveur
        // (comme mstsc) : pas d'écran de connexion graphique en plus.
        // Ouverture de session automatique seulement avec identifiants complets
        // (RustConn) : sans mot de passe, le serveur doit afficher son invite.
        autologon: !cfg.username.is_empty()
            && cfg.password.as_deref().is_some_and(|mdp| !mdp.is_empty()),
        enable_audio_playback: false,
        enable_audio_capture: false,
        performance_flags: drapeaux(&cfg.experience),
        license_cache: None,
        timezone_info: TimezoneInfo::default(),
        // Compression en bloc RDP 6.1 (comme RustConn) : réduit les PDU envoyées
        // par le serveur, surtout en qualité sans perte.
        compression_type: Some(CompressionType::Rdp61),
        // Pointeur rendu dans le tampon par IronRDP : le curseur fait partie des
        // mises à jour de pixels envoyées à l'UI.
        enable_server_pointer: true,
        // Curseur matériel : le serveur envoie son image de pointeur à part
        // (comme RustConn), le curseur n'est pas recopié dans le tampon.
        pointer_software_rendering: false,
        multitransport_flags: None,
        // Annonce du canal EGFX : indispensable pour qu'un hôte Windows
        // ouvre le canal ([MS-RDPEGFX] 1.5.1), sinon le bureau peut figer.
        support_dyn_vc_gfx_protocol: cfg.couleurs >= 32,
    }
}

impl fmt::Debug for RdpClient {
    /// Affichage de débogage : aucune donnée de session.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RdpClient").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests_taille {
    use super::*;

    #[test]
    fn la_taille_initiale_est_toujours_annoncee() {
        let mut suivi = SuiviTaille::default();
        assert_eq!(suivi.changement(1600, 900), Some(RdpEvent::Resized { width: 1600, height: 900 }));
        assert_eq!(suivi.changement(1600, 900), None);
    }

    #[test]
    fn un_changement_sans_reactivation_est_annonce() {
        let mut suivi = SuiviTaille::default();
        suivi.changement(1280, 720);
        assert_eq!(suivi.changement(1920, 1080), Some(RdpEvent::Resized { width: 1920, height: 1080 }));
    }
}

#[cfg(test)]
mod tests_reglages {
    use super::*;
    use crate::Passerelle;

    #[test]
    fn l_experience_par_defaut_reste_celle_d_avant() {
        assert_eq!(drapeaux(&Experience::default()), PerformanceFlags::default());
    }

    #[test]
    fn chaque_case_decochee_est_annoncee_au_serveur() {
        let cfg = RdpConfig {
            couleurs: 16,
            experience: Experience {
                fond: false,
                themes: false,
                lissage_polices: false,
                composition: true,
                animations_menus: true,
                contenu_pendant_deplacement: true,
                ombre_curseur: false,
            },
            ..RdpConfig::default()
        };
        let demande = config_ironrdp(&cfg, 800, 600);
        assert_eq!(
            demande.performance_flags,
            PerformanceFlags::DISABLE_WALLPAPER
                | PerformanceFlags::DISABLE_THEMING
                | PerformanceFlags::ENABLE_DESKTOP_COMPOSITION
                | PerformanceFlags::DISABLE_CURSOR_SHADOW
        );
        assert_eq!(demande.bitmap.map(|b| b.color_depth), Some(16));
        // Sous 32 bits, le canal graphique n'est pas annoncé.
        assert!(!demande.support_dyn_vc_gfx_protocol);
    }

    #[tokio::test]
    async fn une_passerelle_injoignable_est_nommee_dans_l_erreur() {
        // Port fermé sur la boucle locale.
        let cfg = RdpConfig {
            host: "serveur.demo.example".to_string(),
            passerelle: Some(Passerelle {
                serveur: "127.0.0.1:1".to_string(),
                utilisateur: "user-demo".to_string(),
                mot_de_passe: "D3mo-P@ss".to_string(),
                seulement_si_necessaire: false,
            }),
            ..RdpConfig::default()
        };
        let erreur = ouvrir_transport(&cfg).await.err().expect("échec");
        assert!(erreur.message().contains("passerelle RDP 127.0.0.1:1"), "{}", erreur.message());
    }

    #[tokio::test]
    async fn si_le_serveur_repond_en_direct_la_passerelle_est_evitee() {
        let ecoute = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let cfg = RdpConfig {
            host: "serveur.demo.example".to_string(),
            adresse: Some(ecoute.local_addr().unwrap()),
            passerelle: Some(Passerelle {
                serveur: "127.0.0.1:1".to_string(),
                utilisateur: String::new(),
                mot_de_passe: String::new(),
                seulement_si_necessaire: true,
            }),
            ..RdpConfig::default()
        };
        assert!(ouvrir_transport(&cfg).await.is_ok());
    }
}
