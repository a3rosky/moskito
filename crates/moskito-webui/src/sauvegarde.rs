//! Copies de sécurité du coffre (chiffrées, comme lui).

use std::path::{Path, PathBuf};

use moskito_core::options::AppOptions;

const PREFIXE: &str = "moskito-";

/// Dossier des copies : celui choisi, sinon « Backups » à côté du coffre.
pub fn dossier(coffre: &Path, options: &AppOptions) -> PathBuf {
    let choisi = options.backup_folder.trim();
    if choisi.is_empty() {
        coffre.with_file_name("Backups")
    } else {
        crate::modele::chemin_explicite(choisi)
    }
}

/// Nombre de copies à garder (« 10 copies »).
fn nombre(options: &AppOptions) -> usize {
    options
        .backup_count
        .split_whitespace()
        .next()
        .and_then(|n| n.parse().ok())
        .filter(|n| *n > 0)
        .unwrap_or(10)
}

/// Copie le coffre, puis retire les copies les plus anciennes en trop. Seuls
/// les fichiers nommés par Moskito sont retirés.
pub fn copier(coffre: &Path, options: &AppOptions) -> std::io::Result<()> {
    let dossier = dossier(coffre, options);
    std::fs::create_dir_all(&dossier)?;
    let instant = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default();
    std::fs::copy(coffre, dossier.join(format!("{PREFIXE}{instant:015}.dat")))?;
    let mut copies: Vec<PathBuf> = std::fs::read_dir(&dossier)?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| est_une_copie(p))
        .collect();
    copies.sort();
    let en_trop = copies.len().saturating_sub(nombre(options));
    for ancienne in &copies[..en_trop] {
        std::fs::remove_file(ancienne)?;
    }
    Ok(())
}

/// Une copie de sécurité, telle que la page la présente.
#[derive(Debug, serde::Serialize)]
pub struct Copie {
    /// Nom du fichier.
    pub nom: String,
    /// Instant de la copie, en millisecondes depuis 1970.
    pub date: u64,
    /// Taille en octets.
    pub taille: u64,
}

/// Les copies présentes, la plus récente d'abord.
pub fn lister(coffre: &Path, options: &AppOptions) -> Vec<Copie> {
    let Ok(entrees) = std::fs::read_dir(dossier(coffre, options)) else {
        return Vec::new();
    };
    let mut copies: Vec<Copie> = entrees
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| est_une_copie(p))
        .filter_map(|p| {
            let nom = p.file_name()?.to_str()?.to_string();
            let date = nom.strip_prefix(PREFIXE)?.strip_suffix(".dat")?.parse().ok()?;
            let taille = std::fs::metadata(&p).ok()?.len();
            Some(Copie { nom, date, taille })
        })
        .collect();
    copies.sort_by_key(|c| std::cmp::Reverse(c.date));
    copies
}

/// Chemin d'une copie, seulement pour un nom que Moskito a pu écrire.
pub fn chemin(coffre: &Path, options: &AppOptions, nom: &str) -> Option<PathBuf> {
    let chemin = dossier(coffre, options).join(nom);
    (Path::new(nom).file_name()?.to_str()? == nom && est_une_copie(&chemin) && chemin.is_file())
        .then_some(chemin)
}

fn est_une_copie(chemin: &Path) -> bool {
    chemin
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_prefix(PREFIXE)?.strip_suffix(".dat"))
        .is_some_and(|n| n.len() == 15 && n.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_plus_anciennes_copies_partent_et_les_autres_fichiers_restent() {
        let base = std::env::temp_dir().join(format!("moskito-copies-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let coffre = base.join("moskito.dat");
        std::fs::write(&coffre, b"demo").unwrap();
        let options = AppOptions {
            backup_count: "2 copies".to_string(),
            ..AppOptions::default()
        };
        let dossier = dossier(&coffre, &options);
        std::fs::create_dir_all(&dossier).unwrap();
        std::fs::write(dossier.join("moskito-notes.dat"), b"garde").unwrap();
        for _ in 0..3 {
            copier(&coffre, &options).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        let restants = std::fs::read_dir(&dossier).unwrap().count();
        let garde = dossier.join("moskito-notes.dat").exists();
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!((restants, garde), (3, true));
    }
}
