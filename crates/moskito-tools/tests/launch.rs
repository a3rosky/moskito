//! Tests de construction des commandes RDP/VNC/URL (`mstsc`, `cmdkey`,
//! `xfreerdp`, visionneuses VNC, ouverture d'URL) — purs, aucune exécution.

use moskito_tools::launch::{
    cmdkey_delete_command, cmdkey_save_command, mstsc_command,
    windows_start_command, xdg_open_command, xfreerdp_command,
};

// ----- RDP -----

#[test]
fn mstsc_utilise_la_ligne_de_commande_jamais_de_fichier_rdp() {
    let spec = mstsc_command("pc.demo.example", 3389, false);
    assert_eq!(spec.program, "mstsc");
    // Un fichier .rdp déclencherait l'avertissement « éditeur inconnu » :
    // aucun argument ne désigne un fichier.
    assert!(!spec.args.iter().any(|a| a.ends_with(".rdp")));
}

#[test]
fn mstsc_fenetre_par_defaut_jamais_plein_ecran() {
    // Régression v1.1.0 : sans géométrie explicite, mstsc s'ouvrait en plein
    // écran. Le mode fenêtre fixe sa taille et n'envoie jamais /f.
    let spec = mstsc_command("pc.demo.example", 3389, false);
    assert_eq!(
        spec.args,
        vec!["/v:pc.demo.example:3389", "/w:1280", "/h:800"]
    );
    assert!(!spec.args.iter().any(|a| a == "/f"));
}

#[test]
fn mstsc_plein_ecran_seulement_si_demande() {
    let spec = mstsc_command("pc.demo.example", 3389, true);
    assert_eq!(spec.args, vec!["/v:pc.demo.example:3389", "/f"]);
}

#[test]
fn cmdkey_prepositionne_les_identifiants_termsrv() {
    let spec = cmdkey_save_command("pc.demo.example", "user-demo", "D3mo-P@ss", None);
    assert_eq!(spec.program, "cmdkey");
    assert_eq!(
        spec.args,
        vec![
            "/generic:TERMSRV/pc.demo.example",
            "/user:user-demo",
            "/pass:D3mo-P@ss"
        ]
    );
}

#[test]
fn cmdkey_avec_domaine_utilise_le_compte_qualifie() {
    let spec = cmdkey_save_command(
        "pc.demo.example",
        "user-demo",
        "D3mo-P@ss",
        Some("MONDOMAINE"),
    );
    assert_eq!(
        spec.args,
        vec![
            "/generic:TERMSRV/pc.demo.example",
            "/user:MONDOMAINE\\user-demo",
            "/pass:D3mo-P@ss"
        ]
    );
}

#[test]
fn cmdkey_purge_les_identifiants_en_fin_de_session() {
    let spec = cmdkey_delete_command("pc.demo.example");
    assert_eq!(spec.program, "cmdkey");
    assert_eq!(spec.args, vec!["/delete:TERMSRV/pc.demo.example"]);
}

#[test]
fn xfreerdp_options_certificat_et_redimensionnement() {
    let spec = xfreerdp_command(
        "pc.demo.example",
        3389,
        Some("user-demo"),
        Some("D3mo-P@ss"),
        Some("MONDOMAINE"),
        false,
    );
    assert_eq!(spec.program, "xfreerdp3");
    assert_eq!(
        spec.args,
        vec![
            "/v:pc.demo.example:3389",
            "/u:user-demo",
            "/d:MONDOMAINE",
            "/p:D3mo-P@ss",
            "/cert:ignore",
            "/dynamic-resolution"
        ]
    );
}

#[test]
fn xfreerdp_sans_identifiants() {
    let spec = xfreerdp_command("pc.demo.example", 3389, None, None, None, false);
    assert_eq!(
        spec.args,
        vec![
            "/v:pc.demo.example:3389",
            "/cert:ignore",
            "/dynamic-resolution"
        ]
    );

    // Utilisateur sans domaine : pas d'argument /d.
    let spec = xfreerdp_command("pc.demo.example", 3389, Some("user-demo"), None, Some(""), false);
    assert_eq!(
        spec.args,
        vec![
            "/v:pc.demo.example:3389",
            "/u:user-demo",
            "/cert:ignore",
            "/dynamic-resolution"
        ]
    );
}

// ----- VNC -----

// ----- Ouverture d'URL -----

#[test]
fn url_windows_passe_par_start_avec_titre_vide() {
    let spec = windows_start_command("https://demo.example");
    assert_eq!(spec.program, "cmd");
    assert_eq!(
        spec.args,
        vec!["/c", "start", "", "https://demo.example"]
    );
}

#[test]
fn url_linux_passe_par_xdg_open() {
    let spec = xdg_open_command("https://demo.example");
    assert_eq!(spec.program, "xdg-open");
    assert_eq!(spec.args, vec!["https://demo.example"]);
}
