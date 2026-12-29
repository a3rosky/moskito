//! Erreurs RDP en français : classification et messages exploitables par l'UI.
//!
//! Les messages suivent la règle du projet : **français, actionnables**, sans
//! jamais divulguer de secret (un mot de passe ne transite jamais par ici).

use std::fmt;
use std::io;

use ironrdp_connector::{ConnectorError, ConnectorErrorKind, NegotiationFailure};
use ironrdp_pdu::nego::FailureCode;

/// Erreur RDP classée, prête à être traduite en message d'interface.
///
/// [`ErreurRdp::message`] produit le libellé français affichable ; les
/// variantes permettent à l'UI d'adapter son affichage (bouton « Réessayer »,
/// ouverture de l'éditeur de connexion…).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurRdp {
    /// Le serveur est injoignable (adresse introuvable, route absente, délai dépassé).
    Injoignable {
        /// Hôte de la connexion.
        hote: String,
        /// Port de la connexion.
        port: u16,
        /// Cause technique (affichée en complément, jamais un secret).
        cause: String,
    },
    /// Le serveur a refusé la connexion TCP (aucun service à l'écoute).
    Refuse {
        /// Hôte de la connexion.
        hote: String,
        /// Port de la connexion.
        port: u16,
    },
    /// Échec de l'échange TLS (certificat, protocole, coupure pendant l'échange).
    Tls(String),
    /// La négociation RDP a été refusée par le serveur.
    Negociation(String),
    /// Authentification refusée (identifiants invalides ou droits insuffisants).
    Authentification(String),
    /// Erreur de session RDP (flux interrompu, message invalide, canal absent…).
    Session(String),
}

impl ErreurRdp {
    /// Message affichable en français.
    pub fn message(&self) -> String {
        match self {
            ErreurRdp::Refuse { hote, port } => format!(
                "Connexion refusée par {hote}:{port} — aucun serveur RDP n'écoute sur ce port."
            ),
            ErreurRdp::Injoignable { hote, port, cause } => format!(
                "Serveur {hote}:{port} injoignable — vérifiez l'adresse et le réseau ({cause})."
            ),
            ErreurRdp::Tls(cause) => {
                format!("Échange TLS impossible avec le serveur ({cause}).")
            }
            ErreurRdp::Negociation(detail) => {
                format!("Négociation RDP refusée par le serveur — {detail}")
            }
            ErreurRdp::Authentification(_) => "Authentification refusée par le serveur — \
                 vérifiez le nom d'utilisateur, le mot de passe et le domaine."
                .to_string(),
            ErreurRdp::Session(cause) => format!("Session RDP interrompue — {cause}"),
        }
    }

    /// Classifie une erreur d'entrée/sortie de la phase TCP.
    pub fn depuis_tcp(hote: &str, port: u16, erreur: &io::Error) -> Self {
        match erreur.kind() {
            io::ErrorKind::ConnectionRefused => ErreurRdp::Refuse {
                hote: hote.to_string(),
                port,
            },
            io::ErrorKind::TimedOut => ErreurRdp::Injoignable {
                hote: hote.to_string(),
                port,
                cause: "délai de connexion dépassé".to_string(),
            },
            _ => ErreurRdp::Injoignable {
                hote: hote.to_string(),
                port,
                cause: erreur.to_string(),
            },
        }
    }

    /// Classifie une erreur TLS (upgrade du socket).
    pub fn depuis_tls(erreur: impl fmt::Display) -> Self {
        ErreurRdp::Tls(erreur.to_string())
    }

    /// Classifie une erreur de la séquence de connexion IronRDP (négociation,
    /// CredSSP, licence…).
    pub fn depuis_connecteur(hote: &str, port: u16, erreur: &ConnectorError) -> Self {
        match erreur.kind() {
            ConnectorErrorKind::Negotiation(echec) => {
                ErreurRdp::Negociation(message_negociation(echec))
            }
            ConnectorErrorKind::Credssp(_) | ConnectorErrorKind::AccessDenied => {
                ErreurRdp::Authentification(erreur.to_string())
            }
            ConnectorErrorKind::Custom | ConnectorErrorKind::General | ConnectorErrorKind::Reason(_) => {
                // Pendant la négociation, ces erreurs proviennent presque toujours
                // du flux réseau (serveur coupé, réponse incomplète…).
                ErreurRdp::Session(format!("le serveur {hote}:{port} a interrompu la négociation ({erreur})"))
            }
            _ => ErreurRdp::Session(erreur.to_string()),
        }
    }

    /// Classifie une erreur de la session active (flux de trames).
    pub fn depuis_session(erreur: impl fmt::Display) -> Self {
        ErreurRdp::Session(erreur.to_string())
    }
}

impl fmt::Display for ErreurRdp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

/// Traduit en français un échec de négociation RDP ([MS-RDPBCGR] 2.2.1.2.2).
pub fn message_negociation(echec: &NegotiationFailure) -> String {
    match echec.code() {
        FailureCode::SSL_REQUIRED_BY_SERVER => {
            "le serveur exige une sécurité TLS ou CredSSP (NLA).".to_string()
        }
        FailureCode::SSL_NOT_ALLOWED_BY_SERVER => {
            "le serveur refuse TLS et n'utilise que la sécurité RDP standard (non prise en charge)."
                .to_string()
        }
        FailureCode::SSL_CERT_NOT_ON_SERVER => {
            "le serveur ne possède pas de certificat d'authentification valide.".to_string()
        }
        FailureCode::INCONSISTENT_FLAGS => {
            "le serveur a renvoyé des options de négociation incohérentes.".to_string()
        }
        FailureCode::HYBRID_REQUIRED_BY_SERVER => {
            "le serveur exige l'authentification NLA (CredSSP).".to_string()
        }
        FailureCode::SSL_WITH_USER_AUTH_REQUIRED_BY_SERVER => {
            "le serveur exige une authentification par certificat client TLS.".to_string()
        }
        FailureCode::ENTRA_AUTH_REQUIRED_BY_SERVER => {
            "le serveur exige une authentification Microsoft Entra (non prise en charge).".to_string()
        }
        autre => format!("échec de négociation (code 0x{:08x}).", u32::from(autre)),
    }
}
