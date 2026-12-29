//! Tests du client RDP **sans vrai serveur** : erreurs de connexion (message
//! français), fausse négociation, mapping des entrées. Fixtures **fictives**
//! uniquement (`127.0.0.1`, `user-demo`, `D3mo-P@ss`).

use std::time::Duration;

use ironrdp_pdu::input::fast_path::{FastPathInputEvent, KeyboardFlags};
use ironrdp_pdu::input::mouse::PointerFlags;
use ironrdp_pdu::input::mouse_x::PointerXFlags;
use moskito_rdp::client::{
    MouseButton, RdpClient, evenement_deplacement, evenement_molette, evenement_touche, evenements_souris,
    evenements_unicode,
};
use moskito_rdp::{RdpConfig, RdpEvent};

fn config_test(port: u16) -> RdpConfig {
    RdpConfig {
        host: "127.0.0.1".to_string(),
        port,
        username: "user-demo".to_string(),
        password: Some("D3mo-P@ss".to_string()),
        domain: None,
        width: 800,
        height: 600,
        ..RdpConfig::default()
    }
}

/// Attend un événement (le délai couvre la séquence de connexion).
async fn attendre(reception: &mut tokio::sync::mpsc::Receiver<RdpEvent>) -> RdpEvent {
    tokio::time::timeout(Duration::from_secs(15), reception.recv())
        .await
        .expect("délai dépassé en attendant un événement RDP")
        .expect("canal d'événements clos")
}

// ----- Erreurs de connexion -----

#[tokio::test]
async fn connexion_refusee_message_fr() {
    // 127.0.0.1:1 : rien n'écoute sur le port 1 → refus TCP immédiat.
    let (mut client, mut evenements) = RdpClient::connect(config_test(1));
    match attendre(&mut evenements).await {
        RdpEvent::Error(message) => {
            assert!(message.contains("refusée"), "{message}");
            assert!(message.contains("127.0.0.1:1"), "{message}");
        }
        autre => panic!("événement inattendu : {autre:?}"),
    }
    match attendre(&mut evenements).await {
        RdpEvent::Disconnected { reason } => assert!(!reason.is_empty()),
        autre => panic!("événement inattendu : {autre:?}"),
    }
    // Les entrées après la fin ne doivent pas paniquer.
    client.send_mouse(1, 1, MouseButton::Left, true);
    client.send_key(0x1C, true, false);
    client.send_unicode('a' as u16);
    client.resize(1024, 768);
    client.disconnect();
}

#[tokio::test]
async fn serveur_coupant_la_connexion_message_fr() {
    // Faux serveur : accepte puis coupe immédiatement.
    let serveur = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = serveur.local_addr().unwrap().port();
    let tache = tokio::spawn(async move {
        let (socket, _) = serveur.accept().await.unwrap();
        drop(socket);
    });

    let (_client, mut evenements) = RdpClient::connect(config_test(port));
    match attendre(&mut evenements).await {
        RdpEvent::Error(message) => {
            assert!(message.contains("interrompue"), "{message}");
            assert!(message.contains("127.0.0.1"), "{message}");
        }
        autre => panic!("événement inattendu : {autre:?}"),
    }
    match attendre(&mut evenements).await {
        RdpEvent::Disconnected { .. } => {}
        autre => panic!("événement inattendu : {autre:?}"),
    }
    tache.await.unwrap();
}

#[tokio::test]
async fn negociation_refusee_par_le_serveur_message_fr() {
    // Faux serveur RDP : répond à la requête de connexion X.224 par un échec
    // de négociation « SSL_NOT_ALLOWED_BY_SERVER » (TLS refusé).
    let serveur = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = serveur.local_addr().unwrap().port();
    let tache = tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (mut socket, _) = serveur.accept().await.unwrap();
        // Lire la requête X.224 du client (longueur variable).
        let mut tampon = [0u8; 512];
        let _ = socket.read(&mut tampon).await;
        // TPKT + X.224 Connection Confirm + RDP_NEG_FAILURE (SSL_NOT_ALLOWED).
        let echec = [
            0x03, 0x00, 0x00, 0x13, 0x0E, 0xD0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0x00, 0x08, 0x00, 0x02, 0x00,
            0x00, 0x00,
        ];
        socket.write_all(&echec).await.unwrap();
        // Rester ouvert le temps que le client traite l'échec.
        tokio::time::sleep(Duration::from_millis(500)).await;
    });

    let (_client, mut evenements) = RdpClient::connect(config_test(port));
    match attendre(&mut evenements).await {
        RdpEvent::Error(message) => {
            assert!(message.contains("Négociation"), "{message}");
            assert!(message.contains("TLS"), "{message}");
        }
        autre => panic!("événement inattendu : {autre:?}"),
    }
    match attendre(&mut evenements).await {
        RdpEvent::Disconnected { .. } => {}
        autre => panic!("événement inattendu : {autre:?}"),
    }
    tache.await.unwrap();
}

#[test]
fn sans_runtime_tokio_message_fr() {
    // Hors runtime tokio : les événements d'erreur partent immédiatement.
    let (mut client, mut evenements) = RdpClient::connect(config_test(1));
    match evenements.try_recv() {
        Ok(RdpEvent::Error(message)) => assert!(message.contains("runtime tokio"), "{message}"),
        autre => panic!("événement inattendu : {autre:?}"),
    }
    match evenements.try_recv() {
        Ok(RdpEvent::Disconnected { reason }) => assert!(!reason.is_empty()),
        autre => panic!("événement inattendu : {autre:?}"),
    }
    client.disconnect();
}

// ----- Mapping des entrées (testable sans serveur) -----

#[test]
fn touche_appui_puis_relachement() {
    match evenement_touche(0x1C, true, false) {
        FastPathInputEvent::KeyboardEvent(drapeaux, code) => {
            assert_eq!(drapeaux, KeyboardFlags::empty());
            assert_eq!(code, 0x1C);
        }
        autre => panic!("événement inattendu : {autre:?}"),
    }
    match evenement_touche(0x1C, false, false) {
        FastPathInputEvent::KeyboardEvent(drapeaux, code) => {
            assert_eq!(drapeaux, KeyboardFlags::RELEASE);
            assert_eq!(code, 0x1C);
        }
        autre => panic!("événement inattendu : {autre:?}"),
    }
}

#[test]
fn touche_etendue() {
    match evenement_touche(0x48, true, true) {
        FastPathInputEvent::KeyboardEvent(drapeaux, code) => {
            assert_eq!(drapeaux, KeyboardFlags::EXTENDED);
            assert_eq!(code, 0x48);
        }
        autre => panic!("événement inattendu : {autre:?}"),
    }
}

#[test]
fn touche_scancode_sur_huit_bits() {
    match evenement_touche(0x11C, true, true) {
        FastPathInputEvent::KeyboardEvent(_, code) => assert_eq!(code, 0x1C),
        autre => panic!("événement inattendu : {autre:?}"),
    }
}

#[test]
fn souris_bouton_gauche_appui() {
    // Déplacement SÉPARÉ du bouton : un bouton combiné à `MOVE` est traité
    // comme un simple déplacement par certains serveurs (clics sans effet).
    let evenements = evenements_souris(10, 20, MouseButton::Left, true);
    assert_eq!(evenements.len(), 2);
    match &evenements[0] {
        FastPathInputEvent::MouseEvent(pdu) => {
            assert_eq!(pdu.flags, PointerFlags::MOVE);
            assert_eq!((pdu.x_position, pdu.y_position), (10, 20));
        }
        autre => panic!("événement inattendu : {autre:?}"),
    }
    match &evenements[1] {
        FastPathInputEvent::MouseEvent(pdu) => {
            assert_eq!(pdu.flags, PointerFlags::LEFT_BUTTON | PointerFlags::DOWN);
            assert_eq!((pdu.x_position, pdu.y_position), (10, 20));
        }
        autre => panic!("événement inattendu : {autre:?}"),
    }
}

#[test]
fn souris_bouton_droit_relachement() {
    let evenements = evenements_souris(10, 20, MouseButton::Right, false);
    match &evenements[1] {
        FastPathInputEvent::MouseEvent(pdu) => {
            // Le relâchement nomme le bouton sans le drapeau DOWN.
            assert_eq!(pdu.flags, PointerFlags::RIGHT_BUTTON);
        }
        autre => panic!("événement inattendu : {autre:?}"),
    }
}

#[test]
fn souris_bouton_central() {
    let evenements = evenements_souris(0, 0, MouseButton::Middle, true);
    match &evenements[1] {
        FastPathInputEvent::MouseEvent(pdu) => {
            assert!(pdu.flags.contains(PointerFlags::MIDDLE_BUTTON_OR_WHEEL));
            assert!(pdu.flags.contains(PointerFlags::DOWN));
            assert!(!pdu.flags.contains(PointerFlags::MOVE));
        }
        autre => panic!("événement inattendu : {autre:?}"),
    }
}

#[test]
fn souris_boutons_lateraux() {
    let evts = evenements_souris(5, 5, MouseButton::X1, true);
    assert_eq!(evts.len(), 2);
    match &evts[1] {
        FastPathInputEvent::MouseEventEx(pdu) => {
            assert_eq!(pdu.flags, PointerXFlags::BUTTON1 | PointerXFlags::DOWN);
        }
        autre => panic!("événement inattendu : {autre:?}"),
    }
    match &evenements_souris(5, 5, MouseButton::X2, false)[1] {
        FastPathInputEvent::MouseEventEx(pdu) => {
            assert_eq!(pdu.flags, PointerXFlags::BUTTON2);
        }
        autre => panic!("événement inattendu : {autre:?}"),
    }
}

#[test]
fn molette_bornee_a_la_plage_rdp() {
    match evenement_molette(1, 2, 1000) {
        FastPathInputEvent::MouseEvent(pdu) => {
            assert!(pdu.flags.contains(PointerFlags::VERTICAL_WHEEL));
            assert_eq!(pdu.number_of_wheel_rotation_units, 255);
        }
        autre => panic!("événement inattendu : {autre:?}"),
    }
    match evenement_molette(1, 2, -1000) {
        FastPathInputEvent::MouseEvent(pdu) => assert_eq!(pdu.number_of_wheel_rotation_units, -256),
        autre => panic!("événement inattendu : {autre:?}"),
    }
}

#[test]
fn deplacement_sans_bouton_porte_la_position() {
    match evenement_deplacement(640, 360) {
        FastPathInputEvent::MouseEvent(pdu) => {
            assert!(pdu.flags.contains(PointerFlags::MOVE));
            assert!(!pdu.flags.contains(PointerFlags::DOWN));
            assert_eq!(pdu.number_of_wheel_rotation_units, 0);
            assert_eq!((pdu.x_position, pdu.y_position), (640, 360));
        }
        autre => panic!("événement inattendu : {autre:?}"),
    }
}

#[test]
fn unicode_appui_puis_relachement() {
    let evenements = evenements_unicode('é' as u16);
    assert_eq!(evenements.len(), 2);
    assert_eq!(
        evenements[0],
        FastPathInputEvent::UnicodeKeyboardEvent(KeyboardFlags::empty(), 0x00E9)
    );
    assert_eq!(
        evenements[1],
        FastPathInputEvent::UnicodeKeyboardEvent(KeyboardFlags::RELEASE, 0x00E9)
    );
}

/// Régression : le serveur accepte la sécurité renforcée, le client passe en
/// TLS. Deux moteurs de chiffrement étant présents dans le binaire, `rustls`
/// ne savait pas lequel prendre et paniquait — tout Moskito se fermait.
#[tokio::test]
async fn le_passage_en_tls_ne_panique_pas() {
    let serveur = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = serveur.local_addr().unwrap().port();
    let tache = tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (mut socket, _) = serveur.accept().await.unwrap();
        let mut tampon = [0u8; 512];
        let _ = socket.read(&mut tampon).await;
        // Connection Confirm + RDP_NEG_RSP : protocole « HYBRID » retenu.
        let accord = [
            0x03, 0x00, 0x00, 0x13, 0x0E, 0xD0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x08, 0x00, 0x02, 0x00,
            0x00, 0x00,
        ];
        socket.write_all(&accord).await.unwrap();
        // Le client envoie son salut TLS, on coupe.
        let _ = socket.read(&mut tampon).await;
    });

    let (_client, mut evenements) = RdpClient::connect(config_test(port));
    match attendre(&mut evenements).await {
        RdpEvent::Error(message) => assert!(message.contains("TLS"), "{message}"),
        autre => panic!("événement inattendu : {autre:?}"),
    }
    tache.await.unwrap();
}

/// Faux serveur : accepte la sécurité renforcée puis présente un certificat
/// auto-signé. Renvoie le port et l'empreinte du certificat.
async fn serveur_auto_signe() -> (u16, String) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio_rustls::rustls;

    let signe = rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_string()]).unwrap();
    let der = signe.cert.der().clone();
    let cle = rustls::pki_types::PrivateKeyDer::try_from(signe.signing_key.serialize_der()).unwrap();
    let conf = rustls::ServerConfig::builder_with_provider(std::sync::Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(vec![der.clone()], cle)
    .unwrap();
    let accepteur = tokio_rustls::TlsAcceptor::from(std::sync::Arc::new(conf));

    let serveur = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = serveur.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = serveur.accept().await {
            let mut tampon = [0u8; 512];
            let _ = socket.read(&mut tampon).await;
            let accord = [
                0x03, 0x00, 0x00, 0x13, 0x0E, 0xD0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00,
                0x08, 0x00, 0x02, 0x00, 0x00, 0x00,
            ];
            if socket.write_all(&accord).await.is_err() {
                continue;
            }
            if let Ok(mut tls) = accepteur.accept(socket).await {
                // Le client commence l'authentification : on raccroche.
                let _ = tls.read(&mut tampon).await;
            }
        }
    });
    (port, moskito_rdp::client::empreinte_certificat(&der))
}

/// Premier événement d'une connexion au faux serveur.
async fn premier_evenement(
    port: u16,
    certificat: moskito_rdp::Certificat,
    acceptees: Vec<String>,
) -> Vec<RdpEvent> {
    let cfg = RdpConfig {
        certificat,
        empreintes_acceptees: acceptees,
        ..config_test(port)
    };
    let (_client, mut evenements) = RdpClient::connect(cfg);
    let mut recus = Vec::new();
    loop {
        match attendre(&mut evenements).await {
            RdpEvent::Disconnected { .. } => return recus,
            autre => recus.push(autre),
        }
    }
}

#[tokio::test]
async fn certificat_auto_signe_selon_la_politique_choisie() {
    use moskito_rdp::Certificat;
    let (port, empreinte) = serveur_auto_signe().await;

    let refus = premier_evenement(port, Certificat::Refuser, Vec::new()).await;
    assert!(
        matches!(&refus[..], [RdpEvent::Error(m)] if m.contains("refusé") && m.contains(&empreinte)),
        "{refus:?}"
    );

    let demande = premier_evenement(port, Certificat::Demander, Vec::new()).await;
    assert_eq!(demande, vec![RdpEvent::CertificatInconnu { empreinte: empreinte.clone() }]);

    // Accepté une fois : TLS passe, l'échec vient ensuite (faux serveur).
    let connu = premier_evenement(port, Certificat::Demander, vec![empreinte.clone()]).await;
    assert!(
        matches!(&connu[..], [RdpEvent::Error(m)] if !m.contains("certificat")),
        "{connu:?}"
    );
}
