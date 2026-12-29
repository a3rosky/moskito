//! Format historique de mRemoteNG (v2.5 et précédents) : AES-128-CBC, clé MD5.
//!
//! Reproduction exacte de `LegacyRijndaelCryptographyProvider`
//! (`src/mRemoteNG.Core/Security/SymmetricEncryption/LegacyRijndaelCryptographyProvider.cs`,
//! Windows uniquement côté .NET) :
//!
//! ```text
//! clé = MD5( octets UTF-8 du mot de passe )        // 16 octets => AES-128
//! sortie = base64( IV(16) || AES-CBC(clé, IV, texte UTF-8) )   // padding PKCS#7
//! ```
//!
//! Note : la clé dérive ici de l'**UTF-8** du mot de passe (contrairement au
//! format [`aead`](super::aead) qui utilise la troncature BouncyCastle).

use aes::Aes128;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use cbc::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use md5::{Digest, Md5};
use rand::RngCore;

use crate::error::CoreError;

type Aes128Cbc = cbc::Encryptor<Aes128>;
type Aes128CbcDecryptor = cbc::Decryptor<Aes128>;

const TAILLE_IV: usize = 16;

/// Chiffre comme le legacy .NET ; un clair vide ou un mot de passe vide
/// renvoie le texte inchangé (comportement `LegacyRijndaelCryptographyProvider.Encrypt`).
pub fn chiffrer(clair: &str, mot_de_passe: &str) -> Result<String, CoreError> {
    if clair.trim().is_empty() || mot_de_passe.is_empty() {
        return Ok(clair.to_string());
    }

    let cle = Md5::digest(mot_de_passe.as_bytes());
    let mut iv = [0u8; TAILLE_IV];
    rand::thread_rng().fill_bytes(&mut iv);

    let chiffre = Aes128Cbc::new_from_slices(&cle, &iv)
        .map_err(|e| CoreError::ChiffrementEchoue(format!("AES-CBC : {e}")))?
        .encrypt_padded_vec_mut::<Pkcs7>(clair.as_bytes());

    let mut sortie = Vec::with_capacity(TAILLE_IV + chiffre.len());
    sortie.extend_from_slice(&iv);
    sortie.extend_from_slice(&chiffre);
    Ok(BASE64.encode(sortie))
}

/// Déchiffre une valeur legacy ; un chiffré vide ou un mot de passe vide
/// renvoie le texte inchangé (comportement `Decrypt`).
pub fn dechiffrer(chiffre_b64: &str, mot_de_passe: &str) -> Result<String, CoreError> {
    if chiffre_b64.trim().is_empty() || mot_de_passe.is_empty() {
        return Ok(chiffre_b64.to_string());
    }

    let blob = BASE64
        .decode(chiffre_b64.trim())
        .map_err(|e| CoreError::DechiffrementEchoue(format!("base64 invalide : {e}")))?;
    if blob.len() < TAILLE_IV + 16 {
        return Err(CoreError::DechiffrementEchoue("blob trop court".to_string()));
    }

    let (iv, corps) = blob.split_at(TAILLE_IV);
    let cle = Md5::digest(mot_de_passe.as_bytes());
    let clair = Aes128CbcDecryptor::new_from_slices(&cle, iv)
        .map_err(|e| CoreError::DechiffrementEchoue(format!("AES-CBC : {e}")))?
        .decrypt_padded_vec_mut::<Pkcs7>(corps)
        .map_err(|_| CoreError::DechiffrementEchoue("mot de passe incorrect ou données altérées".to_string()))?;

    String::from_utf8(clair).map_err(|e| CoreError::DechiffrementEchoue(format!("UTF-8 invalide : {e}")))
}
