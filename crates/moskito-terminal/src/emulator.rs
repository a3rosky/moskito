//! Émulateur de terminal VT100/xterm : noyau pur sans dépendance UI.
//!
//! Portage fidèle de `TerminalEmulator.cs` : tampon lignes×colonnes avec
//! scrollback, curseur, écran alternatif (`?1049` pour htop/vim…) et séquences
//! usuelles (CSI, SGR, OSC). L'alimentation est assurée par les sessions
//! (SSH, Telnet), le rendu par l'UI — ce module expose seulement les cellules
//! et les stylos.
//!
//! Séquences gérées : imprimables UTF-8, `\n` (défilement), `\r`, `\b`, `\t`,
//! BEL ignoré ; CSI `A/B/C/D` (mouvement), `H/f` (position), `J` (écran
//! 0/1/2/3), `K` (ligne 0/1/2), `L/M` (insertion/suppression de lignes),
//! `P/@/X` (caractères), `S/T` (défilement), `m` (SGR : 30-37, 90-97, 40-47,
//! 100-107, gras, italique, souligné, inverse, couleurs étendues `38/48;5;n`
//! et `38/48;2;r;g;b`), `h/l` privés `?25` (visibilité du curseur), `?7`
//! (retour à la ligne automatique), `?1049/?1047/?47` (écran alternatif),
//! `r` (région de défilement), `n` (rapport d'état), `c` (identité) ;
//! `ESC 7/8` (sauvegarde/restauration curseur), `D/M/E` (index), `c`
//! (réinitialisation) ; OSC (titre ignoré, requêtes de couleur 10/11 de vim) ;
//! DCS ignoré.
//!
//! Les réponses à renvoyer au serveur (DSR, DA, requêtes OSC) s'accumulent
//! dans un tampon consultable par [`Emulator::take_responses`].

use crate::cell::{TerminalAttributes, TerminalCell, TerminalColor};
use crate::line::TerminalLine;
use std::collections::VecDeque;

/// Capacité du scrollback : lignes conservées au-dessus de l'écran.
pub const SCROLLBACK_CAPACITY: usize = 2000;

// Géométries bornées, comme le constructeur C#.
const COLS_MIN: u16 = 2;
const COLS_MAX: u16 = 500;
/// Paramètres retenus par séquence CSI (xterm s'arrête aussi vers 30).
const CSI_PARAMS_MAX: usize = 32;
const ROWS_MIN: u16 = 1;
const ROWS_MAX: u16 = 300;

/// État du parseur de séquences (machine à états du C#).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ParserState {
    Ground,
    Escape,
    Csi,
    Charset,
    Osc,
    OscEsc,
    Str,
    StrEsc,
}

/// Émulateur de terminal VT100/xterm (tampon, curseur, séquences).
///
/// Toutes les méthodes s'appellent depuis un seul thread (le noyau n'est pas
/// protégé contre les accès concurrents).
pub struct Emulator {
    // Tampon d'écran et historique.
    screen: Vec<TerminalLine>,
    main_screen: Option<Vec<TerminalLine>>, // écran principal sauvegardé (?1049)
    scrollback: VecDeque<TerminalLine>,
    /// Lignes conservées au plus au-dessus de l'écran.
    historique: usize,

    // Décodage UTF-8 incrémental (séquence coupée entre deux `feed`).
    utf8_pending: Vec<u8>,

    // Géométrie et curseur.
    cols: u16,
    rows: u16,
    cursor_row: u16,
    cursor_col: u16,
    saved_row: u16,
    saved_col: u16,
    saved_pen: TerminalCell,
    pen: TerminalCell, // style courant (caractère ignoré)
    cursor_visible: bool,
    alt_screen: bool,
    auto_wrap: bool,
    wrap_pending: bool,
    scroll_top: u16,
    scroll_bottom: u16,
    main_saved_row: u16,
    main_saved_col: u16,

    // État du parseur de séquences.
    state: ParserState,
    csi_params: Vec<i32>,
    csi_current: i32,
    csi_has_param: bool,
    csi_private: char,
    string_buffer: String,

    // Sorties : réponses à renvoyer au serveur, invalidation du rendu.
    responses: Vec<u8>,
    dirty: bool,
    size_changed: bool,
}

impl Emulator {
    /// Crée un émulateur de `cols` × `rows` (borné 2-500 × 1-300).
    pub fn new(cols: u16, rows: u16) -> Self {
        let cols = cols.clamp(COLS_MIN, COLS_MAX);
        let rows = rows.clamp(ROWS_MIN, ROWS_MAX);
        let mut emulator = Self {
            screen: Vec::new(),
            main_screen: None,
            scrollback: VecDeque::new(),
            historique: SCROLLBACK_CAPACITY,
            utf8_pending: Vec::new(),
            cols,
            rows,
            cursor_row: 0,
            cursor_col: 0,
            saved_row: 0,
            saved_col: 0,
            saved_pen: TerminalCell::BLANK,
            pen: TerminalCell::BLANK,
            cursor_visible: true,
            alt_screen: false,
            auto_wrap: true,
            wrap_pending: false,
            scroll_top: 0,
            scroll_bottom: rows - 1,
            main_saved_row: 0,
            main_saved_col: 0,
            state: ParserState::Ground,
            csi_params: Vec::new(),
            csi_current: 0,
            csi_has_param: false,
            csi_private: '\0',
            string_buffer: String::new(),
            responses: Vec::new(),
            dirty: false,
            size_changed: false,
        };
        emulator.screen = emulator.create_blank_screen();
        emulator
    }

    // ------------------------------------------------------------------
    // Géométrie, curseur, lecture du tampon
    // ------------------------------------------------------------------

    /// Nombre de colonnes.
    pub fn cols(&self) -> u16 {
        self.cols
    }

    /// Nombre de lignes visibles.
    pub fn rows(&self) -> u16 {
        self.rows
    }

    /// Position et visibilité du curseur : `(colonne, ligne, visible)`.
    pub fn cursor(&self) -> (u16, u16, bool) {
        (self.cursor_col, self.cursor_row, self.cursor_visible)
    }

    /// Ligne **visible** (repère écran, 0 = première ligne affichée ; hors
    /// bornes : dernière ligne).
    ///
    /// Pour parcourir l'historique (scrollback + écran), voir
    /// [`Emulator::view_line`] et [`Emulator::scrollback_text`].
    pub fn line(&self, row: u16) -> &TerminalLine {
        &self.screen[row.min(self.rows - 1) as usize]
    }

    /// Ligne de la vue (0 = plus ancienne ligne du scrollback, puis l'écran) —
    /// portage direct de `TerminalEmulator.GetViewLine`.
    pub fn view_line(&self, index: u16) -> &TerminalLine {
        if self.alt_screen {
            return self.line(index);
        }
        let index = index as usize;
        let count = self.scrollback.len();
        if index < count {
            &self.scrollback[index]
        } else {
            &self.screen[(index - count).min(self.rows as usize - 1)]
        }
    }

    /// Nombre total de lignes affichables : scrollback + écran, ou écran seul
    /// quand l'écran alternatif est actif (sans scrollback).
    pub fn total_line_count(&self) -> usize {
        if self.alt_screen {
            self.rows as usize
        } else {
            self.scrollback.len() + self.rows as usize
        }
    }

    /// Nombre de lignes conservées dans le scrollback.
    pub fn scrollback_line_count(&self) -> usize {
        self.scrollback.len()
    }

    /// Index de vue de la ligne du curseur.
    pub fn cursor_view_line(&self) -> u16 {
        if self.alt_screen {
            self.cursor_row
        } else {
            (self.scrollback.len() + self.cursor_row as usize) as u16
        }
    }

    /// Vrai si l'écran alternatif est actif (htop, vim…).
    pub fn is_alternate_screen(&self) -> bool {
        self.alt_screen
    }

    /// Texte de toute la vue (visible + scrollback), lignes séparées par `\n`,
    /// espaces de fin retirés — pour la sélection / copie intégrale.
    pub fn scrollback_text(&self) -> String {
        let total = self.total_line_count();
        let mut builder = String::new();
        for index in 0..total {
            if index > 0 {
                builder.push('\n');
            }
            builder.push_str(&self.view_line(index as u16).text());
        }
        builder
    }

    /// Extrait le texte d'une **sélection bornée** de l'écran visible (sélection
    /// souris), lignes séparées par `\n` et espaces de fin retirés. Les bornes
    /// peuvent être inversées (sélection de droite à gauche) : `(x1, y1)` est
    /// le coin de début, `(x2, y2)` le coin de fin **exclusif** en colonnes —
    /// mêmes repères que [`Emulator::line`].
    pub fn get_view_text(&self, x1: u16, y1: u16, x2: u16, y2: u16) -> String {
        // Normalisation des bornes inversées (sélection de droite à gauche).
        let (start_line, start_column, end_line, end_column) =
            if y1 > y2 || (y1 == y2 && x1 > x2) {
                (y2, x2, y1, x1)
            } else {
                (y1, x1, y2, x2)
            };

        let last = self.rows - 1;
        let start_line = start_line.min(last);
        let end_line = end_line.min(last);

        let mut builder = String::new();
        for row in start_line..=end_line {
            let line = self.line(row);
            let from = if row == start_line {
                (start_column as usize).min(line.columns() - 1)
            } else {
                0
            };
            let to = if row == end_line {
                (end_column as usize).min(line.columns())
            } else {
                line.columns()
            };
            if row > start_line {
                builder.push('\n');
            }
            builder.push_str(&line.get_text(from, to));
        }
        builder
    }

    // ------------------------------------------------------------------
    // Alimentation et redimensionnement
    // ------------------------------------------------------------------

    /// Alimente l'émulateur avec des octets bruts (UTF-8 + séquences). Un
    /// caractère multibyte coupé entre deux lectures est reconstitué.
    pub fn feed(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let mut data = std::mem::take(&mut self.utf8_pending);
        data.extend_from_slice(bytes);
        let (text, pending) = decode_utf8_incremental(&data);
        self.utf8_pending = pending;
        self.process_str(&text);
        self.dirty = true;
    }

    /// Écrit du texte déjà décodé (messages système, tests).
    pub fn write_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.process_str(text);
        self.dirty = true;
    }

    /// Redimensionne la grille : le contenu est conservé (rogné/complété),
    /// les marges de défilement réinitialisées, la nouvelle taille signalée
    /// (consommable par [`Emulator::take_size_changed`]). La réduction pousse
    /// les lignes du haut dans le scrollback.
    pub fn resize(&mut self, cols: u16, rows: u16) {
        let cols = cols.clamp(COLS_MIN, COLS_MAX);
        let rows = rows.clamp(ROWS_MIN, ROWS_MAX);
        if cols == self.cols && rows == self.rows {
            return;
        }

        for line in &mut self.screen {
            line.resize(cols as usize);
        }
        if let Some(main_screen) = self.main_screen.as_mut() {
            for line in main_screen {
                line.resize(cols as usize);
            }
        }
        for line in &mut self.scrollback {
            line.resize(cols as usize);
        }

        // Écran affiché ; seul l'écran principal alimente le scrollback.
        let historique = (!self.alt_screen).then_some(&mut self.scrollback);
        self.cursor_row =
            ajuster_hauteur(&mut self.screen, self.cursor_row, cols, rows, historique);
        // Écran principal mis de côté pendant un plein écran (vim, htop…).
        if let Some(main_screen) = self.main_screen.as_mut() {
            self.main_saved_row = ajuster_hauteur(
                main_screen,
                self.main_saved_row,
                cols,
                rows,
                Some(&mut self.scrollback),
            );
        }
        self.trim_scrollback();

        self.cols = cols;
        self.rows = rows;
        self.scroll_top = 0;
        self.scroll_bottom = rows - 1;
        self.cursor_row = self.cursor_row.min(rows - 1);
        self.cursor_col = self.cursor_col.min(cols - 1);
        self.saved_row = self.saved_row.min(rows - 1);
        self.saved_col = self.saved_col.min(cols - 1);
        self.wrap_pending = false;

        self.size_changed = true;
        self.dirty = true;
    }

    /// Réponses accumulées à renvoyer au serveur (DSR/DA/OSC) depuis le
    /// dernier appel.
    pub fn take_responses(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.responses)
    }

    /// Vrai si le rendu doit être rafraîchi depuis le dernier appel.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::replace(&mut self.dirty, false)
    }

    /// Vrai si la taille a changé depuis le dernier appel (`resize`).
    pub fn take_size_changed(&mut self) -> bool {
        std::mem::replace(&mut self.size_changed, false)
    }

    // ------------------------------------------------------------------
    // Parseur
    // ------------------------------------------------------------------

    fn process_str(&mut self, text: &str) {
        for c in text.chars() {
            self.process_char(c);
        }
    }

    fn process_char(&mut self, c: char) {
        match self.state {
            ParserState::Ground => self.process_ground(c),
            ParserState::Escape => self.process_escape(c),
            ParserState::Csi => self.process_csi(c),
            ParserState::Charset => {
                // Jeu de caractères (ESC ( x …) : ignoré, on garde UTF-8.
                self.state = ParserState::Ground;
            }
            ParserState::Osc => {
                if c == '\u{7}' {
                    self.apply_osc();
                    self.state = ParserState::Ground;
                } else if c == '\u{1b}' {
                    self.state = ParserState::OscEsc;
                } else if c != '\r' && c != '\n' && self.string_buffer.len() < 256 {
                    self.string_buffer.push(c);
                }
            }
            ParserState::OscEsc => {
                if c == '\\' {
                    self.apply_osc();
                    self.state = ParserState::Ground;
                } else {
                    self.state = ParserState::Ground;
                    self.process_char(c);
                }
            }
            ParserState::Str => {
                // DCS/SOS/PM/APC : contenu ignoré jusqu'à la fin (ST).
                if c == '\u{1b}' {
                    self.state = ParserState::StrEsc;
                }
            }
            ParserState::StrEsc => {
                self.state = if c == '\\' {
                    ParserState::Ground
                } else {
                    ParserState::Str
                };
            }
        }
    }

    fn process_ground(&mut self, c: char) {
        match c {
            '\u{1b}' => self.state = ParserState::Escape,
            '\u{7}' => {}              // BEL ignoré
            '\u{8}' => self.cursor_back(1),
            '\t' => self.move_to_next_tab_stop(),
            '\n' | '\u{b}' | '\u{c}' => self.line_feed(),
            '\r' => {
                self.cursor_col = 0;
                self.wrap_pending = false;
            }
            '\u{e}' | '\u{f}' => {}    // SO/SI : jeux de caractères ignorés
            _ if c < ' ' => {}         // autres contrôles ignorés
            _ => self.print(c),
        }
    }

    fn process_escape(&mut self, c: char) {
        self.state = ParserState::Ground;
        match c {
            '[' => {
                self.reset_csi();
                self.state = ParserState::Csi;
            }
            ']' => {
                self.string_buffer.clear();
                self.state = ParserState::Osc;
            }
            'P' | 'X' | '^' | '_' => self.state = ParserState::Str,
            '(' | ')' | '*' | '+' | '#' | '%' => self.state = ParserState::Charset,
            '7' => self.save_cursor(),
            '8' => self.restore_cursor(),
            'D' => self.line_feed(),
            'E' => {
                self.line_feed();
                self.cursor_col = 0;
                self.wrap_pending = false;
            }
            'M' => self.reverse_index(),
            'c' => self.full_reset(),
            'Z' => self.respond("\u{1b}[?6c"), // DECID : comme CSI c
            '=' | '>' => {}                    // pavé numérique : ignoré
            _ => {}
        }
    }

    fn process_csi(&mut self, c: char) {
        if c.is_ascii_digit() {
            self.csi_current = (self.csi_current * 10 + (c as i32 - '0' as i32)).min(9999);
            self.csi_has_param = true;
        } else if c == ';' || c == ':' {
            // ':' = sous-paramètre SGR (38:2::r:g:b) : traité comme un séparateur.
            // Au-delà du plafond, le reste est ignoré : un serveur ne doit pas
            // pouvoir remplir la mémoire avec une séquence sans fin.
            if self.csi_params.len() < CSI_PARAMS_MAX {
                self.csi_params.push(if self.csi_has_param {
                    self.csi_current
                } else {
                    -1
                });
            }
            self.csi_current = 0;
            self.csi_has_param = false;
        } else if c == '?' || c == '>' || c == '<' || c == '=' {
            self.csi_private = c;
        } else if ('\u{20}'..='\u{2f}').contains(&c) {
            // Intermédiaire : la séquence en désigne une autre (`CSI SP @`…),
            // elle est traitée comme une séquence privée.
            self.csi_private = c;
        } else if ('@'..='~').contains(&c) {
            if (self.csi_has_param || !self.csi_params.is_empty())
                && self.csi_params.len() < CSI_PARAMS_MAX
            {
                self.csi_params
                    .push(if self.csi_has_param { self.csi_current } else { -1 });
            }
            self.dispatch_csi(c);
            self.reset_csi();
            self.state = ParserState::Ground;
        } else if c < ' ' {
            // Contrôle en plein milieu de séquence (comportement xterm).
            self.process_ground(c);
        }
    }

    fn reset_csi(&mut self) {
        self.csi_params.clear();
        self.csi_current = 0;
        self.csi_has_param = false;
        self.csi_private = '\0';
    }

    /// Valeur du paramètre `index`, ou `def` si absent/manquant.
    fn n(&self, index: usize, def: i32) -> i32 {
        match self.csi_params.get(index) {
            Some(&value) if value >= 0 => value,
            _ => def,
        }
    }

    fn dispatch_csi(&mut self, final_byte: char) {
        // Un préfixe privé change le sens de la lettre finale : `CSI < u`
        // (clavier kitty) n'est pas « restaurer le curseur », `CSI > 4 m` n'est
        // pas un style. Seules les séquences connues sont exécutées.
        let connue = match self.csi_private {
            '\0' => true,
            '?' => matches!(final_byte, 'h' | 'l' | 'J' | 'K' | 'n'),
            '>' => final_byte == 'c',
            _ => false,
        };
        if !connue {
            return;
        }
        match final_byte {
            'A' => self.cursor_up(self.n(0, 1)),
            'B' | 'e' => self.cursor_down(self.n(0, 1)),
            'C' | 'a' => self.cursor_forward(self.n(0, 1)),
            'D' => self.cursor_back(self.n(0, 1)),
            'E' => {
                self.cursor_down(self.n(0, 1));
                self.cursor_col = 0;
                self.wrap_pending = false;
            }
            'F' => {
                self.cursor_up(self.n(0, 1));
                self.cursor_col = 0;
                self.wrap_pending = false;
            }
            'G' | '`' => {
                self.cursor_col = (self.n(0, 1) - 1).clamp(0, self.cols as i32 - 1) as u16;
                self.wrap_pending = false;
            }
            'd' => {
                self.cursor_row = (self.n(0, 1) - 1).clamp(0, self.rows as i32 - 1) as u16;
                self.wrap_pending = false;
            }
            'H' | 'f' => {
                self.cursor_row = (self.n(0, 1) - 1).clamp(0, self.rows as i32 - 1) as u16;
                self.cursor_col = (self.n(1, 1) - 1).clamp(0, self.cols as i32 - 1) as u16;
                self.wrap_pending = false;
            }
            'J' => self.erase_display(self.n(0, 0)),
            'K' => self.erase_line(self.n(0, 0)),
            'L' => self.insert_lines(self.n(0, 1)),
            'M' => self.delete_lines(self.n(0, 1)),
            'P' => self.delete_chars(self.n(0, 1)),
            '@' => self.insert_chars(self.n(0, 1)),
            'X' => self.erase_chars(self.n(0, 1)),
            'S' => self.scroll_up(self.n(0, 1)),
            'T' => self.scroll_down(self.n(0, 1)),
            'm' => self.apply_sgr(),
            'h' => self.apply_modes(true),
            'l' => self.apply_modes(false),
            'r' => self.set_scroll_region(),
            'n' => self.device_status_report(),
            'c' => self.respond("\u{1b}[?6c"), // DA : VT102
            's' => self.save_cursor(),
            'u' => self.restore_cursor(),
            // Autres séquences (défilement de fenêtre, etc.) : ignorées.
            _ => {}
        }
    }

    // ------------------------------------------------------------------
    // Curseur et défilement
    // ------------------------------------------------------------------

    fn print(&mut self, c: char) {
        if self.wrap_pending {
            self.wrap_pending = false;
            if self.auto_wrap {
                self.cursor_col = 0;
                self.line_feed();
            }
        }

        let cell = self.pen.with_char(c);
        self.screen[self.cursor_row as usize].set_cell(self.cursor_col as usize, cell);
        if self.cursor_col >= self.cols - 1 {
            if self.auto_wrap {
                self.wrap_pending = true;
            }
        } else {
            self.cursor_col += 1;
        }
    }

    fn line_feed(&mut self) {
        if self.cursor_row == self.scroll_bottom {
            self.scroll_up(1);
        } else if self.cursor_row < self.rows - 1 {
            self.cursor_row += 1;
        }
    }

    fn reverse_index(&mut self) {
        if self.cursor_row == self.scroll_top {
            self.scroll_down(1);
        } else if self.cursor_row > 0 {
            self.cursor_row -= 1;
        }
    }

    fn cursor_up(&mut self, count: i32) {
        self.cursor_row = (self.cursor_row as i32 - count).max(self.scroll_top as i32) as u16;
        self.wrap_pending = false;
    }

    fn cursor_down(&mut self, count: i32) {
        self.cursor_row = (self.cursor_row as i32 + count).min(self.scroll_bottom as i32) as u16;
        self.wrap_pending = false;
    }

    fn cursor_forward(&mut self, count: i32) {
        self.cursor_col = (self.cursor_col as i32 + count).min(self.cols as i32 - 1) as u16;
        self.wrap_pending = false;
    }

    fn cursor_back(&mut self, count: i32) {
        self.cursor_col = (self.cursor_col as i32 - count).max(0) as u16;
        self.wrap_pending = false;
    }

    fn move_to_next_tab_stop(&mut self) {
        self.cursor_col = ((self.cursor_col / 8 + 1) * 8).min(self.cols - 1);
        self.wrap_pending = false;
    }

    fn scroll_up(&mut self, count: i32) {
        for _ in 0..count {
            if self.scroll_top == 0 && self.scroll_bottom == self.rows - 1 && !self.alt_screen {
                // Écran principal : la ligne du haut part dans le scrollback.
                // L'instance est conservée → le cache de rendu par ligne reste
                // valable.
                let line = self.screen.remove(0);
                self.scrollback.push_back(line);
                self.screen.push(TerminalLine::new(self.cols as usize));
                self.trim_scrollback();
            } else {
                // Région de défilement ou écran alternatif : rotation dans la
                // région, la ligne recyclée est effacée en bas.
                let region = self.screen
                    [self.scroll_top as usize..=self.scroll_bottom as usize]
                    .as_mut();
                region.rotate_left(1);
                let erase = self.erase_cell();
                self.screen[self.scroll_bottom as usize].fill(erase);
            }
        }
    }

    fn scroll_down(&mut self, count: i32) {
        for _ in 0..count {
            let region = self.screen
                [self.scroll_top as usize..=self.scroll_bottom as usize]
                .as_mut();
            region.rotate_right(1);
            let erase = self.erase_cell();
            self.screen[self.scroll_top as usize].fill(erase);
        }
    }

    /// Règle le nombre de lignes d'historique (borné : la vue se numérote sur
    /// 16 bits).
    pub fn set_historique(&mut self, lignes: usize) {
        self.historique = lignes.min(60_000);
        self.trim_scrollback();
    }

    fn trim_scrollback(&mut self) {
        while self.scrollback.len() > self.historique {
            self.scrollback.pop_front();
        }
    }

    // ------------------------------------------------------------------
    // Effacements
    // ------------------------------------------------------------------

    /// Cellule de remplissage pour les effacements (fond courant, BCE).
    fn erase_cell(&self) -> TerminalCell {
        TerminalCell::new(
            ' ',
            TerminalColor::Default,
            self.pen.background,
            TerminalAttributes::NONE,
        )
    }

    fn erase_display(&mut self, mode: i32) {
        let erase = self.erase_cell();
        match mode {
            0 => {
                self.screen[self.cursor_row as usize].fill_range(
                    erase,
                    self.cursor_col as usize,
                    None,
                );
                for row in self.cursor_row as usize + 1..self.rows as usize {
                    self.screen[row].fill(erase);
                }
            }
            1 => {
                for row in 0..self.cursor_row as usize {
                    self.screen[row].fill(erase);
                }
                self.screen[self.cursor_row as usize].fill_range(
                    erase,
                    0,
                    Some(self.cursor_col as usize + 1),
                );
            }
            2 => {
                for line in &mut self.screen {
                    line.fill(erase);
                }
            }
            3 => {
                for line in &mut self.screen {
                    line.fill(erase);
                }
                self.scrollback.clear();
            }
            _ => {}
        }
        self.wrap_pending = false;
    }

    fn erase_line(&mut self, mode: i32) {
        let erase = self.erase_cell();
        let line = &mut self.screen[self.cursor_row as usize];
        match mode {
            0 => line.fill_range(erase, self.cursor_col as usize, None),
            1 => line.fill_range(erase, 0, Some(self.cursor_col as usize + 1)),
            2 => line.fill(erase),
            _ => {}
        }
        self.wrap_pending = false;
    }

    fn erase_chars(&mut self, count: i32) {
        let count = count.min(self.cols as i32 - self.cursor_col as i32);
        let erase = self.erase_cell();
        self.screen[self.cursor_row as usize].fill_range(
            erase,
            self.cursor_col as usize,
            Some(count as usize),
        );
        self.wrap_pending = false;
    }

    fn insert_lines(&mut self, count: i32) {
        if self.cursor_row < self.scroll_top || self.cursor_row > self.scroll_bottom {
            return;
        }
        let count = count.min(self.scroll_bottom as i32 - self.cursor_row as i32 + 1);
        for _ in 0..count {
            // Rotation vers la droite : la ligne du bas est recyclée, effacée,
            // puis insérée sous le curseur.
            let region = self.screen
                [self.cursor_row as usize..=self.scroll_bottom as usize]
                .as_mut();
            region.rotate_right(1);
            let erase = self.erase_cell();
            self.screen[self.cursor_row as usize].fill(erase);
        }
        self.wrap_pending = false;
    }

    fn delete_lines(&mut self, count: i32) {
        if self.cursor_row < self.scroll_top || self.cursor_row > self.scroll_bottom {
            return;
        }
        let count = count.min(self.scroll_bottom as i32 - self.cursor_row as i32 + 1);
        for _ in 0..count {
            // Rotation vers la gauche : la ligne du curseur est recyclée en bas.
            let region = self.screen
                [self.cursor_row as usize..=self.scroll_bottom as usize]
                .as_mut();
            region.rotate_left(1);
            let erase = self.erase_cell();
            self.screen[self.scroll_bottom as usize].fill(erase);
        }
        self.wrap_pending = false;
    }

    fn insert_chars(&mut self, count: i32) {
        let count = count.min(self.cols as i32 - self.cursor_col as i32);
        let erase = self.erase_cell();
        let cursor_col = self.cursor_col as usize;
        let line = &mut self.screen[self.cursor_row as usize];
        for i in (cursor_col + count as usize..self.cols as usize).rev() {
            let cell = line[i - count as usize];
            line.set_cell(i, cell);
        }
        for i in 0..count as usize {
            line.set_cell(cursor_col + i, erase);
        }
        self.wrap_pending = false;
    }

    fn delete_chars(&mut self, count: i32) {
        let count = count.min(self.cols as i32 - self.cursor_col as i32);
        let erase = self.erase_cell();
        let cursor_col = self.cursor_col as usize;
        let line = &mut self.screen[self.cursor_row as usize];
        for i in cursor_col..self.cols as usize - count as usize {
            let cell = line[i + count as usize];
            line.set_cell(i, cell);
        }
        for i in self.cols as usize - count as usize..self.cols as usize {
            line.set_cell(i, erase);
        }
        self.wrap_pending = false;
    }

    // ------------------------------------------------------------------
    // SGR (couleurs et attributs)
    // ------------------------------------------------------------------

    fn apply_sgr(&mut self) {
        if self.csi_params.is_empty() {
            self.pen = TerminalCell::BLANK;
            return;
        }

        let mut i = 0;
        while i < self.csi_params.len() {
            let p = self.n(i, 0);
            match p {
                0 => self.pen = TerminalCell::BLANK,
                1 => self.pen.attributes = self.pen.attributes | TerminalAttributes::BOLD,
                2 => self.pen.attributes = self.pen.attributes | TerminalAttributes::DIM,
                3 => self.pen.attributes = self.pen.attributes | TerminalAttributes::ITALIC,
                4 => self.pen.attributes = self.pen.attributes | TerminalAttributes::UNDERLINE,
                7 => self.pen.attributes = self.pen.attributes | TerminalAttributes::INVERSE,
                21 | 22 => {
                    self.pen.attributes =
                        self.pen.attributes & !(TerminalAttributes::BOLD | TerminalAttributes::DIM)
                }
                23 => self.pen.attributes = self.pen.attributes & !TerminalAttributes::ITALIC,
                24 => self.pen.attributes = self.pen.attributes & !TerminalAttributes::UNDERLINE,
                27 => self.pen.attributes = self.pen.attributes & !TerminalAttributes::INVERSE,
                30..=37 => self.pen.foreground = TerminalColor::Palette((p - 30) as u8),
                38 => {
                    let (last, color) = self.parse_extended_color(i);
                    i = last;
                    self.pen.foreground = color;
                }
                39 => self.pen.foreground = TerminalColor::Default,
                40..=47 => self.pen.background = TerminalColor::Palette((p - 40) as u8),
                48 => {
                    let (last, color) = self.parse_extended_color(i);
                    i = last;
                    self.pen.background = color;
                }
                49 => self.pen.background = TerminalColor::Default,
                90..=97 => self.pen.foreground = TerminalColor::Palette((p - 90 + 8) as u8),
                99 => self.pen.foreground = TerminalColor::Default,
                100..=107 => self.pen.background = TerminalColor::Palette((p - 100 + 8) as u8),
                109 => self.pen.background = TerminalColor::Default,
                // Autres attributs (9 barré, 50…) : ignorés.
                _ => {}
            }
            i += 1;
        }
    }

    /// Couleurs étendues SGR 38/48 : `5;n` (palette) ou `2;r;g;b` (RVB).
    /// Renvoie l'indice du dernier paramètre consommé et la couleur lue.
    fn parse_extended_color(&self, index: usize) -> (usize, TerminalColor) {
        if index + 1 >= self.csi_params.len() {
            return (index, TerminalColor::Default);
        }
        let mode = self.csi_params[index + 1];
        if mode == 5 && index + 2 < self.csi_params.len() {
            let color = TerminalColor::Palette(self.n(index + 2, 0).clamp(0, 255) as u8);
            return (index + 2, color);
        }
        if mode == 2 && index + 4 < self.csi_params.len() {
            // `FromRgb` en C# tronque chaque composante sur 8 bits.
            let color = TerminalColor::Rgb(
                (self.n(index + 2, 0) & 0xFF) as u8,
                (self.n(index + 3, 0) & 0xFF) as u8,
                (self.n(index + 4, 0) & 0xFF) as u8,
            );
            return (index + 4, color);
        }
        (index + 1, TerminalColor::Default)
    }

    // ------------------------------------------------------------------
    // Modes privés, région de défilement, rapports
    // ------------------------------------------------------------------

    fn apply_modes(&mut self, enable: bool) {
        if self.csi_params.is_empty() {
            return;
        }
        for i in 0..self.csi_params.len() {
            let mode = self.n(i, 0);
            if self.csi_private == '?' {
                match mode {
                    7 => self.auto_wrap = enable,
                    12 => {} // clignotement du curseur : toujours actif
                    25 => self.cursor_visible = enable,
                    47 | 1047 | 1049 => self.set_alternate_screen(enable),
                    // Autres modes (?1000 souris…) : ignorés.
                    _ => {}
                }
            }
            // Modes publics (4 insertion…) : ignorés.
        }
    }

    fn set_alternate_screen(&mut self, enable: bool) {
        if enable == self.alt_screen {
            return;
        }
        if enable {
            let blank = self.create_blank_screen();
            let previous = std::mem::replace(&mut self.screen, blank);
            self.main_screen = Some(previous);
            self.main_saved_row = self.cursor_row;
            self.main_saved_col = self.cursor_col;
            self.cursor_row = 0;
            self.cursor_col = 0;
            self.alt_screen = true;
        } else {
            let restored = self
                .main_screen
                .take()
                .unwrap_or_else(|| self.create_blank_screen());
            self.screen = restored;
            self.cursor_row = self.main_saved_row.min(self.rows - 1);
            self.cursor_col = self.main_saved_col.min(self.cols - 1);
            self.alt_screen = false;
        }
        self.wrap_pending = false;
    }

    fn set_scroll_region(&mut self) {
        let mut top = self.n(0, 1);
        let mut bottom = self.n(1, self.rows as i32);
        if top < 1 {
            top = 1;
        }
        if bottom > self.rows as i32 {
            bottom = self.rows as i32;
        }
        if top >= bottom {
            return; // région invalide : ignorée
        }
        self.scroll_top = (top - 1) as u16;
        self.scroll_bottom = (bottom - 1) as u16;
        self.cursor_row = 0;
        self.cursor_col = 0;
        self.wrap_pending = false;
    }

    fn device_status_report(&mut self) {
        match self.n(0, 0) {
            5 => self.respond("\u{1b}[0n"),
            6 => self.respond(&format!(
                "\u{1b}[{};{}R",
                self.cursor_row + 1,
                self.cursor_col + 1
            )),
            _ => {}
        }
    }

    fn save_cursor(&mut self) {
        self.saved_row = self.cursor_row;
        self.saved_col = self.cursor_col;
        self.saved_pen = self.pen;
    }

    fn restore_cursor(&mut self) {
        self.cursor_row = self.saved_row.min(self.rows - 1);
        self.cursor_col = self.saved_col.min(self.cols - 1);
        self.pen = self.saved_pen;
        self.wrap_pending = false;
    }

    fn full_reset(&mut self) {
        if let Some(main_screen) = self.main_screen.take() {
            self.screen = main_screen;
            self.alt_screen = false;
        }
        for line in &mut self.screen {
            line.fill(TerminalCell::BLANK);
        }
        self.cursor_row = 0;
        self.cursor_col = 0;
        self.pen = TerminalCell::BLANK;
        self.saved_pen = TerminalCell::BLANK;
        self.saved_row = 0;
        self.saved_col = 0;
        self.scroll_top = 0;
        self.scroll_bottom = self.rows - 1;
        self.auto_wrap = true;
        self.cursor_visible = true;
        self.wrap_pending = false;
    }

    /// OSC : titre de fenêtre ignoré, requêtes de couleur 10/11 (vim) servies.
    fn apply_osc(&mut self) {
        let data = std::mem::take(&mut self.string_buffer);
        let (code_text, rest) = match data.find(';') {
            Some(separator) => (&data[..separator], &data[separator + 1..]),
            None => (data.as_str(), ""),
        };
        let Ok(code) = code_text.trim().parse::<i32>() else {
            return;
        };

        if rest == "?" {
            // Réponses avec les couleurs du thème du terminal (fond sombre).
            match code {
                11 => self.respond("\u{1b}]11;rgb:1e1e/1e1e/1e1e\u{1b}\\"),
                10 => self.respond("\u{1b}]10;rgb:dcdc/dcdc/dcdc\u{1b}\\"),
                _ => {}
            }
        }
    }

    /// Accumule une réponse (octets ASCII) à renvoyer au serveur.
    fn respond(&mut self, response: &str) {
        self.responses.extend_from_slice(response.as_bytes());
    }

    fn create_blank_screen(&self) -> Vec<TerminalLine> {
        (0..self.rows as usize)
            .map(|_| TerminalLine::new(self.cols as usize))
            .collect()
    }
}

/// Porte un écran à `rows` lignes et renvoie la nouvelle ligne du curseur.
///
/// En réduction, les lignes vides sous le curseur partent d'abord (comme xterm) :
/// le contenu ne quitte le haut de l'écran que s'il ne tient réellement plus.
fn ajuster_hauteur(
    screen: &mut Vec<TerminalLine>,
    cursor_row: u16,
    cols: u16,
    rows: u16,
    historique: Option<&mut VecDeque<TerminalLine>>,
) -> u16 {
    let rows = rows as usize;
    while screen.len() > rows
        && screen.len() > cursor_row as usize + 1
        && screen.last().is_some_and(|line| line.text().is_empty())
    {
        screen.pop();
    }
    let dropped = screen.len().saturating_sub(rows);
    let top = screen.drain(0..dropped);
    if let Some(historique) = historique {
        historique.extend(top);
    } else {
        drop(top);
    }
    screen.resize_with(rows, || TerminalLine::new(cols as usize));
    cursor_row.saturating_sub(dropped as u16).min(rows as u16 - 1)
}

/// Décodage UTF-8 incrémental : renvoie le texte décodé et la séquence
/// multioctet incomplète restante (à mélanger aux octets de la prochaine
/// lecture). Les octets invalides deviennent U+FFFD (comme le `Decoder` .NET).
fn decode_utf8_incremental(data: &[u8]) -> (String, Vec<u8>) {
    let mut text = String::new();
    let mut consumed = 0;
    while consumed < data.len() {
        match std::str::from_utf8(&data[consumed..]) {
            Ok(tail) => {
                text.push_str(tail);
                return (text, Vec::new());
            }
            Err(error) => {
                let valid = error.valid_up_to();
                let chunk = std::str::from_utf8(&data[consumed..consumed + valid])
                    .expect("les octets validés par from_utf8 sont valides");
                text.push_str(chunk);
                consumed += valid;
                match error.error_len() {
                    Some(bad) => {
                        text.push('\u{FFFD}');
                        consumed += bad;
                    }
                    None => return (text, data[consumed..].to_vec()),
                }
            }
        }
    }
    (text, Vec::new())
}

#[cfg(test)]
mod tests {
    #[test]
    fn une_sequence_sans_fin_ne_remplit_pas_la_memoire() {
        let mut emu = super::Emulator::new(80, 24);
        emu.feed(b"\x1b[");
        emu.feed("1;".repeat(100_000).as_bytes());
        assert!(emu.csi_params.len() <= 32, "{} paramètres gardés", emu.csi_params.len());
        // La séquence finit normalement et le terminal reste utilisable.
        emu.feed(b"mok");
        assert!(emu.scrollback_text().contains("ok"));
    }

    use super::*;

    #[test]
    fn lutf8_coupe_entre_deux_lectures_est_reconstitue() {
        let octets = "é".as_bytes(); // [0xC3, 0xA9]
        let (texte, reste) = decode_utf8_incremental(&octets[..1]);
        assert_eq!(texte, "");
        assert_eq!(reste, vec![0xC3]);

        let mut data = reste;
        data.extend_from_slice(&octets[1..]);
        let (texte, reste) = decode_utf8_incremental(&data);
        assert_eq!(texte, "é");
        assert!(reste.is_empty());
    }

    #[test]
    fn les_octets_invalides_deviennent_replacement() {
        let (texte, reste) = decode_utf8_incremental(&[0xFF, b'a']);
        assert_eq!(texte, "\u{FFFD}a");
        assert!(reste.is_empty());
    }
}
