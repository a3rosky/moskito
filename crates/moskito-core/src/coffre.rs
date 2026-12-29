//! Coffre unique de Moskito : **un seul fichier chiffré** contenant la
//! configuration des connexions **et** tous les identifiants.
//!
//! C'est le fichier de travail de l'application (et sa seule vérité) :
//! - stocké **en local** quand la synchronisation est désactivée ;
//! - stocké **dans le dossier partagé** sinon (Nextcloud, Drive…) : il est
//!   alors partagé tel quel par toutes les machines.
//!
//! Le fichier est chiffré en AES-256-GCM avec une clé PBKDF2 dérivée du
//! mot de passe du coffre, demandé à chaque ouverture du programme. À
//! l'intérieur, la configuration reste au format confCons (exportable).

use serde::{Deserialize, Serialize};

use crate::confcons;
use crate::crypto::aead;
use crate::error::CoreError;
use crate::model::ConnectionTree;
use crate::vault::VaultItem;

/// Itérations PBKDF2 du coffre (même ordre de grandeur que la synchro).
pub const ITERATIONS_KDF_COFFRE: u32 = 100_000;

/// Nom de fichier du coffre.
pub const NOM_FICHIER: &str = "moskito.dat";

/// Charge utile déchiffrée du coffre (sérialisée en JSON interne).
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ChargeCoffre {
    /// Configuration complète, au format confCons (XML).
    config: String,
    /// Identifiants nommés (compatibilité des anciens coffres `vault.enc`).
    #[serde(default)]
    identifiants: Vec<VaultItem>,
}

/// Coffre déverrouillé en mémoire : la configuration et les identifiants.
#[derive(Debug, Clone)]
pub struct Coffre {
    /// Arbre des connexions (mots de passe inclus — le fichier est chiffré).
    pub arbre: ConnectionTree,
    /// Identifiants nommés (hérités des anciens coffres).
    pub identifiants: Vec<VaultItem>,
}

impl Coffre {
    /// Crée un coffre vide.
    pub fn nouveau() -> Self {
        Coffre {
            arbre: ConnectionTree::nouveau(),
            identifiants: Vec::new(),
        }
    }

    /// Écrit le coffre dans un contenu chiffré (base64), prêt pour le disque.
    pub fn chiffrer(&mut self, mot_de_passe: &str) -> Result<String, CoreError> {
        if mot_de_passe.is_empty() {
            return Err(CoreError::MotDePasseVide);
        }
        // La configuration interne est chiffrée avec le même mot de passe.
        self.arbre.mot_de_passe_maitre = mot_de_passe.to_string();
        let config = confcons::ecrire(&self.arbre, &confcons::OptionsEcriture::default())?;
        let charge = ChargeCoffre {
            config,
            identifiants: self.identifiants.clone(),
        };
        let json =
            serde_json::to_string(&charge).map_err(|e| CoreError::Coffre(e.to_string()))?;
        aead::chiffrer(&json, mot_de_passe, ITERATIONS_KDF_COFFRE)
    }

    /// Lit un coffre chiffré avec le mot de passe du coffre.
    pub fn dechiffrer(contenu: &str, mot_de_passe: &str) -> Result<Coffre, CoreError> {
        let json = aead::dechiffrer(contenu, mot_de_passe, ITERATIONS_KDF_COFFRE)?;
        let charge: ChargeCoffre = serde_json::from_str(&json)
            .map_err(|e| CoreError::Coffre(format!("contenu illisible : {e}")))?;
        let mut arbre = confcons::lire(&charge.config, mot_de_passe)?;
        arbre.mot_de_passe_maitre = mot_de_passe.to_string();
        Ok(Coffre {
            arbre,
            identifiants: charge.identifiants,
        })
    }
}

impl Default for Coffre {
    fn default() -> Self {
        Self::nouveau()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arbre;
    use crate::model::NodeInfo;

    #[test]
    fn aller_retour_chiffre() {
        let mut coffre = Coffre::nouveau();
        let mut connexion = NodeInfo::connexion("Connexion demo");
        connexion.id = arbre::nouvel_id();
        connexion.hostname = "127.0.0.1".to_string();
        connexion.password = "motdepasse-demo".to_string();
        let id_racine = coffre.arbre.racine.id.clone();
        arbre::inserer_enfant(&mut coffre.arbre.racine, &id_racine, connexion);

        let contenu = coffre.chiffrer("phrase-secrete").expect("chiffrement");
        assert!(!contenu.contains("motdepasse-demo"), "le secret ne doit pas apparaître");
        assert!(!contenu.contains("Connexion demo"), "le contenu ne doit pas être lisible");

        let relu = Coffre::dechiffrer(&contenu, "phrase-secrete").expect("déchiffrement");
        let n = relu.arbre.trouver("Connexion demo").expect("connexion présente");
        assert_eq!(n.password, "motdepasse-demo");
    }

    #[test]
    fn mauvais_mot_de_passe_refuse() {
        let mut coffre = Coffre::nouveau();
        let contenu = coffre.chiffrer("phrase-secrete").expect("chiffrement");
        assert!(Coffre::dechiffrer(&contenu, "faux").is_err());
    }

    #[test]
    fn mot_de_passe_vide_refuse() {
        let mut coffre = Coffre::nouveau();
        assert!(coffre.chiffrer("").is_err());
    }
}
