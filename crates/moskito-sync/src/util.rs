//! Petites aides fichiers partagées : lecture tolérante, écriture atomique,
//! chemins absolus normalisés (équivalent `Path.GetFullPath` .NET).

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use rand::RngCore;

/// Lit un fichier en tolérance : absent ou illisible = `None` (fichier en cours
/// d'écriture : repris au passage suivant).
pub(crate) fn read_local(path: &Path) -> Option<Vec<u8>> {
    fs::read(path).ok()
}

/// Écriture atomique : temporaire dans le même dossier puis renommage — jamais
/// de version en demi-teinte.
pub(crate) fn write_atomic(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(directory) = path.parent() {
        if !directory.as_os_str().is_empty() {
            fs::create_dir_all(directory)?;
        }
    }

    let mut temp = path.as_os_str().to_owned();
    temp.push(".");
    temp.push(unique_suffix());
    temp.push(".tmp");
    let temp = PathBuf::from(temp);
    fs::write(&temp, content)?;
    if fs::rename(&temp, path).is_err() {
        // Windows : la cible existe — remplacement puis renommage.
        let _ = fs::remove_file(path);
        fs::rename(&temp, path)?;
    }
    Ok(())
}

/// Suffixe unique pour les fichiers temporaires (équivalent `Guid.NewGuid("N")`).
fn unique_suffix() -> String {
    let mut bytes = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut bytes);
    let mut suffix = format!("{:016x}", std::process::id());
    for byte in bytes {
        suffix.push_str(&format!("{byte:02x}"));
    }
    suffix
}

/// Chemin absolu normalisé (segments `.` et `..` résolus).
pub(crate) fn absolutize(path: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|directory| directory.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };

    let mut out = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}
