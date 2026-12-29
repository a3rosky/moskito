//! Format « moderne » de mRemoteNG (v2.6+) : AES-GCM, clé dérivée PBKDF2-HMAC-SHA1.
//!
//! Reproduction exacte de `AeadCryptographyProvider`
//! (`src/mRemoteNG.Core/Security/SymmetricEncryption/AeadCryptographyProvider.cs`,
//! schéma « Modern Encryption of a String » de James Tuley) :
//!
//! ```text
//! sortie = base64( sel(16) || nonce(16) || chiffré(16) || tag(16) )
//! clé    = PBKDF2-HMAC-SHA1( octets_mdp_bouncycastle(mdp), sel, itérations ) -> 32 octets
//! AAD    = sel
//! ```
//!
//! Le nonce fait **16 octets** (et non 96 bits), le tag 16 octets, les itérations
//! PBKDF2 valent `KdfIterations` (1000 par défaut, attribut du fichier).
//! Les implémentations AES-GCM doivent accepter les nonces non standard : c'est
//! le cas de RustCrypto (`AesGcm<Aes256, U16>`) comme de BouncyCastle.

use aes::Aes256;
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{AesGcm, Key, Nonce};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use rand::RngCore;
use sha1::Sha1;

use crate::crypto::octets_mdp_bouncycastle;
use crate::error::CoreError;

/// AES-256-GCM avec nonce de 16 octets (tailles `NonceBitSize = 128` côté .NET).
type Aes256GcmNonce16 = AesGcm<Aes256, aes_gcm::aead::consts::U16>;

/// Nombre d'itérations PBKDF2 par défaut (`AeadCryptographyProvider.KeyDerivationIterations`).
pub const ITERATIONS_KDF_DEFAUT: u32 = 1000;

const TAILLE_SEL: usize = 16;
const TAILLE_NONCE: usize = 16;

/// Dérive la clé AES-256 comme `Pkcs5S2KeyGenerator` (BouncyCastle) :
/// PBKDF2-HMAC-**SHA1**, sel 128 bits, sortie 256 bits.
pub fn deriver_cle(mot_de_passe: &str, sel: &[u8], iterations: u32) -> Result<[u8; 32], CoreError> {
    if mot_de_passe.is_empty() {
        return Err(CoreError::MotDePasseVide);
    }
    let mut cle = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<Sha1>(&octets_mdp_bouncycastle(mot_de_passe), sel, iterations, &mut cle);
    Ok(cle)
}

/// Chiffre un texte (mRemoteNG `Encrypt`) et renvoie la base64 du blob.
///
/// Un texte vide est renvoyé tel quel (comportement .NET : `Encrypt("") == ""`).
pub fn chiffrer(clair: &str, mot_de_passe: &str, iterations: u32) -> Result<String, CoreError> {
    if clair.is_empty() {
        return Ok(String::new());
    }
    if mot_de_passe.is_empty() {
        return Err(CoreError::MotDePasseVide);
    }

    let mut sel = [0u8; TAILLE_SEL];
    let mut nonce = [0u8; TAILLE_NONCE];
    rand::thread_rng().fill_bytes(&mut sel);
    rand::thread_rng().fill_bytes(&mut nonce);

    let cle = deriver_cle(mot_de_passe, &sel, iterations)?;
    let cle = Key::<Aes256>::from_slice(&cle);
    let chiffre = Aes256GcmNonce16::new(cle)
        .encrypt(
            Nonce::<aes_gcm::aead::consts::U16>::from_slice(&nonce),
            Payload {
                msg: clair.as_bytes(),
                aad: &sel,
            },
        )
        .map_err(|e| CoreError::ChiffrementEchoue(format!("AES-GCM : {e}")))?;

    let mut sortie = Vec::with_capacity(TAILLE_SEL + TAILLE_NONCE + chiffre.len());
    sortie.extend_from_slice(&sel);
    sortie.extend_from_slice(&nonce);
    sortie.extend_from_slice(&chiffre);
    Ok(BASE64.encode(sortie))
}

/// Déchiffre une valeur produite par [`chiffrer`] ou par le .NET (mRemoteNG `Decrypt`).
///
/// Un texte vide est renvoyé tel quel ; un mot de passe vide est refusé.
pub fn dechiffrer(chiffre_b64: &str, mot_de_passe: &str, iterations: u32) -> Result<String, CoreError> {
    if chiffre_b64.is_empty() {
        return Ok(String::new());
    }
    if mot_de_passe.is_empty() {
        return Err(CoreError::MotDePasseVide);
    }

    let blob = BASE64
        .decode(chiffre_b64.trim())
        .map_err(|e| CoreError::DechiffrementEchoue(format!("base64 invalide : {e}")))?;
    if blob.len() < TAILLE_SEL + TAILLE_NONCE + 16 {
        return Err(CoreError::DechiffrementEchoue("blob trop court".to_string()));
    }

    let (sel, reste) = blob.split_at(TAILLE_SEL);
    let (nonce, corps) = reste.split_at(TAILLE_NONCE);

    let cle = deriver_cle(mot_de_passe, sel, iterations)?;
    let cle = Key::<Aes256>::from_slice(&cle);
    let clair = Aes256GcmNonce16::new(cle)
        .decrypt(
            Nonce::<aes_gcm::aead::consts::U16>::from_slice(nonce),
            Payload {
                msg: corps,
                aad: sel,
            },
        )
        .map_err(|_| CoreError::DechiffrementEchoue("mot de passe incorrect ou données altérées".to_string()))?;

    String::from_utf8(clair)
        .map_err(|e| CoreError::DechiffrementEchoue(format!("UTF-8 invalide : {e}")))
}
