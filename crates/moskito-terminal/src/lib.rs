//! # moskito-terminal — émulateur de terminal VT100/xterm
//!
//! Portage fidèle du noyau de terminal C# (`src/Moskito/Sessions/Terminal/`) :
//!
//! - [`cell`] : [`TerminalCell`] — caractère + style SGR (couleurs 0-255 / RVB
//!   / défaut, gras, italique, souligné, inverse) ;
//! - [`line`] : [`TerminalLine`] — cellules + compteur de version
//!   (invalidation du rendu par ligne) ;
//! - [`emulator`] : [`Emulator`] — tampon lignes×colonnes, scrollback
//!   (2 000 lignes), curseur, écran alternatif (`?1049`/`?1047`/`?47`), wrap
//!   xterm différé, `DECSTBM`, UTF-8 recomposé même coupé entre deux `feed`,
//!   séquences CSI/SGR/OSC, réponses DSR/OSC/DA accumulées.
//!
//! Contrat d'API (imposé, utilisé par les backends de session) :
//!
//! - `feed` : flux serveur → terminal (UTF-8 coupé géré) ;
//! - `write_text` : texte local (messages système) ;
//! - `resize` : garde le contenu, signale la nouvelle taille ;
//! - `take_responses` : réponses DSR/OSC/DA à renvoyer au serveur ;
//! - `take_dirty` : vrai si rendu à rafraîchir depuis le dernier appel ;
//! - `line` : ligne visible (repère écran) ; `scrollback_text` /
//!   `get_view_text` : sélections (intégrale / bornée).
//!
//! Le rendu (couleurs, typographie) est **laissé à l'UI** : ce crate expose
//! seulement les cellules et les stylos. Règles du projet : aucun `unsafe`,
//! commentaires en français, zéro donnée réelle.
//!
//! ```
//! use moskito_terminal::Emulator;
//!
//! let mut emu = Emulator::new(20, 5);
//! emu.write_text("bonjour");
//! assert_eq!(emu.line(0).text(), "bonjour");
//! assert_eq!(emu.cursor(), (7, 0, true));
//! assert!(emu.take_dirty());
//! ```

pub mod cell;
pub mod emulator;
pub mod line;

pub use cell::{TerminalAttributes, TerminalCell, TerminalColor};
pub use emulator::{Emulator, SCROLLBACK_CAPACITY};
pub use line::TerminalLine;
