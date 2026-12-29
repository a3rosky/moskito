//! Redirections de ports SSH : tunnel vers un serveur à travers une connexion
//! SSH (« connexion tunnel » de mRemoteNG), et redirections locales ou
//! distantes d'une session.

use std::net::SocketAddr;
use std::sync::Arc;

use russh::client::{Handle, Handler};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

use crate::session::{DUREE_CONNEXION, Echec, SessionConfig};

/// Une redirection de port : un port en écoute et sa destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redirection {
    /// Port en écoute (local, ou sur le serveur pour une redirection distante).
    pub ecoute: u16,
    /// Hôte de destination.
    pub hote: String,
    /// Port de destination.
    pub port: u16,
}

impl Redirection {
    /// Lit une liste « port:hôte:port », séparée par des virgules, des points
    /// virgules ou des retours à la ligne. Une adresse IPv6 s'écrit entre crochets.
    pub fn lire_liste(texte: &str) -> Result<Vec<Redirection>, String> {
        texte
            .split([',', ';', '\n'])
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .map(|entree| {
                let invalide = || format!("tunnel « {entree} » illisible (attendu : port:hôte:port)");
                let (ecoute, reste) = entree.split_once(':').ok_or_else(invalide)?;
                let (hote, port) = reste.rsplit_once(':').ok_or_else(invalide)?;
                let hote = hote.trim().trim_start_matches('[').trim_end_matches(']');
                let numero = |t: &str| t.trim().parse::<u16>().ok().filter(|p| *p > 0);
                match (numero(ecoute), numero(port)) {
                    (Some(ecoute), Some(port)) if !hote.is_empty() => Ok(Redirection {
                        ecoute,
                        hote: hote.to_string(),
                        port,
                    }),
                    _ => Err(invalide()),
                }
            })
            .collect()
    }
}

/// Relaie vers `hote:port`, à travers la session SSH, chaque connexion reçue.
pub(crate) async fn relayer<H: Handler + 'static>(
    ecoute: TcpListener,
    client: Arc<Handle<H>>,
    hote: String,
    port: u16,
) {
    while let Ok((mut socket, origine)) = ecoute.accept().await {
        let (client, hote) = (Arc::clone(&client), hote.clone());
        tokio::spawn(async move {
            let canal = client
                .channel_open_direct_tcpip(
                    hote,
                    u32::from(port),
                    origine.ip().to_string(),
                    u32::from(origine.port()),
                )
                .await;
            // Canal refusé : la socket est fermée, le client voit la coupure.
            if let Ok(canal) = canal {
                let _ = tokio::io::copy_bidirectional(&mut socket, &mut canal.into_stream()).await;
            }
        });
    }
}

/// Relaie un canal ouvert par le serveur (redirection distante) vers sa cible.
pub(crate) async fn relayer_distant(canal: russh::Channel<russh::client::Msg>, cible: Redirection) {
    if let Ok(mut socket) = TcpStream::connect((cible.hote.as_str(), cible.port)).await {
        let _ = tokio::io::copy_bidirectional(&mut socket, &mut canal.into_stream()).await;
    }
}

/// Tunnel ouvert : un port de la boucle locale mène à la destination à travers
/// la connexion SSH. Il se ferme quand la valeur est détruite.
pub struct Tunnel {
    /// Adresse locale à laquelle se connecter.
    pub adresse: SocketAddr,
    tache: JoinHandle<()>,
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.tache.abort();
    }
}

/// Ouvre la connexion SSH `cfg` puis un tunnel vers `hote:port`.
pub async fn ouvrir(cfg: &SessionConfig, hote: &str, port: u16) -> Result<Tunnel, Echec> {
    let (client, _) = tokio::time::timeout(DUREE_CONNEXION, crate::ssh::connecter(cfg, None))
        .await
        .map_err(|_| format!("tunnel SSH : délai dépassé vers {}", cfg.host))?
        .map_err(|e| match e {
            Echec::Autre(e) => Echec::Autre(format!("tunnel SSH : {e}")),
            cle => cle,
        })?;
    let ecoute = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|e| format!("tunnel SSH : écoute locale impossible : {e}"))?;
    let adresse = ecoute
        .local_addr()
        .map_err(|e| format!("tunnel SSH : {e}"))?;
    let tache = tokio::spawn(relayer(ecoute, Arc::new(client), hote.to_string(), port));
    Ok(Tunnel { adresse, tache })
}
