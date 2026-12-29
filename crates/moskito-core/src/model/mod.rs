//! Modèle de connexions — équivalent de `ConnectionInfo` / `ContainerInfo` /
//! `RootNodeInfo` (`src/mRemoteNG.Core/Connection/`, `Container/`, `Tree/Root/`).
//!
//! Un seul type [`NodeInfo`] porte toutes les propriétés (comme en C# où
//! `ContainerInfo` étend `ConnectionInfo`) ; un nœud avec enfants est un dossier,
//! la racine de l'arbre est un [`ConnectionTree`].

pub mod enums;
pub mod inheritance;
pub mod protocol;

pub use enums::*;
pub use inheritance::Inheritance;
pub use protocol::Protocol;

use uuid::Uuid;

use crate::error::CoreError;

/// Mot de passe maître par défaut des fichiers `confCons.xml`
/// (`RootNodeInfo.DefaultPassword`, « mR3m » côté mRemoteNG).
pub const MOT_DE_PASSE_DEFAUT: &str = "mR3m";

/// Nœud de l'arbre de connexions : connexion ou dossier (conteneur).
///
/// Les valeurs sont celles « propres » au nœud telles que lues dans le fichier.
/// La valeur **effective** tient compte de l'héritage dossier → connexion :
/// voir [`NodeInfo::valeur_effective`] et [`ConnectionTree::valeur_effective`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeInfo {
    // ----- Identité / présentation -----
    /// Attribut `Id` (identifiant constant, format `Guid` .NET).
    pub id: String,
    /// Attribut `Name`.
    pub name: String,
    /// Attribut `Type` (`Connection` ou `Container` pour un nœud de fichier).
    pub node_type: TreeNodeType,
    /// Attribut `Descr`.
    pub descr: String,
    /// Attribut `Icon`.
    pub icon: String,
    /// Attribut `Panel`.
    pub panel: String,
    /// Attribut `Color`.
    pub color: String,
    /// Attribut `TabColor`.
    pub tab_color: String,
    /// Attribut `ConnectionFrameColor`.
    pub connection_frame_color: ConnectionFrameColor,
    /// Attribut `Expanded` (dossiers).
    pub expanded: bool,
    /// Attribut `IsRootGroup` (dossiers).
    pub is_root_group: bool,

    // ----- Identifiants -----
    /// Attribut `Username`.
    pub username: String,
    /// Attribut `Domain`.
    pub domain: String,
    /// Attribut `Password` — conservé **déchiffré** en mémoire, jamais écrit en clair.
    pub password: String,
    /// Attribut `MoskitoCredential` : référence d'identifiant dans le coffre
    /// (jamais un secret). Lu et conservé ; le .NET le perd à la réécriture,
    /// Moskito Rust le préserve.
    pub moskito_credential: String,

    // ----- Cible / protocole -----
    /// Attribut `Hostname`.
    pub hostname: String,
    /// Attribut `Protocol`.
    pub protocol: Protocol,
    /// Attribut `Port`.
    pub port: i32,
    /// Attribut `PuttySession`.
    pub putty_session: String,
    /// Attribut `RdpVersion`.
    pub rdp_version: RdpVersion,
    /// Attribut `SSHTunnelConnectionName`.
    pub ssh_tunnel_connection_name: String,
    /// Attribut `OpeningCommand`.
    pub opening_command: String,
    /// Attribut `SSHOptions`.
    pub ssh_options: String,
    /// Attribut `ExtApp` (outil externe).
    pub ext_app: String,
    /// Attribut `UserViaAPI`.
    pub user_via_api: String,
    /// Attribut `ExternalCredentialProvider`.
    pub external_credential_provider: ExternalCredentialProvider,
    /// Attribut `ExternalAddressProvider`.
    pub external_address_provider: ExternalAddressProvider,
    /// Attribut `VaultOpenbaoMount`.
    pub vault_openbao_mount: String,
    /// Attribut `VaultOpenbaoRole`.
    pub vault_openbao_role: String,
    /// Attribut `VaultOpenbaoSecretEngine`.
    pub vault_openbao_secret_engine: VaultOpenbaoSecretEngine,
    /// Attribut `EC2InstanceId`.
    pub ec2_instance_id: String,
    /// Attribut `EC2Region`.
    pub ec2_region: String,

    // ----- Session RDP / terminal -----
    /// Attribut `ConnectToConsole`.
    pub use_console_session: bool,
    /// Attribut `UseCredSsp`.
    pub use_cred_ssp: bool,
    /// Attribut `UseRestrictedAdmin`.
    pub use_restricted_admin: bool,
    /// Attribut `UseRCG`.
    pub use_rcg: bool,
    /// Attribut `UseRedirectionServerName`.
    pub use_redirection_server_name: bool,
    /// Attribut `RenderingEngine`.
    pub rendering_engine: RenderingEngine,
    /// Attribut `TerminalBackend`.
    pub terminal_backend: TerminalBackend,
    /// Attribut `RDPAuthenticationLevel`.
    pub rdp_authentication_level: RdpAuthenticationLevel,
    /// Attribut `RDPMinutesToIdleTimeout`.
    pub rdp_minutes_to_idle_timeout: i32,
    /// Attribut `RDPAlertIdleTimeout`.
    pub rdp_alert_idle_timeout: bool,
    /// Attribut `LoadBalanceInfo`.
    pub load_balance_info: String,
    /// Attribut `Colors`.
    pub colors: RdpColors,
    /// Attribut `Resolution`.
    pub resolution: RdpResolution,
    /// Attribut `AutomaticResize`.
    pub automatic_resize: bool,
    /// Attribut `DisplayWallpaper`.
    pub display_wallpaper: bool,
    /// Attribut `DisplayThemes`.
    pub display_themes: bool,
    /// Attribut `EnableFontSmoothing`.
    pub enable_font_smoothing: bool,
    /// Attribut `EnableDesktopComposition`.
    pub enable_desktop_composition: bool,
    /// Attribut `DisableFullWindowDrag`.
    pub disable_full_window_drag: bool,
    /// Attribut `DisableMenuAnimations`.
    pub disable_menu_animations: bool,
    /// Attribut `DisableCursorShadow`.
    pub disable_cursor_shadow: bool,
    /// Attribut `DisableCursorBlinking`.
    pub disable_cursor_blinking: bool,
    /// Attribut `CacheBitmaps`.
    pub cache_bitmaps: bool,
    /// Attribut `StartProgram`.
    pub start_program: String,
    /// Attribut `StartProgramWorkDir`.
    pub start_program_workdir: String,

    // ----- Redirections RDP -----
    /// Attribut `RedirectDiskDrives`.
    pub redirect_disk_drives: RdpDiskDrives,
    /// Attribut `RedirectDiskDrivesCustom`.
    pub redirect_disk_drives_custom: String,
    /// Attribut `RedirectPorts`.
    pub redirect_ports: bool,
    /// Attribut `RedirectPrinters`.
    pub redirect_printers: bool,
    /// Attribut `RedirectClipboard`.
    pub redirect_clipboard: bool,
    /// Attribut `RedirectSmartCards`.
    pub redirect_smart_cards: bool,
    /// Attribut `RedirectSound`.
    pub redirect_sound: RdpSounds,
    /// Attribut `SoundQuality`.
    pub sound_quality: RdpSoundQuality,
    /// Attribut `RedirectAudioCapture`.
    pub redirect_audio_capture: bool,
    /// Attribut `RedirectKeys`.
    pub redirect_keys: bool,
    /// Attribut `RedirectWebAuthn`.
    pub redirect_web_authn: bool,

    // ----- Divers -----
    /// Attribut `Connected` (reprise de connexion à l'ouverture).
    pub connected: bool,
    /// Attribut `PreExtApp`.
    pub pre_ext_app: String,
    /// Attribut `PostExtApp`.
    pub post_ext_app: String,
    /// Attribut `MacAddress`.
    pub mac_address: String,
    /// Attribut `UserField`.
    pub user_field: String,
    /// Attribut `EnvironmentTags`.
    pub environment_tags: String,
    /// Attribut `Favorite`.
    pub favorite: bool,
    /// Attribut `VmId`.
    pub vm_id: String,
    /// Attribut `UseVmId`.
    pub use_vm_id: bool,
    /// Attribut `UseEnhancedMode`.
    pub use_enhanced_mode: bool,

    // ----- VNC -----
    /// Attribut `VNCCompression`.
    pub vnc_compression: VncCompression,
    /// Attribut `VNCEncoding`.
    pub vnc_encoding: VncEncoding,
    /// Attribut `VNCAuthMode`.
    pub vnc_auth_mode: VncAuthMode,
    /// Attribut `VNCProxyType`.
    pub vnc_proxy_type: VncProxyType,
    /// Attribut `VNCProxyIP`.
    pub vnc_proxy_ip: String,
    /// Attribut `VNCProxyPort`.
    pub vnc_proxy_port: i32,
    /// Attribut `VNCProxyUsername`.
    pub vnc_proxy_username: String,
    /// Attribut `VNCProxyPassword` — conservé déchiffré en mémoire.
    pub vnc_proxy_password: String,
    /// Attribut `VNCColors`.
    pub vnc_colors: VncColors,
    /// Attribut `VNCSmartSizeMode`.
    pub vnc_smart_size_mode: VncSmartSizeMode,
    /// Attribut `VNCViewOnly`.
    pub vnc_view_only: bool,

    // ----- Passerelle RDP -----
    /// Attribut `RDGatewayUsageMethod`.
    pub rd_gateway_usage_method: RdGatewayUsageMethod,
    /// Attribut `RDGatewayHostname`.
    pub rd_gateway_hostname: String,
    /// Attribut `RDGatewayUseConnectionCredentials`.
    pub rd_gateway_use_connection_credentials: RdGatewayUseConnectionCredentials,
    /// Attribut `RDGatewayExternalCredentialProvider`.
    pub rd_gateway_external_credential_provider: ExternalCredentialProvider,
    /// Attribut `RDGatewayUserViaAPI`.
    pub rd_gateway_user_via_api: String,
    /// Attribut `RDGatewayUsername`.
    pub rd_gateway_username: String,
    /// Attribut `RDGatewayPassword` — conservé déchiffré en mémoire.
    pub rd_gateway_password: String,
    /// Attribut `RDGatewayAccessToken` — conservé déchiffré en mémoire.
    pub rd_gateway_access_token: String,
    /// Attribut `RDGatewayDomain`.
    pub rd_gateway_domain: String,

    // ----- Structure -----
    /// Drapeaux d'héritage dossier → connexion.
    pub inheritance: Inheritance,
    /// Contenu de l'élément `PluginData` (données de plugins mRemoteNG), si présent.
    pub plugin_data: Option<String>,
    /// Enfants : vide = connexion, non vide = dossier.
    pub children: Vec<NodeInfo>,
    /// Attributs inconnus du modèle (passés tels quels à la réécriture).
    pub extra: Vec<(String, String)>,
}

impl Default for NodeInfo {
    /// Un nœud neuf aux valeurs par défaut (`Settings.ConDefault…` côté .NET).
    fn default() -> NodeInfo {
        NodeInfo {
            id: Uuid::new_v4().to_string(),
            name: String::new(),
            node_type: TreeNodeType::Connection,
            descr: String::new(),
            icon: String::new(),
            // La culture de l'interface est forcée en français (Program.Main) ;
            // le défaut .NET est la ressource localisée « Général ».
            panel: "Général".to_string(),
            color: String::new(),
            tab_color: String::new(),
            connection_frame_color: ConnectionFrameColor::None,
            expanded: true,
            is_root_group: false,
            username: String::new(),
            domain: String::new(),
            password: String::new(),
            moskito_credential: String::new(),
            hostname: String::new(),
            protocol: Protocol::RDP,
            port: 3389,
            putty_session: "Default Settings".to_string(),
            rdp_version: RdpVersion::Rdc10,
            ssh_tunnel_connection_name: String::new(),
            opening_command: String::new(),
            ssh_options: String::new(),
            ext_app: String::new(),
            user_via_api: String::new(),
            external_credential_provider: ExternalCredentialProvider::None,
            external_address_provider: ExternalAddressProvider::None,
            vault_openbao_mount: String::new(),
            vault_openbao_role: String::new(),
            vault_openbao_secret_engine: VaultOpenbaoSecretEngine::Kv,
            ec2_instance_id: String::new(),
            ec2_region: "eu-central-1".to_string(),
            use_console_session: false,
            use_cred_ssp: true,
            use_restricted_admin: false,
            use_rcg: false,
            use_redirection_server_name: false,
            rendering_engine: RenderingEngine::EdgeChromium,
            terminal_backend: TerminalBackend::PuttyNg,
            rdp_authentication_level: RdpAuthenticationLevel::WarnOnFailedAuth,
            rdp_minutes_to_idle_timeout: 0,
            rdp_alert_idle_timeout: false,
            load_balance_info: String::new(),
            colors: RdpColors::Colors16Bit,
            resolution: RdpResolution::SmartSize,
            automatic_resize: true,
            display_wallpaper: false,
            display_themes: false,
            enable_font_smoothing: false,
            enable_desktop_composition: false,
            disable_full_window_drag: false,
            disable_menu_animations: false,
            disable_cursor_shadow: false,
            disable_cursor_blinking: false,
            cache_bitmaps: false,
            start_program: String::new(),
            start_program_workdir: String::new(),
            redirect_disk_drives: RdpDiskDrives::None,
            redirect_disk_drives_custom: String::new(),
            redirect_ports: false,
            redirect_printers: false,
            redirect_clipboard: false,
            redirect_smart_cards: false,
            redirect_sound: RdpSounds::DoNotPlay,
            sound_quality: RdpSoundQuality::Dynamic,
            redirect_audio_capture: false,
            redirect_keys: false,
            redirect_web_authn: false,
            connected: false,
            pre_ext_app: String::new(),
            post_ext_app: String::new(),
            mac_address: String::new(),
            user_field: String::new(),
            environment_tags: String::new(),
            favorite: false,
            vm_id: String::new(),
            use_vm_id: false,
            use_enhanced_mode: false,
            vnc_compression: VncCompression::CompNone,
            vnc_encoding: VncEncoding::EncHextile,
            vnc_auth_mode: VncAuthMode::AuthVNC,
            vnc_proxy_type: VncProxyType::ProxyNone,
            vnc_proxy_ip: String::new(),
            vnc_proxy_port: 0,
            vnc_proxy_username: String::new(),
            vnc_proxy_password: String::new(),
            vnc_colors: VncColors::ColNormal,
            vnc_smart_size_mode: VncSmartSizeMode::SmartSAspect,
            vnc_view_only: false,
            rd_gateway_usage_method: RdGatewayUsageMethod::Never,
            rd_gateway_hostname: String::new(),
            rd_gateway_use_connection_credentials: RdGatewayUseConnectionCredentials::Yes,
            rd_gateway_external_credential_provider: ExternalCredentialProvider::None,
            rd_gateway_user_via_api: String::new(),
            rd_gateway_username: String::new(),
            rd_gateway_password: String::new(),
            rd_gateway_access_token: String::new(),
            rd_gateway_domain: String::new(),
            inheritance: Inheritance::new(),
            plugin_data: None,
            children: Vec::new(),
            extra: Vec::new(),
        }
    }
}

impl NodeInfo {
    /// Nœud de type dossier (conteneur).
    pub fn dossier(nom: &str) -> NodeInfo {
        NodeInfo {
            name: nom.to_string(),
            node_type: TreeNodeType::Container,
            ..NodeInfo::default()
        }
    }

    /// Nœud de type connexion.
    pub fn connexion(nom: &str) -> NodeInfo {
        NodeInfo {
            name: nom.to_string(),
            node_type: TreeNodeType::Connection,
            ..NodeInfo::default()
        }
    }

    /// Vrai si le nœud est un dossier (conteneur).
    pub fn est_dossier(&self) -> bool {
        self.node_type == TreeNodeType::Container && self.node_type != TreeNodeType::Connection
            || !self.children.is_empty()
    }

    /// Ajoute un enfant et renvoie une référence mutable dessus.
    pub fn ajouter_enfant(&mut self, enfant: NodeInfo) -> &mut NodeInfo {
        self.children.push(enfant);
        self.children.last_mut().expect("enfant venant d'être poussé")
    }

    /// Enfant direct portant ce nom (première occurrence).
    pub fn enfant(&self, nom: &str) -> Option<&NodeInfo> {
        self.children.iter().find(|n| n.name == nom)
    }

    /// Résout une valeur avec l'héritage dossier → connexion.
    ///
    /// `chemin` va de la **racine** (index 0) au **nœud courant** (dernier
    /// index), comme le fournit [`ConnectionTree::parcourir`]. La règle suit
    /// `ConnectionInfo.GetPropertyValue` : un nœud hérite du parent si son
    /// drapeau est actif **et** que son parent n'est pas la racine ; la valeur
    /// du parent est elle-même résolue ainsi.
    pub fn valeur_effective<'a, T: Copy>(
        chemin: &[&'a NodeInfo],
        valeur_propre: fn(&'a NodeInfo) -> T,
        drapeau: fn(&Inheritance) -> bool,
    ) -> T {
        // Parcours du nœud courant vers la racine : le premier ancêtre qui
        // n'hérite pas porte la valeur recherchée.
        for i in (0..chemin.len()).rev() {
            let noeud = chemin[i];
            // Le parent de chemin[i] est chemin[i-1] : il ne doit pas être la
            // racine pour que l'héritage s'applique (i >= 2).
            let herite = drapeau(&noeud.inheritance) && i >= 2;
            if !herite {
                return valeur_propre(noeud);
            }
        }
        // Inatteignable : la racine termine toujours la chaîne sans hériter.
        valeur_propre(chemin[0])
    }
}

/// Arbre de connexions : un nœud racine (`Connections`) et ses descendants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionTree {
    /// Nœud racine (équivalent `RootNodeInfo`, type `Root`).
    pub racine: NodeInfo,
    /// Mot de passe maître du fichier (clé de chiffrement des mots de passe).
    pub mot_de_passe_maitre: String,
}

impl Default for ConnectionTree {
    fn default() -> ConnectionTree {
        ConnectionTree {
            racine: NodeInfo {
                name: "Connections".to_string(),
                node_type: TreeNodeType::Root,
                port: 3389,
                ..NodeInfo::default()
            },
            mot_de_passe_maitre: MOT_DE_PASSE_DEFAUT.to_string(),
        }
    }
}

impl ConnectionTree {
    /// Nouvel arbre vide.
    pub fn nouveau() -> ConnectionTree {
        ConnectionTree::default()
    }

    /// Parcourt l'arbre en profondeur, en fournissant pour chaque nœud le
    /// chemin des ancêtres (racine en tête, nœud courant en queue).
    pub fn parcourir<'a, F>(&'a self, mut f: F)
    where
        F: FnMut(&'a NodeInfo, &[&'a NodeInfo]),
    {
        let mut chemin: Vec<&'a NodeInfo> = vec![&self.racine];
        f(&self.racine, &chemin);
        self.parcourir_enfants(&self.racine, &mut chemin, &mut f);
    }

    fn parcourir_enfants<'a, F>(
        &'a self,
        parent: &'a NodeInfo,
        chemin: &mut Vec<&'a NodeInfo>,
        f: &mut F,
    ) where
        F: FnMut(&'a NodeInfo, &[&'a NodeInfo]),
    {
        for enfant in &parent.children {
            chemin.push(enfant);
            f(enfant, chemin);
            self.parcourir_enfants(enfant, chemin, f);
            chemin.pop();
        }
    }

    /// Liste plate de tous les nœuds sauf la racine.
    pub fn noeuds(&self) -> Vec<&NodeInfo> {
        let mut liste = Vec::new();
        self.parcourir(|n, _| {
            if n.node_type != TreeNodeType::Root {
                liste.push(n);
            }
        });
        liste
    }

    /// Recherche un nœud par nom (première occurrence, profondeur d'abord).
    pub fn trouver(&self, nom: &str) -> Option<&NodeInfo> {
        let mut trouve = None;
        self.parcourir(|n, _| {
            if trouve.is_none() && n.name == nom {
                trouve = Some(n);
            }
        });
        trouve
    }

    /// Valeur effective d'un champ (héritage résolu) pour un nœud identifié par
    /// son chemin d'ancêtres fourni par [`ConnectionTree::parcourir`].
    pub fn valeur_effective<'a, T: Copy>(
        ancetres: &[&'a NodeInfo],
        valeur_propre: fn(&'a NodeInfo) -> T,
        drapeau: fn(&Inheritance) -> bool,
    ) -> T {
        NodeInfo::valeur_effective(ancetres, valeur_propre, drapeau)
    }
}

/// Parse un booléen XML insensible à la casse (« true »/« false », formes
/// .NET `True`/`False`), avec repli comme `XmlExtensions.GetAttributeAsBool`.
pub fn parse_bool(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case("true")
}

/// Parse un entier XML comme `XmlExtensions.GetAttributeAsInt` (repli 0).
pub fn parse_i32(value: &str) -> i32 {
    value.trim().parse::<i32>().unwrap_or(0)
}

/// Valide qu'une chaîne est un identifiant de nœud utilisable (non vide).
pub fn valide_id(id: &str) -> Result<(), CoreError> {
    if id.trim().is_empty() {
        return Err(CoreError::FichierIllisible("identifiant de nœud vide".to_string()));
    }
    Ok(())
}
