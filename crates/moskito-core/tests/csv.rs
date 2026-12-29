//! Tests de l'import CSV (comportement `CsvConnectionsImporter` .NET).

mod helpers;

use helpers::fixture;
use moskito_core::csv::{importer, lire_fichier_texte, parse_csv};
use moskito_core::Protocol;

#[test]
fn importe_la_fixture_de_reference() {
    let (arbre, resultat) = importer(&fixture("entries_sample.csv")).attendu_ok();

    assert_eq!(resultat.row_count, 9);
    assert_eq!(resultat.connection_count, 7);
    assert_eq!(resultat.folder_count, 5);
    assert!(resultat.warnings.is_empty());

    // Un dossier de premier niveau par groupe racine : Clients, Réseau.
    assert_eq!(arbre.racine.children.len(), 2);
    let clients = arbre.racine.enfant("Clients").expect("dossier Clients");
    assert_eq!(clients.descr, "Clients de production");
    // Les identifiants de la ligne « Dossier » sont reportés sur le dossier.
    assert_eq!(clients.username, "user-demo");
    assert_eq!(clients.domain, "demo.example");
    assert_eq!(clients.password, "D3mo-P@ss");

    // Chemins imbriqués : Clients\Alpha\Ancien, Clients\Beta, Réseau (racine).
    let alpha = clients.enfant("Alpha").expect("dossier Alpha");
    let ancien = alpha.enfant("Ancien").expect("dossier Ancien");
    let beta = clients.enfant("Beta").expect("dossier Beta");
    let reseau = arbre.racine.enfant("Réseau").expect("dossier Réseau");
    assert_eq!(alpha.username, "user-demo");
    assert_eq!(alpha.domain, "demo.example");
    assert!(ancien.children.iter().any(|n| n.name == "SRV-OLD"));
    assert!(reseau.children.iter().any(|n| n.name == "SW-CORE"));

    // Connexions : protocoles, ports, domaine, identifiants.
    let srv_app = alpha.enfant("SRV-APP").expect("SRV-APP");
    assert_eq!(srv_app.hostname, "10.0.0.12");
    assert_eq!(srv_app.port, 3389);
    assert_eq!(srv_app.protocol, Protocol::RDP);
    assert_eq!(srv_app.username, "user-demo");
    assert_eq!(srv_app.domain, "demo.example");
    assert_eq!(srv_app.password, "D3mo-P@ss!");
    assert_eq!(srv_app.descr, "Bureau de l'application");

    // Port vide : valeur par défaut du protocole.
    let srv_old = ancien.enfant("SRV-OLD").expect("SRV-OLD");
    assert_eq!(srv_old.port, 3389);
    assert_eq!(srv_old.descr, "Serveur décommissionné");

    let lnx_web = beta.enfant("LNX-WEB").expect("LNX-WEB");
    assert_eq!(lnx_web.protocol, Protocol::SSH2);
    assert_eq!(lnx_web.port, 22);
    assert_eq!(lnx_web.username, "deploy");
    assert_eq!(lnx_web.descr, "Serveur web nginx");

    // Ligne « web » : hôte pris dans WebUrl, protocole HTTP, port par défaut.
    let idrac = beta.enfant("Console iDRAC").expect("Console iDRAC");
    assert_eq!(idrac.protocol, Protocol::HTTP);
    assert_eq!(idrac.hostname, "https://10.0.2.30");
    assert_eq!(idrac.port, 80);
    // Guillemets RFC 4180 : la virgule de la description est préservée.
    assert_eq!(idrac.descr, "Carte de gestion, iDRAC 7");

    let sw_core = reseau.enfant("SW-CORE").expect("SW-CORE");
    assert_eq!(sw_core.protocol, Protocol::Telnet);
    assert_eq!(sw_core.hostname, "10.0.9.1");
    assert_eq!(sw_core.port, 23);
    assert_eq!(sw_core.username, "cisco");
}

#[test]
fn alias_d_entetes_et_types_inconnus() {
    // En-têtes alternatives (« Username », « Folder »…) + type inconnu → avertissement.
    let csv = "Folder,Username,Password,ConnectionType,Name,Host,Port\n\
               Groupe A,,,Bidule,console-1,127.0.0.1,1234\n";
    let (arbre, resultat) = importer(csv).attendu_ok();
    assert_eq!(resultat.connection_count, 1);
    assert_eq!(resultat.warnings.len(), 1);
    assert!(resultat.warnings[0].contains("Bidule"));
    let groupe = arbre.racine.enfant("Groupe A").expect("dossier Groupe A");
    let console = groupe.enfant("console-1").expect("console-1");
    assert_eq!(console.protocol, Protocol::RDP);
    assert_eq!(console.port, 1234);
    assert_eq!(console.username, "");
}

#[test]
fn port_illisible_retombe_sur_le_defaut() {
    let csv = "ConnectionType,Name,Group,Host,Port\nSSH shell,srv,,127.0.0.1,99999\n";
    let (_, resultat) = importer(csv).attendu_ok();
    assert_eq!(resultat.warnings.len(), 1);
    assert!(resultat.warnings[0].contains("99999"));
}

#[test]
fn parse_csv_gere_les_guillemets_et_le_bom() {
    let contenu = "\u{FEFF}Name,Description\n\"a,b\",\"dit \"\"bonjour\"\"\"\n";
    let lignes = parse_csv(contenu);
    assert_eq!(lignes.len(), 1);
    assert_eq!(lignes[0]["Name"], "a,b");
    assert_eq!(lignes[0]["Description"], "dit \"bonjour\"");
}

#[test]
fn lecture_encodage_utf8_et_windows_1252() {
    // UTF-8 valide : lu tel quel.
    let utf8 = "Name,Description\nsrv,démo\n".as_bytes().to_vec();
    assert!(lire_fichier_texte(&utf8).contains("démo"));

    // Octets non UTF-8 (é en Windows-1252 = 0xE9) : repli encodage historique.
    let mut cp1252 = b"Name,Description\nsrv,d".to_vec();
    cp1252.push(0xE9);
    cp1252.push(b'm');
    cp1252.push(b'o');
    assert!(lire_fichier_texte(&cp1252).contains("démo"));
}

/// Petit trait de confort : rend les échecs de test lisibles.
trait AttenduOk<T> {
    fn attendu_ok(self) -> T;
}

impl<T> AttenduOk<T> for Result<T, moskito_core::CoreError> {
    fn attendu_ok(self) -> T {
        match self {
            Ok(v) => v,
            Err(e) => panic!("résultat attendu, erreur obtenue : {e}"),
        }
    }
}
