//! # moskito-rdp — client RDP embarqué de Moskito
//!
//! Moteur de session RDP intégré (crate [IronRDP](https://github.com/Devolutions/IronRDP)),
//! destiné à remplacer le lancement externe `mstsc`/`xfreerdp` : l'écran distant
//! est rendu directement dans un onglet de l'application. Ce crate est un
//! **moteur sans UI** : il gère la connexion (TCP + TLS + NLA/CredSSP), le flux
//! de pixels ([`RdpEvent::FrameUpdate`]) et les entrées clavier/souris
//! ([`RdpClient::send_key`], [`RdpClient::send_mouse`]…).
//!
//! Contrat d'API (imposé à l'UI future) :
//!
//! ```rust,no_run
//! use moskito_rdp::{MouseButton, RdpClient, RdpConfig, RdpEvent};
//!
//! let config = RdpConfig {
//!     host: "demo.example".to_string(),
//!     port: 3389,
//!     username: "user-demo".to_string(),
//!     password: Some("D3mo-P@ss".to_string()),
//!     domain: None,
//!     width: 1280,
//!     height: 720,
//!     ..RdpConfig::default()
//! };
//!
//! // Dans un runtime tokio :
//! let (mut client, mut evenements) = RdpClient::connect(config);
//! client.send_mouse(10, 10, MouseButton::Left, true);
//! client.send_key(0x1C, true, false); // entrée (scancode RDP)
//! client.send_unicode('é' as u16);
//! client.resize(1600, 900);
//! client.disconnect();
//! # let _ = &mut evenements;
//! ```
//!
//! Règles du projet : aucun `unsafe`, commentaires en français, zéro donnée
//! réelle (fixtures de démonstration uniquement), mots de passe jamais dans les
//! journaux ni les [`std::fmt::Debug`] (implémentation manuelle qui masque).
//!
//! Limitations documentées : le presse-papier (`ironrdp-cliprdr`) et la
//! redirection de disques (`ironrdp-rdpdr`) ne sont pas encore câblés ;
//! l'authentification Kerberos via proxy KDC n'est pas prise en charge (NTLM
//! l'est) ; les redirections de serveur (`Load-Balance`/`Redirected`) sont
//! refusées avec un message explicite.

#![forbid(unsafe_code)]

pub mod client;
pub mod redirections;
pub mod error;
pub mod frame;
pub mod gfx;
mod redim;

use std::fmt;

pub use client::{MouseButton, RdpClient};
pub use redirections::Redirections;
pub use error::ErreurRdp;
pub use frame::{CollecteurMaj, FrameBuffer, Rectangle};

/// Port RDP par défaut ([`RdpConfig::port_ou_defaut`]).
pub const PORT_RDP_DEFAUT: u16 = 3389;

/// Largeur initiale par défaut du bureau distant.
pub const LARGEUR_DEFAUT: u16 = 1280;

/// Hauteur initiale par défaut du bureau distant.
pub const HAUTEUR_DEFAUT: u16 = 720;

/// Configuration d'une connexion RDP.
///
/// Les tests du projet n'utilisent que des valeurs **fictives** (règle
/// d'anonymisation) : `demo.example`, `user-demo`, `127.0.0.1`, `D3mo-P@ss`.
#[derive(Clone)]
pub struct RdpConfig {
    /// Hôte ou adresse IP du serveur.
    pub host: String,
    /// Port TCP (0 : [`PORT_RDP_DEFAUT`]).
    pub port: u16,
    /// Nom d'utilisateur.
    pub username: String,
    /// Mot de passe (`None` : authentification sans mot de passe — écran de
    /// connexion graphique côté serveur selon la politique négociée).
    pub password: Option<String>,
    /// Domaine Windows (optionnel — `WORKGROUP` ou vide pour NTLM local).
    pub domain: Option<String>,
    /// Résolution initiale du bureau distant (largeur en pixels).
    pub width: u16,
    /// Résolution initiale du bureau distant (hauteur en pixels).
    pub height: u16,
    /// Adresse TCP à joindre à la place de `host:port` (tunnel SSH) ; `host`
    /// reste le nom du serveur pour TLS et NLA.
    pub adresse: Option<std::net::SocketAddr>,
    /// Profondeur de couleur demandée (15, 16, 24 ou 32 bits).
    pub couleurs: u32,
    /// Effets d'affichage demandés au serveur.
    pub experience: Experience,
    /// Passerelle RD Gateway, le cas échéant.
    pub passerelle: Option<Passerelle>,
    /// Protocole de sécurité demandé au serveur.
    pub securite: Securite,
    /// Conduite à tenir devant un certificat qui ne peut pas être vérifié.
    pub certificat: Certificat,
    /// Empreintes SHA-256 des certificats déjà acceptés pour ce serveur.
    pub empreintes_acceptees: Vec<String>,
    /// Ce que la session partage avec ce poste.
    pub redirections: Redirections,
}

/// Protocole de sécurité d'une connexion RDP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Securite {
    /// NLA ou TLS, selon le serveur.
    #[default]
    Automatique,
    /// Authentification au niveau du réseau exigée.
    Nla,
    /// TLS sans NLA : la connexion s'authentifie sur l'écran du serveur.
    Tls,
}

/// Politique devant un certificat non vérifiable (auto-signé, le plus souvent).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Certificat {
    #[default]
    Accepter,
    AccepterEtAvertir,
    Demander,
    Refuser,
}

/// Effets d'affichage du bureau distant (onglet « Expérience »).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Experience {
    pub fond: bool,
    pub themes: bool,
    pub lissage_polices: bool,
    pub composition: bool,
    pub animations_menus: bool,
    pub contenu_pendant_deplacement: bool,
    pub ombre_curseur: bool,
}

impl Default for Experience {
    fn default() -> Self {
        Experience {
            fond: true,
            themes: true,
            lissage_polices: true,
            composition: false,
            animations_menus: false,
            contenu_pendant_deplacement: false,
            ombre_curseur: true,
        }
    }
}

/// Passerelle Bureau à distance (RD Gateway, MS-TSGU).
#[derive(Clone, PartialEq, Eq)]
pub struct Passerelle {
    /// Nom du serveur, avec un port facultatif (443 par défaut).
    pub serveur: String,
    pub utilisateur: String,
    pub mot_de_passe: String,
    /// Ne passer par la passerelle que si le serveur est injoignable en direct.
    pub seulement_si_necessaire: bool,
}

impl fmt::Debug for Passerelle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Passerelle")
            .field("serveur", &self.serveur)
            .field("utilisateur", &self.utilisateur)
            .field("mot_de_passe", &"***")
            .field("seulement_si_necessaire", &self.seulement_si_necessaire)
            .finish()
    }
}

impl Default for RdpConfig {
    fn default() -> Self {
        RdpConfig {
            host: String::new(),
            port: PORT_RDP_DEFAUT,
            username: String::new(),
            password: None,
            domain: None,
            width: LARGEUR_DEFAUT,
            height: HAUTEUR_DEFAUT,
            adresse: None,
            couleurs: 32,
            experience: Experience::default(),
            passerelle: None,
            securite: Securite::default(),
            certificat: Certificat::default(),
            empreintes_acceptees: Vec::new(),
            redirections: Redirections::default(),
        }
    }
}

impl RdpConfig {
    /// Port effectif : celui de la configuration, ou [`PORT_RDP_DEFAUT`] si
    /// aucun port n'est fixé.
    pub fn port_ou_defaut(&self) -> u16 {
        if self.port == 0 {
            PORT_RDP_DEFAUT
        } else {
            self.port
        }
    }
}

impl fmt::Debug for RdpConfig {
    /// Affichage de débogage : le mot de passe est **masqué** (jamais dans les
    /// journaux ni les traces).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RdpConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &self.password.as_deref().map(|_| "***"))
            .field("domain", &self.domain)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("adresse", &self.adresse)
            .field("couleurs", &self.couleurs)
            .field("experience", &self.experience)
            .field("passerelle", &self.passerelle)
            .finish()
    }
}

/// Événements remontés par une session RDP à l'appelant (UI, tests…).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RdpEvent {
    /// Connexion établie (séquence RDP terminée, le bureau va s'afficher).
    Connected,
    /// Nouveau rectangle de pixels à dessiner (données RGBA **compactes** :
    /// `width × height × 4` octets, lignes serrées sans remplissage).
    FrameUpdate {
        /// Coin supérieur gauche (pixels, repère bureau distant).
        x: u16,
        y: u16,
        width: u16,
        height: u16,
        /// Pixels RGBA (4 octets par pixel, ordre R, G, B, A).
        pixels: Vec<u8>,
    },
    /// Redimensionnement du bureau distant (résolution dynamique — la
    /// résolution effective diffère parfois de la demande, le serveur décide).
    Resized {
        width: u16,
        height: u16,
    },
    /// Session terminée (raison affichable, en français).
    Disconnected {
        reason: String,
    },
    /// Erreur affichable en français ; toujours suivie d'un
    /// [`RdpEvent::Disconnected`].
    Error(String),
    /// Certificat non vérifiable, accepté : à signaler à l'utilisateur.
    Avertissement(String),
    /// Certificat inconnu : l'utilisateur doit l'accepter avant de se
    /// reconnecter. Suivi d'un [`RdpEvent::Disconnected`].
    CertificatInconnu {
        empreinte: String,
    },
    /// Son du poste distant : PCM 16 bits entrelacé.
    Son {
        frequence: u32,
        canaux: u16,
        pcm: Vec<u8>,
    },
}
