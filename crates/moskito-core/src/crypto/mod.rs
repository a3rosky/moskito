//! Crypto compatible mRemoteNG : deux formats coexistent dans `confCons.xml`.
//!
//! - [`aead`] : le format « moderne » (v2.6+, attributs `EncryptionEngine` /
//!   `BlockCipherMode` / `KdfIterations`) — AES-GCM avec clé dérivée PBKDF2 ;
//! - [`legacy`] : le format historique (v2.5 et précédents, chiffré fichier
//!   complet des anciennes versions) — AES-128-CBC, clé MD5 du mot de passe.
//!
//! Les deux formats sont **bit-compatibles** avec `AeadCryptographyProvider` et
//! `LegacyRijndaelCryptographyProvider`
//! (`src/mRemoteNG.Core/Security/SymmetricEncryption/`).

pub mod aead;
pub mod legacy;

/// Mot de passe transformé en octets comme `PbeParametersGenerator.Pkcs5PasswordToBytes`
/// (BouncyCastle) : **l'octet faible de chaque unité UTF-16**, et non l'UTF-8.
///
/// Pour un mot de passe ASCII les deux coïncident ; au-delà, il faut cette
/// troncature pour rester compatible avec le .NET.
pub fn octets_mdp_bouncycastle(mot_de_passe: &str) -> Vec<u8> {
    mot_de_passe.encode_utf16().map(|u| u as u8).collect()
}
