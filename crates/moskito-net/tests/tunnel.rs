//! Tunnels SSH, contre un serveur SSH et un service d'écho sur la boucle locale.

use std::sync::Arc;

use moskito_net::SessionConfig;
use moskito_net::tunnel::{self, Redirection};
use russh::server::{self, Auth, ChannelOpenHandle, Msg, Session};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct Serveur;

/// Clé d'hôte de chaque serveur d'essai, par port.
static CLES: std::sync::Mutex<std::collections::BTreeMap<u16, String>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

impl server::Handler for Serveur {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        Ok(if user == "user-demo" && password == "D3mo-P@ss" {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }

    async fn channel_open_direct_tcpip(
        &mut self,
        channel: russh::Channel<Msg>,
        host_to_connect: &str,
        port_to_connect: u32,
        _originator_address: &str,
        _originator_port: u32,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        let mut cible = TcpStream::connect((host_to_connect, port_to_connect as u16)).await?;
        reply.accept().await;
        tokio::spawn(async move {
            let _ = tokio::io::copy_bidirectional(&mut cible, &mut channel.into_stream()).await;
        });
        Ok(())
    }
}

/// Démarre le serveur SSH de démonstration et renvoie son port.
async fn serveur_ssh() -> u16 {
    let cle = russh::keys::PrivateKey::random(
        &mut russh::keys::key::safe_rng(),
        russh::keys::Algorithm::Ed25519,
    )
    .expect("clé");
    let annonce = format!(
        "{} {}",
        cle.public_key().algorithm().as_str(),
        cle.public_key().fingerprint(russh::keys::HashAlg::Sha256)
    );
    let conf = Arc::new(server::Config {
        keys: vec![cle],
        ..Default::default()
    });
    let ecoute = TcpListener::bind("127.0.0.1:0").await.expect("écoute");
    let port = ecoute.local_addr().expect("adresse").port();
    tokio::spawn(async move {
        while let Ok((socket, _)) = ecoute.accept().await {
            let conf = Arc::clone(&conf);
            tokio::spawn(async move {
                if let Ok(session) = server::run_stream(conf, socket, Serveur).await {
                    let _ = session.await;
                }
            });
        }
    });
    CLES.lock().unwrap().insert(port, annonce);
    port
}

async fn serveur_echo() -> u16 {
    let ecoute = TcpListener::bind("127.0.0.1:0").await.expect("écoute");
    let port = ecoute.local_addr().expect("adresse").port();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = ecoute.accept().await {
            tokio::spawn(async move {
                let (mut lecture, mut ecriture) = socket.split();
                let _ = tokio::io::copy(&mut lecture, &mut ecriture).await;
            });
        }
    });
    port
}

fn config(port: u16, mot_de_passe: &str) -> SessionConfig {
    SessionConfig {
        host: "127.0.0.1".to_string(),
        port,
        username: "user-demo".to_string(),
        password: Some(mot_de_passe.to_string()),
        cle_serveur: CLES.lock().unwrap().get(&port).cloned(),
        ..SessionConfig::default()
    }
}

#[tokio::test]
async fn les_octets_traversent_le_tunnel() {
    let (ssh, echo) = (serveur_ssh().await, serveur_echo().await);
    let tunnel = tunnel::ouvrir(&config(ssh, "D3mo-P@ss"), "127.0.0.1", echo)
        .await
        .expect("tunnel");
    let mut socket = TcpStream::connect(tunnel.adresse).await.expect("connexion");
    socket.write_all(b"bonjour").await.expect("envoi");
    let mut recu = [0u8; 7];
    socket.read_exact(&mut recu).await.expect("réponse");
    assert_eq!(&recu, b"bonjour");
}

#[tokio::test]
async fn un_refus_du_serveur_de_rebond_est_annonce_comme_tel() {
    let ssh = serveur_ssh().await;
    let erreur = tunnel::ouvrir(&config(ssh, "faux"), "127.0.0.1", 9)
        .await
        .err()
        .expect("refus");
    assert!(erreur.to_string().starts_with("tunnel SSH : "), "{erreur}");
}

#[test]
fn la_liste_des_redirections_est_lue_ou_refusee() {
    let lues = Redirection::lire_liste("8080:serveur.demo.example:80; 9000:[::1]:22\n").unwrap();
    assert_eq!(
        lues,
        vec![
            Redirection { ecoute: 8080, hote: "serveur.demo.example".into(), port: 80 },
            Redirection { ecoute: 9000, hote: "::1".into(), port: 22 },
        ]
    );
    assert!(Redirection::lire_liste("").unwrap().is_empty());
    for faux in ["8080", "8080:hote", "0:hote:80", "80::22", "x:hote:80"] {
        assert!(Redirection::lire_liste(faux).is_err(), "{faux}");
    }
}
