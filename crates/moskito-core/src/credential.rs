//! Références d'identifiants d'une connexion — logique pure d'encodage dans
//! l'attribut existant `MoskitoCredential` (format confCons inchangé, aucune
//! migration de fichier).
//!
//! **Un seul stockage de mots de passe** : le fichier chiffré `vault.enc`. Le
//! champ `Password` d'une connexion n'est qu'une saisie de travail : à
//! l'enregistrement, le secret part dans le fichier chiffré et la connexion
//! que la référence (voir `MoskitoApp::save_tree`).
//!
//! | Référence                | Signification                  | `Password` |
//! |--------------------------|--------------------------------|------------|
//! | *(vide)*                 | mot de passe en clair (saisie) | inline     |
//! | `vault:<nom>`            | identifiant du fichier chiffré | *(vide)*   |
//! | `moskito:ask` *(ancien)* | demander à chaque ouverture    | *(vide)*   |
//! | `bw:<id>` *(ancien)*     | non lu — mot de passe demandé | *(vide)* |
//!
//! Règles :
//!
//! - les références anciennes (`bw:<id>`, `moskito:ask`, nom d'identifiant nu)
//!   restent **résolues à l'ouverture** pour ne pas casser les configurations
//!   existantes, mais l'interface n'en crée plus : tout nouvel identifiant est
//!   un item du fichier chiffré ;
//! - un secret inline est déplacé vers le fichier chiffré au prochain enregistrement ;
//! - la référence est héritée du dossier avec la case « Mot de passe »
//!   existante (voir `NodeInfo::valeur_effective` dans l'ouverture de session).

/// Préfixe d'une référence d'identifiant du fichier chiffré (`vault.enc`).
pub const REF_VAULT_PREFIX: &str = "vault:";

/// Sentinelle « Demander à l'ouverture » : aucun secret stocké, l'application
/// demandera le mot de passe à chaque ouverture de connexion.
pub const REF_DEMANDE: &str = "moskito:ask";

/// Source des identifiants d'une connexion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialSource {
    /// Saisie manuelle : le mot de passe est dans le champ `Password`.
    Manual,
    /// Fichier chiffré : nom de l'identifiant dans `vault.enc`.
    Vault(String),
    /// Demander à l'ouverture : rien de stocké, prompt à chaque session.
    Ask,
    /// Ancienne référence externe `bw:<id>` (non lue, conservée telle quelle).
    Bitwarden(String),
}

/// Détermine la source depuis la référence stockée dans `MoskitoCredential`
/// (compat : un nom nu est un identifiant du fichier chiffré).
pub fn source_de(reference: &str) -> CredentialSource {
    let valeur = reference.trim();
    if valeur.is_empty() {
        return CredentialSource::Manual;
    }
    if valeur.eq_ignore_ascii_case(REF_DEMANDE) {
        return CredentialSource::Ask;
    }
    if prefixe(valeur, "bw:").is_some() {
        // La référence bw est conservée telle quelle (voir
        // `moskito_tools::bitwarden::reference`).
        return CredentialSource::Bitwarden(valeur.to_string());
    }
    if let Some(reste) = prefixe(valeur, REF_VAULT_PREFIX) {
        return CredentialSource::Vault(reste.trim().to_string());
    }
    // Référence ancienne : nom d'identifiant du fichier chiffré, sans préfixe.
    CredentialSource::Vault(valeur.to_string())
}

/// Construit la référence « Coffre intégré » à stocker dans `MoskitoCredential`.
pub fn ref_vault(nom: &str) -> String {
    format!("{REF_VAULT_PREFIX}{}", nom.trim())
}

/// Libellé affiché pour une source (nom de l'identifiant choisi, sinon la
/// référence elle-même si elle porte un nom).
pub fn libelle_identifiant(reference: &str, nom_connu: &str) -> String {
    match source_de(reference) {
        CredentialSource::Vault(nom) => nom,
        CredentialSource::Bitwarden(ref_externe) => {
            if nom_connu.is_empty() {
                ref_externe
            } else {
                nom_connu.to_string()
            }
        }
        CredentialSource::Manual | CredentialSource::Ask => String::new(),
    }
}

/// Extrait `reste` si `valeur` commence par `prefixe` (casse ignorée).
fn prefixe<'a>(valeur: &'a str, attendu: &str) -> Option<&'a str> {
    let tete = valeur.get(..attendu.len())?;
    if tete.eq_ignore_ascii_case(attendu) {
        Some(&valeur[attendu.len()..])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_reconnues() {
        assert_eq!(source_de(""), CredentialSource::Manual);
        assert_eq!(source_de("   "), CredentialSource::Manual);
        assert_eq!(source_de(REF_DEMANDE), CredentialSource::Ask);
        assert_eq!(source_de("MOSKITO:ASK"), CredentialSource::Ask);
        assert_eq!(
            source_de("bw:0000-0001"),
            CredentialSource::Bitwarden("bw:0000-0001".to_string())
        );
        assert_eq!(
            source_de("BW:0000-0001"),
            CredentialSource::Bitwarden("BW:0000-0001".to_string())
        );
        assert_eq!(
            source_de("vault:compte-demo"),
            CredentialSource::Vault("compte-demo".to_string())
        );
        // Compat : référence ancienne sans préfixe = coffre intégré.
        assert_eq!(
            source_de("compte-demo"),
            CredentialSource::Vault("compte-demo".to_string())
        );
    }

    #[test]
    fn construction_de_references() {
        assert_eq!(ref_vault("compte-demo"), "vault:compte-demo");
        assert_eq!(ref_vault("  compte-demo  "), "vault:compte-demo");
        // Nom contenant lui-même deux-points : le premier sépare seulement.
        assert_eq!(
            source_de(&ref_vault("service:prod")),
            CredentialSource::Vault("service:prod".to_string())
        );
    }

    #[test]
    fn libelles_affiches() {
        assert_eq!(libelle_identifiant("vault:compte-demo", ""), "compte-demo");
        // Compat : nom nu du coffre intégré.
        assert_eq!(libelle_identifiant("compte-demo", ""), "compte-demo");
        // Bitwarden : le nom d'item connu prime sur la référence technique.
        assert_eq!(libelle_identifiant("bw:0000-0001", "compte-demo"), "compte-demo");
        assert_eq!(libelle_identifiant("bw:0000-0001", ""), "bw:0000-0001");
        assert_eq!(libelle_identifiant("", "inutile"), "");
        assert_eq!(libelle_identifiant(REF_DEMANDE, "inutile"), "");
    }

    #[test]
    fn sources_non_ambigues() {
        // Saisie manuelle et « Demander à l'ouverture » sont distinctes même
        // avec un mot de passe vide des deux côtés.
        assert_ne!(source_de(""), CredentialSource::Ask);
        assert_ne!(source_de(REF_DEMANDE), CredentialSource::Manual);
    }
}
