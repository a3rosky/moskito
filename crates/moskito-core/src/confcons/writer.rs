//! Écriture de `confCons.xml` (mRemoteNG v2.9, clair ou chiffré).
//!
//! Équivalent de `XmlConnectionSerializerFactory` +
//! `XmlConnectionNodeSerializer29` + `XmlConnectionsDocumentEncryptor`
//! (`src/mRemoteNG.Core/Config/Serializers/ConnectionSerializers/Xml/`) :
//! même ordre d'attributs, mêmes formes de valeurs (booléens minuscules,
//! noms de membres d'énumération), mêmes règles d'héritage — les valeurs
//! écrites sont les valeurs **effectives** (héritage résolu), comme les getters
//! .NET utilisés par le sérialiseur.

use crate::crypto::aead;
use crate::error::CoreError;
use crate::model::{
    ConnectionTree, Inheritance, NodeInfo, TreeNodeType, MOT_DE_PASSE_DEFAUT,
};

use super::reader::PourvoyeurCrypto;

/// Options d'écriture d'un fichier `confCons.xml`.
#[derive(Debug, Clone)]
pub struct OptionsEcriture {
    /// Chiffre le corps entier du fichier (attribut `FullFileEncryption`).
    pub chiffrement_fichier_complet: bool,
    /// Itérations PBKDF2 (attribut `KdfIterations`).
    pub iterations_kdf: u32,
}

impl Default for OptionsEcriture {
    fn default() -> OptionsEcriture {
        OptionsEcriture {
            chiffrement_fichier_complet: false,
            iterations_kdf: aead::ITERATIONS_KDF_DEFAUT,
        }
    }
}

/// Écrit l'arbre au format v2.9 (le seul produit par Moskito .NET aujourd'hui).
pub fn ecrire(arbre: &ConnectionTree, options: &OptionsEcriture) -> Result<String, CoreError> {
    let mot_de_passe = &arbre.mot_de_passe_maitre;
    if mot_de_passe.is_empty() {
        return Err(CoreError::MotDePasseVide);
    }
    let pourvoyeur = PourvoyeurCrypto::Aead {
        mot_de_passe: mot_de_passe.clone(),
        iterations: options.iterations_kdf,
    };

    // Corps : nœuds enfants de la racine, indentés de 4 espaces.
    let mut corps = String::new();
    let mut ancetres: Vec<&NodeInfo> = vec![&arbre.racine];
    for enfant in &arbre.racine.children {
        ecrire_noeud(enfant, &mut ancetres, 1, &pourvoyeur, &mut corps)?;
    }

    // Attribut Protected : marqueur de protection chiffré (« ThisIsProtected »
    // si un mot de passe maître est posé, sinon « ThisIsNotProtected »).
    let marqueur = if mot_de_passe == MOT_DE_PASSE_DEFAUT {
        "ThisIsNotProtected"
    } else {
        "ThisIsProtected"
    };
    let protege = pourvoyeur.chiffrer(marqueur)?;

    let mut sortie = String::new();
    sortie.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    sortie.push_str("<mrng:Connections xmlns:mrng=\"http://mremoteng.org\"");
    attribut(&mut sortie, "Name", &arbre.racine.name);
    attribut(&mut sortie, "Export", "false");
    attribut(&mut sortie, "EncryptionEngine", "AES");
    attribut(&mut sortie, "BlockCipherMode", "GCM");
    attribut(&mut sortie, "KdfIterations", &options.iterations_kdf.to_string());
    attribut(
        &mut sortie,
        "FullFileEncryption",
        if options.chiffrement_fichier_complet {
            "true"
        } else {
            "false"
        },
    );
    attribut(&mut sortie, "Protected", &protege);
    attribut(&mut sortie, "ConfVersion", "2.9");

    if options.chiffrement_fichier_complet {
        // Le corps entier est remplacé par son chiffrement (texte de la racine).
        let chiffre = pourvoyeur.chiffrer(&corps)?;
        sortie.push('>');
        sortie.push_str(&chiffre);
        sortie.push_str("</mrng:Connections>");
    } else {
        sortie.push_str(">\n");
        sortie.push_str(&corps);
        sortie.push_str("</mrng:Connections>");
    }
    Ok(sortie)
}

/// Écrit un nœud (et ses enfants) avec indentation.
fn ecrire_noeud<'a>(
    noeud: &'a NodeInfo,
    ancetres: &mut Vec<&'a NodeInfo>,
    niveau: usize,
    pourvoyeur: &PourvoyeurCrypto,
    sortie: &mut String,
) -> Result<(), CoreError> {
    ancetres.push(noeud);
    let indentation = "    ".repeat(niveau);
    sortie.push_str(&indentation);

    let est_dossier = noeud.node_type == TreeNodeType::Container;
    let avec_enfants = !noeud.children.is_empty() || noeud.plugin_data.is_some();

    // ----- Attributs (ordre canonique du sérialiseur .NET 2.9) -----
    sortie.push_str("<Node");
    let eff_str =
        |champ: fn(&NodeInfo) -> &str, drapeau: Option<fn(&Inheritance) -> bool>| -> String {
            match drapeau {
                Some(d) => NodeInfo::valeur_effective(ancetres, champ, d).to_string(),
                None => champ(noeud).to_string(),
            }
        };
    let eff_bool = |champ: fn(&NodeInfo) -> bool, drapeau: Option<fn(&Inheritance) -> bool>| -> bool {
        match drapeau {
            Some(d) => NodeInfo::valeur_effective(ancetres, champ, d),
            None => champ(noeud),
        }
    };
    let eff_i32 =
        |champ: fn(&NodeInfo) -> i32, drapeau: Option<fn(&Inheritance) -> bool>| -> i32 {
            match drapeau {
                Some(d) => NodeInfo::valeur_effective(ancetres, champ, d),
                None => champ(noeud),
            }
        };

    attribut(sortie, "Name", &eff_str(|n| n.name.as_str(), None));
    attribut(sortie, "VmId", &eff_str(|n| n.vm_id.as_str(), Some(|h| h.vm_id)));
    attribut(sortie, "UseVmId", bool_str(eff_bool(|n| n.use_vm_id, Some(|h| h.use_vm_id))));
    attribut(
        sortie,
        "UseEnhancedMode",
        bool_str(eff_bool(|n| n.use_enhanced_mode, Some(|h| h.use_enhanced_mode))),
    );
    attribut(
        sortie,
        "Type",
        if est_dossier {
            "Container"
        } else {
            "Connection"
        },
    );
    if est_dossier {
        attribut(sortie, "Expanded", bool_str(noeud.expanded));
        attribut(sortie, "IsRootGroup", bool_str(noeud.is_root_group));
    }
    attribut(sortie, "Descr", &eff_str(|n| n.descr.as_str(), Some(|h| h.description)));
    attribut(sortie, "Icon", &eff_str(|n| n.icon.as_str(), Some(|h| h.icon)));
    attribut(sortie, "Panel", &eff_str(|n| n.panel.as_str(), Some(|h| h.panel)));
    attribut(sortie, "TabColor", &eff_str(|n| n.tab_color.as_str(), Some(|h| h.tab_color)));
    attribut(
        sortie,
        "ConnectionFrameColor",
        NodeInfo::valeur_effective(
            ancetres,
            |n| n.connection_frame_color,
            |h| h.connection_frame_color,
        )
        .as_str(),
    );
    attribut(sortie, "Id", &noeud.id);

    attribut(sortie, "Username", &eff_str(|n| n.username.as_str(), Some(|h| h.username)));
    attribut(sortie, "Domain", &eff_str(|n| n.domain.as_str(), Some(|h| h.domain)));

    // Le champ Password est écrit vide quand il est hérité (règle du
    // sérialiseur 2.8/2.9) ; sinon il est chiffré avec le mot de passe maître.
    let password = if noeud.inheritance.password {
        String::new()
    } else {
        pourvoyeur.chiffrer(&eff_str(|n| n.password.as_str(), Some(|h| h.password)))?
    };
    attribut(sortie, "Password", &password);

    attribut(sortie, "Hostname", &eff_str(|n| n.hostname.as_str(), None));
    attribut(
        sortie,
        "Protocol",
        NodeInfo::valeur_effective(ancetres, |n| n.protocol, |h| h.protocol)
            .as_str(),
    );
    attribut(
        sortie,
        "RdpVersion",
        &NodeInfo::valeur_effective(ancetres, |n| n.rdp_version, |h| h.rdp_version)
            .as_str()
            .to_lowercase(),
    );
    attribut(
        sortie,
        "SSHTunnelConnectionName",
        &eff_str(|n| n.ssh_tunnel_connection_name.as_str(), Some(|h| h.ssh_tunnel_connection_name)),
    );
    attribut(
        sortie,
        "OpeningCommand",
        &eff_str(|n| n.opening_command.as_str(), Some(|h| h.opening_command)),
    );
    attribut(sortie, "SSHOptions", &eff_str(|n| n.ssh_options.as_str(), Some(|h| h.ssh_options)));
    attribut(
        sortie,
        "PuttySession",
        &eff_str(|n| n.putty_session.as_str(), Some(|h| h.putty_session)),
    );
    attribut(sortie, "Port", &eff_i32(|n| n.port, Some(|h| h.port)).to_string());
    attribut(
        sortie,
        "ConnectToConsole",
        bool_str(eff_bool(|n| n.use_console_session, Some(|h| h.use_console_session))),
    );
    attribut(
        sortie,
        "UseCredSsp",
        bool_str(eff_bool(|n| n.use_cred_ssp, Some(|h| h.use_cred_ssp))),
    );
    attribut(
        sortie,
        "RenderingEngine",
        NodeInfo::valeur_effective(ancetres, |n| n.rendering_engine, |h| h.rendering_engine)
            .as_str(),
    );
    attribut(
        sortie,
        "RDPAuthenticationLevel",
        NodeInfo::valeur_effective(
            ancetres,
            |n| n.rdp_authentication_level,
            |h| h.rdp_authentication_level,
        )
        .as_str(),
    );
    attribut(
        sortie,
        "RDPMinutesToIdleTimeout",
        &eff_i32(|n| n.rdp_minutes_to_idle_timeout, Some(|h| h.rdp_minutes_to_idle_timeout))
            .to_string(),
    );
    attribut(
        sortie,
        "RDPAlertIdleTimeout",
        bool_str(eff_bool(|n| n.rdp_alert_idle_timeout, Some(|h| h.rdp_alert_idle_timeout))),
    );
    attribut(
        sortie,
        "LoadBalanceInfo",
        &eff_str(|n| n.load_balance_info.as_str(), Some(|h| h.load_balance_info)),
    );
    attribut(
        sortie,
        "Colors",
        NodeInfo::valeur_effective(ancetres, |n| n.colors, |h| h.colors)
            .as_str(),
    );
    attribut(
        sortie,
        "Resolution",
        NodeInfo::valeur_effective(ancetres, |n| n.resolution, |h| h.resolution)
            .as_str(),
    );
    attribut(
        sortie,
        "AutomaticResize",
        bool_str(eff_bool(|n| n.automatic_resize, Some(|h| h.automatic_resize))),
    );
    attribut(
        sortie,
        "DisplayWallpaper",
        bool_str(eff_bool(|n| n.display_wallpaper, Some(|h| h.display_wallpaper))),
    );
    attribut(
        sortie,
        "DisplayThemes",
        bool_str(eff_bool(|n| n.display_themes, Some(|h| h.display_themes))),
    );
    attribut(
        sortie,
        "EnableFontSmoothing",
        bool_str(eff_bool(|n| n.enable_font_smoothing, Some(|h| h.enable_font_smoothing))),
    );
    attribut(
        sortie,
        "EnableDesktopComposition",
        bool_str(eff_bool(
            |n| n.enable_desktop_composition,
            Some(|h| h.enable_desktop_composition),
        )),
    );
    attribut(
        sortie,
        "DisableFullWindowDrag",
        bool_str(eff_bool(|n| n.disable_full_window_drag, Some(|h| h.disable_full_window_drag))),
    );
    attribut(
        sortie,
        "DisableMenuAnimations",
        bool_str(eff_bool(|n| n.disable_menu_animations, Some(|h| h.disable_menu_animations))),
    );
    attribut(
        sortie,
        "DisableCursorShadow",
        bool_str(eff_bool(|n| n.disable_cursor_shadow, Some(|h| h.disable_cursor_shadow))),
    );
    attribut(
        sortie,
        "DisableCursorBlinking",
        bool_str(eff_bool(|n| n.disable_cursor_blinking, Some(|h| h.disable_cursor_blinking))),
    );
    attribut(
        sortie,
        "CacheBitmaps",
        bool_str(eff_bool(|n| n.cache_bitmaps, Some(|h| h.cache_bitmaps))),
    );
    attribut(
        sortie,
        "RedirectDiskDrives",
        NodeInfo::valeur_effective(ancetres, |n| n.redirect_disk_drives, |h| h.redirect_disk_drives)
            .as_str(),
    );
    attribut(
        sortie,
        "RedirectDiskDrivesCustom",
        &eff_str(|n| n.redirect_disk_drives_custom.as_str(), Some(|h| h.redirect_disk_drives_custom)),
    );
    attribut(
        sortie,
        "RedirectPorts",
        bool_str(eff_bool(|n| n.redirect_ports, Some(|h| h.redirect_ports))),
    );
    attribut(
        sortie,
        "RedirectPrinters",
        bool_str(eff_bool(|n| n.redirect_printers, Some(|h| h.redirect_printers))),
    );
    attribut(
        sortie,
        "RedirectClipboard",
        bool_str(eff_bool(|n| n.redirect_clipboard, Some(|h| h.redirect_clipboard))),
    );
    attribut(
        sortie,
        "RedirectSmartCards",
        bool_str(eff_bool(|n| n.redirect_smart_cards, Some(|h| h.redirect_smart_cards))),
    );
    attribut(
        sortie,
        "RedirectSound",
        NodeInfo::valeur_effective(ancetres, |n| n.redirect_sound, |h| h.redirect_sound)
            .as_str(),
    );
    attribut(
        sortie,
        "SoundQuality",
        NodeInfo::valeur_effective(ancetres, |n| n.sound_quality, |h| h.sound_quality)
            .as_str(),
    );
    attribut(
        sortie,
        "RedirectAudioCapture",
        bool_str(eff_bool(|n| n.redirect_audio_capture, Some(|h| h.redirect_audio_capture))),
    );
    attribut(
        sortie,
        "RedirectKeys",
        bool_str(eff_bool(|n| n.redirect_keys, Some(|h| h.redirect_keys))),
    );
    attribut(sortie, "Connected", bool_str(noeud.connected));
    attribut(
        sortie,
        "PreExtApp",
        &eff_str(|n| n.pre_ext_app.as_str(), Some(|h| h.pre_ext_app)),
    );
    attribut(
        sortie,
        "PostExtApp",
        &eff_str(|n| n.post_ext_app.as_str(), Some(|h| h.post_ext_app)),
    );
    attribut(sortie, "MacAddress", &eff_str(|n| n.mac_address.as_str(), Some(|h| h.mac_address)));
    attribut(sortie, "UserField", &eff_str(|n| n.user_field.as_str(), Some(|h| h.user_field)));
    attribut(
        sortie,
        "EnvironmentTags",
        &eff_str(|n| n.environment_tags.as_str(), Some(|h| h.environment_tags)),
    );
    attribut(sortie, "Favorite", bool_str(eff_bool(|n| n.favorite, Some(|h| h.favorite))));
    attribut(sortie, "ExtApp", &eff_str(|n| n.ext_app.as_str(), Some(|h| h.ext_app)));
    // StartProgram/StartProgramWorkDir n'ont pas de drapeau d'héritage côté .NET.
    attribut(sortie, "StartProgram", &eff_str(|n| n.start_program.as_str(), None));
    attribut(sortie, "StartProgramWorkDir", &eff_str(|n| n.start_program_workdir.as_str(), None));
    attribut(
        sortie,
        "VNCCompression",
        NodeInfo::valeur_effective(ancetres, |n| n.vnc_compression, |h| h.vnc_compression)
            .as_str(),
    );
    attribut(
        sortie,
        "VNCEncoding",
        NodeInfo::valeur_effective(ancetres, |n| n.vnc_encoding, |h| h.vnc_encoding)
            .as_str(),
    );
    attribut(
        sortie,
        "VNCAuthMode",
        NodeInfo::valeur_effective(ancetres, |n| n.vnc_auth_mode, |h| h.vnc_auth_mode)
            .as_str(),
    );
    attribut(
        sortie,
        "VNCProxyType",
        NodeInfo::valeur_effective(ancetres, |n| n.vnc_proxy_type, |h| h.vnc_proxy_type)
            .as_str(),
    );
    attribut(sortie, "VNCProxyIP", &eff_str(|n| n.vnc_proxy_ip.as_str(), Some(|h| h.vnc_proxy_ip)));
    attribut(
        sortie,
        "VNCProxyPort",
        &eff_i32(|n| n.vnc_proxy_port, Some(|h| h.vnc_proxy_port)).to_string(),
    );
    attribut(
        sortie,
        "VNCProxyUsername",
        &eff_str(|n| n.vnc_proxy_username.as_str(), Some(|h| h.vnc_proxy_username)),
    );
    let vnc_proxy_password =
        pourvoyeur.chiffrer(&eff_str(|n| n.vnc_proxy_password.as_str(), Some(|h| h.vnc_proxy_password)))?;
    attribut(sortie, "VNCProxyPassword", &vnc_proxy_password);
    attribut(
        sortie,
        "VNCColors",
        NodeInfo::valeur_effective(ancetres, |n| n.vnc_colors, |h| h.vnc_colors)
            .as_str(),
    );
    attribut(
        sortie,
        "VNCSmartSizeMode",
        NodeInfo::valeur_effective(ancetres, |n| n.vnc_smart_size_mode, |h| h.vnc_smart_size_mode)
            .as_str(),
    );
    attribut(sortie, "VNCViewOnly", bool_str(eff_bool(|n| n.vnc_view_only, Some(|h| h.vnc_view_only))));
    attribut(
        sortie,
        "RDGatewayUsageMethod",
        NodeInfo::valeur_effective(ancetres, |n| n.rd_gateway_usage_method, |h| h.rd_gateway_usage_method)
            .as_str(),
    );
    attribut(
        sortie,
        "RDGatewayHostname",
        &eff_str(|n| n.rd_gateway_hostname.as_str(), Some(|h| h.rd_gateway_hostname)),
    );
    attribut(
        sortie,
        "RDGatewayUseConnectionCredentials",
        NodeInfo::valeur_effective(
            ancetres,
            |n| n.rd_gateway_use_connection_credentials,
            |h| h.rd_gateway_use_connection_credentials,
        )
        .as_str(),
    );
    attribut(
        sortie,
        "RDGatewayExternalCredentialProvider",
        NodeInfo::valeur_effective(
            ancetres,
            |n| n.rd_gateway_external_credential_provider,
            |h| h.rd_gateway_external_credential_provider,
        )
        .as_str(),
    );
    attribut(
        sortie,
        "RDGatewayUserViaAPI",
        &eff_str(|n| n.rd_gateway_user_via_api.as_str(), Some(|h| h.rd_gateway_user_via_api)),
    );
    attribut(
        sortie,
        "RDGatewayUsername",
        &eff_str(|n| n.rd_gateway_username.as_str(), Some(|h| h.rd_gateway_username)),
    );
    let rd_gateway_password =
        pourvoyeur.chiffrer(&eff_str(|n| n.rd_gateway_password.as_str(), Some(|h| h.rd_gateway_password)))?;
    attribut(sortie, "RDGatewayPassword", &rd_gateway_password);
    let rd_gateway_access_token = pourvoyeur.chiffrer(&eff_str(
        |n| n.rd_gateway_access_token.as_str(),
        Some(|h| h.rd_gateway_access_token),
    ))?;
    attribut(sortie, "RDGatewayAccessToken", &rd_gateway_access_token);
    attribut(
        sortie,
        "RDGatewayDomain",
        &eff_str(|n| n.rd_gateway_domain.as_str(), Some(|h| h.rd_gateway_domain)),
    );
    attribut(sortie, "UseRCG", bool_str(eff_bool(|n| n.use_rcg, Some(|h| h.use_rcg))));
    attribut(
        sortie,
        "UseRestrictedAdmin",
        bool_str(eff_bool(|n| n.use_restricted_admin, Some(|h| h.use_restricted_admin))),
    );
    attribut(
        sortie,
        "UseRedirectionServerName",
        bool_str(eff_bool(|n| n.use_redirection_server_name, Some(|h| h.use_redirection_server_name))),
    );
    attribut(sortie, "UserViaAPI", &eff_str(|n| n.user_via_api.as_str(), Some(|h| h.user_via_api)));
    // EC2InstanceId/EC2Region ne sont pas héritables côté .NET.
    attribut(sortie, "EC2InstanceId", &eff_str(|n| n.ec2_instance_id.as_str(), None));
    attribut(sortie, "EC2Region", &eff_str(|n| n.ec2_region.as_str(), None));
    attribut(
        sortie,
        "ExternalCredentialProvider",
        NodeInfo::valeur_effective(
            ancetres,
            |n| n.external_credential_provider,
            |h| h.external_credential_provider,
        )
        .as_str(),
    );
    // ExternalAddressProvider n'est pas héritable côté .NET (pas d'attribut
    // InheritExternalAddressProvider) : valeur propre.
    attribut(
        sortie,
        "ExternalAddressProvider",
        noeud.external_address_provider.as_str(),
    );
    // VaultOpenbao* ne sont pas héritables côté .NET.
    attribut(sortie, "VaultOpenbaoMount", &eff_str(|n| n.vault_openbao_mount.as_str(), None));
    attribut(sortie, "VaultOpenbaoRole", &eff_str(|n| n.vault_openbao_role.as_str(), None));
    attribut(
        sortie,
        "VaultOpenbaoSecretEngine",
        noeud.vault_openbao_secret_engine.as_str(),
    );
    attribut(
        sortie,
        "TerminalBackend",
        NodeInfo::valeur_effective(ancetres, |n| n.terminal_backend, |h| h.terminal_backend)
            .as_str(),
    );
    attribut(sortie, "Color", &eff_str(|n| n.color.as_str(), Some(|h| h.color)));
    attribut(
        sortie,
        "RedirectWebAuthn",
        bool_str(eff_bool(|n| n.redirect_web_authn, Some(|h| h.redirect_web_authn))),
    );

    // ----- Héritage : seuls les drapeaux actifs sont écrits (règle 2.8/2.9) -----
    for nom in Inheritance::ORDRE_ECRITURE {
        if noeud.inheritance.est_actif(nom) {
            attribut(sortie, &format!("Inherit{nom}"), "true");
        }
    }

    // ----- Spécificités Moskito, puis attributs inconnus (pass-through) -----
    if !noeud.moskito_credential.is_empty() {
        attribut(sortie, "MoskitoCredential", &noeud.moskito_credential);
    }
    for (cle, valeur) in &noeud.extra {
        attribut(sortie, cle, valeur);
    }

    if avec_enfants {
        sortie.push_str(">\n");
        if let Some(plugin) = &noeud.plugin_data {
            sortie.push_str(&"    ".repeat(niveau + 1));
            sortie.push_str("<PluginData>");
            sortie.push_str(&echappement_texte(plugin));
            sortie.push_str("</PluginData>\n");
        }
        for enfant in &noeud.children {
            ecrire_noeud(enfant, ancetres, niveau + 1, pourvoyeur, sortie)?;
        }
        sortie.push_str(&indentation);
        sortie.push_str("</Node>\n");
    } else {
        sortie.push_str(" />\n");
    }

    ancetres.pop();
    Ok(())
}

/// Écrit un attribut XML ` nom="valeur"` (échappement identique à `XmlWriter`).
fn attribut(sortie: &mut String, nom: &str, valeur: &str) {
    sortie.push(' ');
    sortie.push_str(nom);
    sortie.push_str("=\"");
    sortie.push_str(&echappement_attribut(valeur));
    sortie.push('"');
}

/// Booléen XML en minuscules (comme `XmlConvert.ToString(bool)`).
fn bool_str(valeur: bool) -> &'static str {
    if valeur {
        "true"
    } else {
        "false"
    }
}

/// Échappement de valeur d'attribut (comme l'encodeur XML de .NET).
fn echappement_attribut(valeur: &str) -> String {
    let mut sortie = String::with_capacity(valeur.len());
    for c in valeur.chars() {
        match c {
            '&' => sortie.push_str("&amp;"),
            '<' => sortie.push_str("&lt;"),
            '"' => sortie.push_str("&quot;"),
            '\t' => sortie.push_str("&#x9;"),
            '\n' => sortie.push_str("&#xA;"),
            '\r' => sortie.push_str("&#xD;"),
            _ => sortie.push(c),
        }
    }
    sortie
}

/// Échappement de texte (contenu de `PluginData`).
fn echappement_texte(valeur: &str) -> String {
    let mut sortie = String::with_capacity(valeur.len());
    for c in valeur.chars() {
        match c {
            '&' => sortie.push_str("&amp;"),
            '<' => sortie.push_str("&lt;"),
            '>' => sortie.push_str("&gt;"),
            _ => sortie.push(c),
        }
    }
    sortie
}
