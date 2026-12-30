//! Interface en anglais : le dictionnaire, exécuté par le moteur de WebKit.
#![cfg(target_os = "linux")]

use javascriptcore::{Context, ContextExt, ExceptionExt, ValueExt};

fn js(expression: &str) -> String {
    let contexte = Context::new();
    contexte.evaluate(include_str!("../web/langue.js"));
    let valeur = contexte.evaluate(expression);
    if let Some(erreur) = contexte.exception() {
        panic!("{expression} : {:?}", erreur.message());
    }
    valeur.expect("aucune valeur").to_str().to_string()
}

#[test]
fn les_textes_et_les_messages_a_trous_se_traduisent() {
    assert_eq!(js(r#"traduire("Paramètres")"#), "Settings");
    assert_eq!(js(r#"traduire("  Fermer ")"#), "  Close ");
    assert_eq!(js(r#"traduire("Session ouverte : Exemple A")"#), "Session opened: Exemple A");
    assert_eq!(js(r#"traduire("La session « A » est active. La fermer pour ouvrir « B » ?")"#), "Session “A” is active. Close it to open “B”?");
    assert_eq!(js(r#"traduire("Texte inconnu")"#), "Texte inconnu");
    // Pictogramme des messages et des menus, espaces doublés.
    assert_eq!(js(r#"traduire("✓ Paramètres appliqués")"#), "✓ Settings applied");
    assert_eq!(js(r#"traduire("✓ Session ouverte : A")"#), "✓ Session opened: A");
    assert_eq!(js(r#"traduire("🗑 Supprimer")"#), "🗑 Delete");
    assert_eq!(js(r#"traduire("🔍  Rechercher…")"#), "🔍 Search…");
    assert_eq!(js(r#"traduire("Connexion · Exemple A")"#), "Connection · Exemple A");
    assert_eq!(js(r#"traduire("connexion SSH vers demo.example:22 impossible : timeout")"#), "cannot connect over SSH to demo.example:22: timeout");
    assert_eq!(js(r#"traduire("Fichier : ~/demo.dat  ·  Stockage : local")"#), "File: ~/demo.dat · Storage: local");
    // Un nom d'un seul mot reste tel quel, même s'il est au dictionnaire.
    assert_eq!(js(r#"traduire("Session ouverte : Serveur")"#), "Session opened: Serveur");
}

/// Aucun texte fixe de la page ne doit rester en français.
#[test]
fn toute_la_page_a_sa_traduction() {
    let page = include_str!("../web/index.html");
    // Identiques dans les deux langues, ou contenu de démonstration.
    let inchanges = [
        "Moskito", "Ctrl+N", "Ctrl+O", "Ctrl+S", "Ctrl+Q", "Ctrl+X", "Ctrl+C", "Ctrl+V", "SFTP", "TLS", "RDP",
        "12 min", "il y a 2 min", "13 px", "0 o/s", "Langue · Language", "Français", "English", "DejaVu Sans Mono 13 px", "user-demo", "https://serveur.demo.example:5210",
        "Fenêtre distante", "Linux demo-serveur 6.1.0 #1 SMP x86_64", "Dernière connexion : aujourd'hui à 09:12:46",
        "user-demo@demo-serveur", "uptime", "09:15:02 up 12 days, 4:18, 2 users, load average: 0,08 0,12 0,09",
    ];
    let mut textes: Vec<String> = Vec::new();
    let mut reste = page;
    // Les attributs affichés, puis le texte entre les balises.
    for attribut in ["title=\"", "placeholder=\"", "aria-label=\""] {
        for bout in page.split(attribut).skip(1) {
            textes.push(bout.split('"').next().unwrap().to_string());
        }
    }
    while let Some(debut) = reste.find('>') {
        reste = &reste[debut + 1..];
        let fin = reste.find('<').unwrap_or(reste.len());
        if !reste[fin..].starts_with("</script") && !reste[fin..].starts_with("</style") {
            textes.push(reste[..fin].to_string());
        }
    }
    let manquants: Vec<String> = textes
        .iter()
        .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ").replace("&amp;", "&").replace("&nbsp;", ""))
        .filter(|t| t.chars().filter(|c| c.is_alphabetic()).count() > 1 && !inchanges.contains(&t.as_str()))
        .filter(|t| {
            let cite = serde_json::to_string(t).unwrap();
            js(&format!("Object.prototype.hasOwnProperty.call(ANGLAIS, {cite}) || traduire({cite}) !== {cite}")) != "true"
        })
        .collect();
    assert!(manquants.is_empty(), "sans traduction : {manquants:#?}");
}

#[test]
fn le_francais_reste_la_langue_par_defaut() {
    let options = moskito_core::options::AppOptions::default();
    assert_eq!(options.language, "fr");
    let ancienne: moskito_core::options::AppOptions = serde_json::from_str("{}").unwrap();
    assert_eq!(ancienne.language, "fr");
}
