//! Format `confCons.xml` mRemoteNG (v2.5 → v2.9).
//!
//! - [`lire`] : lecture de fichiers produits par mRemoteNG ou Moskito .NET
//!   (clairs, chiffrés par mot de passe maître, ou chiffrés fichier complet) ;
//! - [`ecrire`] : écriture au format v2.9 (celui produit par Moskito .NET).
//!
//! La compatibilité de format est un invariant du projet : les tests
//! `tests/` font l'aller-retour sur les fixtures produites par le .NET.

pub mod reader;
pub mod writer;

pub use reader::{lire, PourvoyeurCrypto};
pub use writer::{ecrire, OptionsEcriture};
