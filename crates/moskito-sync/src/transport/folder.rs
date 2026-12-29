//! Transport « dossier partagé » — portage de `FolderSyncTransport.cs` : les
//! blobs chiffrés (enveloppe « MKSV1 ») sont déposés comme de simples fichiers
//! dans un dossier local — Google Drive, Nextcloud, Syncthing, SMB… Aucun
//! serveur à installer : la réplication est assurée par le client de fichiers
//! du système. Le contenu reste opaque (chiffré côté client) même si le dossier
//! est public.
//!
//! Même protocole que le serveur Moskito : un fichier par blob (enveloppe JSON
//! portant la version monotone, la date et le contenu en base64), écriture
//! conditionnelle de type If-Match, écriture atomique (temporaire puis
//! renommage — jamais de version en demi-teinte).
//!
//! Règles de robustesse :
//! - **lecture tolérante** : un fichier en cours d'écriture (client de fichiers
//!   au milieu d'un téléchargement) ou illisible est ignoré et repris au
//!   passage suivant — comme un blob absent ;
//! - **écriture vérifiée** : après l'écriture, le fichier est relu ; si un autre
//!   écrivain a pris la place entre-temps, un [`SyncError::VersionConflict`] est
//!   signalé — jamais d'écrasement silencieux ;
//! - les fichiers temporaires de synchronisation (`*.tmp`) et les fichiers
//!   parasites (`.DS_Store`, `desktop.ini`…) sont ignorés.

use std::path::{Path, PathBuf};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde::{Deserialize, Serialize};

use super::{is_valid_name, Blob, BlobInfo, SyncTransport};
use crate::state::hash;
use crate::util;
use crate::{iso, SyncError};

/// Extension des fichiers de blob du dossier partagé.
const BLOB_EXTENSION: &str = ".blob";

/// Enveloppe de stockage d'un blob (identique au serveur Moskito) :
/// `{"version":1,"updatedUtc":"…","content":"base64"}`.
#[derive(Debug, Serialize, Deserialize)]
struct Envelope {
    version: u64,
    #[serde(rename = "updatedUtc")]
    updated_utc: String,
    content: String,
}

/// Transport « dossier partagé » : un dossier local, un fichier par blob.
pub struct FolderSyncTransport {
    folder: PathBuf,
}

impl FolderSyncTransport {
    /// Dossier partagé racine (créé à la première écriture s'il n'existe pas).
    pub fn new(folder: impl AsRef<Path>) -> Self {
        Self { folder: util::absolutize(folder.as_ref()) }
    }

    /// Chemin absolu du dossier partagé.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    fn path_for(&self, name: &str) -> PathBuf {
        self.folder.join(format!("{name}{BLOB_EXTENSION}"))
    }

    /// Fichiers de blobs du dossier : extension exacte « .blob » et nom valide.
    /// Les temporaires (`*.tmp`) et fichiers parasites du client de fichiers
    /// sont ignorés.
    fn blob_files(&self) -> Vec<(String, PathBuf)> {
        let Ok(entries) = std::fs::read_dir(&self.folder) else {
            // Dossier injoignable (réseau, verrou) : repris au passage suivant.
            return Vec::new();
        };

        entries
            .flatten()
            .filter(|entry| {
                // L'extension est renvoyée sans le point (« blob »).
                entry
                    .path()
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("blob"))
            })
            .filter_map(|entry| {
                let path = entry.path();
                let stem = path.file_stem()?.to_string_lossy().into_owned();
                is_valid_name(&stem).then_some((stem, path))
            })
            .collect()
    }
}

impl SyncTransport for FolderSyncTransport {
    /// Chaque dossier partagé est un distant différent : sa propre section d'état.
    fn key(&self) -> String {
        format!("folder:{}", self.folder.display())
    }

    fn list(&mut self) -> Result<Vec<BlobInfo>, SyncError> {
        let mut result = Vec::new();
        for (name, path) in self.blob_files() {
            let Some((info, _)) = read_blob(&name, &path) else {
                continue; // écriture en cours : repris au tour suivant
            };
            result.push(info);
        }
        Ok(result)
    }

    fn get(&mut self, name: &str) -> Result<Option<Blob>, SyncError> {
        if !is_valid_name(name) {
            return Ok(None);
        }
        Ok(read_blob(name, &self.path_for(name)).map(|(info, content)| Blob { info, content }))
    }

    fn put(&mut self, name: &str, data: &[u8], expected_version: u64) -> Result<u64, SyncError> {
        if !is_valid_name(name) {
            return Err(SyncError::InvalidName(name.to_string()));
        }

        let path = self.path_for(name);
        let current = read_envelope(&path);
        let current_version = current.as_ref().map(|envelope| envelope.version).unwrap_or(0);

        // Contrôle If-Match identique au serveur : 0 = création uniquement,
        // > 0 = cette version exacte.
        if expected_version == 0 && current.is_some() {
            return Err(SyncError::VersionConflict {
                name: name.to_string(),
                current_version,
            });
        }
        if expected_version != 0 && current_version != expected_version {
            return Err(SyncError::VersionConflict {
                name: name.to_string(),
                current_version,
            });
        }

        let envelope = Envelope {
            version: current_version + 1,
            updated_utc: iso::format(iso::now()),
            content: BASE64.encode(data),
        };
        let json = serde_json::to_string(&envelope)
            .map_err(|e| SyncError::FolderUnreachable(e.to_string()))?;
        util::write_atomic(&path, json.as_bytes())
            .map_err(|e| SyncError::FolderUnreachable(e.to_string()))?;

        // Vérification : si un autre écrivain (autre machine, client de
        // fichiers) a pris la place entre-temps, on signale un conflit — jamais
        // d'écrasement silencieux.
        let readback = read_blob(name, &path);
        match readback {
            Some((info, content)) if info.version == envelope.version && content == data => {
                Ok(envelope.version)
            }
            Some((info, _)) => Err(SyncError::VersionConflict {
                name: name.to_string(),
                current_version: info.version,
            }),
            None => Err(SyncError::VersionConflict { name: name.to_string(), current_version: 0 }),
        }
    }
}

/// Lecture tolérante d'un blob : fichier en cours d'écriture, corrompu ou à
/// contenu partiel = absent (repris au passage suivant).
fn read_blob(name: &str, path: &Path) -> Option<(BlobInfo, Vec<u8>)> {
    let envelope = read_envelope(path)?;
    let content = BASE64.decode(envelope.content).ok()?;
    let updated_utc = iso::parse(&envelope.updated_utc)?;
    let info = BlobInfo {
        name: name.to_string(),
        version: envelope.version,
        updated_utc,
        content_hash: Some(hash(&content)),
    };
    Some((info, content))
}

/// Lecture tolérante de l'enveloppe JSON ; `None` si illisible.
fn read_envelope(path: &Path) -> Option<Envelope> {
    // Écriture concurrente externe, corruption, fichier partiellement
    // téléchargé : traité comme absent (repris au passage suivant).
    let text = util::read_local(path)?;
    serde_json::from_slice(&text).ok()
}
