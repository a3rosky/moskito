//! # moskito-net — sessions SSH et Telnet de Moskito
//!
//! Backends de sessions distantes pour l'émulateur de terminal (voir
//! `docs/rust.md`) :
//!
//! - [`ssh`] : shell interactif **PTY** via `russh` (authentification par mot
//!   de passe et/ou clés privées, redimensionnement `window-change`) ;
//! - [`telnet`] : socket TCP directe + négociation **IAC** (machine d'état
//!   robuste aux séquences coupées, échappement 0xFF, refus poli des options) ;
//! - [`session`] : configuration, événements, interface commune [`Session`].
//!
//! Facade pour l'UI : [`ssh::SshSession::connect`] et
//! [`telnet::TelnetSession::connect`] renvoient `(Box<dyn Session + Send>,
//! mpsc::Receiver<SessionEvent>)`. Les octets reçus transitent par
//! [`SessionEvent::Output`] et sont à donner à `Emulator::feed` (crate
//! `moskito-terminal`) ; les réponses de l'émulateur (DSR, OSC…) reviennent par
//! [`Session::send_input`]. Le crate ne dépend d'aucune UI.
//!
//! Règles du projet : aucun `unsafe`, commentaires en français, zéro donnée
//! réelle (fixtures de démonstration uniquement).

pub mod session;
pub mod fichiers;
pub mod sftp;
pub mod smb;
pub mod ssh;
pub mod telnet;
pub mod tunnel;

pub use session::{CleRefusee, Echec, Session, SessionConfig, SessionEvent};
