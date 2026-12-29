//! Tests de compatibilité `confCons.xml` : lecture des fichiers produits par le
//! .NET (fixtures existantes + fichiers de référence du bâti .NET), écriture au
//! format v2.9, aller-retour, héritage. Fixtures 100 % fictives.

mod helpers;

use helpers::{arbre_demonstration, arbre_demonstration_chiffre, fixture, normaliser};
use moskito_core::confcons::{ecrire, lire, OptionsEcriture};
use moskito_core::model::{TreeNodeType, MOT_DE_PASSE_DEFAUT};
use moskito_core::{CoreError, Protocol};

// ----- Lecture des fichiers produits par Moskito .NET -----

#[test]
fn lit_le_fichier_clair_v29_produit_par_dotnet() {
    let arbre = lire(&fixture("dotnet-clear-v29.xml"), MOT_DE_PASSE_DEFAUT).attendu_ok();

    assert_eq!(arbre.racine.name, "Connections");
    assert_eq!(arbre.racine.children.len(), 1);

    let exemples = &arbre.racine.children[0];
    assert_eq!(exemples.name, "Exemples");
    assert_eq!(exemples.node_type, TreeNodeType::Container);
    assert_eq!(exemples.children.len(), 5);

    let ssh_local = &exemples.children[0];
    assert_eq!(ssh_local.name, "SSH local");
    assert_eq!(ssh_local.hostname, "127.0.0.1");
    assert_eq!(ssh_local.port, 22);
    assert_eq!(ssh_local.protocol, Protocol::SSH2);
    assert_eq!(ssh_local.username, "user-demo");
    // Le mot de passe est écrit chiffré par le .NET, il doit être lisible ici.
    assert_eq!(ssh_local.password, "D3mo-P@ss");
    assert_eq!(ssh_local.color, "#FF8800");

    let rdp_local = &exemples.children[1];
    assert_eq!(rdp_local.domain, "MONDOMAINE");
    assert_eq!(rdp_local.password, "D3mo-P@ss!");
}

#[test]
fn lit_le_fichier_chiffre_v29_produit_par_dotnet() {
    let arbre = lire(&fixture("dotnet-encrypted-v29.xml"), "D3mo-P@ss").attendu_ok();
    let exemples = &arbre.racine.children[0];
    let ssh_local = &exemples.children[0];
    assert_eq!(ssh_local.name, "SSH local");
    assert_eq!(ssh_local.password, "D3mo-P@ss");

    // Mauvais mot de passe maître : authentification refusée.
    let erreur = lire(&fixture("dotnet-encrypted-v29.xml"), "Mauvais-Mot-De-Passe")
        .expect_err("un mauvais mot de passe doit échouer");
    assert!(matches!(erreur, CoreError::MotDePasseIncorrect));
}

#[test]
fn lit_le_fichier_chiffrement_complet_v29_produit_par_dotnet() {
    let arbre = lire(&fixture("dotnet-fullenc-v29.xml"), "D3mo-P@ss").attendu_ok();
    let exemples = &arbre.racine.children[0];
    assert_eq!(exemples.name, "Exemples");
    assert_eq!(exemples.children.len(), 5);
    let imbrique = &exemples.children[4];
    assert_eq!(imbrique.name, "Exemples imbriqués");
    let heritant = &imbrique.children[0];
    assert_eq!(heritant.hostname, "198.51.100.21");
    // Le champ propre est vide (mot de passe hérité, règle 2.8/2.9) ; la
    // valeur effective vient du dossier parent.
    assert_eq!(heritant.password, "");
    assert!(heritant.inheritance.password);
    assert_eq!(imbrique.password, "D3mo-P@ss");

    let erreur = lire(&fixture("dotnet-fullenc-v29.xml"), "Mauvais-Mot-De-Passe")
        .expect_err("un mauvais mot de passe doit échouer");
    assert!(matches!(erreur, CoreError::MotDePasseIncorrect));
}

// ----- Lecture des fixtures historiques du dépôt .NET -----

#[test]
fn lit_la_fixture_v2_5_chiffree_en_legacy() {
    // v2.5 : champs chiffrés en AES-128-CBC/MD5 avec le mot de passe par défaut.
    let arbre = lire(&fixture("confCons_v2_5.xml"), MOT_DE_PASSE_DEFAUT).attendu_ok();

    assert_eq!(arbre.racine.children.len(), 3);
    let folder1 = &arbre.racine.children[0];
    assert_eq!(folder1.name, "Folder1");
    assert_eq!(folder1.node_type, TreeNodeType::Container);
    let connexion = &folder1.children[0];
    assert_eq!(connexion.name, "Connection1.1");
    assert_eq!(connexion.username, "userFolder1");
    assert_eq!(connexion.domain, "domainFolder1");
    assert_eq!(connexion.password, "folder1");
    assert_eq!(connexion.protocol, Protocol::RDP);
    assert_eq!(connexion.port, 3389);

    // L'héritage « complet » d'un nœud imbriqué est lu.
    let folder2 = &arbre.racine.children[1];
    let folder22 = folder2
        .children
        .iter()
        .find(|n| n.name == "Folder2.2")
        .expect("Folder2.2 présent");
    let heritant = folder22
        .children
        .iter()
        .find(|n| n.name == "InheritalAllConnection")
        .expect("InheritalAllConnection présent");
    assert!(heritant.inheritance.username);
    assert!(heritant.inheritance.password);
    assert!(heritant.inheritance.domain);
    assert_eq!(heritant.password, "folder2");

    let racine_connexion = &arbre.racine.children[2];
    assert_eq!(racine_connexion.name, "rootConnection");
    assert_eq!(racine_connexion.password, "rootpassword");
}

#[test]
fn lit_la_fixture_v2_6_claire() {
    let arbre = lire(&fixture("confCons_v2_6.xml"), MOT_DE_PASSE_DEFAUT).attendu_ok();
    assert_eq!(arbre.racine.children.len(), 3);

    let folder1 = &arbre.racine.children[0];
    assert_eq!(folder1.name, "Folder1");
    assert_eq!(folder1.children.len(), 3);

    let ssh = folder1
        .children
        .iter()
        .find(|n| n.name == "Connection1.3")
        .expect("Connection1.3 présent");
    assert_eq!(ssh.protocol, Protocol::SSH2);
    assert_eq!(ssh.port, 22);

    // Imbrication profonde préservée.
    let folder2 = &arbre.racine.children[1];
    let folder21 = folder2
        .children
        .iter()
        .find(|n| n.name == "Folder2.1")
        .expect("Folder2.1 présent");
    let folder211 = folder21
        .children
        .iter()
        .find(|n| n.name == "Folder2.1.1")
        .expect("Folder2.1.1 présent");
    assert!(folder211
        .children
        .iter()
        .any(|n| n.name == "Connection2.1.1.1"));
}

#[test]
fn lit_la_fixture_v2_6_chiffrement_complet() {
    let arbre =
        lire(&fixture("confCons_v2_6_passwordis_Password_fullencryption.xml"), "Password").attendu_ok();
    assert_eq!(arbre.racine.children.len(), 3);

    let erreur = lire(
        &fixture("confCons_v2_6_passwordis_Password_fullencryption.xml"),
        "WrongPassword",
    )
    .expect_err("un mauvais mot de passe doit échouer");
    assert!(matches!(erreur, CoreError::MotDePasseIncorrect));
}

// ----- Compatibilité stricte d'écriture (sortie Rust = sortie .NET) -----

#[test]
fn ecriture_rust_identique_au_dotnet_en_clair() {
    let produit = ecrire(&arbre_demonstration(), &OptionsEcriture::default()).attendu_ok();
    let attendu = fixture("dotnet-clear-v29.xml");
    assert_eq!(
        normaliser(&produit),
        normaliser(&attendu),
        "la sortie Rust doit être identique octet à octet à la sortie .NET (hors valeurs chiffrées)"
    );
}

#[test]
fn ecriture_rust_identique_au_dotnet_en_chiffre() {
    let produit = ecrire(&arbre_demonstration_chiffre(), &OptionsEcriture::default()).attendu_ok();
    let attendu = fixture("dotnet-encrypted-v29.xml");
    assert_eq!(normaliser(&produit), normaliser(&attendu));
}

// ----- Aller-retour Rust (écriture → lecture) -----

#[test]
fn aller_retour_clair() {
    let arbre = arbre_demonstration();
    let xml = ecrire(&arbre, &OptionsEcriture::default()).attendu_ok();
    let relu = lire(&xml, MOT_DE_PASSE_DEFAUT).attendu_ok();

    let exemples = &relu.racine.children[0];
    assert_eq!(exemples.name, "Exemples");
    assert_eq!(exemples.descr, "Dossier de démonstration");
    let ssh_local = &exemples.children[0];
    assert_eq!(ssh_local.password, "D3mo-P@ss");
    let rdp_local = &exemples.children[1];
    assert_eq!(rdp_local.password, "D3mo-P@ss!");
    assert_eq!(rdp_local.domain, "MONDOMAINE");
    // L'héritage survit à l'aller-retour.
    let imbrique = &exemples.children[4];
    let heritant = &imbrique.children[0];
    assert!(heritant.inheritance.username);
    assert!(heritant.inheritance.password);
    assert!(heritant.inheritance.domain);
}

#[test]
fn aller_retour_chiffre_et_chiffrement_complet() {
    let arbre = arbre_demonstration_chiffre();
    for chiffrement_complet in [false, true] {
        let options = OptionsEcriture {
            chiffrement_fichier_complet: chiffrement_complet,
            ..OptionsEcriture::default()
        };
        let xml = ecrire(&arbre, &options).attendu_ok();
        let relu = lire(&xml, "D3mo-P@ss").attendu_ok();
        let exemples = &relu.racine.children[0];
        assert_eq!(exemples.children.len(), 5);
        assert_eq!(exemples.children[0].password, "D3mo-P@ss");
        assert_eq!(exemples.children[1].password, "D3mo-P@ss!");
        assert_eq!(exemples.children[4].children[0].username, "user-demo");
    }
}

#[test]
fn aller_retour_conserve_les_champs_explicites() {
    let mut arbre = moskito_core::ConnectionTree::nouveau();
    let mut noeud = moskito_core::NodeInfo::connexion("srv");
    noeud.hostname = "127.0.0.1".to_string();
    noeud.port = 2222;
    noeud.protocol = Protocol::SSH2;
    noeud.panel = "Administration".to_string();
    noeud.tab_color = "#FF8800".to_string();
    noeud.icon = "Server".to_string();
    noeud.username = "user-demo".to_string();
    noeud.password = "D3mo-P@ss".to_string();
    arbre.racine.children.push(noeud);

    let xml = ecrire(&arbre, &OptionsEcriture::default()).attendu_ok();
    let relu = lire(&xml, MOT_DE_PASSE_DEFAUT).attendu_ok();
    let relu = &relu.racine.children[0];
    assert_eq!(relu.name, "srv");
    assert_eq!(relu.hostname, "127.0.0.1");
    assert_eq!(relu.port, 2222);
    assert_eq!(relu.protocol, Protocol::SSH2);
    assert_eq!(relu.panel, "Administration");
    assert_eq!(relu.tab_color, "#FF8800");
    assert_eq!(relu.icon, "Server");
    assert_eq!(relu.password, "D3mo-P@ss");
}

// ----- Héritage dossier → connexion -----

#[test]
fn heritage_resout_les_valeurs_du_dossier() {
    // Comme le test .NET : dossier parent, enfant héritant du mot de passe.
    let mut arbre = moskito_core::ConnectionTree::nouveau();
    let mut dossier = moskito_core::NodeInfo::dossier("dossier");
    dossier.username = "parent-user".to_string();
    dossier.password = "parent-pass".to_string();
    let mut enfant = moskito_core::NodeInfo::connexion("enfant");
    enfant.username = "propre".to_string();
    enfant.password = "propre-pass".to_string();
    enfant.inheritance.password = true;
    dossier.children.push(enfant);
    arbre.racine.children.push(dossier);

    let racine = &arbre.racine;
    let dossier = &arbre.racine.children[0];
    let enfant = &dossier.children[0];
    // Chemin complet : la racine, le dossier, le nœud lui-même.
    let chemin: Vec<&moskito_core::NodeInfo> = vec![racine, dossier, enfant];
    // Valeur héritée : celle du dossier.
    assert_eq!(
        moskito_core::NodeInfo::valeur_effective(&chemin, |n| n.password.as_str(), |h| h.password),
        "parent-pass"
    );
    // Valeur propre conservée quand le drapeau est éteint.
    assert_eq!(
        moskito_core::NodeInfo::valeur_effective(&chemin, |n| n.username.as_str(), |h| h.username),
        "propre"
    );
}

#[test]
fn heritage_depuis_les_fichiers_dotnet() {
    let arbre = lire(&fixture("dotnet-clear-v29.xml"), MOT_DE_PASSE_DEFAUT).attendu_ok();
    // « RDP local » imbriqué hérite de « Exemples imbriqués ».
    let imbrique = &arbre.racine.children[0].children[4];
    let heritant = &imbrique.children[0];
    assert!(heritant.inheritance.username);
    assert!(heritant.inheritance.password);
    let chemin: Vec<&moskito_core::NodeInfo> =
        vec![&arbre.racine, &arbre.racine.children[0], imbrique, heritant];
    assert_eq!(
        moskito_core::NodeInfo::valeur_effective(&chemin, |n| n.username.as_str(), |h| h.username),
        "user-demo"
    );
    assert_eq!(
        moskito_core::NodeInfo::valeur_effective(&chemin, |n| n.password.as_str(), |h| h.password),
        "D3mo-P@ss"
    );
    assert_eq!(
        moskito_core::NodeInfo::valeur_effective(&chemin, |n| n.domain.as_str(), |h| h.domain),
        "demo.example"
    );
}

// ----- Rejets -----

#[test]
fn refuse_les_versions_hors_plage() {
    let trop_ancien = r#"<?xml version="1.0" encoding="utf-8"?>
<Connections Name="Connections" Export="false" Protected="" ConfVersion="2.4">
</Connections>"#;
    assert!(matches!(
        lire(trop_ancien, MOT_DE_PASSE_DEFAUT),
        Err(CoreError::VersionNonPriseEnCharge(_))
    ));

    let trop_recent = trop_ancien.replace("2.4", "3.0");
    assert!(matches!(
        lire(&trop_recent, MOT_DE_PASSE_DEFAUT),
        Err(CoreError::VersionNonPriseEnCharge(_))
    ));
}

/// Petit trait de confort : rend les échecs de test lisibles.
trait AttenduOk<T> {
    fn attendu_ok(self) -> T;
}

impl<T> AttenduOk<T> for Result<T, CoreError> {
    fn attendu_ok(self) -> T {
        match self {
            Ok(v) => v,
            Err(e) => panic!("résultat attendu, erreur obtenue : {e}"),
        }
    }
}

#[test]
fn les_redirections_sont_lues_et_reecrites_une_seule_fois() {
    let source = fixture("dotnet-clear-v29.xml")
        .replace("RedirectPorts=\"false\"", "RedirectPorts=\"true\"")
        .replace("RedirectPrinters=\"false\"", "RedirectPrinters=\"true\"")
        .replace("RedirectSmartCards=\"false\"", "RedirectSmartCards=\"true\"")
        .replace("RedirectKeys=\"false\"", "RedirectKeys=\"true\"");
    let arbre = lire(&source, MOT_DE_PASSE_DEFAUT).attendu_ok();
    let noeud = &arbre.racine.children[0].children[1];
    assert!(noeud.redirect_ports && noeud.redirect_printers);
    assert!(noeud.redirect_smart_cards && noeud.redirect_keys);
    assert!(noeud.extra.is_empty(), "{:?}", noeud.extra);

    // Un attribut en double rendrait le fichier illisible.
    let ecrit = ecrire(&arbre, &OptionsEcriture::default()).expect("écriture");
    for ligne in ecrit.lines().filter(|l| l.contains("<Node ")) {
        for attribut in ["RedirectPrinters", "PuttySession"] {
            assert_eq!(ligne.matches(&format!(" {attribut}=")).count(), 1, "{ligne}");
        }
    }
    let relu = lire(&ecrit, MOT_DE_PASSE_DEFAUT).attendu_ok();
    assert!(relu.racine.children[0].children[1].redirect_printers);
}

/// Jusqu'à la 1.5.0 en préparation, ces attributs étaient écrits deux fois : la
/// valeur reçue venait après la valeur par défaut. C'est elle qui compte.
#[test]
fn un_fichier_aux_attributs_en_double_retrouve_la_valeur_d_origine() {
    let source = fixture("dotnet-clear-v29.xml").replace(
        "RedirectWebAuthn=\"false\"",
        "RedirectWebAuthn=\"false\" RedirectPrinters=\"True\" PuttySession=\"Exemples\"",
    );
    let arbre = lire(&source, MOT_DE_PASSE_DEFAUT).attendu_ok();
    let noeud = &arbre.racine.children[0].children[1];
    assert!(noeud.redirect_printers);
    assert_eq!(noeud.putty_session, "Exemples");
}
