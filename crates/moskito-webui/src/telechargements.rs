//! Dossier des téléchargements de l'utilisateur.

use std::path::PathBuf;

/// « Téléchargements » ou « Downloads », sinon le dossier personnel.
pub fn dossier() -> PathBuf {
    let maison = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    ["Téléchargements", "Downloads"]
        .iter()
        .map(|nom| maison.join(nom))
        .find(|d| d.is_dir())
        .unwrap_or(maison)
}
