//! Chiffrement côté client des blobs de synchro — enveloppe « MKSV1 »,
//! reproduction exacte de `SyncCrypto.cs` : AES-256-GCM, clé dérivée
//! PBKDF2-SHA256 (100 000 itérations, sel aléatoire par blob). Le serveur ou
//! le dossier partagé ne reçoit et ne stocke que ces paquets opaques.
//!
//! ```text
//! paquet = « MKSV1 » ‖ sel(16) ‖ nonce(12) ‖ empreinte(16) ‖ chiffré
//! clé    = PBKDF2-HMAC-SHA256( octets_UTF-8(secret), sel, 100 000 ) → 32 octets
//! ```

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use rand::RngCore;
use sha2::Sha256;

use crate::SyncError;

/// Signature du paquet (identique à `SyncCrypto.Magic`).
pub const MAGIC: &[u8] = b"MKSV1";
/// Taille du sel aléatoire par blob.
pub const SALT_SIZE: usize = 16;
/// Taille du nonce GCM.
pub const NONCE_SIZE: usize = 12;
/// Taille de l'empreinte GCM.
pub const TAG_SIZE: usize = 16;
/// Taille de la clé AES-256.
pub const KEY_SIZE: usize = 32;
/// Itérations PBKDF2 (`SyncCrypto.Iterations`).
pub const ITERATIONS: u32 = 100_000;

/// Chiffre un contenu ; chaque appel produit un paquet différent (sel/nonce
/// aléatoires).
pub fn encrypt(plain: &[u8], secret: &str) -> Result<Vec<u8>, SyncError> {
    if secret.is_empty() {
        return Err(SyncError::EmptySecret);
    }

    let mut salt = [0u8; SALT_SIZE];
    let mut nonce = [0u8; NONCE_SIZE];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut nonce);

    let key = derive(secret, &salt);
    let sealed = Aes256Gcm::new_from_slice(&key)
        .expect("clé AES-256 de 32 octets")
        .encrypt(Nonce::from_slice(&nonce), plain)
        .map_err(|e| SyncError::EncryptionFailed(e.to_string()))?;

    // `sealed` = chiffré ‖ empreinte : le paquet place l'empreinte avant le chiffré.
    let (cipher, tag) = sealed.split_at(sealed.len() - TAG_SIZE);
    let mut packet = Vec::with_capacity(MAGIC.len() + SALT_SIZE + NONCE_SIZE + TAG_SIZE + cipher.len());
    packet.extend_from_slice(MAGIC);
    packet.extend_from_slice(&salt);
    packet.extend_from_slice(&nonce);
    packet.extend_from_slice(tag);
    packet.extend_from_slice(cipher);
    Ok(packet)
}

/// Déchiffre un paquet. Renvoie [`SyncError::InvalidPacket`] si le paquet est
/// tronqué ou d'en-tête inconnu, [`SyncError::DecryptionFailed`] si le secret
/// est incorrect ou le paquet altéré.
pub fn decrypt(packet: &[u8], secret: &str) -> Result<Vec<u8>, SyncError> {
    if secret.is_empty() {
        return Err(SyncError::EmptySecret);
    }

    let header = MAGIC.len() + SALT_SIZE + NONCE_SIZE + TAG_SIZE;
    if packet.len() < header || &packet[..MAGIC.len()] != MAGIC {
        return Err(SyncError::InvalidPacket);
    }

    let salt = &packet[MAGIC.len()..MAGIC.len() + SALT_SIZE];
    let nonce = &packet[MAGIC.len() + SALT_SIZE..MAGIC.len() + SALT_SIZE + NONCE_SIZE];
    let tag = &packet[MAGIC.len() + SALT_SIZE + NONCE_SIZE..header];
    let cipher = &packet[header..];

    let mut key = derive(secret, salt);
    let engine = Aes256Gcm::new_from_slice(&key).expect("clé AES-256 de 32 octets");
    key.fill(0);

    let mut sealed = Vec::with_capacity(cipher.len() + TAG_SIZE);
    sealed.extend_from_slice(cipher);
    sealed.extend_from_slice(tag);
    engine
        .decrypt(Nonce::from_slice(nonce), sealed.as_slice())
        .map_err(|_| SyncError::DecryptionFailed)
}

/// Dérive la clé AES-256 : PBKDF2-HMAC-SHA256, 100 000 itérations.
fn derive(secret: &str, salt: &[u8]) -> [u8; KEY_SIZE] {
    let mut key = [0u8; KEY_SIZE];
    pbkdf2::pbkdf2_hmac::<Sha256>(secret.as_bytes(), salt, ITERATIONS, &mut key);
    key
}
