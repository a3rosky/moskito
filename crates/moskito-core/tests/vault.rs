//! Tests du coffre `vault.enc` (compatibilité `VaultService` .NET).

mod helpers;

use helpers::fixture;
use moskito_core::vault::{VaultItem, VaultStore};
use moskito_core::CoreError;

#[test]
fn lit_le_coffre_produit_par_dotnet() {
    // Fichier de référence écrit par le bâti .NET (même `AeadCryptographyProvider`).
    let mut coffre = VaultStore::nouveau();
    coffre
        .deverrouiller(&fixture("vault-dotnet.enc"), "D3mo-P@ss")
        .attendu_ok();
    assert!(coffre.est_deverrouille());

    let items = coffre.items();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].nom, "user-demo");
    assert_eq!(items[0].utilisateur, "user-demo");
    assert_eq!(items[0].domaine, "demo.example");
    assert_eq!(items[0].mot_de_passe, "D3mo-P@ss");
    assert_eq!(items[0].description, "Identifiant de démonstration");
    assert_eq!(items[1].nom, "MONDOMAINE");
    assert_eq!(items[1].mot_de_passe, "D3mo-P@ss!");

    // Recherche par nom, insensible à la casse (comportement .NET).
    assert!(coffre.obtenir("USER-DEMO").is_some());
}

#[test]
fn refuse_un_mauvais_mot_de_passe() {
    let mut coffre = VaultStore::nouveau();
    let erreur = coffre
        .deverrouiller(&fixture("vault-dotnet.enc"), "Mauvais-Mot-De-Passe")
        .expect_err("mauvais mot de passe");
    assert!(matches!(erreur, CoreError::Coffre(_)));
    assert!(!coffre.est_deverrouille());
}

#[test]
fn refuse_un_fichier_vide_avec_un_message_explicite() {
    // Contenu absent (fichier non créé, ou non relu au démarrage) : le
    // déchiffrement renverrait une chaîne vide et l'analyse JSON échouerait
    // de façon opaque (« EOF while parsing »).
    let mut coffre = VaultStore::nouveau();
    let erreur = coffre
        .deverrouiller("", "D3mo-P@ss")
        .expect_err("coffre vide");
    let texte = erreur.to_string();
    assert!(texte.contains("fichier d'identifiants introuvable"), "message : {texte}");
    assert!(!coffre.est_deverrouille());

    // Les espaces seuls comptent aussi comme un fichier absent.
    assert!(coffre.deverrouiller("   \n", "D3mo-P@ss").is_err());
}

#[test]
fn aller_retour_chiffrement() {
    let mut coffre = VaultStore::nouveau();
    coffre.creer("D3mo-P@ss").attendu_ok();
    coffre
        .poser(VaultItem {
            nom: "user-demo".to_string(),
            utilisateur: "user-demo".to_string(),
            domaine: "demo.example".to_string(),
            mot_de_passe: "D3mo-P@ss".to_string(),
            description: "Identifiant de démonstration".to_string(),
        })
        .attendu_ok();

    let chiffre = coffre.persister().attendu_ok();
    // Rien de lisible en clair dans le fichier chiffré.
    assert!(!chiffre.contains("user-demo"));
    assert!(!chiffre.contains("D3mo-P@ss"));

    let mut relu = VaultStore::nouveau();
    relu.deverrouiller(&chiffre, "D3mo-P@ss").attendu_ok();
    assert_eq!(relu.items().len(), 1);
    assert_eq!(relu.items()[0].mot_de_passe, "D3mo-P@ss");
}

#[test]
fn format_json_identique_au_dotnet() {
    // Le JSON interne doit garder les noms de propriétés Newtonsoft et leur
    // ordre de déclaration : c'est ce qui rend le fichier lisible par le .NET.
    let mut coffre = VaultStore::nouveau();
    coffre.creer("D3mo-P@ss").attendu_ok();
    coffre
        .poser(VaultItem {
            nom: "user-demo".to_string(),
            utilisateur: "user-demo".to_string(),
            domaine: "demo.example".to_string(),
            mot_de_passe: "D3mo-P@ss".to_string(),
            description: String::new(),
        })
        .attendu_ok();
    let chiffre = coffre.persister().attendu_ok();

    let json = moskito_core::crypto::aead::dechiffrer(&chiffre, "D3mo-P@ss", 1000).attendu_ok();
    assert_eq!(
        json,
        "[{\"Name\":\"user-demo\",\"Username\":\"user-demo\",\"Domain\":\"demo.example\",\"Password\":\"D3mo-P@ss\",\"Description\":\"\"}]"
    );
}

#[test]
fn coffre_verrouille_sans_richesse() {
    let coffre = VaultStore::nouveau();
    assert!(!coffre.est_deverrouille());
    assert!(coffre.items().is_empty());
    assert!(coffre.obtenir("user-demo").is_none());
    assert!(matches!(coffre.persister(), Err(CoreError::Coffre(_))));
}

/// Petit trait de confort : rend les échecs de test lisibles.
trait AttenduOk<T> {
    fn attendu_ok(self) -> T;
}

impl<T> AttenduOk<T> for Result<T, CoreError> {
    fn attendu_ok(self) -> T {
        match self {
            Ok(v) => v,
            Err(e) => panic!("résultat attendu, erreur obtenue : {e}"),
        }
    }
}
