//! Mémorisation facultative du mot de passe du coffre (30 jours).
//!
//! Le mot de passe est confié au **trousseau du système** (service de secrets
//! sous Linux, gestionnaire d'identification sous Windows). Le fichier
//! `souvenir.json` ne porte que la date d'expiration. Sans trousseau, rien
//! n'est mémorisé.

#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use moskito_core::options::AppOptions;

/// Durée de la mémorisation.
pub const DUREE: Duration = Duration::from_secs(30 * 24 * 3600);

/// Coffre à secrets du système (remplacé dans les tests).
pub trait Trousseau {
    fn lire(&self) -> Result<Option<String>, String>;
    fn ecrire(&self, secret: &str) -> Result<(), String>;
    fn effacer(&self) -> Result<(), String>;
}

/// Trousseau du système ; une entrée par dossier de configuration.
pub struct TrousseauSysteme {
    compte: String,
}

impl TrousseauSysteme {
    fn entree(&self) -> Result<keyring::Entry, String> {
        keyring::Entry::new("Moskito", &self.compte).map_err(|e| e.to_string())
    }
}

impl Trousseau for TrousseauSysteme {
    fn lire(&self) -> Result<Option<String>, String> {
        match self.entree()?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn ecrire(&self, secret: &str) -> Result<(), String> {
        self.entree()?.set_password(secret).map_err(|e| e.to_string())
    }

    fn effacer(&self) -> Result<(), String> {
        match self.entree()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Fiche {
    /// Date d'expiration (secondes depuis 1970).
    expire: u64,
    /// Ancien format (avant la 1.5.3) : mot de passe seulement brouillé.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mdp: Option<String>,
}

/// Mémorisation rattachée à un dossier.
pub struct Memoire<T: Trousseau = TrousseauSysteme> {
    fichier: PathBuf,
    trousseau: T,
}

impl Memoire {
    /// Mémorisation de ce poste.
    pub fn du_poste() -> Memoire {
        let dossier = AppOptions::config_dir();
        Memoire {
            fichier: dossier.join("souvenir.json"),
            trousseau: TrousseauSysteme {
                compte: dossier.to_string_lossy().into_owned(),
            },
        }
    }
}

fn maintenant() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Relit l'ancien brouillage, le temps de le convertir.
fn eclaircir(obscurci: &str) -> Option<String> {
    let octets = (0..obscurci.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(obscurci.get(i..i + 2)?, 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    let clair = octets
        .iter()
        .enumerate()
        .map(|(i, o)| o ^ [0x5A, 0x3C, 0xA7, 0x11][i % 4])
        .collect();
    String::from_utf8(clair).ok()
}

impl<T: Trousseau> Memoire<T> {
    #[cfg(test)]
    pub fn avec(fichier: &Path, trousseau: T) -> Memoire<T> {
        Memoire {
            fichier: fichier.to_path_buf(),
            trousseau,
        }
    }

    fn fiche(&self) -> Option<Fiche> {
        serde_json::from_str(&std::fs::read_to_string(&self.fichier).ok()?).ok()
    }

    fn noter(&self, expire: u64) -> Result<(), String> {
        if let Some(parent) = self.fichier.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let fiche = serde_json::to_string(&Fiche { expire, mdp: None }).map_err(|e| e.to_string())?;
        crate::modele::ecrire_atomique(&self.fichier, fiche.as_bytes()).map_err(|e| e.to_string())
    }

    /// Mémorise le mot de passe ; en cas d'échec, rien ne reste sur le disque.
    pub fn memoriser(&self, mot_de_passe: &str) -> Result<(), String> {
        let resultat = self
            .trousseau
            .ecrire(mot_de_passe)
            .and_then(|()| self.noter(maintenant() + DUREE.as_secs()));
        if resultat.is_err() {
            self.oublier();
        }
        resultat
    }

    /// Vrai si une mémorisation est en cours (sans lire le secret).
    pub fn active(&self) -> bool {
        self.fiche().is_some_and(|f| f.expire > maintenant())
    }

    /// Mot de passe mémorisé, s'il est encore valable.
    pub fn mot_de_passe(&self) -> Option<String> {
        let fiche = self.fiche()?;
        if fiche.expire <= maintenant() {
            self.oublier();
            return None;
        }
        // Ancienne mémorisation : le secret quitte le fichier, pour le
        // trousseau s'il y en a un, sinon il est simplement effacé.
        if let Some(ancien) = &fiche.mdp {
            let secret = eclaircir(ancien);
            let converti = secret.as_deref().is_some_and(|s| {
                self.trousseau.ecrire(s).and_then(|()| self.noter(fiche.expire)).is_ok()
            });
            if !converti {
                self.oublier();
            }
            return secret;
        }
        self.trousseau.lire().ok().flatten()
    }

    /// Efface la mémorisation.
    pub fn oublier(&self) {
        let _ = std::fs::remove_file(&self.fichier);
        let _ = self.trousseau.effacer();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Faux {
        secret: Arc<Mutex<Option<String>>>,
        absent: bool,
    }

    impl Trousseau for Faux {
        fn lire(&self) -> Result<Option<String>, String> {
            Ok(self.secret.lock().unwrap().clone())
        }
        fn ecrire(&self, secret: &str) -> Result<(), String> {
            if self.absent {
                return Err("aucun trousseau".to_string());
            }
            *self.secret.lock().unwrap() = Some(secret.to_string());
            Ok(())
        }
        fn effacer(&self) -> Result<(), String> {
            *self.secret.lock().unwrap() = None;
            Ok(())
        }
    }

    fn fichier(nom: &str) -> PathBuf {
        let chemin = std::env::temp_dir().join(format!("moskito-souvenir-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_file(&chemin);
        chemin
    }

    /// Le brouillage d'avant la 1.5.3, qu'il suffisait d'inverser.
    fn brouiller(secret: &str) -> String {
        secret
            .bytes()
            .enumerate()
            .map(|(i, o)| format!("{:02x}", o ^ [0x5A, 0x3C, 0xA7, 0x11][i % 4]))
            .collect()
    }

    #[test]
    fn le_fichier_ne_porte_rien_du_mot_de_passe() {
        let chemin = fichier("neuf");
        let memoire = Memoire::avec(&chemin, Faux::default());
        memoire.memoriser("Phrase-démo").unwrap();
        let contenu = std::fs::read_to_string(&chemin).unwrap();
        assert!(!contenu.contains("Phrase") && !contenu.contains(&brouiller("Phrase-démo")), "{contenu}");
        assert!(memoire.active());
        assert_eq!(memoire.mot_de_passe().as_deref(), Some("Phrase-démo"));
        memoire.oublier();
        assert_eq!(memoire.mot_de_passe(), None);
        assert!(!chemin.exists());
    }

    #[test]
    fn sans_trousseau_rien_n_est_memorise() {
        let chemin = fichier("sans");
        let memoire = Memoire::avec(&chemin, Faux { absent: true, ..Faux::default() });
        assert!(memoire.memoriser("Phrase-demo").is_err());
        assert!(!chemin.exists() && memoire.mot_de_passe().is_none());
    }

    #[test]
    fn une_ancienne_memorisation_quitte_le_fichier() {
        for absent in [false, true] {
            let chemin = fichier(if absent { "vieux-sans" } else { "vieux" });
            let ancien = format!(r#"{{"expire":{},"mdp":"{}"}}"#, maintenant() + 100, brouiller("Phrase-démo"));
            std::fs::write(&chemin, ancien).unwrap();
            let memoire = Memoire::avec(&chemin, Faux { absent, ..Faux::default() });
            // Le coffre s'ouvre encore cette fois-ci.
            assert_eq!(memoire.mot_de_passe().as_deref(), Some("Phrase-démo"));
            let reste = std::fs::read_to_string(&chemin).unwrap_or_default();
            assert!(!reste.contains("mdp"), "{reste}");
            assert_eq!(memoire.mot_de_passe().is_some(), !absent);
            let _ = std::fs::remove_file(chemin);
        }
    }
}
