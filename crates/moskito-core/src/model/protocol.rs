//! Énumération des protocoles de connexion supportés.

use std::fmt;

/// Protocoles de connexion (compatibilité confCons.xml mRemoteNG).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Protocol {
    /// Remote Desktop Protocol (Microsoft).
    #[default]
    RDP,
    /// Virtual Network Computing.
    VNC,
    /// SSH version 1 (obsolète).
    SSH1,
    /// SSH version 2.
    SSH2,
    /// Telnet.
    Telnet,
    /// Rlogin (BSD).
    Rlogin,
    /// Connexion RAW (brut).
    RAW,
    /// HTTP.
    HTTP,
    /// HTTPS.
    HTTPS,
    /// PowerShell Remote.
    PowerShell,
    /// Apple Remote Desktop.
    ARD,
    /// Terminal (shell local).
    Terminal,
    /// Windows Subsystem for Linux.
    WSL,
    /// AnyDesk.
    AnyDesk,
    /// Application interne.
    IntApp,
    /// Prise de main à distance (type RustDesk).
    TakeControl,
}

impl Protocol {
    /// Tous les protocoles supportés.
    pub const ALL: [Protocol; 16] = [
        Protocol::RDP,
        Protocol::VNC,
        Protocol::SSH1,
        Protocol::SSH2,
        Protocol::Telnet,
        Protocol::Rlogin,
        Protocol::RAW,
        Protocol::HTTP,
        Protocol::HTTPS,
        Protocol::PowerShell,
        Protocol::ARD,
        Protocol::Terminal,
        Protocol::WSL,
        Protocol::AnyDesk,
        Protocol::IntApp,
        Protocol::TakeControl,
    ];

    /// Nom du protocole (pour l'affichage).
    pub fn as_str(self) -> &'static str {
        match self {
            Protocol::RDP => "RDP",
            Protocol::VNC => "VNC",
            Protocol::SSH1 => "SSH1",
            Protocol::SSH2 => "SSH2",
            Protocol::Telnet => "Telnet",
            Protocol::Rlogin => "Rlogin",
            Protocol::RAW => "RAW",
            Protocol::HTTP => "HTTP",
            Protocol::HTTPS => "HTTPS",
            Protocol::PowerShell => "PowerShell",
            Protocol::ARD => "ARD",
            Protocol::Terminal => "Terminal",
            Protocol::WSL => "WSL",
            Protocol::AnyDesk => "AnyDesk",
            Protocol::IntApp => "IntApp",
            Protocol::TakeControl => "Take Control",
        }
    }

    /// Parse un nom de protocole.
    pub fn parse(value: &str) -> Option<Protocol> {
        Protocol::ALL
            .iter()
            .find(|p| p.as_str().eq_ignore_ascii_case(value))
            .copied()
    }

    /// Libellé court affiché dans l'interface (« SSH », « WEB »…).
    pub fn libelle(self) -> &'static str {
        match self {
            Protocol::SSH1 | Protocol::SSH2 => "SSH",
            Protocol::HTTP | Protocol::HTTPS => "WEB",
            Protocol::Telnet => "TELNET",
            Protocol::TakeControl => "TAKE CONTROL",
            autre => autre.as_str(),
        }
    }

    /// Protocole désigné par un libellé d'interface ou un nom confCons.
    ///
    /// « WEB » couvre deux protocoles : le port 443 signifie HTTPS.
    pub fn depuis_libelle(libelle: &str, port: i32) -> Option<Protocol> {
        let libelle = libelle.trim();
        if libelle.eq_ignore_ascii_case("SSH") {
            Some(Protocol::SSH2)
        } else if libelle.eq_ignore_ascii_case("WEB") {
            Some(if port == 443 { Protocol::HTTPS } else { Protocol::HTTP })
        } else {
            Protocol::parse(libelle)
        }
    }

    /// Parse avec une valeur par défaut.
    pub fn parse_with_default(value: &str, defaut: Protocol) -> Protocol {
        Protocol::parse(value).unwrap_or(defaut)
    }

    /// Vrai pour les protocoles que l'application sait ouvrir. Les autres
    /// restent lus et écrits tels quels (compatibilité confCons).
    pub fn est_pris_en_charge(self) -> bool {
        matches!(self, Protocol::RDP | Protocol::SSH1 | Protocol::SSH2 | Protocol::Telnet)
    }

    /// Port par défaut du protocole.
    pub fn default_port(self) -> u16 {
        match self {
            Protocol::RDP => 3389,
            Protocol::VNC => 5900,
            Protocol::ARD => 5900,
            Protocol::SSH1 | Protocol::SSH2 | Protocol::Terminal => 22,
            Protocol::Telnet | Protocol::RAW => 23,
            Protocol::Rlogin => 513,
            Protocol::HTTP => 80,
            Protocol::HTTPS => 443,
            Protocol::PowerShell => 5985,
            Protocol::TakeControl => 21114,
            Protocol::WSL | Protocol::AnyDesk | Protocol::IntApp => 0,
        }
    }
}

impl fmt::Display for Protocol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn take_control_est_dans_all() {
        assert!(Protocol::ALL.contains(&Protocol::TakeControl));
    }

    #[test]
    fn take_control_as_str() {
        assert_eq!(Protocol::TakeControl.as_str(), "Take Control");
    }

    #[test]
    fn take_control_default_port() {
        assert_eq!(Protocol::TakeControl.default_port(), 21114);
    }

    #[test]
    fn take_control_parse() {
        assert_eq!(Protocol::parse("Take Control"), Some(Protocol::TakeControl));
        assert_eq!(Protocol::parse("take control"), Some(Protocol::TakeControl));
        assert_eq!(Protocol::parse("TAKE CONTROL"), Some(Protocol::TakeControl));
    }

    #[test]
    fn take_control_display() {
        assert_eq!(Protocol::TakeControl.to_string(), "Take Control");
    }

    #[test]
    fn tous_les_protocoles_ont_un_nom() {
        for protocol in Protocol::ALL {
            assert!(!protocol.as_str().is_empty());
        }
    }

    #[test]
    fn parse_with_default_take_control() {
        assert_eq!(
            Protocol::parse_with_default("Take Control", Protocol::RDP),
            Protocol::TakeControl
        );
        assert_eq!(
            Protocol::parse_with_default("Inconnu", Protocol::RDP),
            Protocol::RDP
        );
    }

    /// Régression : « SSH » et « WEB » n'étaient pas reconnus, et la connexion
    /// créée retombait en RDP.
    #[test]
    fn chaque_libelle_d_interface_est_reconnu() {
        for (libelle, port, attendu) in [
            ("RDP", 3389, Protocol::RDP),
            ("SSH", 22, Protocol::SSH2),
            ("TELNET", 23, Protocol::Telnet),
            ("WEB", 80, Protocol::HTTP),
            ("WEB", 443, Protocol::HTTPS),
            ("VNC", 5900, Protocol::VNC),
            ("TAKE CONTROL", 21114, Protocol::TakeControl),
        ] {
            assert_eq!(Protocol::depuis_libelle(libelle, port), Some(attendu));
            assert_eq!(attendu.libelle(), libelle);
        }
        for p in Protocol::ALL {
            assert!(Protocol::depuis_libelle(p.libelle(), p.default_port().into()).is_some());
        }
    }
}
