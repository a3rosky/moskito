//! Transports de synchro — la « source de vérité » du moteur : list/read/write
//! des blobs opaques + versions monotones, avec écriture conditionnelle
//! (If-Match). Deux implémentations : le serveur Moskito en HTTP
//! ([`HttpSyncTransport`]) et un simple dossier partagé
//! ([`FolderSyncTransport`]). Le merge (LWW sans perte) vit dans le moteur :
//! il est identique quel que soit le transport. Abstraction testable : les
//! tests du moteur utilisent un transport en mémoire.

mod folder;
mod http;

pub use folder::FolderSyncTransport;
pub use http::HttpSyncTransport;

use std::time::SystemTime;

use crate::SyncError;

/// Métadonnées d'un blob distant (version monotone, date de mise à jour).
/// `content_hash` (empreinte SHA-256 hexadécimale du contenu stocké, quand le
/// transport sait la fournir) permet de détecter une réécriture en place du
/// distant — typiquement deux machines écrasées par un client de fichiers sans
/// coordination des versions.
#[derive(Debug, Clone)]
pub struct BlobInfo {
    pub name: String,
    pub version: u64,
    pub updated_utc: SystemTime,
    pub content_hash: Option<String>,
}

/// Contenu d'un blob distant (chiffré) et ses métadonnées.
#[derive(Debug, Clone)]
pub struct Blob {
    pub info: BlobInfo,
    pub content: Vec<u8>,
}

/// Transport de synchro : list/read/write des blobs opaques avec écriture
/// conditionnelle de type If-Match.
pub trait SyncTransport {
    /// Clé d'état du transport : chaque transport conserve sa propre mémoire de
    /// versions dans `sync-state.json`, ce qui rend le changement de mode sans
    /// perte (premier cycle = poussée complète, retour = reprise exacte).
    /// Forme imposée : « server:&lt;url&gt; » / « folder:&lt;chemin&gt; ».
    fn key(&self) -> String;

    /// Versions distantes de tous les blobs (métadonnées seules).
    fn list(&mut self) -> Result<Vec<BlobInfo>, SyncError>;

    /// Contenu distant d'un blob (chiffré), ou `None` s'il n'existe pas.
    fn get(&mut self, name: &str) -> Result<Option<Blob>, SyncError>;

    /// Écrit un blob avec contrôle If-Match : `expected_version = 0` crée,
    /// `> 0` exige cette version. Renvoie
    /// [`SyncError::VersionConflict`] si la condition n'est pas remplie.
    /// Renvoie la nouvelle version.
    fn put(&mut self, name: &str, data: &[u8], expected_version: u64) -> Result<u64, SyncError>;
}

/// Noms acceptés : minuscules, chiffres, point, tiret, underscore (64 max.) —
/// pas de traversée de chemin (`BlobStore.IsValidName` côté serveur).
pub fn is_valid_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return false;
    }
    let first_ok = bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit();
    first_ok
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'_'))
}
