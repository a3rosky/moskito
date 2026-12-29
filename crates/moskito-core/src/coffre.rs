//! Coffre unique de Moskito : **un seul fichier chiffré** contenant la
//! configuration des connexions **et** tous les identifiants.
//!
//! C'est le fichier de travail de l'application (et sa seule vérité) :
//! - stocké **en local** quand la synchronisation est désactivée ;
//! - stocké **dans le dossier partagé** sinon (Nextcloud, Drive…) : il est
//!   alors partagé tel quel par toutes les machines.
//!
//! Le fichier est chiffré en AES-256-GCM avec une clé dérivée du mot de passe
//! du coffre par **Argon2id** (depuis la 1.5.3, en-tête « MOSKITO2 »). Les
//! coffres plus anciens (PBKDF2) restent lisibles. À l'intérieur, la
//! configuration reste au format confCons (exportable).
//!
//! ```text
//! MOSKITO2\n base64( m(4) ‖ t(4) ‖ p(4) ‖ sel(16) ‖ nonce(12) ‖ chiffré + empreinte )
//! ```

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::confcons;
use crate::crypto::aead;
use crate::error::CoreError;
use crate::model::ConnectionTree;
use crate::vault::VaultItem;

/// Itérations PBKDF2 des coffres d'avant la 1.5.3.
pub const ITERATIONS_KDF_COFFRE: u32 = 100_000;

/// En-tête des coffres dérivés par Argon2id.
pub const ENTETE_V2: &str = "MOSKITO2\n";
/// Argon2id : 64 Mio, 3 passes, 1 fil.
const MEMOIRE_KIO: u32 = 64 * 1024;
const PASSES: u32 = 3;
const FILS: u32 = 1;
const TAILLE_SEL: usize = 16;
const TAILLE_NONCE: usize = 12;
const TAILLE_PARAMETRES: usize = 12 + TAILLE_SEL + TAILLE_NONCE;

/// Vrai si ce contenu est un coffre d'avant la 1.5.3.
pub fn est_ancien(contenu: &str) -> bool {
    !contenu.starts_with(ENTETE_V2)
}

fn cle_argon(mot_de_passe: &str, sel: &[u8], memoire: u32, passes: u32, fils: u32) -> Result<[u8; 32], CoreError> {
    let parametres = Params::new(memoire, passes, fils, Some(32))
        .map_err(|e| CoreError::Coffre(format!("paramètres de chiffrement : {e}")))?;
    let mut cle = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, parametres)
        .hash_password_into(mot_de_passe.as_bytes(), sel, &mut cle)
        .map_err(|e| CoreError::Coffre(format!("dérivation de la clé : {e}")))?;
    Ok(cle)
}

fn sceller(clair: &[u8], mot_de_passe: &str) -> Result<String, CoreError> {
    let mut entete = Vec::with_capacity(TAILLE_PARAMETRES);
    for valeur in [MEMOIRE_KIO, PASSES, FILS] {
        entete.extend_from_slice(&valeur.to_le_bytes());
    }
    let mut alea = [0u8; TAILLE_SEL + TAILLE_NONCE];
    rand::thread_rng().fill_bytes(&mut alea);
    entete.extend_from_slice(&alea);
    let (sel, nonce) = alea.split_at(TAILLE_SEL);
    let cle = cle_argon(mot_de_passe, sel, MEMOIRE_KIO, PASSES, FILS)?;
    // Les paramètres sont authentifiés avec le contenu.
    let chiffre = Aes256Gcm::new(&cle.into())
        .encrypt(Nonce::from_slice(nonce), Payload { msg: clair, aad: &entete })
        .map_err(|e| CoreError::ChiffrementEchoue(e.to_string()))?;
    entete.extend_from_slice(&chiffre);
    Ok(format!("{ENTETE_V2}{}", BASE64.encode(entete)))
}

fn desceller(corps: &str, mot_de_passe: &str) -> Result<String, CoreError> {
    let illisible = || CoreError::DechiffrementEchoue("coffre altéré".to_string());
    let octets = BASE64.decode(corps.trim()).map_err(|_| illisible())?;
    if octets.len() < TAILLE_PARAMETRES + 16 {
        return Err(illisible());
    }
    let (entete, chiffre) = octets.split_at(TAILLE_PARAMETRES);
    let nombre = |rang: usize| u32::from_le_bytes([entete[rang], entete[rang + 1], entete[rang + 2], entete[rang + 3]]);
    let (memoire, passes, fils) = (nombre(0), nombre(4), nombre(8));
    // Un fichier trafiqué ne doit pas faire réserver des gigaoctets.
    if memoire > 1024 * 1024 || passes > 16 || fils > 16 {
        return Err(illisible());
    }
    let sel = &entete[12..12 + TAILLE_SEL];
    let nonce = &entete[12 + TAILLE_SEL..];
    let cle = cle_argon(mot_de_passe, sel, memoire, passes, fils)?;
    let clair = Aes256Gcm::new(&cle.into())
        .decrypt(Nonce::from_slice(nonce), Payload { msg: chiffre, aad: entete })
        .map_err(|_| CoreError::DechiffrementEchoue("mot de passe incorrect ou données altérées".to_string()))?;
    String::from_utf8(clair).map_err(|_| illisible())
}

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
        sceller(self.charge(mot_de_passe)?.as_bytes(), mot_de_passe)
    }

    /// Écrit le coffre au format d'avant la 1.5.3 : un coffre partagé le
    /// garde tant que tous les postes ne sont pas à jour.
    pub fn chiffrer_ancien(&mut self, mot_de_passe: &str) -> Result<String, CoreError> {
        aead::chiffrer(&self.charge(mot_de_passe)?, mot_de_passe, ITERATIONS_KDF_COFFRE)
    }

    fn charge(&mut self, mot_de_passe: &str) -> Result<String, CoreError> {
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
        serde_json::to_string(&charge).map_err(|e| CoreError::Coffre(e.to_string()))
    }

    /// Lit un coffre chiffré avec le mot de passe du coffre.
    pub fn dechiffrer(contenu: &str, mot_de_passe: &str) -> Result<Coffre, CoreError> {
        if mot_de_passe.is_empty() {
            return Err(CoreError::MotDePasseVide);
        }
        let json = match contenu.strip_prefix(ENTETE_V2) {
            Some(corps) => desceller(corps, mot_de_passe)?,
            None => aead::dechiffrer(contenu, mot_de_passe, ITERATIONS_KDF_COFFRE)?,
        };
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
