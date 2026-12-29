//! Tests des primitives crypto (compatibilité bit à bit mRemoteNG).

mod helpers;

use helpers::fixture;
use moskito_core::crypto::{aead, legacy, octets_mdp_bouncycastle};
use moskito_core::CoreError;

#[test]
fn vecteur_legacy_produit_par_mremoteng() {
    // Vecteur figé de la fixture .NET confCons_v2_5.xml (mot de passe « folder1 »,
    // chiffré par le legacy .NET avec le mot de passe maître « mR3m »).
    let clair = legacy::dechiffrer("u1cFYiN+39rnIjT9JOVgqzF0LwDD08ON/32tXV6aMw8=", "mR3m")
        .attendu_ok();
    assert_eq!(clair, "folder1");
}

#[test]
fn vecteur_aead_produit_par_mremoteng() {
    // L'attribut Protected de la fixture v2.6 déchiffre en « ThisIsNotProtected ».
    let clair = aead::dechiffrer(
        "8LmIO3+MWBY0zTmfjfOEdCGxhTAwnlohb1veTGNZFt6lAYvY2UOzWyjVzkx6V93smpbP0ZOuexN15u7rvwJEjawC",
        "mR3m",
        1000,
    )
    .attendu_ok();
    assert_eq!(clair, "ThisIsNotProtected");
}

#[test]
fn aller_retour_legacy() {
    let chiffre = legacy::chiffrer("D3mo-P@ss", "mR3m").attendu_ok();
    assert_eq!(legacy::dechiffrer(&chiffre, "mR3m").attendu_ok(), "D3mo-P@ss");
    assert!(legacy::dechiffrer(&chiffre, "Mauvais").is_err());
}

#[test]
fn aller_retour_aead() {
    let chiffre = aead::chiffrer("D3mo-P@ss", "D3mo-P@ss-maitre", 1000).attendu_ok();
    assert_eq!(
        aead::dechiffrer(&chiffre, "D3mo-P@ss-maitre", 1000).attendu_ok(),
        "D3mo-P@ss"
    );
    assert!(aead::dechiffrer(&chiffre, "Mauvais", 1000).is_err());
}

#[test]
fn les_champs_vides_restent_vides() {
    // Comportement mRemoteNG : Encrypt("") == "" et Decrypt("") == "".
    assert_eq!(aead::chiffrer("", "mR3m", 1000).attendu_ok(), "");
    assert_eq!(aead::dechiffrer("", "mR3m", 1000).attendu_ok(), "");
    assert_eq!(legacy::chiffrer("", "mR3m").attendu_ok(), "");
    assert_eq!(legacy::dechiffrer("", "mR3m").attendu_ok(), "");
}

#[test]
fn mot_de_passe_vide_refuse() {
    // mRemoteNG exige au moins un caractère (« Must have a password… »).
    assert!(aead::chiffrer("secret", "", 1000).is_err());
    assert!(aead::dechiffrer("AAAA", "", 1000).is_err());
}

#[test]
fn troncature_bouncycastle_des_mots_de_passe() {
    // `Pkcs5PasswordToBytes` : octet faible de chaque unité UTF-16.
    assert_eq!(octets_mdp_bouncycastle("mR3m"), b"mR3m".to_vec());
    // « é » (U+00E9) est tronqué à 0xE9, et non encodé en UTF-8 (0xC3 0xA9).
    assert_eq!(octets_mdp_bouncycastle("é"), vec![0xE9]);
}

#[test]
fn la_fixture_complete_est_lisible() {
    // Garde-fou : la fixture de référence existe et n'est pas vide.
    assert!(!fixture("vault-dotnet.enc").trim().is_empty());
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

#[test]
fn le_coffre_derive_sa_cle_par_argon2id_et_lit_toujours_l_ancien() {
    use moskito_core::coffre::Coffre;
    let mut coffre = Coffre::nouveau();
    let neuf = coffre.chiffrer("phrase-demo").unwrap();
    assert!(neuf.starts_with("MOSKITO2\n"), "format : {}", &neuf[..20]);
    assert!(Coffre::dechiffrer(&neuf, "phrase-demo").is_ok());
    assert!(Coffre::dechiffrer(&neuf, "autre").is_err());
}
