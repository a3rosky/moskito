//! Tests de configuration : valeurs par défaut, port par défaut, masquage du
//! mot de passe. Fixtures **fictives** uniquement (`demo.example`, `user-demo`,
//! `D3mo-P@ss`).

use moskito_rdp::{HAUTEUR_DEFAUT, LARGEUR_DEFAUT, PORT_RDP_DEFAUT, RdpConfig};

#[test]
fn port_par_defaut_3389() {
    let config = RdpConfig::default();
    assert_eq!(config.port, PORT_RDP_DEFAUT);
    assert_eq!(config.port_ou_defaut(), 3389);
}

#[test]
fn port_zero_ramene_au_port_par_defaut() {
    let config = RdpConfig {
        port: 0,
        ..RdpConfig::default()
    };
    assert_eq!(config.port_ou_defaut(), 3389);
}

#[test]
fn port_explicite_est_conserve() {
    let config = RdpConfig {
        port: 3390,
        ..RdpConfig::default()
    };
    assert_eq!(config.port_ou_defaut(), 3390);
}

#[test]
fn dimensions_par_defaut() {
    let config = RdpConfig::default();
    assert_eq!(config.width, LARGEUR_DEFAUT);
    assert_eq!(config.height, HAUTEUR_DEFAUT);
    assert_eq!(config.width, 1280);
    assert_eq!(config.height, 720);
}

#[test]
fn debug_masque_le_mot_de_passe() {
    let config = RdpConfig {
        host: "demo.example".to_string(),
        username: "user-demo".to_string(),
        password: Some("D3mo-P@ss".to_string()),
        domain: Some("DEMO".to_string()),
        ..RdpConfig::default()
    };
    let trace = format!("{config:?}");
    assert!(!trace.contains("D3mo-P@ss"), "mot de passe divulgué : {trace}");
    assert!(trace.contains("***"), "masque absent : {trace}");
}

#[test]
fn debug_masque_le_mot_de_passe_meme_vide() {
    let config = RdpConfig {
        password: Some(String::new()),
        ..RdpConfig::default()
    };
    let trace = format!("{config:?}");
    assert!(!trace.contains("password: Some(\"\")"), "mot de passe non masqué : {trace}");
    assert!(trace.contains("***"), "masque absent : {trace}");
}

#[test]
fn debug_affiche_les_champs_non_secrets() {
    let config = RdpConfig {
        host: "demo.example".to_string(),
        port: 3389,
        username: "user-demo".to_string(),
        ..RdpConfig::default()
    };
    let trace = format!("{config:?}");
    assert!(trace.contains("demo.example"), "{trace}");
    assert!(trace.contains("user-demo"), "{trace}");
}
