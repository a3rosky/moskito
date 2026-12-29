//! Types communs aux sessions réseau : configuration, événements, interface.
//!
//! Le crate ne dépend ni de l'UI ni de `moskito-terminal` : les octets reçus
//! transitent par [`SessionEvent::Output`] et sont à donner à `Emulator::feed`.

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use tokio::sync::mpsc;

/// Délai maximal d'établissement d'une connexion (TCP + handshake + authentification).
pub const DUREE_CONNEXION: Duration = Duration::from_secs(10);

/// Configuration d'une session distante.
///
/// Les tests du projet n'utilisent que des valeurs **fictives** (règle
/// d'anonymisation) : `demo.example`, `user-demo`, `127.0.0.1`.
#[derive(Clone)]
pub struct SessionConfig {
    /// Hôte ou adresse IP du serveur.
    pub host: String,
    /// Port TCP (0 : port par défaut du protocole — 22 en SSH, 23 en Telnet).
    pub port: u16,
    /// Nom d'utilisateur (vide : nom de l'utilisateur courant).
    pub username: String,
    /// Mot de passe ; sert aussi de passphrase pour une éventuelle clé protégée.
    pub password: Option<String>,
    /// Méthode d'authentification demandée (SSH).
    pub authentification: Authentification,
    /// Passphrase des clés privées (à défaut, le mot de passe est essayé).
    pub passphrase: Option<String>,
    /// Clé de serveur SSH déjà acceptée (« algorithme SHA256:empreinte »).
    /// Sans elle, ou si le serveur en présente une autre, la connexion est
    /// refusée avant toute authentification.
    pub cle_serveur: Option<String>,
    /// Proposer les clés de l'agent SSH du système avant les autres.
    pub agent: bool,
    /// Essayer le mot de passe quand la clé est refusée.
    pub repli_mot_de_passe: bool,
    /// Délai de connexion et d'authentification.
    pub delai: Duration,
    /// Intervalle des keep-alive SSH (`None` : aucun).
    pub keepalive: Option<Duration>,
    /// Demander la compression SSH.
    pub compression: bool,
    /// Commande envoyée au shell dès son ouverture.
    pub commande: Option<String>,
    /// Fichiers de clés privées à proposer (`~/.ssh/id_ed25519`, `id_ecdsa`…).
    pub key_files: Vec<PathBuf>,
    /// Type de terminal annoncé au serveur (« xterm-256color »).
    pub term: String,
    /// Redirections de ports locales (SSH seulement).
    pub tunnels_locaux: Vec<crate::tunnel::Redirection>,
    /// Redirections de ports distantes (SSH seulement).
    pub tunnels_distants: Vec<crate::tunnel::Redirection>,
    /// Dimensions initiales du terminal (comme l'émulateur .NET : 120×40).
    pub cols: u16,
    pub rows: u16,
}

impl Default for SessionConfig {
    fn default() -> Self {
        SessionConfig {
            host: String::new(),
            port: 0,
            username: String::new(),
            password: None,
            key_files: Vec::new(),
            authentification: Authentification::Automatique,
            passphrase: None,
            cle_serveur: None,
            agent: false,
            repli_mot_de_passe: true,
            delai: DUREE_CONNEXION,
            keepalive: Some(Duration::from_secs(30)),
            compression: false,
            commande: None,
            term: "xterm-256color".to_string(),
            tunnels_locaux: Vec::new(),
            tunnels_distants: Vec::new(),
            cols: 120,
            rows: 40,
        }
    }
}

impl SessionConfig {
    /// Port effectif : celui de la configuration, ou `defaut` si aucun port
    /// n'est fixé (22 en SSH, 23 en Telnet).
    pub fn port_ou(&self, defaut: u16) -> u16 {
        if self.port == 0 {
            defaut
        } else {
            self.port
        }
    }
}

impl fmt::Debug for SessionConfig {
    /// Affichage de débogage : le mot de passe est masqué.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &self.password.as_deref().map(|_| "***"))
            .field("key_files", &self.key_files)
            .field("term", &self.term)
            .field("cols", &self.cols)
            .field("rows", &self.rows)
            .finish()
    }
}

/// Méthode d'authentification SSH.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Authentification {
    /// Clés indiquées, puis mot de passe.
    Automatique,
    /// Clés privées (puis mot de passe si le repli est permis).
    Cle,
    /// Mot de passe seul.
    MotDePasse,
    /// Clés détenues par l'agent SSH du système.
    Agent,
    /// Questions posées par le serveur (« keyboard-interactive »).
    Clavier,
}

/// Clé de serveur SSH que l'utilisateur doit accepter avant de continuer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleRefusee {
    /// Clé présentée : « algorithme SHA256:empreinte ».
    pub cle: String,
    /// Une autre clé était attendue pour ce serveur.
    pub changee: bool,
}

/// Échec d'une connexion SSH.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Echec {
    /// Clé du serveur inconnue ou différente : rien n'a été envoyé.
    Cle(CleRefusee),
    /// Toute autre cause, en français.
    Autre(String),
}

impl fmt::Display for Echec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Echec::Cle(c) if c.changee => {
                write!(f, "la clé du serveur SSH a changé (reçue : {})", c.cle)
            }
            Echec::Cle(c) => write!(f, "clé du serveur SSH inconnue ({})", c.cle),
            Echec::Autre(message) => f.write_str(message),
        }
    }
}

impl From<String> for Echec {
    fn from(message: String) -> Self {
        Echec::Autre(message)
    }
}

/// Événements remontés par une session à l'appelant (UI, tests…).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    /// Session établie (`banner` : bannière éventuelle du serveur).
    Connected {
        banner: Option<String>,
    },
    /// Octets reçus du serveur, à donner à `Emulator::feed` (séquences VT comprises).
    Output(Vec<u8>),
    /// Session terminée (raison affichable, en français).
    Closed {
        reason: String,
    },
    /// Erreur affichable en français ; toujours suivie d'un [`SessionEvent::Closed`].
    Error(String),
    /// Clé du serveur SSH à accepter ; toujours suivie d'un [`SessionEvent::Closed`].
    CleServeur(CleRefusee),
}

/// Interface commune d'une session ouverte (implémentations [`crate::ssh`] et
/// [`crate::telnet`]). Les méthodes sont non bloquantes : la saisie part vers la
/// tâche de session en arrière-plan.
pub trait Session {
    /// Envoie des octets vers le serveur — clavier du terminal **et** réponses
    /// de l'émulateur (DSR, OSC…) : l'appelant les renvoie tels quels.
    fn send_input(&mut self, data: &[u8]);

    /// Annonce une nouvelle taille de terminal (redimensionnement de l'onglet).
    /// Sans effet en Telnet simple (pas de sous-négociation NAWS, comme le .NET).
    fn resize(&mut self, cols: u16, rows: u16);

    /// Vrai tant que la connexion est établie.
    fn is_connected(&self) -> bool;
}

/// Commandes de l'application vers la tâche de session (interne).
#[derive(Debug)]
pub(crate) enum Commande {
    /// Octets à verser au serveur.
    Saisie(Vec<u8>),
    /// Nouvelle taille de terminal.
    Redimensionnement { cols: u16, rows: u16 },
}

/// Émet une erreur fatale puis la fermeture associée (chemins de sortie avant
/// la boucle d'échanges).
pub(crate) async fn fin_erreur(
    evenements: &mpsc::Sender<SessionEvent>,
    erreur: String,
    raison: &str,
) {
    let _ = evenements.send(SessionEvent::Error(erreur)).await;
    let _ = evenements
        .send(SessionEvent::Closed {
            reason: raison.to_string(),
        })
        .await;
}
