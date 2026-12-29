//! Cellule du tampon d'écran : caractère + style SGR.
//!
//! Portage fidèle de `TerminalCell.cs` : une cellule associe un caractère aux
//! couleurs premier plan / arrière plan ([`TerminalColor`]) et aux attributs
//! SGR ([`TerminalAttributes`]). Le rendu des couleurs est **laissé à l'UI** :
//! ce module ne décrit que les stylos, jamais leur dessin.

/// Couleur d'une cellule : celle du thème (défaut), une entrée de la palette
/// xterm 0-255, ou une couleur directe RVB (SGR `38;2` / `48;2`).
///
/// Équivalent du codage entier de `TerminalColor.cs` (`Default = -1`,
/// `RgbFlag = 0x1000000`), sous forme d'énumération sûre.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TerminalColor {
    /// Couleur par défaut (celle du thème du terminal).
    Default,
    /// Couleur de la palette xterm (0-255).
    Palette(u8),
    /// Couleur directe RVB (composantes 0-255).
    Rgb(u8, u8, u8),
}

impl TerminalColor {
    /// Encode une couleur directe RVB (équivalent de `TerminalColor.FromRgb`).
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::Rgb(r, g, b)
    }

    /// Vrai si la couleur est un RVB direct (équivalent de `TerminalColor.IsRgb`).
    pub const fn is_rgb(self) -> bool {
        matches!(self, Self::Rgb(_, _, _))
    }

    /// Vrai si la couleur est celle du thème (`TerminalColor.Default`).
    pub const fn is_default(self) -> bool {
        matches!(self, Self::Default)
    }
}

/// Attributs SGR d'une cellule (gras, atténué, italique, souligné, inverse).
///
/// Même codage bit à bit que `TerminalAttributes.cs` ; combinaisons par `|`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct TerminalAttributes(u8);

impl TerminalAttributes {
    /// Aucun attribut.
    pub const NONE: Self = Self(0);
    /// Gras (SGR 1).
    pub const BOLD: Self = Self(1);
    /// Atténué (SGR 2).
    pub const DIM: Self = Self(2);
    /// Italique (SGR 3).
    pub const ITALIC: Self = Self(4);
    /// Souligné (SGR 4).
    pub const UNDERLINE: Self = Self(8);
    /// Inverse vidéo (SGR 7).
    pub const INVERSE: Self = Self(16);

    /// Vrai si tous les attributs de `other` sont présents.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Vrai si aucun attribut n'est actif.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Valeur brute (codage bit à bit).
    pub const fn bits(self) -> u8 {
        self.0
    }
}

impl std::ops::BitOr for TerminalAttributes {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl std::ops::BitAnd for TerminalAttributes {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl std::ops::Not for TerminalAttributes {
    type Output = Self;

    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// Cellule du tampon d'écran : caractère + style SGR.
///
/// Équivalent du `readonly record struct TerminalCell.cs`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TerminalCell {
    /// Caractère affiché (jamais un demi-scalar UTF-16 : un `char` Rust).
    pub character: char,
    /// Couleur du texte.
    pub foreground: TerminalColor,
    /// Couleur de fond.
    pub background: TerminalColor,
    /// Attributs SGR (gras, italique, souligné, inverse…).
    pub attributes: TerminalAttributes,
}

impl TerminalCell {
    /// Cellule vide avec les couleurs par défaut (équivalent de `TerminalCell.Blank`).
    pub const BLANK: Self = Self {
        character: ' ',
        foreground: TerminalColor::Default,
        background: TerminalColor::Default,
        attributes: TerminalAttributes::NONE,
    };

    /// Construit une cellule (caractère + style).
    pub const fn new(
        character: char,
        foreground: TerminalColor,
        background: TerminalColor,
        attributes: TerminalAttributes,
    ) -> Self {
        Self {
            character,
            foreground,
            background,
            attributes,
        }
    }

    /// Même style avec un autre caractère (écriture dans le tampon).
    pub const fn with_char(self, character: char) -> Self {
        Self {
            character,
            foreground: self.foreground,
            background: self.background,
            attributes: self.attributes,
        }
    }

    /// Vrai si cellule sans rendu (espace, pas de fond, pas d'attribut
    /// inverse/souligné) — sert à rogner les espaces de fin de ligne.
    pub fn is_visually_empty(self) -> bool {
        self.character == ' '
            && self.background == TerminalColor::Default
            && (self.attributes & (TerminalAttributes::INVERSE | TerminalAttributes::UNDERLINE))
                .is_empty()
    }
}

impl Default for TerminalCell {
    fn default() -> Self {
        Self::BLANK
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_cellule_vide_est_espaces_et_defaut() {
        let cellule = TerminalCell::BLANK;
        assert_eq!(cellule.character, ' ');
        assert!(cellule.foreground.is_default());
        assert!(cellule.background.is_default());
        assert!(cellule.attributes.is_empty());
        assert!(cellule.is_visually_empty());
    }

    #[test]
    fn les_attributs_se_combinent_et_se_testent() {
        let attrs = TerminalAttributes::BOLD | TerminalAttributes::UNDERLINE;
        assert!(attrs.contains(TerminalAttributes::BOLD));
        assert!(attrs.contains(TerminalAttributes::UNDERLINE));
        assert!(!attrs.contains(TerminalAttributes::INVERSE));
        assert!(!attrs.is_empty());
        assert!((attrs & !TerminalAttributes::BOLD).contains(TerminalAttributes::UNDERLINE));
    }
}
