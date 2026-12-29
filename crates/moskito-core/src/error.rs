//! Erreurs du noyau portable.

use thiserror::Error;

/// Erreurs remontées par le noyau (modèle, crypto, fichiers).
#[derive(Debug, Error)]
pub enum CoreError {
    /// Le fichier de connexions est illisible (XML invalide, tronqué…).
    #[error("fichier de connexions illisible : {0}")]
    FichierIllisible(String),

    /// La version de format n'est pas prise en charge (v2.5 à v2.9 attendues).
    #[error("version de format non prise en charge : {0}")]
    VersionNonPriseEnCharge(String),

    /// Le chiffrement déclaré par le fichier n'est pas implémenté en Rust.
    #[error("chiffrement non pris en charge : {0}")]
    ChiffrementNonPriseEnCharge(String),

    /// Le mot de passe maître est incorrect (authentification du fichier impossible).
    #[error("mot de passe maître incorrect")]
    MotDePasseIncorrect,

    /// Échec de déchiffrement d'un champ ou d'un fichier.
    #[error("échec de déchiffrement : {0}")]
    DechiffrementEchoue(String),

    /// Échec de chiffrement.
    #[error("échec de chiffrement : {0}")]
    ChiffrementEchoue(String),

    /// Mot de passe vide alors que le format exige au moins un caractère
    /// (comportement mRemoteNG : « Must have a password of at least 1 characters »).
    #[error("mot de passe vide")]
    MotDePasseVide,

    /// Coffre illisible ou verrouillé.
    #[error("identifiants : {0}")]
    Coffre(String),

    /// Entrée CSV illisible.
    #[error("import CSV : {0}")]
    ImportCsv(String),
}
