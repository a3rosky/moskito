#![allow(dead_code)]
//! Utilitaires communs des tests — fixtures **fictives uniquement**
//! (valeurs de démonstration du projet).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use moskito_sync::{Blob, BlobInfo, SyncError, SyncTransport};

/// Secret de démonstration (jamais un secret réel).
pub const SECRET: &str = "D3mo-P@ss";

/// Dossier temporaire unique pour un test.
///
/// L'unicité repose sur un compteur atomique (pid + compteur + nanos) : sur
/// Windows la granularité de l'horloge est grossière (~15 ms) et deux tests
/// parallèles pouvaient obtenir le même nom de répertoire, mélangeant leurs
/// fichiers (échec de `fichiers_non_suivis_ignores` en CI).
pub fn temp_dir(prefix: &str) -> PathBuf {
    static COMPTEUR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let compteur = COMPTEUR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "{prefix}-{}-{nanos}-{compteur}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Suppression tolérante d'un dossier de test.
pub fn remove_dir(dir: &std::path::Path) {
    let _ = std::fs::remove_dir_all(dir);
}

/// Recherche d'une sous-séquence d'octets.
pub fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle)
}

/// Transport en mémoire jouant le serveur de synchro (versions monotones,
/// If-Match, simulation hors ligne).
#[derive(Clone)]
pub struct FakeTransport {
    pub key: String,
    inner: Arc<Mutex<FakeStore>>,
}

#[derive(Default)]
pub struct FakeStore {
    pub blobs: HashMap<String, (u64, Vec<u8>)>,
    pub offline: bool,
    pub put_count: u32,
}

impl FakeTransport {
    /// Transport factice avec sa clé d'état (« default », « server:demo »…).
    pub fn new(key: &str) -> Self {
        Self {
            key: key.to_string(),
            inner: Arc::new(Mutex::new(FakeStore::default())),
        }
    }

    /// Simule un distant injoignable.
    pub fn set_offline(&self, offline: bool) {
        self.inner.lock().unwrap().offline = offline;
    }

    /// Nombre d'écritures reçues.
    pub fn put_count(&self) -> u32 {
        self.inner.lock().unwrap().put_count
    }

    /// Fait comme si « l'autre machine » déposait un blob.
    pub fn set_blob(&self, name: &str, version: u64, content: Vec<u8>) {
        self.inner.lock().unwrap().blobs.insert(name.to_string(), (version, content));
    }

    /// Contenu distant stocké.
    pub fn blob(&self, name: &str) -> Option<(u64, Vec<u8>)> {
        self.inner.lock().unwrap().blobs.get(name).cloned()
    }

    /// Vrai si le distant est vide.
    pub fn is_empty(&self) -> bool {
        self.inner.lock().unwrap().blobs.is_empty()
    }
}

impl SyncTransport for FakeTransport {
    fn key(&self) -> String {
        self.key.clone()
    }

    fn list(&mut self) -> Result<Vec<BlobInfo>, SyncError> {
        let store = self.inner.lock().unwrap();
        if store.offline {
            return Err(SyncError::RemoteUnreachable("connexion refusée (simulation)".into()));
        }
        Ok(store
            .blobs
            .iter()
            .map(|(name, (version, _))| BlobInfo {
                name: name.clone(),
                version: *version,
                updated_utc: SystemTime::now(),
                content_hash: None,
            })
            .collect())
    }

    fn get(&mut self, name: &str) -> Result<Option<Blob>, SyncError> {
        let store = self.inner.lock().unwrap();
        if store.offline {
            return Err(SyncError::RemoteUnreachable("connexion refusée (simulation)".into()));
        }
        Ok(store.blobs.get(name).map(|(version, content)| Blob {
            info: BlobInfo {
                name: name.to_string(),
                version: *version,
                updated_utc: SystemTime::now(),
                content_hash: None,
            },
            content: content.clone(),
        }))
    }

    fn put(&mut self, name: &str, data: &[u8], expected_version: u64) -> Result<u64, SyncError> {
        let mut store = self.inner.lock().unwrap();
        if store.offline {
            return Err(SyncError::RemoteUnreachable("connexion refusée (simulation)".into()));
        }
        store.put_count += 1;
        if let Some((version, _)) = store.blobs.get(name) {
            if *version != expected_version {
                return Err(SyncError::VersionConflict {
                    name: name.to_string(),
                    current_version: *version,
                });
            }
        } else if expected_version != 0 {
            return Err(SyncError::VersionConflict {
                name: name.to_string(),
                current_version: 0,
            });
        }
        let version = store.blobs.get(name).map(|(version, _)| *version).unwrap_or(0) + 1;
        store.blobs.insert(name.to_string(), (version, data.to_vec()));
        Ok(version)
    }
}
