//! Tests des messages d'erreur en français : classification TCP/TLS/négociation
//! et libellés exploitables par l'UI. Fixtures **fictives** uniquement.

use std::io;

use ironrdp_connector::{ConnectorError, ConnectorErrorKind, ConnectorErrorExt, NegotiationFailure};
use ironrdp_pdu::nego::FailureCode;
use moskito_rdp::ErreurRdp;

#[test]
fn refus_tcp_message_fr() {
    let erreur = ErreurRdp::Refuse {
        hote: "127.0.0.1".to_string(),
        port: 1,
    };
    let message = erreur.message();
    assert!(message.contains("refusée"), "{message}");
    assert!(message.contains("127.0.0.1:1"), "{message}");
}

#[test]
fn injoignable_message_fr() {
    let erreur = ErreurRdp::Injoignable {
        hote: "demo.example".to_string(),
        port: 3389,
        cause: "délai de connexion dépassé".to_string(),
    };
    let message = erreur.message();
    assert!(message.contains("injoignable"), "{message}");
    assert!(message.contains("demo.example:3389"), "{message}");
    assert!(message.contains("délai de connexion dépassé"), "{message}");
}

#[test]
fn authentification_message_fr() {
    let message = ErreurRdp::Authentification("détail".to_string()).message();
    assert!(message.contains("Authentification refusée"), "{message}");
    assert!(message.contains("mot de passe"), "{message}");
}

#[test]
fn tls_message_fr() {
    let message = ErreurRdp::Tls("certificat invalide".to_string()).message();
    assert!(message.contains("TLS"), "{message}");
    assert!(message.contains("certificat invalide"), "{message}");
}

#[test]
fn session_message_fr() {
    let message = ErreurRdp::Session("flux interrompu".to_string()).message();
    assert!(message.contains("interrompue"), "{message}");
    assert!(message.contains("flux interrompu"), "{message}");
}

#[test]
fn classification_tcp_connection_refused() {
    let erreur = ErreurRdp::depuis_tcp("127.0.0.1", 1, &io::Error::from(io::ErrorKind::ConnectionRefused));
    assert_eq!(
        erreur,
        ErreurRdp::Refuse {
            hote: "127.0.0.1".to_string(),
            port: 1
        }
    );
}

#[test]
fn classification_tcp_delai() {
    let erreur = ErreurRdp::depuis_tcp("demo.example", 3389, &io::Error::from(io::ErrorKind::TimedOut));
    match erreur {
        ErreurRdp::Injoignable { cause, .. } => assert!(cause.contains("délai"), "{cause}"),
        autre => panic!("classification inattendue : {autre:?}"),
    }
}

#[test]
fn classification_tcp_autre() {
    let erreur = ErreurRdp::depuis_tcp("demo.example", 3389, &io::Error::from(io::ErrorKind::HostUnreachable));
    match erreur {
        ErreurRdp::Injoignable { hote, port, .. } => {
            assert_eq!(hote, "demo.example");
            assert_eq!(port, 3389);
        }
        autre => panic!("classification inattendue : {autre:?}"),
    }
}

#[test]
fn negociation_nla_exigee() {
    let echec = NegotiationFailure::from(FailureCode::HYBRID_REQUIRED_BY_SERVER);
    let message = moskito_rdp::error::message_negociation(&echec);
    assert!(message.contains("NLA"), "{message}");
    assert!(message.contains("CredSSP"), "{message}");
}

#[test]
fn negociation_tls_refuse() {
    let echec = NegotiationFailure::from(FailureCode::SSL_NOT_ALLOWED_BY_SERVER);
    let message = moskito_rdp::error::message_negociation(&echec);
    assert!(message.contains("TLS"), "{message}");
}

#[test]
fn negociation_certificat_absent() {
    let echec = NegotiationFailure::from(FailureCode::SSL_CERT_NOT_ON_SERVER);
    let message = moskito_rdp::error::message_negociation(&echec);
    assert!(message.contains("certificat"), "{message}");
}

#[test]
fn negociation_entra_non_prise_en_charge() {
    let echec = NegotiationFailure::from(FailureCode::ENTRA_AUTH_REQUIRED_BY_SERVER);
    let message = moskito_rdp::error::message_negociation(&echec);
    assert!(message.contains("Entra"), "{message}");
    assert!(message.contains("non prise en charge"), "{message}");
}

#[test]
fn negociation_code_inconnu() {
    let echec = NegotiationFailure::from(FailureCode::from(0x1234_5678u32));
    let message = moskito_rdp::error::message_negociation(&echec);
    assert!(message.contains("0x12345678"), "{message}");
}

#[test]
fn classification_connecteur_negociation() {
    let echec = NegotiationFailure::from(FailureCode::HYBRID_REQUIRED_BY_SERVER);
    let erreur = ConnectorError::new("nego", ConnectorErrorKind::Negotiation(echec));
    let classe = ErreurRdp::depuis_connecteur("demo.example", 3389, &erreur);
    match classe {
        ErreurRdp::Negociation(detail) => assert!(detail.contains("NLA"), "{detail}"),
        autre => panic!("classification inattendue : {autre:?}"),
    }
}

#[test]
fn classification_connecteur_acces_refuse() {
    let erreur = ConnectorError::new("acces", ConnectorErrorKind::AccessDenied);
    let classe = ErreurRdp::depuis_connecteur("demo.example", 3389, &erreur);
    assert!(matches!(classe, ErreurRdp::Authentification(_)), "{classe:?}");
}

#[test]
fn classification_connecteur_flux_interrompu() {
    let erreur = ConnectorError::general("read frame");
    let classe = ErreurRdp::depuis_connecteur("demo.example", 3389, &erreur);
    let message = classe.message();
    assert!(message.contains("demo.example:3389"), "{message}");
    assert!(message.contains("interrompue"), "{message}");
}
