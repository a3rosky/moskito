//! Sessions SSH complètes contre un serveur SSH sur la boucle locale.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use moskito_net::session::{Authentification, CleRefusee, Echec};
use moskito_net::sftp::Sftp;
use moskito_net::ssh::SshSession;
use moskito_net::{SessionConfig, SessionEvent};
use russh::keys::{Algorithm, HashAlg, PrivateKey, PublicKey};
use russh::server::{self, Auth, ChannelOpenHandle, Msg, Response, Session};
use russh::{ChannelId, MethodKind, MethodSet};
use tokio::net::TcpListener;

/// Ce que le serveur de démonstration a reçu.
#[derive(Default)]
struct Releve {
    term: String,
    recu: Vec<u8>,
    /// Octets que le serveur a réussi à pousser pendant un déluge.
    pousse: usize,
}

#[derive(Clone)]
struct Serveur {
    releve: Arc<Mutex<Releve>>,
    cle: Option<PublicKey>,
    /// Refuse la méthode « password » et pose des questions.
    interactif: bool,
    etape: u8,
    canaux: Arc<Mutex<Vec<russh::Channel<Msg>>>>,
}

impl server::Handler for Serveur {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        let juste = user == "user-demo" && password == "D3mo-P@ss";
        Ok(if juste && !self.interactif { Auth::Accept } else { Auth::reject() })
    }

    async fn auth_publickey(
        &mut self,
        _: &str,
        presentee: server::VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        let connue = self.cle.as_ref().is_some_and(|c| c.key_data() == presentee.public_key.key_data());
        Ok(if connue { Auth::Accept } else { Auth::reject() })
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        _: &str,
        _: &str,
        reponse: Option<Response<'a>>,
    ) -> Result<Auth, Self::Error> {
        if !self.interactif {
            return Ok(Auth::reject());
        }
        let recue: Vec<u8> = reponse.into_iter().flatten().flat_map(|b| b.to_vec()).collect();
        let question = |texte: &'static str| Auth::Partial {
            name: "".into(),
            instructions: "".into(),
            prompts: vec![(texte.into(), false)].into(),
        };
        self.etape += 1;
        Ok(match (self.etape, recue.as_slice()) {
            (1, _) => question("Mot de passe : "),
            (2, b"D3mo-P@ss") => question("Code : "),
            (3, b"123456") => Auth::Accept,
            _ => Auth::Reject {
                proceed_with_methods: Some(MethodSet::from(&[MethodKind::Password][..])),
                partial_success: false,
            },
        })
    }

    async fn channel_open_session(
        &mut self,
        canal: russh::Channel<Msg>,
        reply: ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        self.canaux.lock().unwrap().push(canal);
        reply.accept().await;
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        id: ChannelId,
        nom: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let canal = {
            let mut canaux = self.canaux.lock().unwrap();
            let rang = canaux.iter().position(|c| c.id() == id);
            rang.map(|i| canaux.remove(i))
        };
        match canal {
            Some(canal) if nom == "sftp" => {
                session.channel_success(id)?;
                tokio::spawn(servir_sftp(canal));
            }
            _ => session.channel_failure(id)?,
        }
        Ok(())
    }

    async fn pty_request(
        &mut self,
        _: ChannelId,
        term: &str,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: &[(russh::Pty, u32)],
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        self.releve.lock().unwrap().term = term.to_string();
        Ok(())
    }

    async fn shell_request(&mut self, canal: ChannelId, session: &mut Session) -> Result<(), Self::Error> {
        session.channel_success(canal)?;
        session.data(canal, &b"pret\r\n"[..])?;
        let releve = self.releve.clone();
        if releve.lock().unwrap().term == "deluge" {
            let mut canaux = self.canaux.lock().unwrap();
            if let Some(rang) = canaux.iter().position(|c| c.id() == canal) {
                let flux = canaux.remove(rang);
                tokio::spawn(async move {
                    let bloc = vec![b'x'; 32 * 1024];
                    // 512 Mo au plus, et seulement au rythme où le client lit.
                    for _ in 0..16 * 1024 {
                        if flux.data_bytes(bloc.clone()).await.is_err() {
                            break;
                        }
                        releve.lock().unwrap().pousse += bloc.len();
                    }
                });
            }
        }
        Ok(())
    }

    async fn data(&mut self, _: ChannelId, data: &[u8], _: &mut Session) -> Result<(), Self::Error> {
        self.releve.lock().unwrap().recu.extend_from_slice(data);
        Ok(())
    }
}

async fn serveur(cle: Option<PublicKey>, interactif: bool) -> (u16, Arc<Mutex<Releve>>) {
    let cle_hote = nouvelle_cle();
    let annonce = annonce(&cle_hote);
    let releve = Arc::new(Mutex::new(Releve::default()));
    let modele = Serveur { releve: releve.clone(), cle, interactif, etape: 0, canaux: Default::default() };
    let conf = Arc::new(server::Config {
        keys: vec![cle_hote],
        auth_rejection_time: Duration::from_millis(10),
        auth_rejection_time_initial: Some(Duration::ZERO),
        ..Default::default()
    });
    let ecoute = TcpListener::bind("127.0.0.1:0").await.expect("écoute");
    let port = ecoute.local_addr().expect("adresse").port();
    tokio::spawn(async move {
        while let Ok((socket, _)) = ecoute.accept().await {
            let (conf, gestionnaire) = (Arc::clone(&conf), modele.clone());
            tokio::spawn(async move {
                if let Ok(session) = server::run_stream(conf, socket, gestionnaire).await {
                    let _ = session.await;
                }
            });
        }
    });
    CLES.lock().unwrap().insert(port, annonce);
    (port, releve)
}

/// Clé d'hôte de chaque serveur d'essai, par port.
static CLES: Mutex<std::collections::BTreeMap<u16, String>> = Mutex::new(std::collections::BTreeMap::new());

fn annonce(cle: &PrivateKey) -> String {
    let publique = cle.public_key();
    format!("{} {}", publique.algorithm().as_str(), publique.fingerprint(HashAlg::Sha256))
}

fn nouvelle_cle() -> PrivateKey {
    PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519).expect("clé")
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

/// Fait vivre la session jusqu'à la sortie attendue ou à l'erreur ; `tape` est
/// envoyé dès qu'une question se termine par « Code : ».
async fn ouvrir(cfg: SessionConfig, tape: &str) -> Result<Box<dyn moskito_net::session::Session + Send>, String> {
    let (mut session, mut rx) = SshSession::connect(cfg);
    let mut sortie = String::new();
    loop {
        match tokio::time::timeout(Duration::from_secs(8), rx.recv()).await {
            Ok(Some(SessionEvent::Output(octets))) => {
                sortie.push_str(&String::from_utf8_lossy(&octets));
                if sortie.ends_with("Code : ") {
                    session.send_input(tape.as_bytes());
                }
                if sortie.contains("pret") {
                    return Ok(session);
                }
            }
            Ok(Some(SessionEvent::Error(message))) => return Err(message),
            Ok(Some(SessionEvent::Connected { .. })) => {}
            autre => return Err(format!("{autre:?}")),
        }
    }
}

/// Clé privée écrite dans un fichier temporaire, protégée ou non.
fn fichier_cle(nom: &str, passphrase: Option<&str>) -> (PathBuf, PublicKey) {
    let cle = nouvelle_cle();
    let publique = cle.public_key().clone();
    let cle = match passphrase {
        Some(p) => cle.encrypt(&mut russh::keys::key::safe_rng(), p).expect("chiffrement"),
        None => cle,
    };
    let chemin = std::env::temp_dir().join(format!("moskito-{nom}-{}", std::process::id()));
    cle.write_openssh_file(&chemin, Default::default()).expect("écriture");
    (chemin, publique)
}

#[tokio::test]
async fn cle_protegee_par_passphrase() {
    let (chemin, publique) = fichier_cle("phrase", Some("phrase-demo"));
    let (port, _) = serveur(Some(publique), false).await;
    let cfg = SessionConfig {
        authentification: Authentification::Cle,
        key_files: vec![chemin.clone()],
        passphrase: Some("phrase-demo".to_string()),
        repli_mot_de_passe: false,
        ..config(port, "")
    };
    let resultat = ouvrir(cfg, "").await.map(|_| ());
    let _ = std::fs::remove_file(chemin);
    assert_eq!(resultat, Ok(()));
}

#[tokio::test]
async fn sans_repli_le_mot_de_passe_n_est_pas_essaye() {
    let (chemin, _) = fichier_cle("refusee", None);
    let (port, _) = serveur(None, false).await;
    let cfg = |repli| SessionConfig {
        authentification: Authentification::Cle,
        key_files: vec![chemin.clone()],
        repli_mot_de_passe: repli,
        ..config(port, "D3mo-P@ss")
    };
    let sans = ouvrir(cfg(false), "").await.map(|_| ());
    let avec = ouvrir(cfg(true), "").await.map(|_| ());
    let _ = std::fs::remove_file(&chemin);
    assert!(sans.expect_err("refus").contains("clé SSH refusée"));
    assert_eq!(avec, Ok(()));
}

#[tokio::test]
async fn questions_du_serveur_et_code_tape_dans_le_terminal() {
    let (port, _) = serveur(None, true).await;
    let resultat = ouvrir(config(port, "D3mo-P@ss"), "123456\r").await;
    assert_eq!(resultat.map(|_| ()), Ok(()));
}

#[tokio::test]
async fn type_de_terminal_commande_et_compression() {
    let (port, releve) = serveur(None, false).await;
    let cfg = SessionConfig {
        term: "vt100".to_string(),
        commande: Some("uptime".to_string()),
        compression: true,
        keepalive: None,
        ..config(port, "D3mo-P@ss")
    };
    let mut session = ouvrir(cfg, "").await.expect("session");
    session.send_input(b"ls\r");
    for _ in 0..100 {
        if releve.lock().unwrap().recu.ends_with(b"ls\r") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let releve = releve.lock().unwrap();
    assert_eq!(releve.term, "vt100");
    assert_eq!(releve.recu, b"uptime\rls\r");
}

#[tokio::test]
async fn le_delai_choisi_est_respecte() {
    // Un serveur qui accepte la connexion et se tait.
    let muet = TcpListener::bind("127.0.0.1:0").await.expect("écoute");
    let port = muet.local_addr().expect("adresse").port();
    let cfg = SessionConfig { delai: Duration::from_secs(1), ..config(port, "") };
    let message = ouvrir(cfg, "").await.map(|_| ()).expect_err("délai");
    assert!(message.contains("délai de connexion dépassé (1 s)"), "{message}");
}

/// Programme SFTP d'OpenSSH : le serveur réel, branché sur le canal de test.
fn sftp_server() -> String {
    std::env::var("MOSKITO_SFTP_SERVER")
        .unwrap_or_else(|_| "/usr/lib/openssh/sftp-server".to_string())
}

async fn servir_sftp(canal: russh::Channel<Msg>) {
    let mut programme = tokio::process::Command::new(sftp_server())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("sftp-server");
    let entree = programme.stdin.take().expect("entrée");
    let sortie = programme.stdout.take().expect("sortie");
    let mut programme_io = tokio::io::join(sortie, entree);
    let _ = tokio::io::copy_bidirectional(&mut canal.into_stream(), &mut programme_io).await;
}

#[tokio::test]
async fn sftp_lister_creer_envoyer_et_relire() {
    if !std::path::Path::new(&sftp_server()).exists() {
        eprintln!("sftp-server absent : test sauté");
        return;
    }
    let (port, _) = serveur(None, false).await;
    let base = std::env::temp_dir().join(format!("moskito-sftp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).expect("dossier");
    let racine = base.to_string_lossy().into_owned();

    let sftp = Sftp::ouvrir(&config(port, "D3mo-P@ss")).await.expect("sftp");
    let neuf = sftp.dossier(&format!("{racine}/envoi"), true).await.expect("création");
    let contenu: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    sftp.ecrire(&format!("{neuf}/demo.bin"), &contenu).await.expect("envoi");

    let liste = sftp.lister(&neuf).await.expect("liste");
    assert_eq!(liste.len(), 1);
    assert_eq!((liste[0].nom.as_str(), liste[0].dossier, liste[0].taille), ("demo.bin", false, 300_000));
    assert_eq!(sftp.lire(&format!("{neuf}/demo.bin"), 1_000_000).await.expect("lecture"), contenu);
    let accueil = sftp.dossier("~/", false).await.expect("accueil");
    assert!(accueil.starts_with('/'));
    let _ = std::fs::remove_dir_all(&base);
}

/// Premier événement significatif : la clé refusée, ou la session ouverte.
async fn cle_refusee(cfg: SessionConfig) -> Option<CleRefusee> {
    let (_session, mut rx) = SshSession::connect(cfg);
    while let Ok(Some(evenement)) = tokio::time::timeout(Duration::from_secs(8), rx.recv()).await {
        match evenement {
            SessionEvent::CleServeur(cle) => return Some(cle),
            SessionEvent::Connected { .. } => return None,
            _ => {}
        }
    }
    None
}

#[tokio::test]
async fn un_serveur_a_la_cle_inconnue_est_refuse() {
    let (port, releve) = serveur(None, false).await;
    let inconnue = SessionConfig { cle_serveur: None, ..config(port, "D3mo-P@ss") };
    let refusee = cle_refusee(inconnue).await.expect("refus");
    assert!(!refusee.changee);
    assert_eq!(Some(&refusee.cle), CLES.lock().unwrap().get(&port));
    assert!(releve.lock().unwrap().term.is_empty(), "rien ne doit être demandé au serveur");
    // La clé annoncée est celle qu'il suffit d'accepter.
    let acceptee = SessionConfig { cle_serveur: Some(refusee.cle), ..config(port, "D3mo-P@ss") };
    assert_eq!(ouvrir(acceptee, "").await.map(|_| ()), Ok(()));
}

#[tokio::test]
async fn une_cle_changee_est_signalee_et_refusee() {
    let (port, _) = serveur(None, false).await;
    let autre = annonce(&nouvelle_cle());
    let cfg = SessionConfig { cle_serveur: Some(autre), ..config(port, "D3mo-P@ss") };
    assert!(cle_refusee(cfg.clone()).await.expect("refus").changee);
    let sftp = Sftp::ouvrir(&cfg).await.map(|_| ()).expect_err("SFTP refusé");
    assert!(matches!(sftp, Echec::Cle(c) if c.changee));
}

/// Un serveur qui déverse sans fin vers un onglet qui ne lit plus ne remplit pas
/// la mémoire : la pression remonte jusqu'à lui.
#[tokio::test]
async fn un_deluge_non_lu_reste_borne() {
    let (port, releve) = serveur(None, false).await;
    let cfg = SessionConfig { term: "deluge".to_string(), ..config(port, "D3mo-P@ss") };
    let (_session, _rx) = SshSession::connect(cfg);
    tokio::time::sleep(Duration::from_secs(4)).await;
    let avant = releve.lock().unwrap().pousse;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let apres = releve.lock().unwrap().pousse;
    assert!(avant > 0, "le déluge n'a pas commencé");
    assert_eq!(avant, apres, "le serveur pousse encore alors que rien n'est lu");
    assert!(apres < 64 * 1024 * 1024, "{apres} octets retenus");
}
