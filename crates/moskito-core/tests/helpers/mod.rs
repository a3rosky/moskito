//! Utilitaires partagés des tests d'intégration (fixtures fictives uniquement).
#![allow(dead_code)]

use std::path::PathBuf;

use moskito_core::model::{ConnectionTree, NodeInfo};
use moskito_core::Protocol;

/// Lit une fixture du dossier `tests/fixtures/`.
pub fn fixture(nom: &str) -> String {
    let chemin = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(nom);
    std::fs::read_to_string(&chemin)
        .unwrap_or_else(|e| panic!("fixture {nom} illisible ({e}) : {chemin:?}"))
}

/// Neutralise les valeurs aléatoires (chiffrées et identifiants) pour comparer
/// deux sorties XML octet à octet : `Protected`, `Id` et les quatre attributs
/// de mots de passe chiffrés deviennent `X`.
pub fn normaliser(xml: &str) -> String {
    let mut sortie = xml.replace("\r\n", "\n");
    for attribut in [
        "Protected",
        "Id",
        "Password",
        "VNCProxyPassword",
        "RDGatewayPassword",
        "RDGatewayAccessToken",
    ] {
        let motif = format!(" {attribut}=\"");
        let mut position = 0;
        while let Some(debut_rel) = sortie[position..].find(&motif) {
            let debut = position + debut_rel;
            let valeur = debut + motif.len();
            if let Some(fin) = sortie[valeur..].find('"') {
                sortie.replace_range(debut..valeur + fin + 1, &format!(" {attribut}=\"X\""));
                // On repart après la valeur remplacée pour ne jamais la reprendre.
                position = debut + motif.len() + 2;
            } else {
                break;
            }
        }
    }
    sortie
}

/// Arbre de démonstration — **strictement identique** à celui produit par le
/// bâti .NET de référence (fixtures `dotnet-*-v29.xml`) : c'est la base du test
/// de compatibilité stricte écriture Rust ↔ écriture .NET.
pub fn arbre_demonstration() -> ConnectionTree {
    let mut arbre = ConnectionTree::nouveau();

    let mut exemples = NodeInfo::dossier("Exemples");
    exemples.descr = "Dossier de démonstration".to_string();
    exemples.ec2_region = String::new();

    let mut ssh_local = NodeInfo::connexion("SSH local");
    ssh_local.hostname = "127.0.0.1".to_string();
    ssh_local.port = 22;
    ssh_local.protocol = Protocol::SSH2;
    ssh_local.username = "user-demo".to_string();
    ssh_local.password = "D3mo-P@ss".to_string();
    ssh_local.descr = "Poste de démonstration".to_string();
    ssh_local.icon = "SSH".to_string();
    ssh_local.panel = "Général".to_string();
    ssh_local.color = "#FF8800".to_string();
    ssh_local.ec2_region = String::new();

    let mut rdp_local = NodeInfo::connexion("RDP local");
    rdp_local.hostname = "192.0.2.10".to_string();
    rdp_local.port = 3389;
    rdp_local.protocol = Protocol::RDP;
    rdp_local.username = "user-demo".to_string();
    rdp_local.domain = "MONDOMAINE".to_string();
    rdp_local.password = "D3mo-P@ss!".to_string();
    rdp_local.descr = "Bureau à distance de démonstration".to_string();
    rdp_local.ec2_region = String::new();

    let mut ssh_distant = NodeInfo::connexion("SSH distant");
    ssh_distant.hostname = "198.51.100.20".to_string();
    ssh_distant.port = 22;
    ssh_distant.protocol = Protocol::SSH2;
    ssh_distant.username = "user-demo".to_string();
    ssh_distant.password = "D3mo-P@ss".to_string();
    ssh_distant.ec2_region = String::new();

    let mut telnet_local = NodeInfo::connexion("Telnet local");
    telnet_local.hostname = "127.0.0.1".to_string();
    telnet_local.port = 23;
    telnet_local.protocol = Protocol::Telnet;
    telnet_local.ec2_region = String::new();

    let mut sous_dossier = NodeInfo::dossier("Exemples imbriqués");
    sous_dossier.username = "user-demo".to_string();
    sous_dossier.domain = "demo.example".to_string();
    sous_dossier.password = "D3mo-P@ss".to_string();
    sous_dossier.ec2_region = String::new();

    let mut heritant = NodeInfo::connexion("RDP local");
    heritant.hostname = "198.51.100.21".to_string();
    heritant.port = 3389;
    heritant.protocol = Protocol::RDP;
    heritant.ec2_region = String::new();
    heritant.inheritance.username = true;
    heritant.inheritance.password = true;
    heritant.inheritance.domain = true;

    sous_dossier.children.push(heritant);
    exemples.children.push(ssh_local);
    exemples.children.push(rdp_local);
    exemples.children.push(ssh_distant);
    exemples.children.push(telnet_local);
    exemples.children.push(sous_dossier);
    arbre.racine.ec2_region = String::new();
    arbre.racine.children.push(exemples);
    arbre
}

/// Variante « chiffrée » : même arbre, mot de passe maître de démonstration.
pub fn arbre_demonstration_chiffre() -> ConnectionTree {
    let mut arbre = arbre_demonstration();
    arbre.mot_de_passe_maitre = "D3mo-P@ss".to_string();
    arbre
}
