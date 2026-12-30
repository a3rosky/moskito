//! Sessions distantes exposées à l'interface web.
//!
//! - sessions **terminal** (SSH, Telnet) : les octets distants alimentent
//!   l'émulateur VT [`moskito_terminal::Emulator`] côté serveur, et la grille
//!   rendue part vers le navigateur en JSON (texte + styles par ligne) ;
//! - sessions **RDP** : les rectangles de mise à jour du
//!   [`moskito_rdp::FrameBuffer`] partent en binaire (en-tête x/y/largeur/
//!   hauteur puis pixels RGBA) vers un canvas.
//!
//! Chaque session diffuse ses événements sur un canal `broadcast` consommé par
//! le WebSocket de l'onglet, et reçoit ses actions (saisie, tailles, clics)
//! sur un canal `mpsc`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use moskito_net::session::{Authentification, SessionConfig, SessionEvent};
use moskito_net::ssh::SshSession;
use moskito_net::telnet::TelnetSession;
use moskito_net::tunnel::{self, Redirection};
use moskito_net::Echec;

use crate::cles::{Cible, REGLAGE_RELAIS, REGLAGE_SERVEUR};
use moskito_rdp::{Certificat, Redirections, Securite,
    Experience, MouseButton, Passerelle, RdpClient, RdpConfig, RdpEvent, HAUTEUR_DEFAUT,
    LARGEUR_DEFAUT, PORT_RDP_DEFAUT,
};
use moskito_rdp::frame::{ajuster_taille, CollecteurMaj, FrameBuffer, Rectangle};
use moskito_core::model::Protocol;
use moskito_core::options::AppOptions;
use moskito_terminal::{Emulator, TerminalColor};
use tokio::sync::{broadcast, mpsc};

use crate::encodage::Encodage;
use crate::modele::{ConfigTunnel, ConnexionEffective};

/// Message diffusé vers le WebSocket de l'onglet.
#[derive(Debug, Clone)]
pub enum MessageSession {
    /// Message JSON (écran, fin, erreur, tailles).
    Json(serde_json::Value),
    /// Image binaire (mise à jour RDP).
    Binaire(Vec<u8>),
}

/// Action envoyée par le navigateur vers la session.
#[derive(Debug, Clone)]
pub enum ActionSession {
    /// Octets de saisie (terminal).
    Saisie(Vec<u8>),
    /// Nouvelle taille du terminal.
    Taille { colonnes: u16, lignes: u16 },
    /// Clic souris RDP.
    Souris { x: u16, y: u16, bouton: u8, presse: bool },
    /// Déplacement du pointeur RDP.
    Deplace { x: u16, y: u16 },
    /// Molette RDP.
    Molette { x: u16, y: u16, delta: i16 },
    /// Touche RDP (scancode PS/2).
    Touche { scancode: u16, presse: bool, etendue: bool },
    /// Caractère unicode RDP.
    Unicode { code: u16 },
    /// Nouvelle taille de la session RDP.
    TailleRdp { largeur: u16, hauteur: u16 },
    /// Défilement dans l'historique du terminal (positif : vers le haut).
    Defiler { lignes: i32 },
    /// Renvoyer l'écran complet (l'onglet a manqué des mises à jour).
    Rafraichir,
    /// L'onglet RDP est affiché ou masqué.
    Visible(bool),
    /// Fermer la session.
    Fermer,
}

impl ActionSession {
    /// Vrai pour ce qui agit sur la machine distante (clavier, souris) :
    /// refusé tant que le coffre est verrouillé.
    pub fn est_une_saisie(&self) -> bool {
        matches!(
            self,
            Self::Saisie(_)
                | Self::Souris { .. }
                | Self::Deplace { .. }
                | Self::Molette { .. }
                | Self::Touche { .. }
                | Self::Unicode { .. }
        )
    }
}

/// Type de rendu d'une session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeSession {
    /// Terminal (SSH, Telnet).
    Terminal,
    /// Bureau RDP.
    Rdp,
}

impl TypeSession {
    /// Libellé envoyé à l'UI.
    pub fn libelle(self) -> &'static str {
        match self {
            TypeSession::Terminal => "term",
            TypeSession::Rdp => "rdp",
        }
    }
}

/// Session ouverte, avec ses canaux.
pub struct SessionActive {
    /// Type de rendu.
    pub type_session: TypeSession,
    /// Canal des actions du navigateur.
    pub actions: mpsc::Sender<ActionSession>,
    /// Canal de diffusion des événements.
    pub diffusion: broadcast::Sender<MessageSession>,
}

/// Gestionnaire des sessions ouvertes.
#[derive(Clone, Default)]
pub struct GestionnaireSessions {
    inner: Arc<Mutex<HashMap<String, SessionActive>>>,
    compteur: Arc<std::sync::atomic::AtomicU64>,
}

impl GestionnaireSessions {
    /// Crée un gestionnaire vide.
    pub fn nouveau() -> Self {
        Self::default()
    }

    /// Enregistre une session et renvoie son identifiant.
    fn enregistrer(&self, type_session: TypeSession, actions: mpsc::Sender<ActionSession>) -> (String, broadcast::Sender<MessageSession>) {
        let id = format!(
            "s{}",
            self.compteur
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                + 1
        );
        let (diffusion, _) = broadcast::channel(64);
        if let Ok(mut sessions) = self.inner.lock() {
            sessions.insert(
                id.clone(),
                SessionActive {
                    type_session,
                    actions,
                    diffusion: diffusion.clone(),
                },
            );
        }
        (id, diffusion)
    }

    /// S'abonne aux événements d'une session.
    pub fn abonner(&self, id: &str) -> Option<broadcast::Receiver<MessageSession>> {
        self.inner
            .lock()
            .ok()
            .and_then(|s| s.get(id).map(|s| s.diffusion.subscribe()))
    }

    /// Envoie une action à une session.
    pub async fn agir(&self, id: &str, action: ActionSession) -> bool {
        let canal = self
            .inner
            .lock()
            .ok()
            .and_then(|s| s.get(id).map(|s| s.actions.clone()));
        match canal {
            Some(canal) => canal.send(action).await.is_ok(),
            None => false,
        }
    }

    /// Ferme une session (fin de session demandée par l'UI).
    pub async fn fermer(&self, id: &str) {
        // Une session dont la tâche n'écoute plus est retirée ici.
        if !self.agir(id, ActionSession::Fermer).await {
            self.retirer(id);
        }
    }

    /// Retire une session du registre.
    fn retirer(&self, id: &str) {
        if let Ok(mut sessions) = self.inner.lock() {
            sessions.remove(id);
        }
    }

    /// Ouvre la session correspondant à une connexion résolue, à travers le
    /// tunnel SSH `via` le cas échéant.
    pub fn ouvrir(
        &self,
        connexion: &ConnexionEffective,
        params: &Params,
        via: Option<ConfigTunnel>,
    ) -> Result<(String, TypeSession), String> {
        if !connexion.protocole.est_pris_en_charge() {
            return Err(format!(
                "Le protocole {} n'est plus pris en charge (la connexion est conservée)",
                connexion.protocole.libelle()
            ));
        }
        let hote = connexion.hote.clone();
        if hote.trim().is_empty() {
            return Err("Aucun hôte défini pour cette connexion".to_string());
        }
        let port = if connexion.port > 0 { connexion.port as u16 } else { 0 };
        let via = via.map(config_tunnel);
        match connexion.protocole {
            Protocol::SSH1 | Protocol::SSH2 => {
                let mut config = config_reseau(connexion, config_port(port, 22));
                regler_ssh(&mut config, params)?;
                let via = via.or_else(|| relais(&config, &connexion.id, params));
                let cible = Cible::nouvelle(
                    &mut config,
                    &connexion.id,
                    REGLAGE_SERVEUR,
                    reglage(params, REGLAGE_SERVEUR),
                );
                let terminal = Terminal {
                    encodage: Encodage::depuis(reglage(params, "Ssh.Encodage").unwrap_or_default()),
                    historique: Some(
                        reglage(params, "Ssh.Historique").and_then(|n| n.parse().ok()).unwrap_or(5000),
                    ),
                };
                self.ouvrir_terminal(config, Some(cible), via, terminal)
            }
            Protocol::Telnet => {
                let config = config_reseau(connexion, config_port(port, 23));
                self.ouvrir_terminal(config, None, via, Terminal::default())
            }
            Protocol::RDP => self.ouvrir_rdp(config_rdp(connexion, params), via),
            autre => Err(format!("Le protocole {autre} n'est plus pris en charge")),
        }
    }

    /// Ouvre une session terminal (SSH ou Telnet).
    fn ouvrir_terminal(
        &self,
        mut config: SessionConfig,
        // Serveur SSH à vérifier ; `None` en Telnet.
        ssh: Option<Cible>,
        via: Option<Saut>,
        terminal: Terminal,
    ) -> Result<(String, TypeSession), String> {
        if config.host.trim().is_empty() {
            return Err("Aucun hôte défini pour cette connexion".to_string());
        }
        let (canal_actions, actions_rx) = mpsc::channel(256);
        let (id, diffusion) = self.enregistrer(TypeSession::Terminal, canal_actions);
        let id_tache = id.clone();
        let gestionnaire = self.clone();
        // La connexion tokio est lancée depuis la tâche (runtime serveur).
        tokio::spawn(async move {
            attendre_onglet(&diffusion).await;
            // Le tunnel reste ouvert aussi longtemps que la session.
            let _tunnel = match via {
                Some(via) => match tunnel::ouvrir(&via.config, &config.host, config.port).await {
                    Ok(ouvert) => {
                        config.host = ouvert.adresse.ip().to_string();
                        config.port = ouvert.adresse.port();
                        Some(ouvert)
                    }
                    Err(echec) => {
                        annoncer_echec(&diffusion, &via.cible, echec);
                        gestionnaire.retirer(&id_tache);
                        return;
                    }
                },
                None => None,
            };
            let (mut session, mut rx) = if ssh.is_some() {
                SshSession::connect(config)
            } else {
                TelnetSession::connect(config)
            };
            let mut emu = Emulator::new(120, 40);
            if let Some(lignes) = terminal.historique {
                emu.set_historique(lignes);
            }
            let mut actions_rx = actions_rx;
            boucle_terminal(
                &mut session,
                &mut rx,
                &mut emu,
                terminal.encodage,
                ssh,
                &mut actions_rx,
                &diffusion,
            )
            .await;
            gestionnaire.retirer(&id_tache);
        });
        Ok((id, TypeSession::Terminal))
    }

    /// Ouvre une session RDP.
    fn ouvrir_rdp(
        &self,
        mut config: RdpConfig,
        via: Option<Saut>,
    ) -> Result<(String, TypeSession), String> {
        let (canal_actions, actions_rx) = mpsc::channel(256);
        let (id, diffusion) = self.enregistrer(TypeSession::Rdp, canal_actions);
        let id_tache = id.clone();
        let gestionnaire = self.clone();
        tokio::spawn(async move {
            attendre_onglet(&diffusion).await;
            let _tunnel = match via {
                Some(via) => match tunnel::ouvrir(&via.config, &config.host, config.port).await {
                    Ok(ouvert) => {
                        config.adresse = Some(ouvert.adresse);
                        // Le tunnel est le chemin voulu : pas de passerelle en plus.
                        config.passerelle = None;
                        Some(ouvert)
                    }
                    Err(echec) => {
                        annoncer_echec(&diffusion, &via.cible, echec);
                        gestionnaire.retirer(&id_tache);
                        return;
                    }
                },
                None => None,
            };
            let (client, rx) = RdpClient::connect(config);
            boucle_rdp(client, rx, actions_rx, &diffusion).await;
            gestionnaire.retirer(&id_tache);
        });
        Ok((id, TypeSession::Rdp))
    }

}

/// Attend que l'onglet écoute avant de se connecter : une erreur immédiate
/// (hôte injoignable) serait sinon diffusée dans le vide.
async fn attendre_onglet(diffusion: &broadcast::Sender<MessageSession>) {
    for _ in 0..250 {
        if diffusion.receiver_count() > 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Cause annoncée quand une session tombe en panne.
const ERREUR_INTERNE: &str = "Session interrompue par une erreur interne";

/// Message de fin de session.
fn fin(raison: &str) -> MessageSession {
    MessageSession::Json(serde_json::json!({ "t": "fin", "raison": raison }))
}

/// Fin de session sur un échec : l'interface l'affiche comme tel.
fn fin_en_echec(cause: &str) -> MessageSession {
    MessageSession::Json(serde_json::json!({ "t": "fin", "raison": cause, "echec": true }))
}

/// Échec d'un tunnel : une clé à vérifier devient une question.
fn annoncer_echec(diffusion: &broadcast::Sender<MessageSession>, cible: &Cible, echec: Echec) {
    let _ = diffusion.send(match echec {
        Echec::Cle(refusee) => {
            let _ = diffusion.send(MessageSession::Json(cible.question(&refusee)));
            fin("clé du serveur à vérifier")
        }
        Echec::Autre(message) => fin_en_echec(&message),
    });
}

/// Message d'erreur (la session peut continuer).
fn erreur(message: &str) -> MessageSession {
    MessageSession::Json(serde_json::json!({ "t": "erreur", "message": message }))
}

/// Annonce de la taille du bureau distant.
fn taille(largeur: u16, hauteur: u16) -> MessageSession {
    MessageSession::Json(serde_json::json!({ "t": "taille", "largeur": largeur, "hauteur": hauteur }))
}

type Params = std::collections::BTreeMap<String, String>;

/// Réglage renseigné.
fn reglage<'a>(params: &'a Params, cle: &str) -> Option<&'a str> {
    params.get(cle).map(|v| v.trim()).filter(|v| !v.is_empty())
}

/// Case cochée (`defaut` si le réglage est absent).
fn coche(params: &Params, cle: &str, defaut: bool) -> bool {
    reglage(params, cle).map_or(defaut, |v| v == "true")
}

/// Configuration SSH ou Telnet d'une connexion.
fn config_reseau(connexion: &ConnexionEffective, port: u16) -> SessionConfig {
    SessionConfig {
        host: connexion.hote.clone(),
        port,
        username: connexion.identifiants.utilisateur.clone(),
        password: Some(connexion.identifiants.mot_de_passe.clone()),
        ..SessionConfig::default()
    }
}

/// Réglages d'un terminal appliqués de ce côté-ci de la connexion.
#[derive(Default)]
struct Terminal {
    encodage: Encodage,
    historique: Option<usize>,
}

/// Configuration SSH d'une connexion (et son tunnel ou relais), pour le
/// transfert de fichiers.
pub fn config_ssh(
    connexion: &ConnexionEffective,
    params: &Params,
    via: Option<ConfigTunnel>,
) -> Result<(SessionConfig, Cible, Option<Saut>), String> {
    let port = if connexion.port > 0 { connexion.port as u16 } else { 0 };
    let mut config = config_reseau(connexion, config_port(port, 22));
    regler_ssh(&mut config, params)?;
    // Les redirections appartiennent au terminal, pas au transfert.
    config.tunnels_locaux.clear();
    config.tunnels_distants.clear();
    let via = via.map(config_tunnel).or_else(|| relais(&config, &connexion.id, params));
    let cible = Cible::nouvelle(
        &mut config,
        &connexion.id,
        REGLAGE_SERVEUR,
        reglage(params, REGLAGE_SERVEUR),
    );
    Ok((config, cible, via))
}

/// Serveur de rebond et de quoi vérifier sa clé.
pub struct Saut {
    pub config: SessionConfig,
    pub cible: Cible,
}

/// Rebond SSH d'une connexion, pour ce qui n'est pas une session.
pub fn saut(tunnel: ConfigTunnel) -> Saut {
    config_tunnel(tunnel)
}

fn config_tunnel(tunnel: ConfigTunnel) -> Saut {
    let port = if tunnel.connexion.port > 0 { tunnel.connexion.port as u16 } else { 0 };
    let mut config = config_reseau(&tunnel.connexion, config_port(port, 22));
    config.key_files = tunnel.clef.into_iter().collect();
    let cible = Cible::nouvelle(
        &mut config,
        &tunnel.connexion.id,
        REGLAGE_SERVEUR,
        tunnel.cle_serveur.as_deref(),
    );
    Saut { config, cible }
}

/// Secondes d'un libellé « 30 s ».
fn secondes(params: &Params, cle: &str) -> Option<Duration> {
    let nombre = reglage(params, cle)?.split_whitespace().next()?.parse().ok()?;
    Some(Duration::from_secs(nombre))
}

/// Applique les réglages SSH d'une connexion à sa configuration.
fn regler_ssh(config: &mut SessionConfig, params: &Params) -> Result<(), String> {
    config.authentification = match reglage(params, "Ssh.Methode") {
        Some("Clé privée") => Authentification::Cle,
        Some("Mot de passe") => Authentification::MotDePasse,
        Some("Agent SSH") => Authentification::Agent,
        Some("Keyboard-interactive") => Authentification::Clavier,
        _ => Authentification::Automatique,
    };
    let clef = reglage(params, "Ssh.Clef");
    config.key_files = match clef {
        Some(chemin) => vec![crate::modele::chemin_explicite(chemin)],
        // Méthode « clé » sans fichier indiqué : les clés habituelles du profil.
        None if config.authentification == Authentification::Cle => ["id_ed25519", "id_ecdsa", "id_rsa"]
            .iter()
            .map(|nom| crate::modele::chemin_explicite(&format!("~/.ssh/{nom}")))
            .filter(|chemin| chemin.exists())
            .collect(),
        None => Vec::new(),
    };
    config.passphrase = reglage(params, "Ssh.Passphrase").map(str::to_string);
    config.agent = coche(params, "Ssh.Agent", false);
    config.repli_mot_de_passe = coche(params, "Ssh.RepliMdp", true);
    if let Some(term) = reglage(params, "Ssh.Term") {
        config.term = term.to_string();
    }
    if let Some(delai) = secondes(params, "Ssh.Timeout") {
        config.delai = delai;
    }
    config.keepalive = coche(params, "Ssh.KeepAlive", true)
        .then(|| secondes(params, "Ssh.KeepAliveIntervalle").unwrap_or(Duration::from_secs(30)));
    config.compression = coche(params, "Ssh.Compression", false);
    config.commande = reglage(params, "Ssh.Commande").map(str::to_string);
    let tunnels = |cle| Redirection::lire_liste(reglage(params, cle).unwrap_or_default());
    config.tunnels_locaux = tunnels("Ssh.TunnelsLocaux")?;
    config.tunnels_distants = tunnels("Ssh.TunnelsDistants")?;
    Ok(())
}

/// Saut d'hôte : « [utilisateur@]hôte[:port] », avec les identifiants de la
/// connexion. (Le nom d'une connexion enregistrée est résolu en amont.)
fn relais(cible: &SessionConfig, noeud: &str, params: &Params) -> Option<Saut> {
    if !coche(params, "Ssh.Bastion", false) {
        return None;
    }
    let adresse = reglage(params, "Ssh.SautHote")?;
    let (utilisateur, adresse) = match adresse.rsplit_once('@') {
        Some((utilisateur, reste)) => (utilisateur.to_string(), reste),
        None => (cible.username.clone(), adresse),
    };
    let (hote, port) = match adresse.rsplit_once(':') {
        Some((hote, port)) if !hote.contains(':') => match port.parse() {
            Ok(port) => (hote, port),
            Err(_) => (adresse, 22),
        },
        _ => (adresse, 22),
    };
    let mut config = SessionConfig {
        host: hote.to_string(),
        port,
        username: utilisateur,
        password: cible.password.clone(),
        key_files: cible.key_files.clone(),
        passphrase: cible.passphrase.clone(),
        agent: cible.agent,
        ..SessionConfig::default()
    };
    let cible = Cible::nouvelle(&mut config, noeud, REGLAGE_RELAIS, reglage(params, REGLAGE_RELAIS));
    Some(Saut { config, cible })
}

/// Résolution fixe (« 1920 × 1080 ») demandée par le mode « Fenêtre ».
fn resolution_fixe(params: &Params) -> Option<(u16, u16)> {
    if reglage(params, "Rdp.Mode") != Some("Fenêtre") {
        return None;
    }
    let (l, h) = reglage(params, "Rdp.Resolution")
        .unwrap_or("1280 × 800")
        .split_once('×')?;
    Some((l.trim().parse().ok()?, h.trim().parse().ok()?))
}

/// Ce que l'onglet doit respecter à l'affichage d'un bureau distant.
pub fn affichage(params: &Params) -> serde_json::Value {
    let fixe = resolution_fixe(params);
    serde_json::json!({
        "largeur": fixe.map(|f| f.0),
        "hauteur": fixe.map(|f| f.1),
        "dynamique": fixe.is_none() && coche(params, "Rdp.RedimDynamique", true),
        "plein_ecran": reglage(params, "Rdp.Mode") == Some("Plein écran"),
        "police": reglage(params, "Ssh.Police"),
        "palette": reglage(params, "Ssh.Palette"),
        "curseur": coche(params, "Ssh.Curseur", true),
        "copier_coller": coche(params, "Ssh.CopierColler", true),
    })
}

/// Configuration RDP d'une connexion et de ses réglages.
fn config_rdp(connexion: &ConnexionEffective, params: &Params) -> RdpConfig {
    let port = if connexion.port > 0 { connexion.port as u16 } else { 0 };
    let identifiants = &connexion.identifiants;
    let (width, height) = resolution_fixe(params).unwrap_or((LARGEUR_DEFAUT, HAUTEUR_DEFAUT));
    let mode_passerelle = reglage(params, "Rdp.Gw.Mode").unwrap_or("Jamais");
    let passerelle = reglage(params, "Rdp.Gw.Serveur")
        .filter(|_| mode_passerelle != "Jamais")
        .map(|serveur| {
            let (utilisateur, mot_de_passe, domaine) = if coche(params, "Rdp.Gw.Identifiants", true)
            {
                (
                    identifiants.utilisateur.clone(),
                    identifiants.mot_de_passe.clone(),
                    identifiants.domaine.clone(),
                )
            } else {
                let lu = |cle| reglage(params, cle).unwrap_or_default().to_string();
                (
                    lu("Rdp.Gw.Utilisateur"),
                    params.get("Rdp.Gw.MotDePasse").cloned().unwrap_or_default(),
                    lu("Rdp.Gw.Domaine"),
                )
            };
            Passerelle {
                serveur: serveur.to_string(),
                utilisateur: if domaine.is_empty() {
                    utilisateur
                } else {
                    format!("{domaine}\\{utilisateur}")
                },
                mot_de_passe,
                seulement_si_necessaire: mode_passerelle == "Si nécessaire",
            }
        });
    let base = Experience::default();
    RdpConfig {
        securite: match reglage(params, "Rdp.Secu.Niveau").unwrap_or_default() {
            n if n.starts_with("NLA") => Securite::Nla,
            n if n.starts_with("SSL") => Securite::Tls,
            _ => Securite::Automatique,
        },
        certificat: match reglage(params, "Rdp.Secu.Serveur").unwrap_or_default() {
            "Accepter et avertir" => Certificat::AccepterEtAvertir,
            "Accepter sans vérifier" => Certificat::Accepter,
            "Refuser si non vérifiable" => Certificat::Refuser,
            // Comme pour une clé SSH : accepté une fois, puis comparé.
            _ => Certificat::Demander,
        },
        empreintes_acceptees: reglage(params, "Rdp.Secu.Empreinte")
            .map(|e| vec![e.to_string()])
            .unwrap_or_default(),
        host: connexion.hote.clone(),
        port: config_port(port, PORT_RDP_DEFAUT),
        username: identifiants.utilisateur.clone(),
        password: Some(identifiants.mot_de_passe.clone()),
        domain: Some(identifiants.domaine.clone()).filter(|d| !d.is_empty()),
        width,
        height,
        adresse: None,
        couleurs: reglage(params, "Rdp.Couleurs")
            .and_then(|c| c.split(' ').next()?.parse().ok())
            // IronRDP ne propose pas les 256 couleurs : 16 bits au plus bas.
            .map_or(32, |c: u32| if c < 15 { 16 } else { c }),
        experience: Experience {
            fond: coche(params, "Rdp.Exp.Fond", base.fond),
            themes: coche(params, "Rdp.Exp.Themes", base.themes),
            lissage_polices: coche(params, "Rdp.Exp.Police", base.lissage_polices),
            composition: coche(params, "Rdp.Exp.Composition", base.composition),
            animations_menus: coche(params, "Rdp.Exp.Animations", base.animations_menus),
            contenu_pendant_deplacement: coche(
                params,
                "Rdp.Exp.Glissement",
                base.contenu_pendant_deplacement,
            ),
            ombre_curseur: coche(params, "Rdp.Exp.Ombre", base.ombre_curseur),
        },
        passerelle,
        redirections: Redirections {
            presse_papiers: coche(params, "Rdp.Redir.PressePapier", false),
            son: reglage(params, "Rdp.Audio") == Some(AUDIO_ICI),
            lecteurs: coche(params, "Rdp.Redir.Lecteurs", false),
            dossier: reglage(params, "Rdp.Redir.Dossier").map(str::to_string),
            imprimante: coche(params, "Rdp.Redir.Imprimantes", false),
            ports_serie: coche(params, "Rdp.Redir.PortsSerie", false),
            lettres: reglage(params, "Rdp.Redir.Lettres").map(str::to_string),
        },
    }
}

/// Port effectif (0 = défaut du protocole).
fn config_port(port: u16, defaut: u16) -> u16 {
    if port == 0 {
        defaut
    } else {
        port
    }
}

/// Période minimale entre deux envois de l'écran du terminal (~60 im/s).
const PERIODE_TERMINAL: Duration = Duration::from_millis(16);

/// Pompe les événements d'une session terminal.
async fn boucle_terminal(
    session: &mut Box<dyn moskito_net::session::Session + Send>,
    rx: &mut mpsc::Receiver<SessionEvent>,
    emu: &mut Emulator,
    encodage: Encodage,
    cible: Option<Cible>,
    actions_rx: &mut mpsc::Receiver<ActionSession>,
    diffusion: &broadcast::Sender<MessageSession>,
) {
    // L'écran part au plus une fois par période, quel que soit le nombre de
    // paquets reçus : une sortie massive (`cat`, journaux) sérialisait sinon la
    // grille entière à chaque paquet.
    let mut a_envoyer = false;
    let mut recul = 0usize;
    let mut minuterie = tokio::time::interval(PERIODE_TERMINAL);
    minuterie.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut fermer = false;
    // Cause du dernier échec : elle accompagne la fin de session, sinon son
    // message est aussitôt remplacé par « session non établie ».
    let mut cause: Option<String> = None;
    while !fermer {
        tokio::select! {
            _ = minuterie.tick(), if a_envoyer => {
                a_envoyer = false;
                let _ = diffusion.send(MessageSession::Json(ecran_json(emu, recul)));
            }
            evenement = rx.recv() => match evenement {
                Some(SessionEvent::Output(data)) => {
                    emu.feed(&encodage.decoder(data));
                    let reponses = emu.take_responses();
                    if !reponses.is_empty() {
                        session.send_input(&reponses);
                    }
                    emu.take_dirty();
                    a_envoyer = true;
                }
                Some(SessionEvent::Connected { banner }) => {
                    if let Some(banner) = banner {
                        emu.write_text(&banner);
                        emu.write_text("\r\n");
                    }
                    a_envoyer = true;
                }
                Some(SessionEvent::CleServeur(refusee)) => {
                    if let Some(cible) = &cible {
                        let _ = diffusion.send(MessageSession::Json(cible.question(&refusee)));
                    }
                }
                Some(SessionEvent::Closed { reason }) => {
                    tracing::info!("terminal fermé : {reason}");
                    let _ = diffusion.send(match cause.take() {
                        Some(cause) => fin_en_echec(&cause),
                        None => fin(&reason),
                    });
                    fermer = true;
                }
                Some(SessionEvent::Error(message)) => {
                    tracing::error!("terminal : {message}");
                    let _ = diffusion.send(erreur(&message));
                    cause = Some(message);
                }
                // Toute fin normale est annoncée : un canal qui se ferme sans
                // prévenir signale une tâche de session tombée en panne.
                None => {
                    let _ = diffusion.send(fin_en_echec(ERREUR_INTERNE));
                    fermer = true;
                }
            },
            action = actions_rx.recv() => match action {
                Some(ActionSession::Saisie(data)) => {
                    // Taper ramène à l'écran courant.
                    a_envoyer |= std::mem::take(&mut recul) > 0;
                    session.send_input(&encodage.encoder(data));
                }
                Some(ActionSession::Defiler { lignes }) => {
                    let historique = emu.total_line_count() - emu.rows() as usize;
                    recul = recul.saturating_add_signed(lignes as isize).min(historique);
                    a_envoyer = true;
                }
                Some(ActionSession::Taille { colonnes, lignes }) => {
                    emu.resize(colonnes, lignes);
                    session.resize(colonnes, lignes);
                    a_envoyer = true;
                }
                Some(ActionSession::Rafraichir) => a_envoyer = true,
                Some(ActionSession::Fermer) | None => {
                    let _ = diffusion.send(fin("Session fermée"));
                    fermer = true;
                }
                _ => {}
            },
        }
    }
}

/// Pompe les événements d'une session RDP.
async fn boucle_rdp(
    mut client: RdpClient,
    mut rx: mpsc::Receiver<RdpEvent>,
    mut actions_rx: mpsc::Receiver<ActionSession>,
    diffusion: &broadcast::Sender<MessageSession>,
) {
    let mut framebuffer = FrameBuffer::new(LARGEUR_DEFAUT, HAUTEUR_DEFAUT);
    // Le client RDP cadence déjà les images : elles repartent dès que ce qui
    // est arrivé ensemble est lu.
    let mut collecteur = CollecteurMaj::new(Duration::ZERO);
    // Onglet masqué : le tampon suit, aucune image ne part.
    let mut visible = true;
    // Dernière taille demandée au serveur (adoption de la résolution
    // appliquée sans `DeactivateAll`).
    let mut derniere_demande: Option<(u16, u16)> = None;
    let mut fermer = false;
    while !fermer {
        tokio::select! {
            evenement = rx.recv() => match evenement {
                Some(RdpEvent::Connected) => {
                    let _ = diffusion.send(MessageSession::Json(serde_json::json!({
                        "t": "taille",
                        "largeur": framebuffer.largeur(),
                        "hauteur": framebuffer.hauteur(),
                    })));
                }
                Some(RdpEvent::FrameUpdate { x, y, width, height, pixels }) => {
                    let rect = Rectangle { x, y, largeur: width, hauteur: height };
                    // Le serveur peut appliquer la résolution demandée sans
                    // prévenir : une peinture pleine écran qui correspond à la
                    // demande en attente en est la preuve — on l'adopte.
                    if let Some((dw, dh)) = taille_appliquee(
                        derniere_demande,
                        (x, y, width, height),
                        (framebuffer.largeur(), framebuffer.hauteur()),
                    ) {
                        framebuffer.redimensionner(dw, dh);
                        derniere_demande = None;
                        let _ = diffusion.send(MessageSession::Json(serde_json::json!({
                            "t": "taille", "largeur": dw, "hauteur": dh,
                        })));
                    }
                    if framebuffer.appliquer(&rect, &pixels).is_ok() && visible {
                        collecteur.ajouter(rect);
                    }
                }
                Some(RdpEvent::Resized { width, height }) => {
                    framebuffer.redimensionner(width, height);
                    derniere_demande = None;
                    let _ = diffusion.send(MessageSession::Json(serde_json::json!({
                        "t": "taille", "largeur": width, "hauteur": height,
                    })));
                }
                Some(RdpEvent::Son { frequence, canaux, pcm }) => {
                    let _ = diffusion.send(MessageSession::Binaire(trame_son(frequence, canaux, &pcm)));
                }
                Some(RdpEvent::Avertissement(message)) => {
                    let _ = diffusion.send(MessageSession::Json(serde_json::json!({
                        "t": "avertissement", "message": message,
                    })));
                }
                Some(RdpEvent::CertificatInconnu { empreinte }) => {
                    let _ = diffusion.send(MessageSession::Json(serde_json::json!({
                        "t": "certificat", "empreinte": empreinte,
                    })));
                }
                Some(RdpEvent::Disconnected { reason }) => {
                    tracing::info!("RDP fermé : {reason}");
                    let _ = diffusion.send(fin(&reason));
                    fermer = true;
                }
                Some(RdpEvent::Error(message)) => {
                    tracing::error!("RDP : {message}");
                    let _ = diffusion.send(MessageSession::Json(serde_json::json!({ "t": "erreur", "message": message.clone() })));
                    let _ = diffusion.send(fin_en_echec(&message));
                    fermer = true;
                }
                // Toute fin normale est annoncée : un canal qui se ferme sans
                // prévenir signale une tâche de session tombée en panne.
                None => {
                    let _ = diffusion.send(fin_en_echec(ERREUR_INTERNE));
                    fermer = true;
                }
            },
            action = actions_rx.recv() => match action {
                Some(ActionSession::Souris { x, y, bouton, presse }) => {
                    client.send_mouse(x, y, bouton_souris(bouton), presse);
                }
                Some(ActionSession::Deplace { x, y }) => client.send_move(x, y),
                Some(ActionSession::Molette { x, y, delta }) => client.send_wheel(x, y, delta),
                Some(ActionSession::Touche { scancode, presse, etendue }) => {
                    client.send_key(scancode, presse, etendue);
                }
                Some(ActionSession::Unicode { code }) => client.send_unicode(code),
                Some(ActionSession::TailleRdp { largeur, hauteur }) => {
                    derniere_demande = Some(ajuster_taille(largeur, hauteur));
                    client.resize(largeur, hauteur);
                }
                Some(ActionSession::Visible(affiche)) if affiche != visible => {
                    visible = affiche;
                    if visible {
                        tout_renvoyer(&framebuffer, &mut collecteur, diffusion);
                    }
                }
                Some(ActionSession::Rafraichir) if visible => {
                    tout_renvoyer(&framebuffer, &mut collecteur, diffusion);
                }
                Some(ActionSession::Fermer) | None => {
                    client.disconnect();
                    let _ = diffusion.send(fin("Session fermée"));
                    fermer = true;
                }
                _ => {}
            },
        }
        if rx.is_empty() {
            for rect in collecteur.vider_sans_delai() {
                if let Some(pixels) = framebuffer.pixels_rect(&rect) {
                    let _ = diffusion.send(MessageSession::Binaire(trame_image(&rect, &pixels)));
                }
            }
        }
    }
}

/// Renvoie la taille du bureau et l'écran entier.
fn tout_renvoyer(
    framebuffer: &FrameBuffer,
    collecteur: &mut CollecteurMaj,
    diffusion: &broadcast::Sender<MessageSession>,
) {
    let (largeur, hauteur) = (framebuffer.largeur(), framebuffer.hauteur());
    let _ = diffusion.send(taille(largeur, hauteur));
    collecteur.ajouter(Rectangle::new(0, 0, largeur, hauteur));
}

/// Taille à adopter si `rect` est une peinture pleine écran identique à la
/// demande en attente : le serveur a appliqué le changement de résolution
/// sans `DeactivateAll` (canal Display Control) — sinon le bureau reste dans
/// un coin du noir (même règle que `moskito-ui::rdp_tab`).
fn taille_appliquee(
    demande: Option<(u16, u16)>,
    rect: (u16, u16, u16, u16),
    actuel: (u16, u16),
) -> Option<(u16, u16)> {
    let (dw, dh) = demande?;
    let (x, y, largeur, hauteur) = rect;
    if x == 0 && y == 0 && largeur == dw && hauteur == dh && (dw, dh) != actuel {
        Some((dw, dh))
    } else {
        None
    }
}

/// Code bouton → bouton RDP.
fn bouton_souris(code: u8) -> MouseButton {
    match code {
        1 => MouseButton::Right,
        2 => MouseButton::Middle,
        3 => MouseButton::X1,
        4 => MouseButton::X2,
        _ => MouseButton::Left,
    }
}

/// Trame binaire d'une mise à jour : en-tête 16 octets (x, y, largeur,
/// hauteur en u32 little-endian) puis pixels RGBA compacts.
fn trame_image(rect: &Rectangle, pixels: &[u8]) -> Vec<u8> {
    let mut trame = Vec::with_capacity(16 + pixels.len());
    trame.extend_from_slice(&(rect.x as u32).to_le_bytes());
    trame.extend_from_slice(&(rect.y as u32).to_le_bytes());
    trame.extend_from_slice(&(rect.largeur as u32).to_le_bytes());
    trame.extend_from_slice(&(rect.hauteur as u32).to_le_bytes());
    trame.extend_from_slice(pixels);
    trame
}

/// Trame binaire de son : marque `FFFFFFFF`, fréquence, canaux, taille (u32
/// little-endian) puis PCM 16 bits entrelacé.
fn trame_son(frequence: u32, canaux: u16, pcm: &[u8]) -> Vec<u8> {
    let mut trame = Vec::with_capacity(16 + pcm.len());
    for valeur in [u32::MAX, frequence, u32::from(canaux), pcm.len() as u32] {
        trame.extend_from_slice(&valeur.to_le_bytes());
    }
    trame.extend_from_slice(pcm);
    trame
}

/// Sérialise la grille du terminal en JSON (texte + styles par ligne).
///
/// `recul` : nombre de lignes remontées dans l'historique (0 = écran courant).
fn ecran_json(emu: &Emulator, recul: usize) -> serde_json::Value {
    let (cx, cy, cv) = emu.cursor();
    let mut lignes = Vec::with_capacity(emu.rows() as usize);
    let historique = emu.total_line_count() - emu.rows() as usize;
    let premiere = historique.saturating_sub(recul) as u16;
    for row in 0..emu.rows() {
        // `view_line` numérote depuis le début de l'historique : l'écran
        // courant en occupe les dernières lignes.
        let ligne = emu.view_line(premiere + row);
        let texte = ligne.text();
        let mut styles: Vec<[serde_json::Value; 5]> = Vec::new();
        let mut debut = 0usize;
        let mut style_courant: Option<(serde_json::Value, serde_json::Value, u8)> = None;
        for col in 0..ligne.columns() {
            let cellule = ligne.cell(col);
            let (fg, bg, at) = match cellule {
                Some(cellule) => (
                    couleur_json(cellule.foreground),
                    couleur_json(cellule.background),
                    cellule.attributes.bits(),
                ),
                None => (serde_json::Value::Null, serde_json::Value::Null, 0),
            };
            let style = (fg.clone(), bg.clone(), at);
            if style_courant.as_ref() != Some(&style) {
                if let Some((fg, bg, at)) = style_courant.take() {
                    styles.push([
                        serde_json::json!(debut),
                        serde_json::json!(col),
                        fg,
                        bg,
                        serde_json::json!(at),
                    ]);
                    debut = col;
                }
                style_courant = Some(style);
            }
        }
        if let Some((fg, bg, at)) = style_courant.take() {
            styles.push([
                serde_json::json!(debut),
                serde_json::json!(ligne.columns()),
                fg,
                bg,
                serde_json::json!(at),
            ]);
        }
        lignes.push(serde_json::json!({
            "texte": texte,
            "styles": styles,
        }));
    }
    serde_json::json!({
        "t": "ecran",
        "colonnes": emu.cols(),
        "lignes": lignes,
        "curseur": { "x": cx, "y": cy, "visible": cv && recul == 0 },
    })
}

/// Couleur de cellule → `null` (défaut) ou `#rrggbb`.
fn couleur_json(couleur: TerminalColor) -> serde_json::Value {
    match couleur {
        TerminalColor::Default => serde_json::Value::Null,
        TerminalColor::Rgb(r, g, b) => serde_json::Value::String(format!("#{r:02x}{g:02x}{b:02x}")),
        TerminalColor::Palette(n) => {
            let (r, g, b) = palette_rgb(n);
            serde_json::Value::String(format!("#{r:02x}{g:02x}{b:02x}"))
        }
    }
}

/// Palette xterm 256 couleurs.
fn palette_rgb(n: u8) -> (u8, u8, u8) {
    const BASE: [(u8, u8, u8); 16] = [
        (0, 0, 0), (205, 0, 0), (0, 205, 0), (205, 205, 0),
        (0, 0, 238), (205, 0, 205), (0, 205, 205), (229, 229, 229),
        (127, 127, 127), (255, 0, 0), (0, 255, 0), (255, 255, 0),
        (92, 92, 255), (255, 0, 255), (0, 255, 255), (255, 255, 255),
    ];
    match n {
        0..=15 => BASE[n as usize],
        16..=231 => {
            let n = n - 16;
            let niveaux = [0u8, 95, 135, 175, 215, 255];
            (
                niveaux[(n / 36) as usize],
                niveaux[((n / 6) % 6) as usize],
                niveaux[(n % 6) as usize],
            )
        }
        _ => {
            let gris = 8 + (n as u16 - 232) * 10;
            let gris = gris.min(255) as u8;
            (gris, gris, gris)
        }
    }
}

/// Valeur de `Rdp.Audio` qui demande le son sur ce poste.
const AUDIO_ICI: &str = "Rediriger sur le poste";

/// Complète les réglages d'une connexion RDP ou SSH avec les valeurs par défaut de la
/// fenêtre Paramètres ; ce que la connexion précise l'emporte.
pub fn avec_defauts(mut params: Params, options: &AppOptions) -> Params {
    let mut defaut = |cle: &str, valeur: &str| {
        if reglage(&params, cle).is_none() {
            params.insert(cle.to_string(), valeur.to_string());
        }
    };
    defaut("Rdp.Redir.PressePapier", &options.rdp_clipboard.to_string());
    let son = if options.rdp_audio { AUDIO_ICI } else { "Ne pas rediriger" };
    defaut("Rdp.Audio", son);
    defaut("Ssh.Police", &options.ssh_font);
    defaut("Ssh.Palette", &options.ssh_palette);
    defaut("Ssh.KeepAlive", &options.ssh_keep_alive.to_string());
    params
}

/// Affichage RDP donné à une connexion nouvellement créée.
pub fn defauts_rdp(options: &AppOptions) -> Params {
    let mut params = Params::from([
        ("Rdp.Couleurs".to_string(), options.rdp_default_colors.clone()),
        ("Rdp.RedimDynamique".to_string(), options.rdp_dynamic_resize.to_string()),
    ]);
    let resolution = &options.rdp_default_resolution;
    if resolution.contains('×') {
        params.insert("Rdp.Mode".to_string(), "Fenêtre".to_string());
        params.insert("Rdp.Resolution".to_string(), resolution.clone());
    }
    params
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_redirections_rdp_suivent_la_connexion_puis_les_parametres() {
        let c = connexion(Protocol::RDP, "demo.example", "");
        let mut options = AppOptions::default();
        let sans = config_rdp(&c, &avec_defauts(Params::new(), &options)).redirections;
        assert!(sans.presse_papiers && !sans.son && !sans.lecteurs && !sans.imprimante);

        options.rdp_audio = true;
        options.rdp_clipboard = false;
        let generales = config_rdp(&c, &avec_defauts(Params::new(), &options)).redirections;
        assert!(generales.son && !generales.presse_papiers);

        let choix = Params::from([
            ("Rdp.Audio".to_string(), "Ne pas rediriger".to_string()),
            ("Rdp.Redir.PressePapier".to_string(), "true".to_string()),
            ("Rdp.Redir.Lecteurs".to_string(), "true".to_string()),
            ("Rdp.Redir.Dossier".to_string(), "/srv/Exemples".to_string()),
            ("Rdp.Redir.Imprimantes".to_string(), "true".to_string()),
        ]);
        let r = config_rdp(&c, &avec_defauts(choix, &options)).redirections;
        assert!(r.presse_papiers && r.lecteurs && r.imprimante && !r.son);
        assert_eq!(r.dossier.as_deref(), Some("/srv/Exemples"));
    }
    use crate::modele::Identifiants;
    use moskito_core::model::Protocol;
    use std::collections::BTreeMap;

    fn connexion(protocole: Protocol, hote: &str, mdp: &str) -> ConnexionEffective {
        ConnexionEffective {
            id: "n1".to_string(),
            nom: "demo".to_string(),
            hote: hote.to_string(),
            port: 0,
            protocole,
            identifiants: Identifiants {
                utilisateur: String::new(),
                domaine: String::new(),
                mot_de_passe: mdp.to_string(),
            },
        }
    }

    /// Seuls RDP, SSH et Telnet s'ouvrent : le reste est refusé avec un
    /// message clair, sans lancer de client externe.
    #[tokio::test]
    async fn protocoles_non_pris_en_charge_refuses() {
        let g = GestionnaireSessions::nouveau();
        for p in [
            Protocol::VNC,
            Protocol::HTTP,
            Protocol::HTTPS,
            Protocol::TakeControl,
            Protocol::Rlogin,
        ] {
            let r = g.ouvrir(&connexion(p, "demo.example", "demo-pass"), &BTreeMap::new(), None);
            let message = r.expect_err(p.as_str());
            assert!(message.contains(p.libelle()), "{message}");
            assert!(message.contains("pris en charge"), "{message}");
        }
    }

    /// Régression : un échec de connexion n'affichait que « session non
    /// établie », la cause disparaissait avec l'onglet.
    #[tokio::test]
    async fn echec_de_connexion_annonce_sa_cause() {
        // Port libéré aussitôt : la connexion y est refusée.
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let mut c = connexion(Protocol::Telnet, "127.0.0.1", "");
        c.port = port.into();
        let g = GestionnaireSessions::nouveau();
        let (id, _) = g.ouvrir(&c, &BTreeMap::new(), None).unwrap();
        let mut flux = g.abonner(&id).unwrap();
        let mut cause = String::new();
        loop {
            let recu = tokio::time::timeout(Duration::from_secs(20), flux.recv()).await;
            let Ok(MessageSession::Json(m)) = recu.expect("fin attendue") else { continue };
            if m["t"] == "erreur" {
                cause = m["message"].as_str().unwrap().to_string();
            } else if m["t"] == "fin" {
                assert!(!cause.is_empty());
                assert_eq!(m["raison"], cause.as_str());
                assert_eq!(m["echec"], true, "l'interface doit l'afficher en échec");
                break;
            }
        }
    }

    /// Une sortie massive arrive entière, sans envoyer la grille à chaque
    /// paquet.
    #[tokio::test]
    async fn rafale_de_terminal_regroupee() {
        use tokio::io::AsyncWriteExt;

        let ecouteur = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = ecouteur.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut flux, _) = ecouteur.accept().await.unwrap();
            let texte: String = (0..20_000).map(|i| format!("ligne {i}\r\n")).collect();
            flux.write_all(texte.as_bytes()).await.unwrap();
            flux.write_all(b"FIN").await.unwrap();
            tokio::time::sleep(Duration::from_secs(60)).await;
        });
        let mut c = connexion(Protocol::Telnet, "127.0.0.1", "");
        c.port = port.into();
        let g = GestionnaireSessions::nouveau();
        let (id, _) = g.ouvrir(&c, &BTreeMap::new(), None).unwrap();
        let mut flux = g.abonner(&id).unwrap();
        let mut ecrans = 0;
        loop {
            let recu = tokio::time::timeout(Duration::from_secs(20), flux.recv()).await;
            match recu.expect("la fin de la rafale doit s'afficher") {
                Ok(MessageSession::Json(m)) if m["t"] == "ecran" => {
                    ecrans += 1;
                    if m["lignes"].as_array().unwrap().iter().any(|l| {
                        l["texte"].as_str().unwrap().starts_with("FIN")
                    }) {
                        break;
                    }
                }
                _ => {}
            }
        }
        assert!(ecrans < 2_000, "{ecrans} écrans envoyés");

        // La molette remonte dans l'historique.
        g.agir(&id, ActionSession::Defiler { lignes: 100 }).await;
        let m = tokio::time::timeout(Duration::from_secs(5), flux.recv()).await.unwrap().unwrap();
        let MessageSession::Json(m) = m else { panic!("écran attendu") };
        let bas = m["lignes"].as_array().unwrap().last().unwrap()["texte"].to_string();
        assert!(bas.contains("ligne 19900"), "{bas}");
        assert_eq!(m["curseur"]["visible"], false);
    }
}

#[cfg(test)]
mod tests_reglages {
    use super::*;
    use crate::modele::Identifiants;

    /// Régression : un certificat non vérifiable était accepté d'office, et le
    /// mot de passe pouvait partir vers un intercepteur.
    #[test]
    fn un_certificat_inconnu_est_demande_par_defaut() {
        let certificat = |p: Params| config_rdp(&connexion(), &p).certificat;
        assert_eq!(certificat(Params::new()), Certificat::Demander);
        let choix = |v: &str| Params::from([("Rdp.Secu.Serveur".to_string(), v.to_string())]);
        assert_eq!(certificat(choix("Accepter sans vérifier")), Certificat::Accepter);
        assert_eq!(certificat(choix("Refuser si non vérifiable")), Certificat::Refuser);
    }

    fn connexion() -> ConnexionEffective {
        ConnexionEffective {
            id: "n1".to_string(),
            nom: "Demo".to_string(),
            hote: "serveur.demo.example".to_string(),
            port: 3389,
            protocole: Protocol::RDP,
            identifiants: Identifiants {
                utilisateur: "user-demo".to_string(),
                domaine: "DEMO".to_string(),
                mot_de_passe: "D3mo-P@ss".to_string(),
            },
        }
    }

    fn params(valeurs: &[(&str, &str)]) -> Params {
        valeurs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn les_reglages_ssh_arrivent_au_moteur() {
        let mut config = config_reseau(&connexion(), 22);
        let voulus = params(&[
            ("Ssh.Methode", "Agent SSH"),
            ("Ssh.Timeout", "30 s"),
            ("Ssh.KeepAlive", "false"),
            ("Ssh.Compression", "true"),
            ("Ssh.Commande", "uptime"),
            ("Ssh.Term", "vt100"),
            ("Ssh.Bastion", "true"),
            ("Ssh.SautHote", "user-relais@relais.demo.example:2222"),
        ]);
        regler_ssh(&mut config, &voulus).expect("réglages");
        assert_eq!(config.authentification, Authentification::Agent);
        assert_eq!(config.delai, Duration::from_secs(30));
        assert_eq!(config.keepalive, None);
        assert!(config.compression);
        assert_eq!(config.commande.as_deref(), Some("uptime"));
        assert_eq!(config.term, "vt100");
        let via = relais(&config, "n1", &voulus).expect("relais").config;
        assert_eq!(
            (via.username.as_str(), via.host.as_str(), via.port),
            ("user-relais", "relais.demo.example", 2222)
        );
    }

    #[test]
    fn les_reglages_rdp_arrivent_au_moteur() {
        let p = params(&[
            ("Rdp.Couleurs", "16 bits"),
            ("Rdp.Exp.Fond", "false"),
            ("Rdp.Mode", "Fenêtre"),
            ("Rdp.Resolution", "1600 × 900"),
            ("Rdp.Gw.Mode", "Toujours"),
            ("Rdp.Gw.Serveur", "gateway.demo.example"),
        ]);
        let config = config_rdp(&connexion(), &p);
        assert_eq!((config.width, config.height, config.couleurs), (1600, 900, 16));
        assert!(!config.experience.fond);
        let passerelle = config.passerelle.expect("passerelle");
        assert_eq!(passerelle.utilisateur, "DEMO\\user-demo");
        assert_eq!(affichage(&p)["dynamique"], false);
    }

    #[test]
    fn une_passerelle_peut_avoir_ses_propres_identifiants() {
        let p = params(&[
            ("Rdp.Gw.Mode", "Si nécessaire"),
            ("Rdp.Gw.Serveur", "gateway.demo.example"),
            ("Rdp.Gw.Identifiants", "false"),
            ("Rdp.Gw.Utilisateur", "portail-demo"),
            ("Rdp.Gw.MotDePasse", "autre-demo"),
        ]);
        let passerelle = config_rdp(&connexion(), &p).passerelle.expect("passerelle");
        assert_eq!(passerelle.utilisateur, "portail-demo");
        assert!(passerelle.seulement_si_necessaire);
        assert!(config_rdp(&connexion(), &Params::new()).passerelle.is_none());
    }
}

#[cfg(test)]
mod tests_panne {
    use super::*;

    /// Régression : une panique fermait tout Moskito. Elle doit rester
    /// cantonnée à la tâche qui la subit.
    #[test]
    fn une_panique_ne_ferme_pas_le_programme() {
        let racine = include_str!("../../../Cargo.toml");
        assert!(!racine.contains("panic = \"abort\""));
    }

    #[tokio::test]
    async fn une_session_tombee_est_annoncee_en_echec() {
        let config = RdpConfig {
            host: "127.0.0.1".to_string(),
            port: 1,
            ..RdpConfig::default()
        };
        let (client, _) = RdpClient::connect(config);
        // La tâche de la session disparaît sans rien annoncer.
        let (evenements, rx) = mpsc::channel(1);
        drop(evenements);
        let (_actions, actions_rx) = mpsc::channel(1);
        let (diffusion, mut ecoute) = broadcast::channel(8);
        boucle_rdp(client, rx, actions_rx, &diffusion).await;
        let Ok(MessageSession::Json(message)) = ecoute.recv().await else {
            panic!("fin de session attendue");
        };
        assert_eq!(message["echec"], true, "{message}");
    }
}

#[cfg(test)]
mod tests_images {
    use super::*;

    struct Banc {
        evenements: mpsc::Sender<RdpEvent>,
        actions: mpsc::Sender<ActionSession>,
        ecoute: broadcast::Receiver<MessageSession>,
    }

    /// La boucle d'une session RDP, nourrie à la main.
    fn banc() -> Banc {
        let config = RdpConfig { host: "127.0.0.1".to_string(), port: 1, ..RdpConfig::default() };
        let (client, _) = RdpClient::connect(config);
        let (evenements, rx) = mpsc::channel(32);
        let (actions, actions_rx) = mpsc::channel(32);
        let (diffusion, ecoute) = broadcast::channel(64);
        tokio::spawn(async move { boucle_rdp(client, rx, actions_rx, &diffusion).await });
        Banc { evenements, actions, ecoute }
    }

    fn peinture(x: u16, y: u16, width: u16, height: u16) -> RdpEvent {
        let pixels = vec![255; usize::from(width) * usize::from(height) * 4];
        RdpEvent::FrameUpdate { x, y, width, height, pixels }
    }

    /// Messages reçus après un court repos : tailles des images, et le reste.
    async fn recu(banc: &mut Banc) -> (Vec<usize>, Vec<serde_json::Value>) {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let (mut images, mut json) = (Vec::new(), Vec::new());
        while let Ok(message) = banc.ecoute.try_recv() {
            match message {
                MessageSession::Binaire(trame) => images.push(trame.len()),
                MessageSession::Json(m) => json.push(m),
            }
        }
        (images, json)
    }

    /// Régression : un onglet masqué recevait toutes les images, au détriment
    /// de la session affichée.
    #[tokio::test(start_paused = true)]
    async fn une_vue_masquee_ne_recoit_plus_d_images() {
        let mut b = banc();
        b.actions.send(ActionSession::Visible(false)).await.unwrap();
        recu(&mut b).await;
        b.evenements.send(peinture(0, 0, 10, 10)).await.unwrap();
        assert!(recu(&mut b).await.0.is_empty());
        // De retour : l'écran entier, avec ce qui a changé entre-temps.
        b.actions.send(ActionSession::Visible(true)).await.unwrap();
        let ecran = usize::from(LARGEUR_DEFAUT) * usize::from(HAUTEUR_DEFAUT) * 4 + 16;
        assert_eq!(recu(&mut b).await.0, [ecran]);
    }

    /// Régression : une image attendait la minuterie du serveur local, en plus
    /// de celle du client RDP.
    #[tokio::test(start_paused = true)]
    async fn une_image_part_sans_attendre() {
        let mut b = banc();
        for _ in 0..5 {
            tokio::time::sleep(Duration::from_millis(7)).await;
            let depart = tokio::time::Instant::now();
            b.evenements.send(peinture(0, 0, 10, 10)).await.unwrap();
            loop {
                if let MessageSession::Binaire(_) = b.ecoute.recv().await.unwrap() {
                    break;
                }
            }
            assert_eq!(depart.elapsed(), Duration::ZERO);
        }
    }

    /// Le bureau appliqué sans préavis est reconnu même après une largeur
    /// impaire, que le client RDP arrondit.
    #[tokio::test(start_paused = true)]
    async fn une_largeur_impaire_demandee_est_reconnue() {
        let mut b = banc();
        b.actions.send(ActionSession::TailleRdp { largeur: 1601, hauteur: 900 }).await.unwrap();
        recu(&mut b).await;
        b.evenements.send(peinture(0, 0, 1600, 900)).await.unwrap();
        let json = recu(&mut b).await.1;
        assert!(json.iter().any(|m| m["t"] == "taille" && m["largeur"] == 1600), "{json:?}");
    }
}
