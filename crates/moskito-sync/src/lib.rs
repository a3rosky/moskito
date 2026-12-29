//! # moskito-sync — synchronisation multi-machines offline-first
//!
//! Portage fidèle du moteur C# (`src/Moskito/Sync/` + `src/Moskito.SyncServer/`)
//! : les fichiers locaux font foi, la file d'attente est persistée, le merge est
//! LWW **sans perte** (backup `*.conflict-<date>`), et tout ce qui transite est
//! chiffré côté client (enveloppe « MKSV1 ») — le serveur ou le dossier partagé
//! ne voit que des paquets opaques.
//!
//! - [`crypto`] : enveloppe MKSV1 (AES-256-GCM, clé PBKDF2 100 000 itérations) ;
//! - [`transport`] : trait [`SyncTransport`] + [`FolderSyncTransport`] et
//!   [`HttpSyncTransport`] ;
//! - [`engine`] : [`SyncEngine`] (merge LWW sans perte) ;
//! - [`state`] : [`SyncStateStore`] (`sync-state.json`, par transport) ;
//! - [`watcher`] : [`FileChangeWatcher`] (surveillance locale avec debounce).
//!
//! Règles du projet : aucun `unsafe`, commentaires en français, zéro donnée
//! réelle (fixtures de démonstration uniquement).

#![forbid(unsafe_code)]

pub mod crypto;
pub mod engine;
pub mod state;
pub mod transport;
pub mod watcher;

mod iso;
mod util;

use std::path::PathBuf;
use std::time::SystemTime;

use thiserror::Error;

pub use engine::{KeyProvider, SharedSecret, SyncEngine, SyncEngineOptions};
pub use state::SyncStateStore;
pub use transport::{
    is_valid_name, Blob, BlobInfo, FolderSyncTransport, HttpSyncTransport, SyncTransport,
};
pub use watcher::FileChangeWatcher;

/// Mode de synchronisation choisi dans les options. Modifiable à tout moment
/// sans perte de données : l'état local reste la référence et chaque transport
/// conserve sa propre mémoire de versions (voir [`SyncStateStore`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncMode {
    /// Synchronisation désactivée.
    Off,
    /// Serveur Moskito (REST) — `src/Moskito.SyncServer`, Docker ou binaire.
    Server,
    /// Dossier partagé (Google Drive, Nextcloud, Syncthing, SMB…) : mêmes blobs
    /// chiffrés déposés comme fichiers, la réplication passe par le client de
    /// fichiers du système — aucun serveur à installer.
    Folder,
}

/// État de la synchronisation, publié par le moteur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncStatus {
    /// À jour, ou inactif (message explicite).
    Idle,
    /// Passage de synchronisation en cours.
    Syncing,
    /// Distant injoignable — file d'attente locale, retry avec backoff.
    Offline,
    /// Conflit détecté : copie locale conservée en `*.conflict-<date>`.
    Conflict,
    /// Erreur (secret incorrect, fichier illisible…).
    Error,
}

/// Fichier suivi par la synchro : nom du blob distant et chemin local.
#[derive(Debug, Clone)]
pub struct SyncBlobSpec {
    pub name: String,
    pub file_path: PathBuf,
}

impl SyncBlobSpec {
    /// Déclare un fichier suivi (« connections », « vault », « options »…).
    pub fn new(name: &str, file_path: impl Into<PathBuf>) -> Self {
        Self { name: name.to_string(), file_path: file_path.into() }
    }
}

/// Résultat d'un passage complet ([`SyncEngine::sync_once`] ou
/// [`SyncEngine::import_remote`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncReport {
    /// Statut du passage.
    pub status: SyncStatus,
    /// Message lisible (français).
    pub message: String,
    /// Blobs poussés vers le distant.
    pub pushed: Vec<String>,
    /// Blobs appliqués localement.
    pub applied: Vec<String>,
    /// Copies de conflit créées pendant ce passage (`*.conflict-<date>`).
    pub conflicts: Vec<String>,
    /// Erreurs par blob (« &lt;nom&gt; : message »).
    pub errors: Vec<String>,
}

/// Instantané d'état de la synchronisation : statut, dernière synchro réussie,
/// message lisible et fichiers de conflit récents (jamais de données perdues) —
/// équivalent `SyncStateInfo` côté C#.
#[derive(Debug, Clone)]
pub struct SyncStateInfo {
    pub status: SyncStatus,
    pub last_sync_utc: Option<SystemTime>,
    pub message: String,
    pub conflicts: Vec<String>,
}

impl SyncStateInfo {
    /// État initial : synchronisation inactive.
    pub fn initial() -> Self {
        Self {
            status: SyncStatus::Idle,
            last_sync_utc: None,
            message: "Synchronisation inactive.".to_string(),
            conflicts: Vec::new(),
        }
    }
}

/// Erreurs de synchronisation (messages identiques au C#).
#[derive(Debug, Error)]
pub enum SyncError {
    /// Le secret de synchro est absent ou vide : rien n'est synchronisé.
    #[error("le secret de synchro ne peut pas être vide")]
    EmptySecret,

    /// Échec de chiffrement.
    #[error("échec de chiffrement : {0}")]
    EncryptionFailed(String),

    /// Paquet MKSV1 invalide (en-tête inconnu ou tronqué).
    #[error("paquet de synchro invalide (en-tête inconnu)")]
    InvalidPacket,

    /// Déchiffrement impossible : secret incorrect ou paquet altéré.
    #[error("déchiffrement impossible : secret de synchro incorrect ou paquet altéré")]
    DecryptionFailed,

    /// Nom de blob refusé (voir [`is_valid_name`]).
    #[error("nom de blob invalide : {0}")]
    InvalidName(String),

    /// If-Match obsolète : le blob distant a été modifié depuis notre dernière
    /// synchro. Porte la version courante pour réconcilier
    /// (`SyncConflictException` côté C#).
    #[error("version distante « {name} » obsolète (courante : {current_version})")]
    VersionConflict { name: String, current_version: u64 },

    /// Distant injoignable (réseau, HTTP) — le moteur passe en `Offline`.
    #[error("distant injoignable : {0}")]
    RemoteUnreachable(String),

    /// Dossier de synchro injoignable (réseau, verrou, E/S) — idem.
    #[error("dossier de synchro injoignable : {0}")]
    FolderUnreachable(String),

    /// Erreur interne d'état (blob non suivi…).
    #[error("état de synchronisation : {0}")]
    State(String),
}
