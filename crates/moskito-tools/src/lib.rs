//! # moskito-tools — lanceurs d'outils système
//!
//! Outillage système de Moskito (voir `docs/rust.md`) :
//!
//! - [`launch`] : lanceurs d'outils système par plateforme — RDP (`mstsc` sous
//!   Windows avec identifiants pré-posés via `cmdkey`, FreeRDP ailleurs), VNC
//!   (TigerVNC/visionneuses Windows) et URL (`ShellExecute`/`xdg-open`).
//!
//! Règles du projet : aucun `unsafe`, commentaires et messages en français,
//! zéro donnée réelle (fixtures de démonstration uniquement).

#![forbid(unsafe_code)]

pub mod launch;
