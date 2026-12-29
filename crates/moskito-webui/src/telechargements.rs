//! Fichiers reçus d'un serveur : ils vont dans le dossier des téléchargements.

use std::path::{Path, PathBuf};

fn dossier() -> PathBuf {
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

/// Enregistre `contenu` sous le nom du fichier distant.
pub fn enregistrer(distant: &str, contenu: &[u8]) -> Result<PathBuf, String> {
    ecrire_dans(&dossier(), distant, contenu)
}

/// Le nom vient du serveur : réduit au dernier composant, jamais un fichier
/// existant.
fn ecrire_dans(dossier: &Path, distant: &str, contenu: &[u8]) -> Result<PathBuf, String> {
    use std::io::Write;
    let nom = distant
        .rsplit(['/', '\\'])
        .next()
        .filter(|n| !matches!(*n, "" | "." | ".."))
        .ok_or("nom de fichier refusé")?
        .replace([':', '*', '?', '"', '<', '>', '|'], "_");
    let (base, extension) = match nom.rsplit_once('.') {
        Some((base, ext)) if !base.is_empty() => (base.to_string(), format!(".{ext}")),
        _ => (nom.clone(), String::new()),
    };
    for rang in 1..1000 {
        let candidat = match rang {
            1 => dossier.join(&nom),
            _ => dossier.join(format!("{base} ({rang}){extension}")),
        };
        let ouvert = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidat);
        match ouvert {
            Ok(mut fichier) => {
                return fichier
                    .write_all(contenu)
                    .map(|()| candidat)
                    .map_err(|e| format!("écriture impossible : {e}"));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("écriture impossible : {e}")),
        }
    }
    Err("trop de fichiers du même nom".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_nom_du_serveur_ne_sort_pas_du_dossier_et_n_ecrase_rien() {
        let base = std::env::temp_dir().join(format!("moskito-recu-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let premier = ecrire_dans(&base, "/srv/demo.txt", b"a").unwrap();
        let second = ecrire_dans(&base, "..\\..\\demo.txt", b"b").unwrap();
        assert_eq!(premier, base.join("demo.txt"));
        assert_eq!(second, base.join("demo (2).txt"));
        assert!(ecrire_dans(&base, "/srv/..", b"c").is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
