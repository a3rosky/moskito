//! Fichier d'identifiants chiffrés `vault.enc` — équivalent de `VaultService`
//! (`src/Moskito/Security/VaultService.cs`).
//!
//! Format (identique au .NET) : une liste JSON d'identifiants
//! (`Name`, `Username`, `Domain`, `Password`, `Description`, ordre de
//! déclaration Newtonsoft), chiffrée avec le format « moderne » mRemoteNG
//! ([`crate::crypto::aead`], AES-256-GCM + PBKDF2) et stockée en base64.
//!
//! Le fichier est **verrouillé** par défaut : rien n'est lisible sans le mot de
//! passe maître.

use serde::{Deserialize, Serialize};

use crate::crypto::aead;
use crate::error::CoreError;

/// Identifiant stocké dans le fichier chiffré (jamais en clair sur le disque).
///
/// Les `rename` maintiennent les noms de propriétés Newtonsoft (`Name`,
/// `Username`…) : le JSON reste lisible par le .NET et inversement.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultItem {
    #[serde(rename = "Name")]
    pub nom: String,
    #[serde(rename = "Username")]
    pub utilisateur: String,
    #[serde(rename = "Domain")]
    pub domaine: String,
    #[serde(rename = "Password")]
    pub mot_de_passe: String,
    #[serde(rename = "Description")]
    pub description: String,
}

/// Stockage chiffré des identifiants de Moskito.
///
/// Le contenu n'est accessible qu'une fois déverrouillé avec le mot de passe
/// maître (comportement `VaultService.IsUnlocked`).
#[derive(Debug, Default)]
pub struct VaultStore {
    items: Option<Vec<VaultItem>>,
    mot_de_passe: Option<String>,
}

impl VaultStore {
    /// Verrouillé, sans fichier.
    pub fn nouveau() -> VaultStore {
        VaultStore::default()
    }

    /// Vrai si les identifiants sont déverrouillés.
    pub fn est_deverrouille(&self) -> bool {
        self.items.is_some()
    }

    /// Identifiants (vide si verrouillé).
    pub fn items(&self) -> &[VaultItem] {
        self.items.as_deref().unwrap_or(&[])
    }

    /// Crée un stockage vide protégé par un nouveau mot de passe maître.
    pub fn creer(&mut self, mot_de_passe: &str) -> Result<(), CoreError> {
        if mot_de_passe.is_empty() {
            return Err(CoreError::Coffre(
                "le mot de passe maître ne peut pas être vide".to_string(),
            ));
        }
        if self.items.is_some() {
            return Err(CoreError::Coffre("les identifiants sont déjà déverrouillés".to_string()));
        }
        self.items = Some(Vec::new());
        self.mot_de_passe = Some(mot_de_passe.to_string());
        Ok(())
    }

    /// Déverrouille depuis le contenu chiffré (`vault.enc`).
    pub fn deverrouiller(&mut self, contenu_chiffre: &str, mot_de_passe: &str) -> Result<(), CoreError> {
        if mot_de_passe.is_empty() {
            return Err(CoreError::Coffre(
                "le mot de passe maître ne peut pas être vide".to_string(),
            ));
        }
        // Fichier absent ou vide : message explicite (sinon le déchiffrement
        // renvoie une chaîne vide et l'analyse JSON échoue de façon opaque).
        if contenu_chiffre.trim().is_empty() {
            return Err(CoreError::Coffre(
                "fichier d'identifiants introuvable : aucun vault.enc à déverrouiller".to_string(),
            ));
        }
        let json =
            aead::dechiffrer(contenu_chiffre.trim(), mot_de_passe, aead::ITERATIONS_KDF_DEFAUT).map_err(|_| {
                CoreError::Coffre("mot de passe maître incorrect ou fichier illisible".to_string())
            })?;
        let items: Vec<VaultItem> = serde_json::from_str(&json)
            .map_err(|e| CoreError::Coffre(format!("contenu du fichier illisible : {e}")))?;
        self.items = Some(items);
        self.mot_de_passe = Some(mot_de_passe.to_string());
        Ok(())
    }

    /// Verrouille (le contenu mémoire est oublié).
    pub fn verrouiller(&mut self) {
        self.items = None;
        self.mot_de_passe = None;
    }

    /// Recherche un identifiant par nom (insensible à la casse, comme le .NET).
    pub fn obtenir(&self, nom: &str) -> Option<&VaultItem> {
        self.items
            .as_ref()?
            .iter()
            .find(|i| i.nom.eq_ignore_ascii_case(nom))
    }

    /// Ajoute ou remplace un identifiant (par nom).
    pub fn poser(&mut self, item: VaultItem) -> Result<(), CoreError> {
        if item.nom.trim().is_empty() {
            return Err(CoreError::Coffre("l'identifiant doit avoir un nom".to_string()));
        }
        let items = self
            .items
            .as_mut()
            .ok_or_else(|| CoreError::Coffre("les identifiants sont verrouillés".to_string()))?;
        items.retain(|i| !i.nom.eq_ignore_ascii_case(&item.nom));
        items.push(item);
        Ok(())
    }

    /// Supprime un identifiant par nom (silencieux s'il est absent).
    pub fn supprimer(&mut self, nom: &str) -> Result<(), CoreError> {
        let items = self
            .items
            .as_mut()
            .ok_or_else(|| CoreError::Coffre("les identifiants sont verrouillés".to_string()))?;
        items.retain(|i| !i.nom.eq_ignore_ascii_case(nom));
        Ok(())
    }

    /// Chiffre le stockage en vue de sa persistance (contenu de `vault.enc`).
    pub fn persister(&self) -> Result<String, CoreError> {
        let items = self
            .items
            .as_ref()
            .ok_or_else(|| CoreError::Coffre("les identifiants sont verrouillés".to_string()))?;
        let mot_de_passe = self
            .mot_de_passe
            .as_ref()
            .ok_or_else(|| CoreError::Coffre("les identifiants sont verrouillés".to_string()))?;
        let json = serde_json::to_string(items)
            .map_err(|e| CoreError::Coffre(format!("sérialisation JSON : {e}")))?;
        aead::chiffrer(&json, mot_de_passe, aead::ITERATIONS_KDF_DEFAUT)
            .map_err(|e| CoreError::Coffre(e.to_string()))
    }
}
