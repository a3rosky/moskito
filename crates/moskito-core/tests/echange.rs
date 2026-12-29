//! Export et import des connexions (données fictives).

use moskito_core::echange::{exporter, importer};
use moskito_core::error::CoreError;
use moskito_core::model::{ConnectionTree, NodeInfo, RdGatewayUsageMethod};

fn arbre() -> ConnectionTree {
    let mut arbre = ConnectionTree::nouveau();
    let mut dossier = NodeInfo::dossier("Exemples");
    let mut c = NodeInfo::connexion("Demo");
    c.hostname = "serveur.demo.example".to_string();
    c.username = "user-demo".to_string();
    c.password = "D3mo-secret-connexion".to_string();
    c.rd_gateway_usage_method = RdGatewayUsageMethod::Always;
    c.rd_gateway_hostname = "gateway.demo.example".to_string();
    c.rd_gateway_password = "D3mo-secret-passerelle".to_string();
    c.extra = vec![
        ("Ssh.Passphrase".to_string(), "D3mo-secret-cle".to_string()),
        ("Ssh.TunnelsLocaux".to_string(), "8080:127.0.0.1:80".to_string()),
    ];
    dossier.children.push(c);
    arbre.racine.children.push(dossier);
    arbre
}

fn relire(contenu: &str, mot_de_passe: &str) -> NodeInfo {
    let mut cible = NodeInfo::dossier("Cible");
    assert_eq!(importer(&mut cible, contenu, mot_de_passe).expect("import"), 1);
    cible.children[0].children[0].clone()
}

#[test]
fn un_export_lisible_ne_contient_aucun_secret() {
    let contenu = exporter(&arbre(), &[], None).expect("export");
    assert!(contenu.contains("serveur.demo.example"));
    assert!(!contenu.contains("D3mo-secret"), "{contenu}");
    let c = relire(&contenu, "");
    assert!(c.password.is_empty() && c.rd_gateway_password.is_empty());
    assert_eq!(c.rd_gateway_hostname, "gateway.demo.example");
    assert!(c.extra.iter().any(|(k, _)| k == "Ssh.TunnelsLocaux"), "{:?}", c.extra);
}

#[test]
fn un_export_avec_mots_de_passe_est_chiffre_en_entier() {
    let contenu = exporter(&arbre(), &[], Some("phrase-demo")).expect("export");
    for clair in ["D3mo-secret", "serveur.demo.example", "user-demo", "Exemples"] {
        assert!(!contenu.contains(clair), "{clair} lisible");
    }
    let mut cible = NodeInfo::dossier("Cible");
    for essai in ["", "faux"] {
        assert!(matches!(
            importer(&mut cible, &contenu, essai),
            Err(CoreError::MotDePasseIncorrect)
        ));
    }
    let c = relire(&contenu, "phrase-demo");
    assert_eq!(c.password, "D3mo-secret-connexion");
    assert_eq!(c.rd_gateway_password, "D3mo-secret-passerelle");
}

#[test]
fn un_mot_de_passe_vide_est_refuse() {
    assert!(matches!(
        exporter(&arbre(), &[], Some("")),
        Err(CoreError::MotDePasseVide)
    ));
}

#[test]
fn importer_deux_fois_ne_duplique_pas_les_identifiants() {
    let contenu = exporter(&arbre(), &[], None).expect("export");
    let mut cible = NodeInfo::dossier("Cible");
    importer(&mut cible, &contenu, "").unwrap();
    importer(&mut cible, &contenu, "").unwrap();
    assert_eq!(cible.children.len(), 2);
    assert_ne!(cible.children[0].id, cible.children[1].id);
}

#[test]
fn un_export_chiffre_coute_cher_a_deviner() {
    let mut source = moskito_core::model::ConnectionTree::nouveau();
    let mut connexion = moskito_core::model::NodeInfo::connexion("Demo");
    connexion.password = "motdepasse-demo".to_string();
    source.racine.children.push(connexion);
    let fichier = moskito_core::echange::exporter(&source, &[], Some("phrase-demo")).unwrap();
    let iterations: u32 = fichier
        .split("KdfIterations=\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .and_then(|s| s.parse().ok())
        .expect("attribut KdfIterations");
    assert!(iterations >= 100_000, "{iterations} itérations seulement");
}
