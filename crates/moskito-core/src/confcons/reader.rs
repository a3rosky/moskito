//! Lecture de `confCons.xml` (mRemoteNG v2.5 → v2.9, clair ou chiffré).
//!
//! Équivalent de `XmlConnectionsDeserializer` + `XmlConnectionsDecryptor`
//! (`src/mRemoteNG.Core/Config/Serializers/`) avec les mêmes règles de
//! versionnage de champs et le même repli sur valeurs par défaut.

use std::collections::HashSet;

use quick_xml::events::Event;
use quick_xml::Reader;

use crate::crypto::{aead, legacy};
use crate::error::CoreError;
use crate::model::{
    parse_bool, parse_i32, ConnectionTree, ConnectionFrameColor, ExternalAddressProvider,
    ExternalCredentialProvider, Inheritance, NodeInfo, Protocol, RdpAuthenticationLevel, RdpColors,
    RdpDiskDrives, RdpResolution, RdpSounds, RdpSoundQuality, RdpVersion, RdGatewayUsageMethod,
    RdGatewayUseConnectionCredentials, RenderingEngine, TerminalBackend, TreeNodeType,
    VaultOpenbaoSecretEngine, VncAuthMode, VncColors, VncCompression, VncEncoding, VncProxyType,
    VncSmartSizeMode, MOT_DE_PASSE_DEFAUT,
};

/// Version maximale de format acceptée (écrite par le sérialiseur .NET 2.9).
pub const VERSION_MAX: f64 = 2.9;
/// Version minimale de format acceptée.
pub const VERSION_MIN: f64 = 2.5;

/// Mots acceptés dans l'attribut `Protected` après déchiffrement
/// (chaînes `ThisIsProtected` / `ThisIsNotProtected` de mRemoteNG).
const MARQUEURS_PROTEGE: [&str; 2] = ["ThisIsProtected", "ThisIsNotProtected"];

/// Pourvoyeur de chiffrement pour un champ ou un document.
pub enum PourvoyeurCrypto {
    /// v2.5 et précédents : AES-128-CBC, clé MD5.
    Legacy { mot_de_passe: String },
    /// v2.6+ : AES-GCM, clé PBKDF2 (itérations du fichier).
    Aead { mot_de_passe: String, iterations: u32 },
}

impl PourvoyeurCrypto {
    /// Chiffre une valeur (mots de passe de champs).
    pub fn chiffrer(&self, clair: &str) -> Result<String, CoreError> {
        match self {
            PourvoyeurCrypto::Legacy { mot_de_passe } => legacy::chiffrer(clair, mot_de_passe),
            PourvoyeurCrypto::Aead { mot_de_passe, iterations } => {
                aead::chiffrer(clair, mot_de_passe, *iterations)
            }
        }
    }

    /// Déchiffre une valeur ; les champs illisibles sont conservés tels quels
    /// (comportement `DecryptSafe` du désérialiseur .NET).
    pub fn dechiffrer_prudent(&self, chiffre: &str) -> String {
        if chiffre.is_empty() {
            return String::new();
        }
        match self {
            PourvoyeurCrypto::Legacy { mot_de_passe } => legacy::dechiffrer(chiffre, mot_de_passe),
            PourvoyeurCrypto::Aead { mot_de_passe, iterations } => {
                aead::dechiffrer(chiffre, mot_de_passe, *iterations)
            }
        }
        .unwrap_or_else(|_| chiffre.to_string())
    }
}

/// Attributs d'un élément XML, normalisés en texte.
struct Attributs {
    valeurs: Vec<(String, String)>,
    connus: HashSet<String>,
}

impl Attributs {
    fn nouvelle() -> Attributs {
        Attributs {
            valeurs: Vec::new(),
            connus: HashSet::new(),
        }
    }

    fn ajouter(&mut self, nom: String, valeur: String) {
        self.valeurs.push((nom, valeur));
    }

    fn texte(&self, nom: &str) -> Option<&str> {
        self.valeurs
            .iter()
            .find(|(cle, _)| cle == nom)
            .map(|(_, v)| v.as_str())
    }

    /// Dernière occurrence : Moskito a écrit certains attributs deux fois, sa
    /// valeur par défaut d'abord, puis celle reçue du fichier d'origine.
    fn dernier(&self, nom: &str) -> Option<&str> {
        self.valeurs
            .iter()
            .rev()
            .find(|(cle, _)| cle == nom)
            .map(|(_, v)| v.as_str())
    }

    /// Attribut texte avec repli chaîne vide (comme `GetAttributeAsString`).
    fn s(&self, nom: &str) -> String {
        self.texte(nom).unwrap_or("").to_string()
    }

    /// Attribut booléen insensible à la casse (comme `GetAttributeAsBool`).
    fn b(&self, nom: &str) -> bool {
        self.texte(nom).map(parse_bool).unwrap_or(false)
    }

    /// Attribut entier (comme `GetAttributeAsInt`, repli 0).
    fn i(&self, nom: &str) -> i32 {
        self.texte(nom).map(parse_i32).unwrap_or(0)
    }

    /// Marque un attribut comme consommé (le reste part dans les « extras »).
    fn consommer(&mut self, nom: &str) {
        self.connus.insert(nom.to_string());
    }
}

/// Lit un fichier `confCons.xml` (v2.5 → v2.9) et construit l'arbre.
///
/// `mot_de_passe` est le mot de passe maître ; [`MOT_DE_PASSE_DEFAUT`] convient
/// pour un fichier non protégé. Une erreur [`CoreError::MotDePasseIncorrect`]
/// signale un mauvais mot de passe.
pub fn lire(contenu: &str, mot_de_passe: &str) -> Result<ConnectionTree, CoreError> {
    // 1) Chiffré fichier complet « legacy » (anciennes versions) : le contenu
    //    ne commence pas par une déclaration XML.
    let contenu = contenu.trim_start();
    let contenu_owned;
    let contenu: &str = if contenu.starts_with("<?xml") || contenu.starts_with('<') {
        contenu
    } else {
        let dechiffre = dechiffrer_document_legacy(contenu, mot_de_passe)?;
        contenu_owned = dechiffre;
        contenu_owned.trim_start()
    };

    // 2) Racine + attributs de métadonnées.
    let (mut racine_attrs, texte_interne) = extraire_racine(contenu)?;
    let version = lire_version(&racine_attrs)?;

    // 3) Crypto du fichier : le mot de passe retenu est celui qui authentifie
    //    le fichier (comme `RootNodeInfo.PasswordString` côté .NET).
    let mot_de_passe_retenu = authentifier(&racine_attrs, mot_de_passe, version)?;
    let pourvoyeur = if version < 2.6 {
        PourvoyeurCrypto::Legacy {
            mot_de_passe: mot_de_passe_retenu.clone(),
        }
    } else {
        let iterations = match racine_attrs.texte("KdfIterations") {
            Some(v) if !v.trim().is_empty() => parse_i32(v).max(1) as u32,
            _ => aead::ITERATIONS_KDF_DEFAUT,
        };
        let engine = racine_attrs.s("EncryptionEngine");
        let mode = racine_attrs.s("BlockCipherMode");
        if !engine.is_empty() && !engine.eq_ignore_ascii_case("AES") {
            return Err(CoreError::ChiffrementNonPriseEnCharge(format!(
                "moteur {engine} (seul AES est implémenté en Rust)"
            )));
        }
        if !mode.is_empty() && !mode.eq_ignore_ascii_case("GCM") {
            return Err(CoreError::ChiffrementNonPriseEnCharge(format!(
                "mode {mode} (seul GCM est implémenté en Rust)"
            )));
        }
        PourvoyeurCrypto::Aead {
            mot_de_passe: mot_de_passe_retenu.clone(),
            iterations,
        }
    };

    // 4) Corps des nœuds : directement, ou après déchiffrement fichier complet.
    let corps_dechiffre;
    let corps: &str = if version >= 2.6 && racine_attrs.b("FullFileEncryption") {
        let iterations = match &pourvoyeur {
            PourvoyeurCrypto::Aead { iterations, .. } => *iterations,
            PourvoyeurCrypto::Legacy { .. } => aead::ITERATIONS_KDF_DEFAUT,
        };
        corps_dechiffre = aead::dechiffrer(texte_interne.trim(), &mot_de_passe_retenu, iterations)
            .map_err(|_| CoreError::MotDePasseIncorrect)?;
        &corps_dechiffre
    } else {
        texte_interne
    };

    // 5) Nœuds.
    let mut vus: HashSet<String> = HashSet::new();
    let enfants = parser_noeuds(corps, version, &pourvoyeur, &mut vus)?;

    let mut racine = NodeInfo {
        name: racine_attrs.s("Name").trim().to_string(),
        node_type: TreeNodeType::Root,
        ..NodeInfo::default()
    };
    racine_attrs.consommer("Name");
    racine.extra = extras_racine(&racine_attrs);
    racine.children = enfants;

    Ok(ConnectionTree {
        racine,
        mot_de_passe_maitre: mot_de_passe_retenu,
    })
}

/// Déchiffrement « fichier complet » des anciennes versions (AES-CBC/MD5).
fn dechiffrer_document_legacy(contenu: &str, mot_de_passe: &str) -> Result<String, CoreError> {
    legacy::dechiffrer(contenu, mot_de_passe)
        .or_else(|_| legacy::dechiffrer(contenu, MOT_DE_PASSE_DEFAUT))
        .map_err(|_| CoreError::MotDePasseIncorrect)
}

/// Extrait les attributs de l'élément racine et son contenu interne.
fn extraire_racine(contenu: &str) -> Result<(Attributs, &str), CoreError> {
    let mut reader = Reader::from_str(contenu);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();
    loop {
        match reader
            .read_event_into(&mut buf)
            .map_err(|e| CoreError::FichierIllisible(format!("XML : {e}")))?
        {
            Event::Start(e) | Event::Empty(e) => {
                let nom = nom_local(&e);
                if nom != "Connections" {
                    return Err(CoreError::FichierIllisible(format!(
                        "élément racine « {nom} » inattendu (« Connections » attendu)"
                    )));
                }
                let mut attrs = Attributs::nouvelle();
                for attr in e.attributes().with_checks(false) {
                    let attr = attr.map_err(|e| CoreError::FichierIllisible(format!("attribut : {e}")))?;
                    let cle = nom_attribut(&attr);
                    let valeur = attr
                        .unescape_value()
                        .map_err(|e| CoreError::FichierIllisible(format!("attribut : {e}")))?
                        .to_string();
                    attrs.ajouter(cle, valeur);
                }
                // Contenu interne : tout ce qui suit la balise ouvrante.
                let position = reader.buffer_position() as usize;
                let fin = contenu.rfind("</").unwrap_or(contenu.len());
                return Ok((attrs, &contenu[position..fin]));
            }
            Event::Decl(_) | Event::Comment(_) | Event::Text(_) | Event::CData(_) => {}
            Event::Eof => {
                return Err(CoreError::FichierIllisible(
                    "élément racine « Connections » introuvable".to_string(),
                ))
            }
            _ => {}
        }
        buf.clear();
    }
}

/// Lit et valide l'attribut `ConfVersion`.
fn lire_version(attrs: &Attributs) -> Result<f64, CoreError> {
    let brut = match attrs.texte("ConfVersion") {
        Some(v) => v.trim().replace(',', "."),
        None => {
            return Err(CoreError::FichierIllisible(
                "attribut ConfVersion absent".to_string(),
            ))
        }
    };
    let version: f64 = brut
        .parse()
        .map_err(|_| CoreError::FichierIllisible(format!("ConfVersion illisible : {brut}")))?;
    if version > VERSION_MAX {
        return Err(CoreError::VersionNonPriseEnCharge(format!(
            "version {version} supérieure à {VERSION_MAX}"
        )));
    }
    if version < VERSION_MIN {
        return Err(CoreError::VersionNonPriseEnCharge(format!(
            "version {version} inférieure à {VERSION_MIN} (seules les v2.5 à v2.9 sont prises en charge)"
        )));
    }
    Ok(version)
}

/// Vérifie l'attribut `Protected` et renvoie le mot de passe maître retenu
/// (celui qui a réussi, comme `RootNodeInfo.PasswordString` mis à jour côté .NET).
fn authentifier(attrs: &Attributs, mot_de_passe: &str, version: f64) -> Result<String, CoreError> {
    let protege = match attrs.texte("Protected") {
        Some(v) if !v.is_empty() => v,
        _ => return Ok(mot_de_passe.to_string()),
    };

    let candidats: [&str; 2] = if mot_de_passe == MOT_DE_PASSE_DEFAUT {
        [mot_de_passe, mot_de_passe]
    } else {
        // Comportement .NET : un fichier non protégé est chiffré avec le mot de
        // passe par défaut, quel que soit le mot de passe fourni.
        [mot_de_passe, MOT_DE_PASSE_DEFAUT]
    };

    for candidat in candidats {
        let clair = if version < 2.6 {
            legacy::dechiffrer(protege, candidat)
        } else {
            let iterations = match attrs.texte("KdfIterations") {
                Some(v) if !v.trim().is_empty() => parse_i32(v).max(1) as u32,
                _ => aead::ITERATIONS_KDF_DEFAUT,
            };
            aead::dechiffrer(protege, candidat, iterations)
        };
        if let Ok(clair) = clair {
            if MARQUEURS_PROTEGE.contains(&clair.as_str()) {
                return Ok(candidat.to_string());
            }
        }
    }
    Err(CoreError::MotDePasseIncorrect)
}

/// Attributs racine non consommés (préservés à la réécriture).
fn extras_racine(attrs: &Attributs) -> Vec<(String, String)> {
    let connus = [
        "Name",
        "Export",
        "EncryptionEngine",
        "BlockCipherMode",
        "KdfIterations",
        "FullFileEncryption",
        "Protected",
        "ConfVersion",
    ];
    attrs
        .valeurs
        .iter()
        .filter(|(cle, _)| !connus.contains(&cle.as_str()))
        .cloned()
        .collect()
}

/// Parse la liste des nœuds `<Node>` d'un fragment XML.
fn parser_noeuds(
    fragment: &str,
    version: f64,
    pourvoyeur: &PourvoyeurCrypto,
    vus: &mut HashSet<String>,
) -> Result<Vec<NodeInfo>, CoreError> {
    let mut reader = Reader::from_str(fragment);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut pile: Vec<NodeInfo> = Vec::new();
    let mut racine: Vec<NodeInfo> = Vec::new();
    let mut plugin_data: Option<String> = None;
    let mut dans_plugin_data = false;

    loop {
        match reader
            .read_event_into(&mut buf)
            .map_err(|e| CoreError::FichierIllisible(format!("XML : {e}")))?
        {
            Event::Start(e) => {
                let nom = nom_local(&e);
                if nom == "Node" {
                    let attrs = lire_attributs(&e)?;
                    let mut noeud = construire_noeud(attrs, version, pourvoyeur, vus)?;
                    noeud.node_type = noeud_type(&noeud);
                    pile.push(noeud);
                } else if nom == "PluginData" {
                    dans_plugin_data = true;
                    plugin_data = Some(String::new());
                }
            }
            Event::Empty(e) => {
                let nom = nom_local(&e);
                if nom == "Node" {
                    let attrs = lire_attributs(&e)?;
                    let mut noeud = construire_noeud(attrs, version, pourvoyeur, vus)?;
                    noeud.node_type = noeud_type(&noeud);
                    ajouter_fils(&mut pile, &mut racine, noeud);
                }
            }
            Event::Text(e) => {
                if dans_plugin_data {
                    if let Some(texte) = plugin_data.as_mut() {
                        texte.push_str(&e.unescape().unwrap_or_default());
                    }
                }
            }
            Event::CData(e) => {
                if dans_plugin_data {
                    if let Some(texte) = plugin_data.as_mut() {
                        texte.push_str(&String::from_utf8_lossy(&e.into_inner()));
                    }
                }
            }
            Event::End(e) => {
                let nom = nom_depuis(e.name().as_ref());
                if nom == "PluginData" {
                    dans_plugin_data = false;
                    if let Some(noeud) = pile.last_mut() {
                        let donnees = plugin_data.take().unwrap_or_default();
                        if !donnees.is_empty() {
                            noeud.plugin_data = Some(donnees);
                        }
                    }
                } else if nom == "Node" {
                    if let Some(noeud) = pile.pop() {
                        ajouter_fils(&mut pile, &mut racine, noeud);
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }

    if !pile.is_empty() {
        return Err(CoreError::FichierIllisible(
            "nœud(s) non fermé(s) dans le fichier".to_string(),
        ));
    }
    Ok(racine)
}

fn ajouter_fils(pile: &mut [NodeInfo], racine: &mut Vec<NodeInfo>, noeud: NodeInfo) {
    match pile.last_mut() {
        Some(parent) => parent.children.push(noeud),
        None => racine.push(noeud),
    }
}

fn noeud_type(noeud: &NodeInfo) -> TreeNodeType {
    if noeud.node_type == TreeNodeType::Container {
        TreeNodeType::Container
    } else {
        TreeNodeType::Connection
    }
}

fn lire_attributs(e: &quick_xml::events::BytesStart<'_>) -> Result<Attributs, CoreError> {
    let mut attrs = Attributs::nouvelle();
    for attr in e.attributes().with_checks(false) {
        let attr = attr.map_err(|e| CoreError::FichierIllisible(format!("attribut : {e}")))?;
        let cle = nom_attribut(&attr);
        let valeur = attr
            .unescape_value()
            .map_err(|e| CoreError::FichierIllisible(format!("attribut : {e}")))?
            .to_string();
        attrs.ajouter(cle, valeur);
    }
    Ok(attrs)
}

fn nom_local(e: &quick_xml::events::BytesStart<'_>) -> String {
    nom_depuis(e.name().as_ref())
}

/// Nom local (sans préfixe d'espace de noms) d'un nom XML.
fn nom_depuis(nom: &[u8]) -> String {
    let brut = String::from_utf8_lossy(nom).to_string();
    match brut.rsplit_once(':') {
        Some((_, local)) => local.to_string(),
        None => brut,
    }
}

fn nom_attribut(attr: &quick_xml::events::attributes::Attribute<'_>) -> String {
    let brut = String::from_utf8_lossy(attr.key.as_ref()).to_string();
    match brut.rsplit_once(':') {
        Some((_, local)) => local.to_string(),
        None => brut,
    }
}

/// Construit un nœud à partir de ses attributs, avec les règles de versionnage
/// du désérialiseur .NET (`confVersion` 2.5 à 2.9).
fn construire_noeud(
    mut attrs: Attributs,
    version: f64,
    pourvoyeur: &PourvoyeurCrypto,
    vus: &mut HashSet<String>,
) -> Result<NodeInfo, CoreError> {
    let mut noeud = NodeInfo::default();
    // Identifiant : conservé s'il est unique, sinon renouvelé (comportement .NET).
    let id = attrs.s("Id").trim().to_string();
    if id.is_empty() || !vus.insert(id.clone()) {
        noeud.id = uuid::Uuid::new_v4().to_string();
    } else {
        noeud.id = id;
    }

    // ----- Toujours lu (v2.5+) -----
    noeud.name = attrs.s("Name");
    attrs.consommer("Name");
    noeud.descr = attrs.s("Descr");
    attrs.consommer("Descr");
    noeud.hostname = attrs.s("Hostname");
    attrs.consommer("Hostname");
    noeud.display_wallpaper = attrs.b("DisplayWallpaper");
    attrs.consommer("DisplayWallpaper");
    noeud.display_themes = attrs.b("DisplayThemes");
    attrs.consommer("DisplayThemes");
    noeud.cache_bitmaps = attrs.b("CacheBitmaps");
    attrs.consommer("CacheBitmaps");

    noeud.username = attrs.s("Username");
    attrs.consommer("Username");
    noeud.password = pourvoyeur.dechiffrer_prudent(&attrs.s("Password"));
    attrs.consommer("Password");
    noeud.domain = attrs.s("Domain");
    attrs.consommer("Domain");

    noeud.protocol = match attrs.texte("Protocol") {
        Some(v) => Protocol::parse_with_default(v, Protocol::RDP),
        None => Protocol::RDP,
    };
    attrs.consommer("Protocol");
    noeud.port = attrs.i("Port");
    attrs.consommer("Port");
    noeud.use_console_session = attrs.b("ConnectToConsole");
    attrs.consommer("ConnectToConsole");
    noeud.use_cred_ssp = attrs.b("UseCredSsp");
    attrs.consommer("UseCredSsp");
    noeud.rendering_engine = match attrs.texte("RenderingEngine") {
        Some(v) => RenderingEngine::parse_with_default(v, RenderingEngine::IE),
        None => RenderingEngine::default(),
    };
    attrs.consommer("RenderingEngine");
    noeud.rdp_authentication_level = match attrs.texte("RDPAuthenticationLevel") {
        Some(v) => RdpAuthenticationLevel::parse_with_default(v, RdpAuthenticationLevel::NoAuth),
        None => RdpAuthenticationLevel::default(),
    };
    attrs.consommer("RDPAuthenticationLevel");
    if let Some(session) = attrs.dernier("PuttySession") {
        noeud.putty_session = session.to_string();
    }
    attrs.consommer("PuttySession");
    noeud.load_balance_info = attrs.s("LoadBalanceInfo");
    attrs.consommer("LoadBalanceInfo");
    noeud.colors = match attrs.texte("Colors") {
        Some(v) => RdpColors::parse_with_default(v, RdpColors::Colors256),
        None => RdpColors::default(),
    };
    attrs.consommer("Colors");
    noeud.resolution = RdpResolution::parse_with_default(&attrs.s("Resolution"), RdpResolution::SmartSize);
    attrs.consommer("Resolution");
    noeud.redirect_sound = match attrs.texte("RedirectSound") {
        Some(v) => RdpSounds::parse_with_default(v, RdpSounds::BringToThisComputer),
        None => RdpSounds::default(),
    };
    attrs.consommer("RedirectSound");
    noeud.redirect_audio_capture = attrs.b("RedirectAudioCapture");
    attrs.consommer("RedirectAudioCapture");
    noeud.redirect_printers = attrs.dernier("RedirectPrinters").is_some_and(parse_bool);
    attrs.consommer("RedirectPrinters");
    noeud.redirect_ports = attrs.dernier("RedirectPorts").is_some_and(parse_bool);
    attrs.consommer("RedirectPorts");
    noeud.redirect_smart_cards = attrs.dernier("RedirectSmartCards").is_some_and(parse_bool);
    attrs.consommer("RedirectSmartCards");
    noeud.redirect_keys = attrs.dernier("RedirectKeys").is_some_and(parse_bool);
    attrs.consommer("RedirectKeys");

    noeud.icon = attrs.s("Icon");
    attrs.consommer("Icon");
    noeud.panel = attrs.s("Panel");
    attrs.consommer("Panel");
    noeud.tab_color = attrs.s("TabColor");
    attrs.consommer("TabColor");
    noeud.connection_frame_color = ConnectionFrameColor::parse(&attrs.s("ConnectionFrameColor"));
    attrs.consommer("ConnectionFrameColor");

    noeud.connected = attrs.b("Connected");
    attrs.consommer("Connected");

    noeud.pre_ext_app = attrs.s("PreExtApp");
    attrs.consommer("PreExtApp");
    noeud.post_ext_app = attrs.s("PostExtApp");
    attrs.consommer("PostExtApp");

    // ----- VNC (v1.7+) -----
    noeud.vnc_compression = match attrs.texte("VNCCompression") {
        Some(v) => VncCompression::parse_with_default(v, VncCompression::Comp0),
        None => VncCompression::default(),
    };
    attrs.consommer("VNCCompression");
    noeud.vnc_encoding = match attrs.texte("VNCEncoding") {
        Some(v) => VncEncoding::parse_with_default(v, VncEncoding::EncRaw),
        None => VncEncoding::default(),
    };
    attrs.consommer("VNCEncoding");
    noeud.vnc_auth_mode = VncAuthMode::parse(&attrs.s("VNCAuthMode"));
    attrs.consommer("VNCAuthMode");
    noeud.vnc_proxy_type = VncProxyType::parse(&attrs.s("VNCProxyType"));
    attrs.consommer("VNCProxyType");
    noeud.vnc_proxy_ip = attrs.s("VNCProxyIP");
    attrs.consommer("VNCProxyIP");
    noeud.vnc_proxy_port = attrs.i("VNCProxyPort");
    attrs.consommer("VNCProxyPort");
    noeud.vnc_proxy_username = attrs.s("VNCProxyUsername");
    attrs.consommer("VNCProxyUsername");
    noeud.vnc_proxy_password = pourvoyeur.dechiffrer_prudent(&attrs.s("VNCProxyPassword"));
    attrs.consommer("VNCProxyPassword");
    noeud.vnc_colors = VncColors::parse(&attrs.s("VNCColors"));
    attrs.consommer("VNCColors");
    noeud.vnc_smart_size_mode = match attrs.texte("VNCSmartSizeMode") {
        Some(v) => VncSmartSizeMode::parse_with_default(v, VncSmartSizeMode::SmartSNo),
        None => VncSmartSizeMode::default(),
    };
    attrs.consommer("VNCSmartSizeMode");
    noeud.vnc_view_only = attrs.b("VNCViewOnly");
    attrs.consommer("VNCViewOnly");

    // ----- Passerelle RDP (v2.2+) -----
    noeud.rd_gateway_usage_method = RdGatewayUsageMethod::parse(&attrs.s("RDGatewayUsageMethod"));
    attrs.consommer("RDGatewayUsageMethod");
    noeud.rd_gateway_hostname = attrs.s("RDGatewayHostname");
    attrs.consommer("RDGatewayHostname");
    noeud.rd_gateway_use_connection_credentials = match attrs
        .texte("RDGatewayUseConnectionCredentials")
    {
        Some(v) => {
            RdGatewayUseConnectionCredentials::parse_with_default(v, RdGatewayUseConnectionCredentials::No)
        }
        None => RdGatewayUseConnectionCredentials::default(),
    };
    attrs.consommer("RDGatewayUseConnectionCredentials");
    noeud.rd_gateway_username = attrs.s("RDGatewayUsername");
    attrs.consommer("RDGatewayUsername");
    noeud.rd_gateway_password = pourvoyeur.dechiffrer_prudent(&attrs.s("RDGatewayPassword"));
    attrs.consommer("RDGatewayPassword");
    noeud.rd_gateway_access_token = pourvoyeur.dechiffrer_prudent(&attrs.s("RDGatewayAccessToken"));
    attrs.consommer("RDGatewayAccessToken");
    noeud.rd_gateway_domain = attrs.s("RDGatewayDomain");
    attrs.consommer("RDGatewayDomain");

    // ----- v2.3 → v2.6 -----
    noeud.enable_font_smoothing = attrs.b("EnableFontSmoothing");
    attrs.consommer("EnableFontSmoothing");
    noeud.enable_desktop_composition = attrs.b("EnableDesktopComposition");
    attrs.consommer("EnableDesktopComposition");
    noeud.automatic_resize = attrs.b("AutomaticResize");
    attrs.consommer("AutomaticResize");
    noeud.sound_quality = RdpSoundQuality::parse(&attrs.s("SoundQuality"));
    attrs.consommer("SoundQuality");
    if version >= 2.6 {
        noeud.rdp_minutes_to_idle_timeout = attrs.i("RDPMinutesToIdleTimeout");
        noeud.rdp_alert_idle_timeout = attrs.b("RDPAlertIdleTimeout");
    }
    attrs.consommer("RDPMinutesToIdleTimeout");
    attrs.consommer("RDPAlertIdleTimeout");

    // ----- v1.9 → v2.2 -----
    noeud.terminal_backend = TerminalBackend::parse(&attrs.s("TerminalBackend"));
    attrs.consommer("TerminalBackend");
    noeud.mac_address = attrs.s("MacAddress");
    attrs.consommer("MacAddress");
    noeud.user_field = attrs.s("UserField");
    attrs.consommer("UserField");
    noeud.ext_app = attrs.s("ExtApp");
    attrs.consommer("ExtApp");
    noeud.moskito_credential = attrs.s("MoskitoCredential");
    attrs.consommer("MoskitoCredential");

    // ----- Héritage (branches <= 2.6 du désérialiseur) -----
    lire_heritage_jusque_26(&mut attrs, &mut noeud.inheritance);

    // ----- v2.7+ -----
    if version >= 2.7 {
        noeud.redirect_clipboard = attrs.b("RedirectClipboard");
        attrs.consommer("RedirectClipboard");
        noeud.favorite = attrs.b("Favorite");
        attrs.consommer("Favorite");
        noeud.use_vm_id = attrs.b("UseVmId");
        attrs.consommer("UseVmId");
        noeud.vm_id = attrs.s("VmId");
        attrs.consommer("VmId");
        noeud.use_enhanced_mode = attrs.b("UseEnhancedMode");
        attrs.consommer("UseEnhancedMode");
        noeud.rdp_version = match attrs.texte("RdpVersion") {
            Some(v) => RdpVersion::parse_with_default(v, RdpVersion::Highest),
            None => RdpVersion::Highest,
        };
        attrs.consommer("RdpVersion");
        noeud.ssh_tunnel_connection_name = attrs.s("SSHTunnelConnectionName");
        attrs.consommer("SSHTunnelConnectionName");
        noeud.opening_command = attrs.s("OpeningCommand");
        attrs.consommer("OpeningCommand");
        noeud.ssh_options = attrs.s("SSHOptions");
        attrs.consommer("SSHOptions");
        noeud.start_program = attrs.s("StartProgram");
        attrs.consommer("StartProgram");
        noeud.start_program_workdir = attrs.s("StartProgramWorkDir");
        attrs.consommer("StartProgramWorkDir");
        noeud.disable_full_window_drag = attrs.b("DisableFullWindowDrag");
        attrs.consommer("DisableFullWindowDrag");
        noeud.disable_menu_animations = attrs.b("DisableMenuAnimations");
        attrs.consommer("DisableMenuAnimations");
        noeud.disable_cursor_shadow = attrs.b("DisableCursorShadow");
        attrs.consommer("DisableCursorShadow");
        noeud.disable_cursor_blinking = attrs.b("DisableCursorBlinking");
        attrs.consommer("DisableCursorBlinking");
        noeud.external_credential_provider = match attrs.texte("ExternalCredentialProvider") {
            Some(v) => ExternalCredentialProvider::parse_with_default(v, ExternalCredentialProvider::None),
            None => ExternalCredentialProvider::default(),
        };
        attrs.consommer("ExternalCredentialProvider");
        noeud.user_via_api = attrs.s("UserViaAPI");
        attrs.consommer("UserViaAPI");
        noeud.external_address_provider = match attrs.texte("ExternalAddressProvider") {
            Some(v) => ExternalAddressProvider::parse_with_default(v, ExternalAddressProvider::None),
            None => ExternalAddressProvider::default(),
        };
        attrs.consommer("ExternalAddressProvider");
        noeud.vault_openbao_mount = attrs.s("VaultOpenbaoMount");
        attrs.consommer("VaultOpenbaoMount");
        noeud.vault_openbao_role = attrs.s("VaultOpenbaoRole");
        attrs.consommer("VaultOpenbaoRole");
        noeud.vault_openbao_secret_engine = match attrs.texte("VaultOpenbaoSecretEngine") {
            Some(v) => VaultOpenbaoSecretEngine::parse_with_default(v, VaultOpenbaoSecretEngine::Kv),
            None => VaultOpenbaoSecretEngine::default(),
        };
        attrs.consommer("VaultOpenbaoSecretEngine");
        noeud.ec2_instance_id = attrs.s("EC2InstanceId");
        attrs.consommer("EC2InstanceId");
        noeud.ec2_region = attrs.s("EC2Region");
        attrs.consommer("EC2Region");
        noeud.use_restricted_admin = attrs.b("UseRestrictedAdmin");
        attrs.consommer("UseRestrictedAdmin");
        noeud.use_rcg = attrs.b("UseRCG");
        attrs.consommer("UseRCG");
        noeud.use_redirection_server_name = attrs.b("UseRedirectionServerName");
        attrs.consommer("UseRedirectionServerName");
        noeud.rd_gateway_external_credential_provider = match attrs
            .texte("RDGatewayExternalCredentialProvider")
        {
            Some(v) => ExternalCredentialProvider::parse_with_default(v, ExternalCredentialProvider::None),
            None => ExternalCredentialProvider::default(),
        };
        attrs.consommer("RDGatewayExternalCredentialProvider");
        noeud.rd_gateway_user_via_api = attrs.s("RDGatewayUserViaAPI");
        attrs.consommer("RDGatewayUserViaAPI");

        lire_heritage_27(&mut attrs, &mut noeud.inheritance);
    } else {
        // Fichiers d'avant la v2.7 : pas d'attribut RedirectClipboard ; ces
        // versions partageaient le presse-papiers (comportement .NET conservé).
        noeud.redirect_clipboard = true;
    }

    // ----- v2.8+ -----
    if version >= 2.8 {
        noeud.redirect_disk_drives = RdpDiskDrives::parse(&attrs.s("RedirectDiskDrives"));
        noeud.redirect_disk_drives_custom = attrs.s("RedirectDiskDrivesCustom");
        attrs.consommer("RedirectDiskDrivesCustom");
        noeud.environment_tags = attrs.s("EnvironmentTags");
        attrs.consommer("EnvironmentTags");
        lire_heritage_28(&mut attrs, &mut noeud.inheritance);
    } else {
        // Avant la v2.8, RedirectDiskDrives était un booléen.
        noeud.redirect_disk_drives = if attrs.b("RedirectDiskDrives") {
            RdpDiskDrives::Local
        } else {
            RdpDiskDrives::None
        };
    }
    attrs.consommer("RedirectDiskDrives");

    // ----- v2.9+ -----
    if version >= 2.9 {
        noeud.color = attrs.s("Color");
        attrs.consommer("Color");
        noeud.redirect_web_authn = attrs.b("RedirectWebAuthn");
        attrs.consommer("RedirectWebAuthn");
        lire_heritage_29(&mut attrs, &mut noeud.inheritance);
    }

    // Type de nœud (défaut : connexion).
    noeud.node_type = match attrs.texte("Type") {
        Some(v) => TreeNodeType::parse_with_default(v, TreeNodeType::Connection),
        None => TreeNodeType::Connection,
    };
    attrs.consommer("Type");
    if noeud.node_type == TreeNodeType::Container {
        noeud.expanded = attrs.b("Expanded");
        attrs.consommer("Expanded");
        noeud.is_root_group = attrs.b("IsRootGroup");
        attrs.consommer("IsRootGroup");
    }

    // Attributs inconnus : conservés pour la réécriture.
    for (cle, valeur) in &attrs.valeurs {
        if !attrs.connus.contains(cle) && cle != "Id" {
            if let Some(sans_prefixe) = cle.strip_prefix("Inherit") {
                // Héritage de version non gérée : conservé aussi en pass-through.
                if Inheritance::ORDRE_ECRITURE.contains(&sans_prefixe) {
                    continue;
                }
            }
            noeud.extra.push((cle.clone(), valeur.clone()));
        }
    }

    Ok(noeud)
}

/// Lit les attributs `Inherit…` des branches ≤ 2.6 (les versions 2.5/2.6).
fn lire_heritage_jusque_26(attrs: &mut Attributs, heritage: &mut Inheritance) {
    const AVANT_27: &[&str] = &[
        "CacheBitmaps",
        "Colors",
        "Description",
        "DisplayThemes",
        "DisplayWallpaper",
        "EnableFontSmoothing",
        "EnableDesktopComposition",
        "Domain",
        "Icon",
        "Panel",
        "Password",
        "Port",
        "Protocol",
        "PuttySession",
        "RedirectDiskDrives",
        "RedirectKeys",
        "RedirectPorts",
        "RedirectPrinters",
        "RedirectSmartCards",
        "RedirectSound",
        "SoundQuality",
        "RedirectAudioCapture",
        "Resolution",
        "AutomaticResize",
        "UseConsoleSession",
        "UseCredSsp",
        "RenderingEngine",
        "Username",
        "RDPAuthenticationLevel",
        "LoadBalanceInfo",
        "PreExtApp",
        "PostExtApp",
        "MacAddress",
        "UserField",
        "ExtApp",
        "VNCCompression",
        "VNCEncoding",
        "VNCAuthMode",
        "VNCProxyType",
        "VNCProxyIP",
        "VNCProxyPort",
        "VNCProxyUsername",
        "VNCProxyPassword",
        "VNCColors",
        "VNCSmartSizeMode",
        "VNCViewOnly",
        "RDGatewayUsageMethod",
        "RDGatewayHostname",
        "RDGatewayUseConnectionCredentials",
        "RDGatewayUsername",
        "RDGatewayPassword",
        "RDGatewayDomain",
        "TerminalBackend",
    ];
    for nom in AVANT_27 {
        let attribut = format!("Inherit{nom}");
        if let Some(valeur) = attrs.texte(&attribut) {
            heritage.definir(nom, parse_bool(valeur));
        }
        attrs.consommer(&attribut);
    }
    // InheritColor et InheritRedirectWebAuthn existent en 2.9 ; InheritTabColor et
    // InheritConnectionFrameColor sont lus par le .NET dès la v1.3.
    for nom in ["TabColor", "ConnectionFrameColor", "RDPMinutesToIdleTimeout", "RDPAlertIdleTimeout"] {
        let attribut = format!("Inherit{nom}");
        if let Some(valeur) = attrs.texte(&attribut) {
            heritage.definir(nom, parse_bool(valeur));
        }
        attrs.consommer(&attribut);
    }
}

/// Lit les attributs `Inherit…` introduits en v2.7.
fn lire_heritage_27(attrs: &mut Attributs, heritage: &mut Inheritance) {
    const EN_27: &[&str] = &[
        "RedirectClipboard",
        "Favorite",
        "RdpVersion",
        "UseVmId",
        "VmId",
        "UseEnhancedMode",
        "SSHTunnelConnectionName",
        "OpeningCommand",
        "SSHOptions",
        "DisableFullWindowDrag",
        "DisableMenuAnimations",
        "DisableCursorShadow",
        "DisableCursorBlinking",
        "ExternalCredentialProvider",
        "UserViaAPI",
        "UseRestrictedAdmin",
        "UseRCG",
        "UseRedirectionServerName",
        "RDGatewayAccessToken",
        "RDGatewayExternalCredentialProvider",
        "RDGatewayUserViaAPI",
    ];
    for nom in EN_27 {
        let attribut = format!("Inherit{nom}");
        if let Some(valeur) = attrs.texte(&attribut) {
            heritage.definir(nom, parse_bool(valeur));
        }
        attrs.consommer(&attribut);
    }
}

/// Lit les attributs `Inherit…` introduits en v2.8.
fn lire_heritage_28(attrs: &mut Attributs, heritage: &mut Inheritance) {
    for nom in ["RedirectDiskDrivesCustom", "EnvironmentTags"] {
        let attribut = format!("Inherit{nom}");
        if let Some(valeur) = attrs.texte(&attribut) {
            heritage.definir(nom, parse_bool(valeur));
        }
        attrs.consommer(&attribut);
    }
}

/// Lit les attributs `Inherit…` introduits en v2.9.
fn lire_heritage_29(attrs: &mut Attributs, heritage: &mut Inheritance) {
    for nom in ["TerminalBackend", "Color", "RedirectWebAuthn"] {
        let attribut = format!("Inherit{nom}");
        if let Some(valeur) = attrs.texte(&attribut) {
            heritage.definir(nom, parse_bool(valeur));
        }
        attrs.consommer(&attribut);
    }
}
