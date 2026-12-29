//! Drapeaux d'héritage dossier → connexion — équivalent de
//! `ConnectionInfoInheritance` (`src/mRemoteNG.Core/Connection/ConnectionInfoInheritance.cs`).
//!
//! Un drapeau actif signifie que la valeur de la propriété est **héritée du
//! parent** (récursivement) plutôt que propre au nœud. La résolution exacte est
//! dans [`crate::model::NodeInfo::valeur_resolue`].
//!
//! L'ordre des champs est aussi l'ordre d'écriture des attributs `Inherit…`
//! dans `confCons.xml` (sérialiseurs .NET 2.8/2.9).

/// Déclare les drapeaux d'héritage avec leurs noms d'attributs XML.
macro_rules! drapeaux_heritage {
    ($($champ:ident => $attribut:literal),+ $(,)?) => {
        /// Drapeaux d'héritage d'un nœud (un par propriété héritable).
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct Inheritance {
            $(pub $champ: bool,)+
        }

        impl Inheritance {
            /// Tous les drapeaux à `false` (comportement par défaut).
            pub fn new() -> Inheritance {
                Inheritance { $($champ: false),+ }
            }

            /// Active tous les drapeaux (ancien attribut `Inherit="True"` des
            /// fichiers d'avant la v1.3, voir `TurnOnInheritanceCompletely`).
            pub fn tout_activer(&mut self) {
                $(self.$champ = true;)+
            }

            /// Vrai si au moins un drapeau est actif.
            pub fn au_moins_un_actif(&self) -> bool {
                $(self.$champ ||)+ false
            }

            /// Nom d'attribut XML (avec le préfixe « Inherit ») → état du drapeau.
            pub fn est_actif(&self, attribut_sans_prefixe: &str) -> bool {
                match attribut_sans_prefixe {
                    $($attribut => self.$champ,)+
                    _ => false,
                }
            }

            /// Règle un drapeau à partir du nom d'attribut sans le préfixe « Inherit ».
            pub fn definir(&mut self, attribut_sans_prefixe: &str, valeur: bool) {
                match attribut_sans_prefixe {
                    $($attribut => self.$champ = valeur,)+
                    _ => {}
                }
            }

            /// Noms d'attributs (sans préfixe) dans l'ordre d'écriture .NET.
            pub const ORDRE_ECRITURE: &'static [&'static str] = &[$($attribut),+];
        }

        impl Default for Inheritance {
            fn default() -> Inheritance { Inheritance::new() }
        }
    };
}

drapeaux_heritage! {
    cache_bitmaps => "CacheBitmaps",
    colors => "Colors",
    description => "Description",
    display_themes => "DisplayThemes",
    display_wallpaper => "DisplayWallpaper",
    enable_font_smoothing => "EnableFontSmoothing",
    enable_desktop_composition => "EnableDesktopComposition",
    disable_full_window_drag => "DisableFullWindowDrag",
    disable_menu_animations => "DisableMenuAnimations",
    disable_cursor_shadow => "DisableCursorShadow",
    disable_cursor_blinking => "DisableCursorBlinking",
    domain => "Domain",
    icon => "Icon",
    panel => "Panel",
    tab_color => "TabColor",
    connection_frame_color => "ConnectionFrameColor",
    password => "Password",
    port => "Port",
    protocol => "Protocol",
    rdp_version => "RdpVersion",
    ssh_tunnel_connection_name => "SSHTunnelConnectionName",
    opening_command => "OpeningCommand",
    ssh_options => "SSHOptions",
    putty_session => "PuttySession",
    redirect_disk_drives => "RedirectDiskDrives",
    redirect_disk_drives_custom => "RedirectDiskDrivesCustom",
    redirect_keys => "RedirectKeys",
    redirect_ports => "RedirectPorts",
    redirect_printers => "RedirectPrinters",
    redirect_clipboard => "RedirectClipboard",
    redirect_smart_cards => "RedirectSmartCards",
    redirect_sound => "RedirectSound",
    sound_quality => "SoundQuality",
    redirect_audio_capture => "RedirectAudioCapture",
    resolution => "Resolution",
    automatic_resize => "AutomaticResize",
    use_console_session => "UseConsoleSession",
    use_cred_ssp => "UseCredSsp",
    rendering_engine => "RenderingEngine",
    username => "Username",
    rdp_authentication_level => "RDPAuthenticationLevel",
    rdp_minutes_to_idle_timeout => "RDPMinutesToIdleTimeout",
    rdp_alert_idle_timeout => "RDPAlertIdleTimeout",
    load_balance_info => "LoadBalanceInfo",
    pre_ext_app => "PreExtApp",
    post_ext_app => "PostExtApp",
    mac_address => "MacAddress",
    user_field => "UserField",
    environment_tags => "EnvironmentTags",
    favorite => "Favorite",
    ext_app => "ExtApp",
    vnc_compression => "VNCCompression",
    vnc_encoding => "VNCEncoding",
    vnc_auth_mode => "VNCAuthMode",
    vnc_proxy_type => "VNCProxyType",
    vnc_proxy_ip => "VNCProxyIP",
    vnc_proxy_port => "VNCProxyPort",
    vnc_proxy_username => "VNCProxyUsername",
    vnc_proxy_password => "VNCProxyPassword",
    vnc_colors => "VNCColors",
    vnc_smart_size_mode => "VNCSmartSizeMode",
    vnc_view_only => "VNCViewOnly",
    rd_gateway_usage_method => "RDGatewayUsageMethod",
    rd_gateway_hostname => "RDGatewayHostname",
    rd_gateway_use_connection_credentials => "RDGatewayUseConnectionCredentials",
    rd_gateway_username => "RDGatewayUsername",
    rd_gateway_password => "RDGatewayPassword",
    rd_gateway_access_token => "RDGatewayAccessToken",
    rd_gateway_domain => "RDGatewayDomain",
    rd_gateway_external_credential_provider => "RDGatewayExternalCredentialProvider",
    rd_gateway_user_via_api => "RDGatewayUserViaAPI",
    vm_id => "VmId",
    use_vm_id => "UseVmId",
    use_enhanced_mode => "UseEnhancedMode",
    external_credential_provider => "ExternalCredentialProvider",
    user_via_api => "UserViaAPI",
    use_rcg => "UseRCG",
    use_restricted_admin => "UseRestrictedAdmin",
    use_redirection_server_name => "UseRedirectionServerName",
    terminal_backend => "TerminalBackend",
    color => "Color",
    redirect_web_authn => "RedirectWebAuthn",
}
