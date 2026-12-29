//! Énumérations de réglages sérialisées dans `confCons.xml`.
//!
//! Chaque variante porte exactement le nom du membre C# correspondant : la
//! valeur écrite dans l'attribut XML est le nom de la variante (comportement de
//! `XAttribute` + `Enum.ToString()` côté .NET). L'analyse est insensible à la
//! casse (`Enum.TryParse(value, true)`).
//!
//! Deux notions de défaut coexistent côté .NET et sont distinguées ici :
//! - le **défaut de propriété** (valeur d'un nœud neuf, `Settings.ConDefault…`) :
//!   c'est `Default::default()` ;
//! - le **repli de lecture** (`default(T)` de `GetAttributeAsEnum`, souvent le
//!   membre de valeur 0) : c'est le second argument de
//!   [`parse_with_default`](Self::parse_with_default), utilisé par le lecteur
//!   `confCons` quand l'attribut est absent ou illisible.

/// Déclare une énumération de réglage avec analyse insensible à la casse et
/// sérialisation sous forme de nom de variante (identique au membre C#).
macro_rules! enum_reglage {
    (
        $(#[$doc:meta])*
        $vis:vis enum $nom:ident {
            $($(#[$vdoc:meta])* $variante:ident = $valeur:expr),+ $(,)?
        }
        default = $defaut:ident;
    ) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        $vis enum $nom {
            $($(#[$vdoc])* $variante = $valeur,)+
        }

        impl $nom {
            /// Toutes les variantes, dans l'ordre de déclaration C#.
            pub const ALL: &'static [$nom] = &[$($nom::$variante),+];

            /// Nom écrit dans `confCons.xml`.
            pub fn as_str(self) -> &'static str {
                match self {
                    $($nom::$variante => stringify!($variante),)+
                }
            }

            /// Analyse insensible à la casse, avec repli sur `defaut`
            /// (comme `XmlExtensions.GetAttributeAsEnum`).
            pub fn parse_with_default(value: &str, defaut: $nom) -> $nom {
                let value = value.trim();
                $(
                    if stringify!($variante).eq_ignore_ascii_case(value) {
                        return $nom::$variante;
                    }
                )+
                defaut
            }

            /// Analyse insensible à la casse, avec repli sur le défaut de propriété.
            pub fn parse(value: &str) -> $nom {
                $nom::parse_with_default(value, $nom::$defaut)
            }
        }

        impl Default for $nom {
            fn default() -> $nom { $nom::$defaut }
        }

        impl std::fmt::Display for $nom {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

enum_reglage! {
    /// Type d'un nœud de l'arbre (`TreeNodeType`).
    pub enum TreeNodeType {
        None = 0,
        Root = 1,
        Container = 2,
        Connection = 3,
        PuttyRoot = 4,
        PuttySession = 5,
    }
    default = Connection;
}

enum_reglage! {
    /// Couleur de cadre de la connexion (`ConnectionFrameColor`).
    pub enum ConnectionFrameColor {
        None = 0,
        Red = 1,
        Yellow = 2,
        Green = 3,
        Blue = 4,
        Purple = 5,
    }
    default = None;
}

enum_reglage! {
    /// Version du client RDP (`RdpVersion`). Écrit en minuscules par le .NET
    /// (`ToString().ToLowerInvariant()`), analysé insensiblement à la casse.
    ///
    /// Défaut de propriété : `Rdc10` ; repli de lecture : `Highest`.
    pub enum RdpVersion {
        Rdc6 = 0,
        Rdc7 = 1,
        Rdc8 = 2,
        Rdc9 = 3,
        Rdc10 = 4,
        Rdc11 = 5,
        Highest = 1000,
    }
    default = Rdc10;
}

enum_reglage! {
    /// Profondeur de couleur RDP (`RDPColors`).
    ///
    /// Défaut de propriété : `Colors16Bit` ; repli de lecture du .NET :
    /// `default(T)` = 0, qui ne correspond à aucun membre (approximé par
    /// `Colors256`, la plus petite valeur).
    pub enum RdpColors {
        Colors256 = 8,
        Colors15Bit = 15,
        Colors16Bit = 16,
        Colors24Bit = 24,
        Colors32Bit = 32,
    }
    default = Colors16Bit;
}

enum_reglage! {
    /// Résolution RDP (`RDPResolutions`).
    pub enum RdpResolution {
        SmartSize = 0,
        FitToWindow = 1,
        Fullscreen = 2,
    }
    default = SmartSize;
}

enum_reglage! {
    /// Redirection du son RDP (`RDPSounds`).
    ///
    /// Défaut de propriété : `DoNotPlay` ; repli de lecture : `BringToThisComputer`.
    pub enum RdpSounds {
        BringToThisComputer = 0,
        LeaveAtRemoteComputer = 1,
        DoNotPlay = 2,
    }
    default = DoNotPlay;
}

enum_reglage! {
    /// Qualité du son RDP (`RDPSoundQuality`).
    pub enum RdpSoundQuality {
        Dynamic = 0,
        Medium = 1,
        High = 2,
    }
    default = Dynamic;
}

enum_reglage! {
    /// Redirection des disques RDP (`RDPDiskDrives`).
    pub enum RdpDiskDrives {
        None = 0,
        Local = 1,
        All = 2,
        Custom = 3,
    }
    default = None;
}

enum_reglage! {
    /// Niveau d'authentification RDP (`AuthenticationLevel`).
    ///
    /// Défaut de propriété : `WarnOnFailedAuth` ; repli de lecture : `NoAuth`.
    pub enum RdpAuthenticationLevel {
        NoAuth = 0,
        AuthRequired = 1,
        WarnOnFailedAuth = 2,
    }
    default = WarnOnFailedAuth;
}

enum_reglage! {
    /// Mode d'usage de la passerelle RDP (`RDGatewayUsageMethod`).
    pub enum RdGatewayUsageMethod {
        Never = 0,
        Always = 1,
        Detect = 2,
    }
    default = Never;
}

enum_reglage! {
    /// Identifiants passés à la passerelle RDP (`RDGatewayUseConnectionCredentials`).
    ///
    /// Défaut de propriété : `Yes` ; repli de lecture : `No`.
    pub enum RdGatewayUseConnectionCredentials {
        No = 0,
        Yes = 1,
        SmartCard = 2,
        ExternalCredentialProvider = 3,
        AccessToken = 4,
    }
    default = Yes;
}

enum_reglage! {
    /// Moteur de rendu web (`HTTPBase.RenderingEngine`).
    ///
    /// Défaut de propriété : `EdgeChromium` ; repli de lecture : `IE`.
    pub enum RenderingEngine {
        IE = 1,
        EdgeChromium = 2,
    }
    default = EdgeChromium;
}

enum_reglage! {
    /// Backend de terminal SSH (`TerminalBackend`).
    pub enum TerminalBackend {
        PuttyNg = 0,
        WindowsTerminal = 1,
    }
    default = PuttyNg;
}

enum_reglage! {
    /// Fournisseur d'identifiants externe (`ExternalCredentialProvider`).
    pub enum ExternalCredentialProvider {
        None = 0,
        DelineaSecretServer = 1,
        ClickstudiosPasswordState = 2,
        OnePassword = 3,
        VaultOpenbao = 4,
    }
    default = None;
}

enum_reglage! {
    /// Fournisseur d'adresse externe (`ExternalAddressProvider`).
    pub enum ExternalAddressProvider {
        None = 0,
        AmazonWebServices = 1,
    }
    default = None;
}

enum_reglage! {
    /// Moteur de secrets OpenBao/Vault (`VaultOpenbaoSecretEngine`).
    pub enum VaultOpenbaoSecretEngine {
        Kv = 0,
        LdapDynamic = 1,
        LdapStatic = 2,
        SSHOTP = 3,
    }
    default = Kv;
}

enum_reglage! {
    /// Compression VNC (`ProtocolVNC.Compression`).
    ///
    /// Défaut de propriété : `CompNone` ; repli de lecture : `Comp0`.
    pub enum VncCompression {
        CompNone = 99,
        Comp0 = 0,
        Comp1 = 1,
        Comp2 = 2,
        Comp3 = 3,
        Comp4 = 4,
        Comp5 = 5,
        Comp6 = 6,
        Comp7 = 7,
        Comp8 = 8,
        Comp9 = 9,
    }
    default = CompNone;
}

enum_reglage! {
    /// Encodage VNC (`ProtocolVNC.Encoding`).
    ///
    /// Défaut de propriété : `EncHextile` ; repli de lecture : `EncRaw`.
    pub enum VncEncoding {
        EncRaw = 0,
        EncRRE = 1,
        EncCorre = 2,
        EncHextile = 3,
        EncZlib = 4,
        EncTight = 5,
        EncZLibHex = 6,
        EncZRLE = 7,
    }
    default = EncHextile;
}

enum_reglage! {
    /// Mode d'authentification VNC (`ProtocolVNC.AuthMode`).
    pub enum VncAuthMode {
        AuthVNC = 0,
        AuthWin = 1,
    }
    default = AuthVNC;
}

enum_reglage! {
    /// Type de proxy VNC (`ProtocolVNC.ProxyType`).
    pub enum VncProxyType {
        ProxyNone = 0,
        ProxyHTTP = 1,
        ProxySocks5 = 2,
        ProxyUltra = 3,
    }
    default = ProxyNone;
}

enum_reglage! {
    /// Couleurs VNC (`ProtocolVNC.Colors`).
    pub enum VncColors {
        ColNormal = 0,
        Col8Bit = 1,
    }
    default = ColNormal;
}

enum_reglage! {
    /// Mode « taille intelligente » VNC (`ProtocolVNC.SmartSizeMode`).
    ///
    /// Défaut de propriété : `SmartSAspect` ; repli de lecture : `SmartSNo`.
    pub enum VncSmartSizeMode {
        SmartSNo = 0,
        SmartSFree = 1,
        SmartSAspect = 2,
    }
    default = SmartSAspect;
}
