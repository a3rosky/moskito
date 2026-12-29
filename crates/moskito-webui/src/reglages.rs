//! Correspondance entre les réglages affichés par l'interface (`params`) et
//! les attributs natifs du format confCons : affichage et expérience RDP,
//! passerelle, tunnel SSH.
//!
//! La valeur vit dans l'attribut natif (lisible par mRemoteNG, héritable).
//! Les défauts de mRemoteNG (16 bits, effets coupés) n'ont jamais été appliqués
//! par Moskito : tant qu'un réglage n'a pas été choisi, l'affichage reste celui
//! que Moskito a toujours donné. Un choix fait ici laisse sa clé dans les
//! attributs libres, ce qui le distingue d'un défaut.

use std::collections::BTreeMap;

use moskito_core::model::{
    Inheritance, NodeInfo, Protocol, RdGatewayUsageMethod, RdGatewayUseConnectionCredentials,
    RdpColors, RdpDiskDrives, RdpResolution, RdpSounds,
};

type Params = BTreeMap<String, String>;

/// Case à cocher de l'onglet « Expérience ».
struct Case {
    cle: &'static str,
    lire: fn(&NodeInfo) -> bool,
    ecrire: fn(&mut NodeInfo, bool),
    herite: fn(&Inheritance) -> bool,
    ne_plus_heriter: fn(&mut Inheritance),
    /// Attribut natif en négatif (« Disable… »).
    inverse: bool,
    /// Valeur de l'attribut natif quand rien n'a été choisi.
    defaut: bool,
}

macro_rules! cases {
    ($($cle:literal => $champ:ident, inverse: $inverse:literal, defaut: $defaut:literal;)+) => {
        const CASES: &[Case] = &[$(Case {
            cle: $cle,
            lire: |n| n.$champ,
            ecrire: |n, v| n.$champ = v,
            herite: |h| h.$champ,
            ne_plus_heriter: |h| h.$champ = false,
            inverse: $inverse,
            defaut: $defaut,
        }),+];
    };
}

cases! {
    "Rdp.Exp.Fond" => display_wallpaper, inverse: false, defaut: true;
    "Rdp.Exp.Themes" => display_themes, inverse: false, defaut: true;
    "Rdp.Exp.Police" => enable_font_smoothing, inverse: false, defaut: true;
    "Rdp.Exp.Composition" => enable_desktop_composition, inverse: false, defaut: false;
    "Rdp.Exp.Animations" => disable_menu_animations, inverse: true, defaut: true;
    "Rdp.Exp.Glissement" => disable_full_window_drag, inverse: true, defaut: true;
    "Rdp.Exp.Ombre" => disable_cursor_shadow, inverse: true, defaut: false;
}

/// Cases de l'onglet « Redirections » qui ont un attribut natif.
const PARTAGES: &[Partage] = &[
    Partage {
        cle: "Rdp.Redir.PressePapier",
        lire: |n| n.redirect_clipboard,
        ecrire: |n, v| n.redirect_clipboard = v,
        herite: |h| h.redirect_clipboard,
        ne_plus_heriter: |h| h.redirect_clipboard = false,
    },
    Partage {
        cle: "Rdp.Redir.Imprimantes",
        lire: |n| n.redirect_printers,
        ecrire: |n, v| n.redirect_printers = v,
        herite: |h| h.redirect_printers,
        ne_plus_heriter: |h| h.redirect_printers = false,
    },
    Partage {
        cle: "Rdp.Redir.PortsSerie",
        lire: |n| n.redirect_ports,
        ecrire: |n, v| n.redirect_ports = v,
        herite: |h| h.redirect_ports,
        ne_plus_heriter: |h| h.redirect_ports = false,
    },
];

/// Attribut natif coupé par défaut : coupé, il ne dit rien et les Paramètres
/// (ou un choix gardé dans les attributs libres) décident.
struct Partage {
    cle: &'static str,
    lire: fn(&NodeInfo) -> bool,
    ecrire: fn(&mut NodeInfo, bool),
    herite: fn(&Inheritance) -> bool,
    ne_plus_heriter: fn(&mut Inheritance),
}

/// Nœud du chemin qui fournit une valeur, selon son drapeau d'héritage.
fn porteur<'a>(chemin: &[&'a NodeInfo], herite: fn(&Inheritance) -> bool) -> &'a NodeInfo {
    let rang = (0..chemin.len())
        .rev()
        .find(|&i| !(i >= 2 && herite(&chemin[i].inheritance)))
        .unwrap_or(0);
    chemin[rang]
}

fn libre<'a>(noeud: &'a NodeInfo, cle: &str) -> Option<&'a str> {
    noeud.extra.iter().find(|(k, _)| k == cle).map(|(_, v)| v.as_str())
}

/// Redirections RDP, héritage compris.
fn redirections(chemin: &[&NodeInfo], p: &mut Params) {
    let mut reprendre = |cle: &str, natif: Option<String>, source: &NodeInfo| {
        if let Some(v) = natif.or_else(|| libre(source, cle).map(str::to_string)) {
            p.insert(cle.to_string(), v);
        }
    };
    for partage in PARTAGES {
        let source = porteur(chemin, partage.herite);
        let natif = (partage.lire)(source).then(|| "true".to_string());
        reprendre(partage.cle, natif, source);
    }
    let source = porteur(chemin, |h| h.redirect_sound);
    let natif = match source.redirect_sound {
        RdpSounds::BringToThisComputer => Some("Rediriger sur le poste".to_string()),
        RdpSounds::LeaveAtRemoteComputer => Some("Ne pas rediriger".to_string()),
        RdpSounds::DoNotPlay => None,
    };
    reprendre("Rdp.Audio", natif, source);

    let source = porteur(chemin, |h| h.redirect_disk_drives);
    let disques = source.redirect_disk_drives;
    let natif = (disques != RdpDiskDrives::None).then(|| "true".to_string());
    reprendre("Rdp.Redir.Lecteurs", natif, source);
    // « Custom » : seules les lettres citées par le fichier sont partagées.
    if disques == RdpDiskDrives::Custom {
        let lettres = porteur(chemin, |h| h.redirect_disk_drives_custom);
        p.insert("Rdp.Redir.Lettres".to_string(), lettres.redirect_disk_drives_custom.clone());
    }
}

/// Reporte sur le nœud les cases de redirection qui ont changé.
fn ecrire_redirections(noeud: &mut NodeInfo, avant: &Params, params: &Params) {
    let change = |cle: &str| params.get(cle).filter(|v| avant.get(cle) != Some(v));
    for partage in PARTAGES {
        if let Some(v) = change(partage.cle) {
            // Une case restée décochée ne retire pas l'héritage.
            let coche = v == "true";
            if coche || avant.contains_key(partage.cle) {
                (partage.ecrire)(noeud, coche);
                (partage.ne_plus_heriter)(&mut noeud.inheritance);
            }
        }
    }
    if let Some(v) = change("Rdp.Audio") {
        let ici = v == "Rediriger sur le poste";
        if ici || avant.contains_key("Rdp.Audio") {
            noeud.redirect_sound =
                if ici { RdpSounds::BringToThisComputer } else { RdpSounds::DoNotPlay };
            noeud.inheritance.redirect_sound = false;
        }
    }
    if let Some(v) = change("Rdp.Redir.Lecteurs") {
        let coche = v == "true";
        if coche || avant.contains_key("Rdp.Redir.Lecteurs") {
            noeud.redirect_disk_drives =
                if coche { RdpDiskDrives::All } else { RdpDiskDrives::None };
            noeud.inheritance.redirect_disk_drives = false;
        }
    }
}

/// Un fichier importé décide aussi quand il ne partage rien : sans cela, les
/// Paramètres activeraient le presse-papiers ou le son à sa place.
pub fn figer_redirections(noeud: &mut NodeInfo) {
    if noeud.est_dossier() || noeud.protocol == Protocol::RDP {
        let figer = |noeud: &mut NodeInfo, cle: &str, valeur: &str| {
            if libre(noeud, cle).is_none() {
                noeud.extra.push((cle.to_string(), valeur.to_string()));
            }
        };
        if !noeud.redirect_clipboard {
            figer(noeud, "Rdp.Redir.PressePapier", "false");
        }
        if noeud.redirect_sound == RdpSounds::DoNotPlay {
            figer(noeud, "Rdp.Audio", "Ne pas rediriger");
        }
    }
    noeud.children.iter_mut().for_each(figer_redirections);
}

/// Texte d'un attribut hérité ou propre.
fn texte<'a>(
    chemin: &[&'a NodeInfo],
    lire: fn(&'a NodeInfo) -> &'a str,
    herite: fn(&Inheritance) -> bool,
) -> String {
    NodeInfo::valeur_effective(chemin, lire, herite).to_string()
}

/// Les réglages tels que les attributs natifs les portent (héritage compris).
/// `chemin` va de la racine au nœud.
fn natifs(chemin: &[&NodeInfo]) -> Params {
    let noeud = chemin[chemin.len() - 1];
    let choisi = |cle: &str| noeud.extra.iter().any(|(k, _)| k == cle);
    let mut p = Params::new();
    let mut poser = |cle: &str, valeur: String| {
        p.insert(cle.to_string(), valeur);
    };

    for case in CASES {
        let natif = NodeInfo::valeur_effective(chemin, case.lire, case.herite);
        let natif = if natif || choisi(case.cle) { natif } else { case.defaut };
        poser(case.cle, (natif != case.inverse).to_string());
    }

    let couleurs = NodeInfo::valeur_effective(chemin, |n| n.colors, |h| h.colors);
    let couleurs = match couleurs {
        RdpColors::Colors16Bit if !choisi("Rdp.Couleurs") => RdpColors::Colors32Bit,
        autre => autre,
    };
    poser(
        "Rdp.Couleurs",
        match couleurs {
            RdpColors::Colors256 => "256 couleurs",
            RdpColors::Colors15Bit => "15 bits",
            RdpColors::Colors16Bit => "16 bits",
            RdpColors::Colors24Bit => "24 bits",
            RdpColors::Colors32Bit => "32 bits",
        }
        .to_string(),
    );

    let resolution = NodeInfo::valeur_effective(chemin, |n| n.resolution, |h| h.resolution);
    let fenetre = noeud.extra.iter().any(|(k, v)| k == "Rdp.Mode" && v == "Fenêtre");
    let mode = match resolution {
        RdpResolution::Fullscreen => "Plein écran",
        _ if fenetre => "Fenêtre",
        _ => "Ajuster",
    };
    poser("Rdp.Mode", mode.to_string());
    poser(
        "Rdp.RedimDynamique",
        NodeInfo::valeur_effective(chemin, |n| n.automatic_resize, |h| h.automatic_resize)
            .to_string(),
    );

    let usage = NodeInfo::valeur_effective(
        chemin,
        |n| n.rd_gateway_usage_method,
        |h| h.rd_gateway_usage_method,
    );
    poser(
        "Rdp.Gw.Mode",
        match usage {
            RdGatewayUsageMethod::Never => "Jamais",
            RdGatewayUsageMethod::Always => "Toujours",
            RdGatewayUsageMethod::Detect => "Si nécessaire",
        }
        .to_string(),
    );
    poser(
        "Rdp.Gw.Serveur",
        texte(chemin, |n| &n.rd_gateway_hostname, |h| h.rd_gateway_hostname),
    );
    let identifiants = NodeInfo::valeur_effective(
        chemin,
        |n| n.rd_gateway_use_connection_credentials,
        |h| h.rd_gateway_use_connection_credentials,
    );
    poser(
        "Rdp.Gw.Identifiants",
        (identifiants == RdGatewayUseConnectionCredentials::Yes).to_string(),
    );
    poser(
        "Rdp.Gw.Utilisateur",
        texte(chemin, |n| &n.rd_gateway_username, |h| h.rd_gateway_username),
    );
    poser(
        "Rdp.Gw.MotDePasse",
        texte(chemin, |n| &n.rd_gateway_password, |h| h.rd_gateway_password),
    );
    poser(
        "Rdp.Gw.Domaine",
        texte(chemin, |n| &n.rd_gateway_domain, |h| h.rd_gateway_domain),
    );
    poser(
        "Tunnel.Via",
        texte(chemin, |n| &n.ssh_tunnel_connection_name, |h| h.ssh_tunnel_connection_name),
    );
    redirections(chemin, &mut p);
    p
}

/// Tous les réglages d'une connexion : attributs libres puis attributs natifs.
pub fn lire(chemin: &[&NodeInfo]) -> Params {
    let noeud = chemin[chemin.len() - 1];
    let mut p: Params = noeud.extra.iter().cloned().collect();
    // Passerelle saisie avant la 1.5.0, rangée dans les attributs libres.
    let ancienne = p.get("Rdp.Gw.Actif").is_some_and(|v| v == "true")
        && noeud.rd_gateway_usage_method == RdGatewayUsageMethod::Never;
    let ancien_serveur = p.get("Rdp.Gw.Serveur").cloned().unwrap_or_default();
    p.extend(natifs(chemin));
    if ancienne && !ancien_serveur.is_empty() {
        p.insert("Rdp.Gw.Mode".to_string(), "Toujours".to_string());
        p.insert("Rdp.Gw.Serveur".to_string(), ancien_serveur);
    }
    p
}

/// Applique au dernier nœud de `chemin` les réglages renvoyés par l'interface.
/// Seul ce qui diffère de la valeur en vigueur est écrit : un réglage hérité
/// le reste tant qu'il n'est pas modifié.
pub fn ecrire(chemin: &[&NodeInfo], mut params: Params) -> NodeInfo {
    let avant = natifs(chemin);
    let mut noeud = chemin[chemin.len() - 1].clone();
    let change = |cle: &str, params: &Params| {
        params.get(cle).filter(|v| avant.get(cle) != Some(v)).cloned()
    };

    let mut choisis = Vec::new();
    for case in CASES {
        if let Some(v) = change(case.cle, &params) {
            (case.ecrire)(&mut noeud, (v == "true") != case.inverse);
            (case.ne_plus_heriter)(&mut noeud.inheritance);
            choisis.push(case.cle);
        }
    }
    if let Some(v) = change("Rdp.Couleurs", &params) {
        noeud.colors = match v.as_str() {
            "256 couleurs" => RdpColors::Colors256,
            "15 bits" => RdpColors::Colors15Bit,
            "16 bits" => RdpColors::Colors16Bit,
            "24 bits" => RdpColors::Colors24Bit,
            _ => RdpColors::Colors32Bit,
        };
        noeud.inheritance.colors = false;
        choisis.push("Rdp.Couleurs");
    }
    if let Some(v) = change("Rdp.Mode", &params) {
        if v == "Plein écran" {
            noeud.resolution = RdpResolution::Fullscreen;
            noeud.inheritance.resolution = false;
        } else if avant.get("Rdp.Mode").is_some_and(|m| m == "Plein écran") {
            noeud.resolution = RdpResolution::SmartSize;
            noeud.inheritance.resolution = false;
        }
    }
    if let Some(v) = change("Rdp.RedimDynamique", &params) {
        noeud.automatic_resize = v == "true";
        noeud.inheritance.automatic_resize = false;
    }
    if let Some(v) = change("Rdp.Gw.Mode", &params) {
        noeud.rd_gateway_usage_method = match v.as_str() {
            "Toujours" => RdGatewayUsageMethod::Always,
            "Si nécessaire" => RdGatewayUsageMethod::Detect,
            _ => RdGatewayUsageMethod::Never,
        };
        noeud.inheritance.rd_gateway_usage_method = false;
    }
    if let Some(v) = change("Rdp.Gw.Identifiants", &params) {
        noeud.rd_gateway_use_connection_credentials = if v == "true" {
            RdGatewayUseConnectionCredentials::Yes
        } else {
            RdGatewayUseConnectionCredentials::No
        };
        noeud.inheritance.rd_gateway_use_connection_credentials = false;
    }
    macro_rules! textes {
        ($($cle:literal => $champ:ident),+) => {$(
            if let Some(v) = change($cle, &params) {
                noeud.$champ = v;
                noeud.inheritance.$champ = false;
            }
        )+};
    }
    textes!(
        "Rdp.Gw.Serveur" => rd_gateway_hostname,
        "Rdp.Gw.Utilisateur" => rd_gateway_username,
        "Rdp.Gw.MotDePasse" => rd_gateway_password,
        "Rdp.Gw.Domaine" => rd_gateway_domain,
        "Tunnel.Via" => ssh_tunnel_connection_name
    );

    ecrire_redirections(&mut noeud, &avant, &params);

    // Les attributs libres ne gardent que ce qui n'a pas d'attribut natif, et
    // la marque des réglages choisis. Jamais le mot de passe de la passerelle.
    params.retain(|cle, valeur| {
        // Une redirection modifiée reste notée, y compris « non ».
        let redirection = cle == "Rdp.Audio" || cle.starts_with("Rdp.Redir.");
        cle == "Rdp.Mode"
            || (redirection && avant.get(cle) != Some(valeur))
            || !avant.contains_key(cle)
            || choisis.contains(&cle.as_str())
            || chemin[chemin.len() - 1].extra.iter().any(|(k, _)| {
                k == cle
                    && (k == "Rdp.Couleurs"
                        || k == "Rdp.Audio"
                        || k.starts_with("Rdp.Redir.")
                        || CASES.iter().any(|c| c.cle == k))
            })
    });
    params.remove("Rdp.Gw.Actif");
    noeud.extra = params.into_iter().collect();
    noeud
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Racine, dossier, connexion.
    fn arbre() -> (NodeInfo, NodeInfo, NodeInfo) {
        (
            NodeInfo::dossier("Connections"),
            NodeInfo::dossier("Exemples"),
            NodeInfo::connexion("Demo"),
        )
    }

    #[test]
    fn sans_choix_l_affichage_reste_celui_de_moskito() {
        let (r, d, c) = arbre();
        let p = lire(&[&r, &d, &c]);
        assert_eq!(p["Rdp.Couleurs"], "32 bits");
        assert_eq!(p["Rdp.Exp.Police"], "true");
        assert_eq!(p["Rdp.Exp.Animations"], "false");
        assert_eq!(p["Rdp.Gw.Mode"], "Jamais");
        // Renvoyés tels quels, rien ne change.
        let apres = ecrire(&[&r, &d, &c], p);
        assert_eq!(apres.colors, c.colors);
        assert_eq!(apres.display_themes, c.display_themes);
        assert!(apres.extra.iter().all(|(k, _)| k == "Rdp.Mode"), "{:?}", apres.extra);
    }

    #[test]
    fn un_choix_va_dans_l_attribut_natif_et_se_relit() {
        let (r, d, c) = arbre();
        let mut p = lire(&[&r, &d, &c]);
        for (cle, valeur) in [
            ("Rdp.Couleurs", "16 bits"),
            ("Rdp.Exp.Fond", "false"),
            ("Rdp.Exp.Animations", "true"),
            ("Rdp.Gw.Mode", "Toujours"),
            ("Rdp.Gw.Serveur", "gateway.demo.example"),
            ("Rdp.Gw.MotDePasse", "D3mo-P@ss"),
            ("Tunnel.Via", "rebond"),
        ] {
            p.insert(cle.to_string(), valeur.to_string());
        }
        let apres = ecrire(&[&r, &d, &c], p);
        assert_eq!(apres.colors, RdpColors::Colors16Bit);
        assert!(!apres.disable_menu_animations);
        assert_eq!(apres.rd_gateway_usage_method, RdGatewayUsageMethod::Always);
        assert_eq!(apres.rd_gateway_hostname, "gateway.demo.example");
        assert_eq!(apres.ssh_tunnel_connection_name, "rebond");
        assert!(apres.extra.iter().all(|(_, v)| v != "D3mo-P@ss"), "{:?}", apres.extra);
        let relu = lire(&[&r, &d, &apres]);
        assert_eq!(relu["Rdp.Couleurs"], "16 bits");
        assert_eq!(relu["Rdp.Exp.Fond"], "false");
        assert_eq!(relu["Rdp.Exp.Animations"], "true");
    }

    #[test]
    fn un_reglage_herite_le_reste_tant_qu_il_n_est_pas_modifie() {
        let (r, mut d, mut c) = arbre();
        d.rd_gateway_usage_method = RdGatewayUsageMethod::Always;
        d.rd_gateway_hostname = "gateway.demo.example".to_string();
        c.inheritance.rd_gateway_usage_method = true;
        c.inheritance.rd_gateway_hostname = true;
        let p = lire(&[&r, &d, &c]);
        assert_eq!(p["Rdp.Gw.Serveur"], "gateway.demo.example");
        let mut apres = ecrire(&[&r, &d, &c], p);
        assert!(apres.inheritance.rd_gateway_hostname);
        let mut p = lire(&[&r, &d, &apres]);
        p.insert("Rdp.Gw.Serveur".to_string(), "autre.demo.example".to_string());
        apres = ecrire(&[&r, &d, &apres], p);
        assert!(!apres.inheritance.rd_gateway_hostname);
        assert!(apres.inheritance.rd_gateway_usage_method);
        assert_eq!(apres.rd_gateway_hostname, "autre.demo.example");
    }

    #[test]
    fn une_passerelle_saisie_avant_la_1_5_0_est_reprise() {
        let (r, d, mut c) = arbre();
        c.extra = vec![
            ("Rdp.Gw.Actif".to_string(), "true".to_string()),
            ("Rdp.Gw.Serveur".to_string(), "gateway.demo.example".to_string()),
        ];
        let p = lire(&[&r, &d, &c]);
        assert_eq!(p["Rdp.Gw.Mode"], "Toujours");
        let apres = ecrire(&[&r, &d, &c], p);
        assert_eq!(apres.rd_gateway_usage_method, RdGatewayUsageMethod::Always);
        assert_eq!(apres.rd_gateway_hostname, "gateway.demo.example");
        assert!(apres.extra.iter().all(|(k, _)| !k.starts_with("Rdp.Gw.")));
    }
}
