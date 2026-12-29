//! Tests de la négociation telnet — **sans vrai serveur** : machine d'état IAC
//! pure, puis socket locale (127.0.0.1) simulant un serveur. Fixtures
//! fictives uniquement.

use std::time::Duration;

use moskito_net::telnet::{echapper_iac, NegociationIac};
use moskito_net::{SessionConfig, SessionEvent};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

// ----- Machine d'état IAC (tests déterministes, buffer par buffer) -----

#[test]
fn iac_coupe_entre_deux_lectures_attend_l_octet_manquant() {
    let mut negociation = NegociationIac::nouvelle();

    // « IAC WILL SGA » coupé entre la commande (251) et l'option (3).
    let premiere = negociation.pousser(&[255, 251]);
    assert!(premiere.donnees.is_empty());
    assert!(premiere.reponses.is_empty()); // pas de réponse tant que l'option manque

    let seconde = negociation.pousser(&[3]);
    assert!(seconde.donnees.is_empty());
    assert_eq!(seconde.reponses, vec![255, 254, 3]); // refus : DONT 3
}

#[test]
fn iac_double_renvoye_un_octet_0xff() {
    let mut negociation = NegociationIac::nouvelle();
    let sortie = negociation.pousser(&[255, 255]);
    assert_eq!(sortie.donnees, vec![255]);
    assert!(sortie.reponses.is_empty());
}

#[test]
fn do_et_will_sont_refuses_poliment() {
    let mut negociation = NegociationIac::nouvelle();
    // DO NAWS (31), WILL TTYPE (24), puis « hi ».
    let sortie = negociation.pousser(&[255, 253, 31, 255, 251, 24, b'h', b'i']);
    assert_eq!(sortie.donnees, b"hi");
    // Refus : WONT 31 puis DONT 24 — les options ne sont jamais activées.
    assert_eq!(sortie.reponses, vec![255, 252, 31, 255, 254, 24]);
}

#[test]
fn wont_et_dont_du_serveur_sont_ignorees() {
    let mut negociation = NegociationIac::nouvelle();
    // WONT NAWS, DONT TTYPE : aucune réponse (évite les boucles de négociation).
    let sortie = negociation.pousser(&[255, 252, 31, 255, 254, 24, b'!']);
    assert_eq!(sortie.donnees, b"!");
    assert!(sortie.reponses.is_empty());
}

#[test]
fn sous_negociation_ignoree_meme_coupee() {
    let mut negociation = NegociationIac::nouvelle();

    // « IAC SB NAWS 0 80 0 24 IAC SE » coupé en pleine sous-négociation.
    let premiere = negociation.pousser(&[255, 250, 31, 0, 80]);
    assert!(premiere.donnees.is_empty());
    assert!(premiere.reponses.is_empty());

    let seconde = negociation.pousser(&[0, 24, 255]);
    assert!(seconde.donnees.is_empty());

    // SE (240) clos la sous-négociation : les données reprennent après.
    let troisieme = negociation.pousser(&[240, b'X']);
    assert_eq!(troisieme.donnees, b"X");
}

#[test]
fn commandes_iac_simples_ignorees() {
    let mut negociation = NegociationIac::nouvelle();
    // NOP (241) et GA (249) : ignorées, données intactes de part et d'autre.
    let sortie = negociation.pousser(&[255, 241, b'A', 255, 249, b'B']);
    assert_eq!(sortie.donnees, b"AB");
    assert!(sortie.reponses.is_empty());
}

#[test]
fn sequences_vt_ne_sont_jamais_filtrees() {
    let mut negociation = NegociationIac::nouvelle();
    // ESC[31m + BEL : le flux de l'émulateur passe tel quel.
    let entree = vec![0x1B, b'[', b'3', b'1', b'm', 0x07];
    let sortie = negociation.pousser(&entree);
    assert_eq!(sortie.donnees, entree);
    assert!(sortie.reponses.is_empty());
}

#[test]
fn echappement_iac_des_donnees_envoyees() {
    // 0xFF des données devient 0xFF 0xFF (IAC doublé).
    assert_eq!(echapper_iac(&[b'a', 255, b'b']), vec![b'a', 255, 255, b'b']);
    assert_eq!(echapper_iac(&[]), Vec::<u8>::new());
    assert_eq!(echapper_iac(&[255, 255]), vec![255, 255, 255, 255]);
}

// ----- Session complète sur une socket locale (serveur simulé) -----

/// Configuration de démonstration (valeurs fictives, hôte local).
fn config_locale(port: u16) -> SessionConfig {
    SessionConfig {
        host: "127.0.0.1".to_string(),
        port,
        username: "user-demo".to_string(),
        ..SessionConfig::default()
    }
}

#[tokio::test]
async fn session_telnet_complete_avec_un_serveur_simule() {
    let serveur = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind 127.0.0.1");
    let port = serveur.local_addr().expect("adresse locale").port();

    // Serveur simulé : négociation coupée en deux écritures, données « ok »,
    // puis vérification de la saisie (0xFF échappé) et de la déconnexion.
    let simulation = tokio::spawn(async move {
        let (mut socket, _) = serveur.accept().await.expect("accept");
        // DO NAWS coupé en deux écritures (IAC volontairement séparé).
        socket.write_all(&[255, 253]).await.expect("écriture 1");
        tokio::time::sleep(Duration::from_millis(50)).await;
        socket.write_all(&[31, 255, 251, 24, b'o', b'k']).await.expect("écriture 2");

        // Refus attendus : WONT 31, DONT 24 (3 octets chacun).
        let mut refus = [0u8; 6];
        socket.read_exact(&mut refus).await.expect("refus");
        assert_eq!(refus, [255, 252, 31, 255, 254, 24]);

        // Saisie : « x » puis 0xFF échappé en 0xFF 0xFF.
        let mut saisie = [0u8; 3];
        socket.read_exact(&mut saisie).await.expect("saisie");
        assert_eq!(saisie, [b'x', 255, 255]);

        // L'application ferme : le socket est clos proprement.
        let mut fin = [0u8; 1];
        assert_eq!(socket.read(&mut fin).await.expect("fin"), 0);
    });

    let (mut session, mut evenements) = moskito_net::telnet::TelnetSession::connect(config_locale(port));

    // 1. Connexion.
    match evenements.recv().await {
        Some(SessionEvent::Connected { banner: None }) => {}
        autre => panic!("Connected attendu, reçu : {autre:?}"),
    }
    assert!(session.is_connected());

    // 2. Données utiles : uniquement « ok » (la négociation est filtrée).
    let mut recu = Vec::new();
    while recu != b"ok" {
        match evenements.recv().await {
            Some(SessionEvent::Output(donnees)) => recu.extend(donnees),
            autre => panic!("Output attendu, reçu : {autre:?}"),
        }
    }

    // 3. Saisie transmise avec échappement IAC.
    session.send_input(&[b'x', 255]);

    // 4. Fermeture demandée par l'application : événement Closed.
    drop(session);
    match evenements.recv().await {
        Some(SessionEvent::Closed { reason }) => {
            assert_eq!(reason, "Session fermée par l'application.");
        }
        autre => panic!("Closed attendu, reçu : {autre:?}"),
    }

    simulation.await.expect("simulation serveur");
}

#[tokio::test]
async fn session_telnet_refuse_un_hote_injoignable() {
    // Port réservé puis relâché : plus aucun serveur n'y écoute, la connexion
    // TCP est refusée aussitôt.
    let prise = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind 127.0.0.1");
    let port = prise.local_addr().expect("adresse locale").port();
    drop(prise);

    let (poignee, mut evenements) = moskito_net::telnet::TelnetSession::connect(config_locale(port));
    assert!(!poignee.is_connected());

    match evenements.recv().await {
        Some(SessionEvent::Error(message)) => {
            assert!(
                message.contains(&format!("connexion à 127.0.0.1:{port} impossible")),
                "{message}"
            );
        }
        autre => panic!("Error attendu, reçu : {autre:?}"),
    }
    match evenements.recv().await {
        Some(SessionEvent::Closed { reason }) => assert_eq!(reason, "session non établie"),
        autre => panic!("Closed attendu, reçu : {autre:?}"),
    }
}
