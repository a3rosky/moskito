//! # moskito-core — noyau portable de Moskito
//!
//! Fondation de la réécriture Rust de Moskito (voir `docs/rust.md`) :
//!
//! - [`model`] : modèle de connexions (`ConnectionInfo`, dossiers, héritage
//!   dossier → connexion, protocoles et ports par défaut) ;
//! - [`confcons`] : lecture/écriture `confCons.xml` mRemoteNG **v2.5 → v2.9**,
//!   clair ou chiffré par mot de passe maître, compatible bit à bit avec le
//!   noyau .NET (`src/mRemoteNG.Core/`) ;
//! - [`vault`] : coffre `vault.enc` (AES-256-GCM + PBKDF2), lisible par le
//!   `VaultService` .NET et inversement ;
//! - [`csv`] : import CSV RDM/mRemoteNG ;
//! - [`crypto`] : primitives de chiffrement compatibles mRemoteNG.
//!
//! Règles du projet : aucun `unsafe`, commentaires en français, zéro donnée
//! réelle (fixtures de démonstration uniquement).

pub mod arbre;
pub mod corbeille;
pub mod coffre;
pub mod confcons;
pub mod credential;
pub mod csv;
pub mod crypto;
pub mod echange;
pub mod error;
pub mod model;
pub mod options;
pub mod vault;

pub use error::CoreError;
pub use model::{ConnectionTree, NodeInfo, Protocol};
