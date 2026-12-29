//! Encodage des caractères d'un serveur SSH (l'émulateur parle UTF-8).

/// Encodage choisi pour une connexion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Encodage {
    #[default]
    Utf8,
    Latin1,
    Latin9,
    Ascii,
}

/// Les huit caractères qui distinguent ISO-8859-15 d'ISO-8859-1.
const LATIN9: [(u8, char); 8] = [
    (0xA4, '€'), (0xA6, 'Š'), (0xA8, 'š'), (0xB4, 'Ž'),
    (0xB8, 'ž'), (0xBC, 'Œ'), (0xBD, 'œ'), (0xBE, 'Ÿ'),
];

impl Encodage {
    pub fn depuis(libelle: &str) -> Self {
        match libelle {
            "ISO-8859-1" => Self::Latin1,
            "ISO-8859-15" => Self::Latin9,
            "ASCII" => Self::Ascii,
            _ => Self::Utf8,
        }
    }

    /// Octets du serveur → UTF-8.
    pub fn decoder(self, octets: Vec<u8>) -> Vec<u8> {
        if self == Self::Utf8 {
            return octets;
        }
        let texte: String = octets
            .into_iter()
            .map(|o| match self {
                Self::Ascii if o > 0x7F => '?',
                Self::Latin9 => LATIN9
                    .iter()
                    .find(|(code, _)| *code == o)
                    .map_or(o as char, |(_, c)| *c),
                _ => o as char,
            })
            .collect();
        texte.into_bytes()
    }

    /// Saisie UTF-8 → octets attendus par le serveur.
    pub fn encoder(self, saisie: Vec<u8>) -> Vec<u8> {
        if self == Self::Utf8 {
            return saisie;
        }
        String::from_utf8_lossy(&saisie)
            .chars()
            .map(|c| match self {
                _ if c.is_ascii() => c as u8,
                Self::Ascii => b'?',
                Self::Latin9 => match LATIN9.iter().find(|(_, l)| *l == c) {
                    Some((code, _)) => *code,
                    None if LATIN9.iter().any(|(code, _)| u32::from(*code) == u32::from(c)) => b'?',
                    None => u8::try_from(u32::from(c)).unwrap_or(b'?'),
                },
                _ => u8::try_from(u32::from(c)).unwrap_or(b'?'),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::Encodage;

    #[test]
    fn accents_et_euro_dans_les_deux_sens() {
        let latin9 = Encodage::depuis("ISO-8859-15");
        assert_eq!(latin9.decoder(vec![b'e', 0xE9, 0xA4]), "eé€".as_bytes());
        assert_eq!(latin9.encoder("é€".as_bytes().to_vec()), vec![0xE9, 0xA4]);
        assert_eq!(Encodage::Latin1.encoder("é€".as_bytes().to_vec()), vec![0xE9, b'?']);
        assert_eq!(Encodage::Ascii.decoder(vec![0xE9]), b"?");
    }
}
