//! Ligne du tampon d'écran : cellules + compteur de version.
//!
//! Portage fidèle de `TerminalLine.cs`. Le compteur de version est incrémenté
//! à chaque mutation : le rendu ne reconstruit que les lignes réellement
//! modifiées (invalidation par ligne), au lieu de tout recalculer.

use crate::cell::TerminalCell;

/// Ligne du tampon d'écran : cellules + compteur de version (invalidation).
#[derive(Clone, Debug)]
pub struct TerminalLine {
    cells: Vec<TerminalCell>,
    version: u64,
}

impl TerminalLine {
    /// Ligne de `columns` cellules vides (au moins une colonne).
    pub fn new(columns: usize) -> Self {
        Self {
            cells: vec![TerminalCell::BLANK; columns.max(1)],
            version: 0,
        }
    }

    /// Nombre de colonnes de la ligne.
    pub fn columns(&self) -> usize {
        self.cells.len()
    }

    /// Compteur de mutations : incrémenté à chaque écriture dans la ligne.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Cellule d'une colonne, ou `None` hors bornes.
    pub fn cell(&self, column: usize) -> Option<&TerminalCell> {
        self.cells.get(column)
    }

    /// Écrit une cellule (hors bornes : ignoré).
    pub fn set_cell(&mut self, column: usize, cell: TerminalCell) {
        if column >= self.cells.len() {
            return;
        }
        self.cells[column] = cell;
        self.version += 1;
    }

    /// Remplit toute la ligne d'une cellule.
    pub fn fill(&mut self, cell: TerminalCell) {
        self.fill_range(cell, 0, None);
    }

    /// Remplit une plage de cellules (`count` = `None` → jusqu'à la fin).
    pub fn fill_range(&mut self, cell: TerminalCell, start: usize, count: Option<usize>) {
        if start >= self.cells.len() {
            return;
        }
        let length = match count {
            None => self.cells.len() - start,
            Some(count) => count.min(self.cells.len() - start),
        };
        if length == 0 {
            return;
        }
        for slot in &mut self.cells[start..start + length] {
            *slot = cell;
        }
        self.version += 1;
    }

    /// Redimensionne la ligne : rogne ou compléte par des cellules vides.
    pub fn resize(&mut self, columns: usize) {
        let columns = columns.max(1);
        if columns == self.cells.len() {
            return;
        }
        let previous = self.cells.len();
        self.cells.resize(columns, TerminalCell::BLANK);
        if columns > previous {
            for slot in &mut self.cells[previous..columns] {
                *slot = TerminalCell::BLANK;
            }
        }
        self.version += 1;
    }

    /// Texte de la ligne, espaces de fin retirés.
    pub fn text(&self) -> String {
        self.get_text(0, self.cells.len())
    }

    /// Texte d'une plage de colonnes (début inclus, fin exclusive), espaces de
    /// fin retirés (sélection souris).
    pub fn get_text(&self, start: usize, end: usize) -> String {
        let start = start.min(self.cells.len());
        let end = end.clamp(start, self.cells.len());
        let mut end = end;
        while end > start && self.cells[end - 1].is_visually_empty() {
            end -= 1;
        }
        let mut builder = String::with_capacity(end - start);
        for cell in &self.cells[start..end] {
            // '\0' ne devrait jamais être imprimé (contrôles ignorés) : sécurité.
            builder.push(if cell.character == '\0' {
                ' '
            } else {
                cell.character
            });
        }
        builder
    }
}

impl std::ops::Index<usize> for TerminalLine {
    type Output = TerminalCell;

    /// Cellule d'une colonne (panique hors bornes, comme l'indexeur C#).
    fn index(&self, column: usize) -> &TerminalCell {
        &self.cells[column]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cell::{TerminalAttributes, TerminalColor};

    #[test]
    fn le_texte_est_rogne_des_espaces_de_fin() {
        let mut ligne = TerminalLine::new(10);
        ligne.set_cell(0, TerminalCell::BLANK.with_char('a'));
        ligne.set_cell(1, TerminalCell::BLANK.with_char('b'));
        assert_eq!(ligne.text(), "ab");
    }

    #[test]
    fn les_mutations_incremente_le_compteur_de_version() {
        let mut ligne = TerminalLine::new(4);
        assert_eq!(ligne.version(), 0);
        ligne.set_cell(0, TerminalCell::BLANK);
        assert_eq!(ligne.version(), 1);
        ligne.set_cell(99, TerminalCell::BLANK); // hors bornes : ignoré
        assert_eq!(ligne.version(), 1);
        ligne.fill(TerminalCell::BLANK);
        assert_eq!(ligne.version(), 2);
    }

    #[test]
    fn le_redimensionnement_rogne_ou_complete() {
        let mut ligne = TerminalLine::new(4);
        ligne.set_cell(3, TerminalCell::new('x', TerminalColor::Palette(1), TerminalColor::Default, TerminalAttributes::NONE));
        ligne.resize(2);
        assert_eq!(ligne.columns(), 2);
        ligne.resize(5);
        assert_eq!(ligne.columns(), 5);
        assert!(ligne[4].is_visually_empty());
    }
}
