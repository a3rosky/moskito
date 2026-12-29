//! Chiffrement des blobs de synchro (enveloppe « MKSV1 ») : roundtrip, secret
//! incorrect, paquets tronqués/altérés, jamais de clair dans le paquet.
//! Fixtures fictives uniquement.

mod common;

use moskito_sync::crypto::{decrypt, encrypt};
use moskito_sync::SyncError;

use common::{contains, SECRET};

#[test]
fn aller_retour_restitue_le_contenu() {
    let plain = "connexions de démonstration".as_bytes();
    let packet = encrypt(plain, SECRET).unwrap();
    let result = decrypt(&packet, SECRET).unwrap();
    assert_eq!(plain, result);
}

#[test]
fn chiffrement_produit_un_paquet_different_a_chaque_appel() {
    let plain = "meme contenu".as_bytes();
    let first = encrypt(plain, SECRET).unwrap();
    let second = encrypt(plain, SECRET).unwrap();
    assert_ne!(first, second); // sel et nonce aléatoires
}

#[test]
fn dechiffrement_mauvais_secret_echoue() {
    let packet = encrypt(b"secret", SECRET).unwrap();
    assert!(matches!(
        decrypt(&packet, "mauvais-secret"),
        Err(SyncError::DecryptionFailed)
    ));
}

#[test]
fn dechiffrement_paquet_tronque_echoue() {
    let packet = encrypt(b"contenu", SECRET).unwrap();
    let truncated = &packet[..packet.len() - 4];
    assert!(decrypt(truncated, SECRET).is_err());
}

#[test]
fn dechiffrement_paquet_altere_echoue() {
    let mut packet = encrypt(b"contenu confidentiel", SECRET).unwrap();
    let last = packet.len() - 1;
    packet[last] ^= 0xFF; // altération du chiffré
    assert!(matches!(
        decrypt(&packet, SECRET),
        Err(SyncError::DecryptionFailed)
    ));
}

#[test]
fn le_clair_napparait_jamais_dans_le_paquet() {
    let plain = b"mot-de-passe-demo-unique";
    let packet = encrypt(plain, SECRET).unwrap();

    // Aucune sous-séquence de 4 octets du clair ne doit apparaître dans le paquet.
    for fragment in plain.windows(4) {
        assert!(!contains(&packet, fragment), "Fragment en clair détecté dans le paquet.");
    }
}

#[test]
fn secret_vide_echoue() {
    assert!(matches!(encrypt(b"x", ""), Err(SyncError::EmptySecret)));
    let packet = encrypt(b"x", SECRET).unwrap();
    assert!(matches!(decrypt(&packet, ""), Err(SyncError::EmptySecret)));
}

#[test]
fn paquet_en_tete_inconnu_echoue() {
    let mut packet = encrypt(b"contenu", SECRET).unwrap();
    packet[0] = b'X';
    assert!(matches!(decrypt(&packet, SECRET), Err(SyncError::InvalidPacket)));
}

#[test]
fn un_coffre_argon2id_voyage_dans_une_enveloppe_aussi_solide() {
    // Sinon le mot de passe se devine sur l'enveloppe, bien moins coûteuse.
    let coffre = b"MOSKITO2\ncontenu-demo";
    let paquet = encrypt(coffre, SECRET).unwrap();
    assert!(paquet.starts_with(b"MKSV2"), "enveloppe MKSV1 pour un coffre neuf");
    assert_eq!(decrypt(&paquet, SECRET).unwrap(), coffre);
    assert!(decrypt(&paquet, "autre").is_err());
    // Un ancien coffre garde l'enveloppe que les postes pas à jour savent lire.
    assert!(encrypt(b"ancien", SECRET).unwrap().starts_with(b"MKSV1"));
}
