//! Session Telnet : socket TCP directe et négociation IAC.
//!
//! Équivalent du backend .NET `TelnetSessionViewModel` : la négociation
//! d'options reste minimale (**refus poli** des options, DO→WONT, WILL→DONT),
//! suffisante pour les serveurs courants. La machine d'état [`NegociationIac`]
//! est robuste aux séquences coupées entre deux lectures, et les octets IAC des
//! données envoyées sont échappés (0xFF → 0xFF 0xFF). Le flux VT n'est **jamais**
//! filtré : les séquences de l'émulateur passent telles quelles.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;

use crate::session::{Commande, DUREE_CONNEXION, Session, SessionConfig, SessionEvent, fin_erreur};

// ----- Constantes telnet (RFC 854/855) -----

/// Fin de sous-négociation (SE).
const SE: u8 = 240;
/// Début de sous-négociation (SB).
const SB: u8 = 250;
/// Le serveur activera une option (WILL).
const WILL: u8 = 251;
/// Le serveur n'activera pas une option (WONT).
const WONT: u8 = 252;
/// Le serveur demande l'activation d'une option (DO).
const DO: u8 = 253;
/// Le serveur demande la désactivation d'une option (DONT).
const DONT: u8 = 254;
/// Introduit une commande telnet (IAC) ; 0xFF dans les données.
const IAC: u8 = 255;

/// États de la machine de négociation (robustes aux séquences coupées d'un
/// buffer à l'autre).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum EtatNegociation {
    /// Données de terminal.
    #[default]
    Donnees,
    /// Un IAC vient d'être lu.
    Iac,
    /// Une commande WILL/WONT/DO/DONT attend son octet d'option.
    Negociation,
    /// Sous-négociation en cours (contenu ignoré).
    SousNegociation,
    /// Un IAC a été lu dans une sous-négociation (SE attendu).
    SousNegociationIac,
}

/// Résultat d'un poussage d'octets dans [`NegociationIac`].
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SortieNegociation {
    /// Octets utiles pour l'émulateur (jamais filtrés).
    pub donnees: Vec<u8>,
    /// Réponses à envoyer au serveur (refus poli des options).
    pub reponses: Vec<u8>,
}

/// Machine d'état de la négociation telnet (IAC), entretenue d'une lecture à
/// l'autre : une séquence coupée en plein milieu ne produit rien tant que
/// l'octet manquant n'est pas arrivé.
#[derive(Debug, Default)]
pub struct NegociationIac {
    etat: EtatNegociation,
    /// Commande WILL/WONT/DO/DONT en attente de son octet d'option.
    commande: u8,
}

impl NegociationIac {
    /// Nouvelle machine, prête à recevoir des données.
    pub fn nouvelle() -> Self {
        Self::default()
    }

    /// Pousse des octets lus sur le socket : renvoie les données utiles pour
    /// l'émulateur et les réponses à renvoyer au serveur.
    pub fn pousser(&mut self, entree: &[u8]) -> SortieNegociation {
        let mut sortie = SortieNegociation::default();
        for &octet in entree {
            match self.etat {
                EtatNegociation::Donnees => {
                    if octet == IAC {
                        self.etat = EtatNegociation::Iac;
                    } else {
                        sortie.donnees.push(octet);
                    }
                }
                EtatNegociation::Iac => match octet {
                    // IAC échappé : 0xFF littéral dans les données.
                    IAC => {
                        sortie.donnees.push(IAC);
                        self.etat = EtatNegociation::Donnees;
                    }
                    WILL | WONT | DO | DONT => {
                        self.commande = octet;
                        self.etat = EtatNegociation::Negociation;
                    }
                    // SB : début de sous-négociation (contenu ignoré).
                    SB => self.etat = EtatNegociation::SousNegociation,
                    // NOP, GA, IP… : ignorés.
                    _ => self.etat = EtatNegociation::Donnees,
                },
                EtatNegociation::Negociation => {
                    // Refus poli : DO→WONT, WILL→DONT. Les WONT/DONT du
                    // serveur sont ignorés (pas de réponse : évite les boucles).
                    if self.commande == DO {
                        sortie.reponses.extend_from_slice(&[IAC, WONT, octet]);
                    } else if self.commande == WILL {
                        sortie.reponses.extend_from_slice(&[IAC, DONT, octet]);
                    }
                    self.etat = EtatNegociation::Donnees;
                }
                EtatNegociation::SousNegociation => {
                    if octet == IAC {
                        self.etat = EtatNegociation::SousNegociationIac;
                    }
                }
                EtatNegociation::SousNegociationIac => {
                    self.etat = if octet == SE {
                        EtatNegociation::Donnees
                    } else {
                        // IAC échappé ou IAC suivi d'une autre commande
                        // interne : la sous-négociation continue.
                        EtatNegociation::SousNegociation
                    };
                }
            }
        }
        sortie
    }
}

/// Échappe les données envoyées au serveur : chaque 0xFF devient 0xFF 0xFF
/// (protocole telnet).
pub fn echapper_iac(donnees: &[u8]) -> Vec<u8> {
    let doubles = donnees.iter().filter(|&&b| b == IAC).count();
    let mut sortie = Vec::with_capacity(donnees.len() + doubles);
    for &octet in donnees {
        sortie.push(octet);
        if octet == IAC {
            sortie.push(IAC);
        }
    }
    sortie
}

// ----- Poignée de session -----

/// Session Telnet : poignée envoyée à l'UI, la connexion vit dans une tâche tokio.
pub struct TelnetSession {
    commandes: mpsc::UnboundedSender<Commande>,
    connecte: Arc<AtomicBool>,
}

impl Session for TelnetSession {
    fn send_input(&mut self, data: &[u8]) {
        let _ = self.commandes.send(Commande::Saisie(data.to_vec()));
    }

    fn resize(&mut self, _cols: u16, _rows: u16) {
        // Rien à annoncer en telnet simple (parité avec le backend .NET) :
        // pas de sous-négociation NAWS.
    }

    fn is_connected(&self) -> bool {
        self.connecte.load(Ordering::Relaxed)
    }
}

impl TelnetSession {
    /// Ouvre une session Telnet (socket TCP directe) et renvoie la poignée et le
    /// récepteur d'événements. Non bloquant : la connexion s'établit en
    /// arrière-plan ([`SessionEvent::Connected`] à la réussite,
    /// [`SessionEvent::Error`] puis [`SessionEvent::Closed`] à l'échec). Doit
    /// être appelé dans un runtime tokio, sinon les événements d'erreur partent
    /// immédiatement.
    #[allow(clippy::type_complexity)] // contrat d'imposé : (poignée, récepteur)
    pub fn connect(
        config: SessionConfig,
    ) -> (Box<dyn Session + Send>, mpsc::Receiver<SessionEvent>) {
        let (canal_commandes, commandes) = mpsc::unbounded_channel();
        let (evenements, reception) = mpsc::channel(256);
        let poignee = TelnetSession {
            commandes: canal_commandes,
            connecte: Arc::new(AtomicBool::new(false)),
        };

        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                let connecte = Arc::clone(&poignee.connecte);
                runtime.spawn(async move {
                    tache_telnet(config, commandes, evenements, connecte).await;
                });
                (Box::new(poignee), reception)
            }
            Err(_) => {
                // Pas de runtime tokio : la session ne peut pas démarrer.
                let _ = evenements.try_send(SessionEvent::Error(
                    "aucun runtime tokio actif : impossible de démarrer la session Telnet"
                        .to_string(),
                ));
                let _ = evenements.try_send(SessionEvent::Closed {
                    reason: "session non démarrée".to_string(),
                });
                (Box::new(poignee), reception)
            }
        }
    }
}

// ----- Tâche de session -----

/// Tâche de fond : connexion TCP, négociation IAC, échanges.
async fn tache_telnet(
    cfg: SessionConfig,
    mut commandes: mpsc::UnboundedReceiver<Commande>,
    evenements: mpsc::Sender<SessionEvent>,
    connecte: Arc<AtomicBool>,
) {
    let port = cfg.port_ou(23);

    // 1. Connexion TCP (délai maximal de 10 s).
    let socket = match tokio::time::timeout(
        DUREE_CONNEXION,
        TcpStream::connect((cfg.host.as_str(), port)),
    )
    .await
    {
        Err(_) => {
            fin_erreur(
                &evenements,
                format!(
                    "délai de connexion dépassé ({} s) — serveur {}:{port} injoignable",
                    DUREE_CONNEXION.as_secs(),
                    cfg.host
                ),
                "délai de connexion dépassé",
            )
            .await;
            return;
        }
        Ok(Err(e)) => {
            fin_erreur(
                &evenements,
                format!("connexion à {}:{port} impossible : {e}", cfg.host),
                "session non établie",
            )
            .await;
            return;
        }
        Ok(Ok(socket)) => socket,
    };

    connecte.store(true, Ordering::Relaxed);
    if evenements
        .send(SessionEvent::Connected { banner: None })
        .await
        .is_err()
    {
        // L'appelant a disparu avant même la connexion.
        connecte.store(false, Ordering::Relaxed);
        return;
    }

    // 2. Boucle d'échanges : lecture (négociation IAC) et saisie (échappée).
    let (mut lecture, mut ecriture) = socket.into_split();
    let mut negociation = NegociationIac::nouvelle();
    let mut tampon = [0u8; 8192];
    let mut raison = "Session terminée.".to_string();
    let mut terminee = false;
    loop {
        tokio::select! {
            lecture = lecture.read(&mut tampon) => {
                match lecture {
                    Ok(0) => {
                        raison = "Session terminée par le serveur.".to_string();
                        break;
                    }
                    Ok(lus) => {
                        let sortie = negociation.pousser(&tampon[..lus]);
                        if !sortie.reponses.is_empty()
                            && ecriture.write_all(&sortie.reponses).await.is_err()
                        {
                            raison = "Connexion interrompue.".to_string();
                            break;
                        }
                        if !sortie.donnees.is_empty()
                            && evenements.send(SessionEvent::Output(sortie.donnees)).await.is_err()
                        {
                            terminee = true;
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = evenements
                            .send(SessionEvent::Error(format!("flux interrompu : {e}")))
                            .await;
                        raison = "Connexion interrompue.".to_string();
                        break;
                    }
                }
            }
            commande = commandes.recv() => {
                match commande {
                    Some(Commande::Saisie(donnees)) => {
                        // 0xFF des données doit être doublé (IAC échappé).
                        let echappe = echapper_iac(&donnees);
                        if ecriture.write_all(&echappe).await.is_err() {
                            raison = "Connexion interrompue.".to_string();
                            break;
                        }
                    }
                    Some(Commande::Redimensionnement { .. }) => {
                        // Rien à annoncer en telnet simple (voir `resize`).
                    }
                    None => {
                        raison = "Session fermée par l'application.".to_string();
                        break;
                    }
                }
            }
        }
    }

    // 3. Fermeture propre du socket.
    let _ = ecriture.shutdown().await;
    connecte.store(false, Ordering::Relaxed);
    if !terminee {
        let _ = evenements.send(SessionEvent::Closed { reason: raison }).await;
    }
}
