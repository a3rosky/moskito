//! Surveillance des fichiers locaux suivis par la synchro — portage de
//! `FileChangeWatcher.cs` : chaque écriture (locale ou appliquée depuis le
//! distant) réveille le moteur une fois le fichier stabilisé. Une seule
//! notification par rafale (debounce).
//!
//! Implémentation sans dépendance : sondage périodique des métadonnées
//! (présence, date de modification, taille) dans un fil de fond — léger,
//! portable, et suffisant pour la périodicité visée (~1 s).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

/// Surveillance de fichiers nommés avec debounce.
pub struct FileChangeWatcher {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl FileChangeWatcher {
    /// Surveille les fichiers `file_names` dans les répertoires `directories` et
    /// appelle `on_change` une fois la rafale stabilisée (~`debounce` après la
    /// dernière écriture).
    pub fn new<I, J, F>(directories: I, file_names: J, debounce: Duration, on_change: F) -> Self
    where
        I: IntoIterator<Item = PathBuf>,
        J: IntoIterator<Item = String>,
        F: Fn() + Send + 'static,
    {
        // Chemins surveillés : chaque nom dans chaque répertoire existant
        // (dédoublonnés).
        let names: Vec<String> = file_names.into_iter().collect();
        let mut candidates: Vec<PathBuf> = Vec::new();
        for directory in directories {
            if !directory.is_dir() {
                continue;
            }
            for name in &names {
                let path = directory.join(name);
                if !candidates.contains(&path) {
                    candidates.push(path);
                }
            }
        }

        let mut snapshot: HashMap<PathBuf, Option<(SystemTime, u64, u64)>> = HashMap::new();
        for path in &candidates {
            snapshot.insert(path.clone(), signature(path));
        }

        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let poll = (debounce / 4).clamp(Duration::from_millis(20), Duration::from_millis(250));
        let handle = std::thread::spawn(move || {
            let mut snapshot = snapshot;
            let mut last_change: Option<Instant> = None;
            while !thread_stop.load(Ordering::Relaxed) {
                std::thread::sleep(poll);

                let mut changed = false;
                for path in &candidates {
                    let signature = signature(path);
                    if snapshot.get(path) != Some(&signature) {
                        snapshot.insert(path.clone(), signature);
                        changed = true;
                    }
                }
                if changed {
                    last_change = Some(Instant::now());
                }

                // Une seule notification ~`debounce` après la dernière écriture.
                if last_change.is_some_and(|instant| instant.elapsed() >= debounce) {
                    last_change = None;
                    on_change();
                }
            }
        });

        Self { stop, handle: Some(handle) }
    }
}

impl Drop for FileChangeWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Signature d'un fichier : présence, date de modification, taille, contenu.
///
/// Le contenu entre dans la signature : la date a une granularité trop grossière
/// sur certains systèmes (Windows ~15 ms) pour distinguer deux écritures
/// rapprochées de même taille (`v1` → `v2`), et un changement invisible
/// empêchait toute notification.
fn signature(path: &Path) -> Option<(SystemTime, u64, u64)> {
    let metadata = std::fs::metadata(path).ok()?;
    let contenu = std::fs::read(path).ok()?;
    let empreinte = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        contenu.hash(&mut h);
        h.finish()
    };
    Some((metadata.modified().ok()?, metadata.len(), empreinte))
}
