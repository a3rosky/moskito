//! Session SSH interactive (shell avec PTY) via `russh`.
//!
//! Équivalent du backend .NET `SshSessionViewModel` (SSH.NET
//! `CreateShellStream("xterm-256color", …)`) : shell interactif avec PTY,
//! authentification par mot de passe et/ou clés privées, redimensionnement
//! annoncé au serveur (`window-change`). Les réponses de l'émulateur (DSR,
//! OSC…) sont renvoyées par l'appelant via [`Session::send_input`].

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use russh::client::{self, AuthResult, Handle};
use russh::keys::{Algorithm, HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate, load_secret_key};
use russh::ChannelMsg;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::tunnel::Redirection;
use crate::session::{
    Authentification, CleRefusee, Commande, Echec, Session, SessionConfig, SessionEvent,
    fin_erreur,
};

// ----- Construction des commandes SSH (testable sans serveur) -----

/// Largeur d'un caractère pour le calcul de la taille en pixels — même calcul
/// que le redimensionnement du backend .NET (`colonnes × 8`).
pub const LARGEUR_CARACTERE_PX: u32 = 8;

/// Hauteur d'un caractère pour le calcul de la taille en pixels — même calcul
/// que le redimensionnement du backend .NET (`lignes × 16`).
pub const HAUTEUR_CARACTERE_PX: u32 = 16;

/// Demande de pseudo-terminal (PTY, RFC 4254 §6.2) : type de terminal et
/// taille de la grille, en caractères et en pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandePty {
    /// Variable TERM annoncée au serveur (« xterm-256color »).
    pub term: String,
    /// Grille en colonnes et lignes.
    pub colonnes: u32,
    pub lignes: u32,
    /// Grille en pixels (`colonnes × 8`, `lignes × 16`).
    pub largeur_px: u32,
    pub hauteur_px: u32,
}

impl DemandePty {
    /// Construit la demande pour la grille donnée.
    pub fn depuis(term: &str, colonnes: u16, lignes: u16) -> Self {
        let mut demande = DemandePty {
            term: term.to_string(),
            colonnes: 0,
            lignes: 0,
            largeur_px: 0,
            hauteur_px: 0,
        };
        demande.redimensionner(colonnes, lignes);
        demande
    }

    /// Applique une nouvelle grille (caractères et pixels).
    pub fn redimensionner(&mut self, colonnes: u16, lignes: u16) {
        self.colonnes = u32::from(colonnes);
        self.lignes = u32::from(lignes);
        self.largeur_px = self.colonnes * LARGEUR_CARACTERE_PX;
        self.hauteur_px = self.lignes * HAUTEUR_CARACTERE_PX;
    }
}

/// Commandes d'ouverture d'un shell SSH, dans l'ordre d'envoi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandeSsh {
    /// Requête « pty-req ».
    PseudoTerminal(DemandePty),
    /// Requête « env » (variable d'environnement).
    Variable { nom: String, valeur: String },
    /// Requête « shell » (toujours dernière).
    Shell,
}

/// Variables d'environnement envoyées au serveur avant le shell.
///
/// Le backend .NET ne porte TERM que dans la requête PTY ; le Rust envoie en
/// plus `env TERM=…` (refus silencieux des serveurs qui filtrent `AcceptEnv`).
pub fn variables_environnement(cfg: &SessionConfig) -> Vec<(String, String)> {
    vec![("TERM".to_string(), cfg.term.clone())]
}

/// Séquence d'ouverture du shell : PTY, variables d'environnement, puis shell.
pub fn commandes_ouverture(cfg: &SessionConfig) -> Vec<CommandeSsh> {
    let mut sequence =
        vec![CommandeSsh::PseudoTerminal(DemandePty::depuis(&cfg.term, cfg.cols, cfg.rows))];
    for (nom, valeur) in variables_environnement(cfg) {
        sequence.push(CommandeSsh::Variable { nom, valeur });
    }
    sequence.push(CommandeSsh::Shell);
    sequence
}

// ----- Gestionnaire d'événements russh -----

/// Gestionnaire d'événements `russh` : mémorise la bannière d'authentification
/// et n'accepte que la clé de serveur attendue.
pub(crate) struct GestionnaireSsh {
    banniere: Arc<Mutex<Option<String>>>,
    /// Redirections distantes demandées : seules leurs connexions sont acceptées.
    distantes: Vec<Redirection>,
    /// Clé acceptée pour ce serveur, le cas échéant.
    attendue: Option<String>,
    /// Clé présentée et refusée.
    refusee: Arc<Mutex<Option<CleRefusee>>>,
}

impl client::Handler for GestionnaireSsh {
    type Error = russh::Error;

    async fn auth_banner(
        &mut self,
        banner: &str,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        if let Ok(mut memoire) = self.banniere.lock() {
            *memoire = Some(banner.to_string());
        }
        Ok(())
    }

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: russh::Channel<client::Msg>,
        _connected_address: &str,
        connected_port: u32,
        _originator_address: &str,
        _originator_port: u32,
        reply: client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        let cible = self
            .distantes
            .iter()
            .find(|r| u32::from(r.ecoute) == connected_port);
        if let Some(cible) = cible {
            reply.accept().await;
            tokio::spawn(crate::tunnel::relayer_distant(channel, cible.clone()));
        }
        // Sinon `reply` est abandonné : le canal est refusé.
        Ok(())
    }

    async fn check_server_key(
        &mut self,
        cle: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let presentee = match cle {
            PublicKeyOrCertificate::PublicKey { key, .. } => decrire(key.key_data()),
            PublicKeyOrCertificate::Certificate(c) => decrire(c.public_key()),
        };
        if self.attendue.as_deref() == Some(presentee.as_str()) {
            return Ok(true);
        }
        if let Ok(mut refusee) = self.refusee.lock() {
            *refusee = Some(CleRefusee { cle: presentee, changee: self.attendue.is_some() });
        }
        Ok(false)
    }
}

/// « algorithme SHA256:empreinte » d'une clé de serveur.
fn decrire(cle: &russh::keys::ssh_key::public::KeyData) -> String {
    format!("{} {}", cle.algorithm().as_str(), cle.fingerprint(HashAlg::Sha256))
}

// ----- Poignée de session -----

/// Session SSH : poignée envoyée à l'UI, la connexion vit dans une tâche tokio.
pub struct SshSession {
    commandes: mpsc::UnboundedSender<Commande>,
    connecte: Arc<AtomicBool>,
}

impl Session for SshSession {
    fn send_input(&mut self, data: &[u8]) {
        let _ = self.commandes.send(Commande::Saisie(data.to_vec()));
    }

    fn resize(&mut self, cols: u16, rows: u16) {
        let _ = self.commandes.send(Commande::Redimensionnement { cols, rows });
    }

    fn is_connected(&self) -> bool {
        self.connecte.load(Ordering::Relaxed)
    }
}

impl SshSession {
    /// Ouvre une session SSH (shell interactif PTY) et renvoie la poignée et le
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
        let poignee = SshSession {
            commandes: canal_commandes,
            connecte: Arc::new(AtomicBool::new(false)),
        };

        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                let connecte = Arc::clone(&poignee.connecte);
                runtime.spawn(async move {
                    tache_ssh(config, commandes, evenements, connecte).await;
                });
                (Box::new(poignee), reception)
            }
            Err(_) => {
                // Pas de runtime tokio : la session ne peut pas démarrer.
                let _ = evenements.try_send(SessionEvent::Error(
                    "aucun runtime tokio actif : impossible de démarrer la session SSH"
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

/// Tâches d'écoute des redirections locales, arrêtées avec la session.
struct Ecoutes(Vec<JoinHandle<()>>);

impl Drop for Ecoutes {
    fn drop(&mut self) {
        self.0.iter().for_each(JoinHandle::abort);
    }
}

/// Tâche de fond : connexion, authentification, ouverture du shell, échanges.
async fn tache_ssh(
    cfg: SessionConfig,
    mut commandes: mpsc::UnboundedReceiver<Commande>,
    evenements: mpsc::Sender<SessionEvent>,
    connecte: Arc<AtomicBool>,
) {
    // 1. Connexion + handshake + authentification.
    let mut invite = Invite {
        commandes: &mut commandes,
        evenements: &evenements,
    };
    let (client, banniere) = match connecter(&cfg, Some(&mut invite)).await {
        Err(Echec::Cle(refusee)) => {
            let _ = evenements.send(SessionEvent::CleServeur(refusee)).await;
            let _ = evenements
                .send(SessionEvent::Closed { reason: "clé du serveur à vérifier".to_string() })
                .await;
            return;
        }
        Err(Echec::Autre(message)) => {
            fin_erreur(&evenements, message, "session non établie").await;
            return;
        }
        Ok(ouvert) => ouvert,
    };

    // Redirections de ports : un échec est signalé sans empêcher le shell.
    let client = Arc::new(client);
    let mut ecoutes = Vec::new();
    let mut avertissements = Vec::new();
    for r in &cfg.tunnels_locaux {
        match TcpListener::bind(("127.0.0.1", r.ecoute)).await {
            Ok(ecoute) => ecoutes.push(tokio::spawn(crate::tunnel::relayer(
                ecoute,
                Arc::clone(&client),
                r.hote.clone(),
                r.port,
            ))),
            Err(e) => avertissements.push(format!("port local {} indisponible : {e}", r.ecoute)),
        }
    }
    for r in &cfg.tunnels_distants {
        if let Err(e) = client.tcpip_forward("localhost", u32::from(r.ecoute)).await {
            avertissements.push(format!("port distant {} refusé : {e}", r.ecoute));
        }
    }
    let _ecoutes = Ecoutes(ecoutes);

    // 2. Ouverture du canal de session et du shell interactif (PTY compris).
    let mut canal = match client.channel_open_session().await {
        Ok(canal) => canal,
        Err(e) => {
            fin_erreur(
                &evenements,
                format!("ouverture du canal SSH impossible : {e}"),
                "session non établie",
            )
            .await;
            return;
        }
    };
    for commande in commandes_ouverture(&cfg) {
        let resultat = match commande {
            CommandeSsh::PseudoTerminal(d) => {
                canal
                    .request_pty(
                        false,
                        &d.term,
                        d.colonnes,
                        d.lignes,
                        d.largeur_px,
                        d.hauteur_px,
                        &[],
                    )
                    .await
            }
            CommandeSsh::Variable { nom, valeur } => canal.set_env(false, nom, valeur).await,
            CommandeSsh::Shell => canal.request_shell(true).await,
        };
        if let Err(e) = resultat {
            fin_erreur(
                &evenements,
                format!("ouverture du shell SSH impossible : {e}"),
                "session non établie",
            )
            .await;
            return;
        }
    }

    connecte.store(true, Ordering::Relaxed);
    if evenements
        .send(SessionEvent::Connected { banner: banniere })
        .await
        .is_err()
    {
        // L'appelant a disparu avant même la connexion : fermeture propre.
        let _ = canal.eof().await;
        let _ = canal.close().await;
        let _ = client
            .disconnect(russh::Disconnect::ByApplication, "session terminée", "")
            .await;
        connecte.store(false, Ordering::Relaxed);
        return;
    }

    if let Some(commande) = cfg.commande.as_deref().filter(|c| !c.trim().is_empty()) {
        let _ = canal.data_bytes(format!("{commande}\r").into_bytes()).await;
    }

    for avertissement in avertissements {
        let ligne = format!("\x1b[33m[tunnel] {avertissement}\x1b[0m\r\n");
        let _ = evenements.send(SessionEvent::Output(ligne.into_bytes())).await;
    }

    // 3. Boucle d'échanges : serveur → émulateur, saisie → serveur.
    let mut raison = "Session terminée.".to_string();
    let mut terminee = false;
    loop {
        tokio::select! {
            message = canal.wait() => {
                match message {
                    Some(ChannelMsg::Data { data }) => {
                        if evenements.send(SessionEvent::Output(data.to_vec())).await.is_err() {
                            terminee = true;
                            break;
                        }
                    }
                    Some(ChannelMsg::ExtendedData { data, .. }) => {
                        // Flux d'erreurs distant : affiché dans le terminal.
                        if evenements.send(SessionEvent::Output(data.to_vec())).await.is_err() {
                            terminee = true;
                            break;
                        }
                    }
                    Some(ChannelMsg::ExitStatus { exit_status }) => {
                        raison = format!("Session terminée par le serveur (code {exit_status}).");
                    }
                    Some(ChannelMsg::Failure) => {
                        // Requête refusée (shell, PTY…) : session inutilisable.
                        let _ = evenements
                            .send(SessionEvent::Error(
                                "le serveur a refusé l'ouverture du shell".to_string(),
                            ))
                            .await;
                        raison = "ouverture du shell refusée".to_string();
                        break;
                    }
                    Some(ChannelMsg::Eof) | Some(ChannelMsg::Close) | None => {
                        raison = "Session terminée par le serveur.".to_string();
                        break;
                    }
                    _ => {}
                }
            }
            commande = commandes.recv() => {
                match commande {
                    Some(Commande::Saisie(donnees)) => {
                        if canal.data_bytes(donnees).await.is_err() {
                            raison = "Connexion interrompue.".to_string();
                            break;
                        }
                    }
                    Some(Commande::Redimensionnement { cols, rows }) => {
                        let d = DemandePty::depuis(&cfg.term, cols, rows);
                        // Session déjà fermée : le redimensionnement n'a plus de
                        // destinataire, l'erreur est ignorée (parité .NET).
                        let _ = canal
                            .window_change(d.colonnes, d.lignes, d.largeur_px, d.hauteur_px)
                            .await;
                    }
                    None => {
                        raison = "Session fermée par l'application.".to_string();
                        break;
                    }
                }
            }
        }
    }

    // 4. Déconnexion propre (aucun canal laissé ouvert).
    let _ = canal.eof().await;
    let _ = canal.close().await;
    let _ = client
        .disconnect(russh::Disconnect::ByApplication, "session terminée", "")
        .await;
    connecte.store(false, Ordering::Relaxed);
    if !terminee {
        let _ = evenements.send(SessionEvent::Closed { reason: raison }).await;
    }
}

/// De quoi poser une question à l'utilisateur dans le terminal.
pub(crate) struct Invite<'a> {
    commandes: &'a mut mpsc::UnboundedReceiver<Commande>,
    evenements: &'a mpsc::Sender<SessionEvent>,
}

impl Invite<'_> {
    /// Affiche la question et lit une ligne tapée (masquée si `!visible`).
    async fn demander(&mut self, question: &str, visible: bool) -> Option<String> {
        self.afficher(question).await;
        let mut saisie = Vec::new();
        loop {
            let Commande::Saisie(octets) = self.commandes.recv().await? else {
                continue;
            };
            for octet in octets {
                match octet {
                    b'\r' | b'\n' => {
                        self.afficher("\r\n").await;
                        return Some(String::from_utf8_lossy(&saisie).into_owned());
                    }
                    3 => return None,
                    8 | 127 => {
                        if saisie.pop().is_some() && visible {
                            self.afficher("\x08 \x08").await;
                        }
                    }
                    _ => {
                        saisie.push(octet);
                        if visible {
                            self.afficher(&String::from_utf8_lossy(&[octet])).await;
                        }
                    }
                }
            }
        }
    }

    async fn afficher(&self, texte: &str) {
        let octets = texte.as_bytes().to_vec();
        let _ = self.evenements.send(SessionEvent::Output(octets)).await;
    }
}

/// Attend une réponse du serveur, sans dépasser le délai de la connexion.
async fn borne<T>(
    cfg: &SessionConfig,
    attente: impl std::future::Future<Output = T>,
) -> Result<T, String> {
    tokio::time::timeout(cfg.delai, attente).await.map_err(|_| {
        format!(
            "délai de connexion dépassé ({} s) — serveur {} injoignable",
            cfg.delai.as_secs(),
            cfg.host
        )
    })
}

/// Connexion TCP + handshake SSH + authentification. Renvoie le client et la
/// bannière éventuelle du serveur.
pub(crate) async fn connecter(
    cfg: &SessionConfig,
    invite: Option<&mut Invite<'_>>,
) -> Result<(Handle<GestionnaireSsh>, Option<String>), Echec> {
    let mut conf = client::Config {
        keepalive_interval: cfg.keepalive,
        ..Default::default()
    };
    if cfg.compression {
        conf.preferred.compression = std::borrow::Cow::Borrowed(&[
            russh::compression::ZLIB_LEGACY,
            russh::compression::ZLIB,
            russh::compression::NONE,
        ]);
    }

    // La clé connue est demandée en premier : un serveur qui en a plusieurs
    // ne doit pas passer pour un autre.
    if let Some(algorithme) = cfg
        .cle_serveur
        .as_deref()
        .and_then(|c| c.split(' ').next())
        .and_then(|a| a.parse::<Algorithm>().ok())
    {
        let mut ordre = conf.preferred.key.to_vec();
        ordre.sort_by_key(|a| {
            !(*a == algorithme || (a.clone().is_rsa() && algorithme.clone().is_rsa()))
        });
        conf.preferred.key = ordre.into();
    }

    let banniere = Arc::new(Mutex::new(None));
    let refusee = Arc::new(Mutex::new(None));
    let gestionnaire = GestionnaireSsh {
        banniere: Arc::clone(&banniere),
        distantes: cfg.tunnels_distants.clone(),
        attendue: cfg.cle_serveur.clone(),
        refusee: Arc::clone(&refusee),
    };

    let port = cfg.port_ou(22);
    let mut client = borne(
        cfg,
        client::connect(Arc::new(conf), (cfg.host.as_str(), port), gestionnaire),
    )
    .await?
    .map_err(|e| match refusee.lock().ok().and_then(|mut r| r.take()) {
        Some(cle) => Echec::Cle(cle),
        None => Echec::Autre(format!("connexion SSH vers {}:{port} impossible : {e}", cfg.host)),
    })?;

    authentifier(&mut client, cfg, invite).await?;

    let banniere = banniere.lock().ok().and_then(|memoire| memoire.clone());
    Ok((client, banniere))
}

const REFUS: &str = "authentification refusée par le serveur — \
                     vérifiez l'hôte, le port et les identifiants";

/// Authentification selon la méthode choisie. En automatique : chaque clé
/// privée (dans l'ordre), puis le mot de passe, comme un client SSH classique.
async fn authentifier(
    client: &mut Handle<GestionnaireSsh>,
    cfg: &SessionConfig,
    invite: Option<&mut Invite<'_>>,
) -> Result<(), String> {
    use Authentification as A;
    let utilisateur = utilisateur_effectif(cfg);
    let mut detail: Option<String> = None;

    let hash_rsa = borne(cfg, client.best_supported_rsa_hash())
        .await?
        .ok()
        .flatten()
        .flatten();

    if cfg.agent || cfg.authentification == A::Agent {
        match borne(cfg, par_agent(client, &utilisateur, hash_rsa)).await? {
            Ok(true) => return Ok(()),
            Ok(false) => detail = Some("aucune clé de l'agent SSH n'est acceptée".to_string()),
            Err(e) => detail = Some(e),
        }
    }

    if matches!(cfg.authentification, A::Automatique | A::Cle | A::Agent) {
        for chemin in &cfg.key_files {
            let secrets = [None, cfg.passphrase.as_deref(), cfg.password.as_deref()];
            // Clé illisible (passphrase inconnue, format non géré) : passée.
            let Some(cle) = secrets
                .into_iter()
                .find_map(|secret| load_secret_key(chemin, secret).ok())
            else {
                detail = Some(format!(
                    "clé illisible : {} (fichier absent, format ou passphrase)",
                    chemin.display()
                ));
                continue;
            };
            let cle = PrivateKeyWithHashAlg::new(Arc::new(cle), hash_rsa);
            match borne(cfg, client.authenticate_publickey(utilisateur.clone(), cle)).await? {
                Ok(AuthResult::Success) => return Ok(()),
                Ok(AuthResult::Failure { .. }) => detail = Some("clé SSH refusée".to_string()),
                Err(e) => detail = Some(format!("clés SSH : {e}")),
            }
        }
    }

    let avec_detail = |message: &str| match &detail {
        Some(detail) => format!("{message} ({detail})"),
        None => message.to_string(),
    };

    let cle_seule = matches!(cfg.authentification, A::Cle | A::Agent) && !cfg.repli_mot_de_passe;
    if cle_seule {
        return Err(avec_detail(REFUS));
    }

    if cfg.authentification != A::Clavier {
        // Mot de passe (vide en dernier recours, comme le .NET).
        let mot_de_passe = cfg.password.clone().unwrap_or_default();
        match borne(cfg, client.authenticate_password(utilisateur.clone(), mot_de_passe)).await? {
            Ok(AuthResult::Success) => return Ok(()),
            Ok(AuthResult::Failure { .. }) => {}
            Err(e) => return Err(avec_detail(&format!("authentification SSH impossible : {e}"))),
        }
    }

    // Beaucoup de serveurs ne demandent le mot de passe que de cette façon.
    if par_clavier(client, cfg, &utilisateur, invite).await? {
        return Ok(());
    }
    Err(avec_detail(REFUS))
}

/// Questions du serveur : le mot de passe enregistré répond à la première,
/// les suivantes (code à usage unique…) sont posées dans le terminal.
async fn par_clavier(
    client: &mut Handle<GestionnaireSsh>,
    cfg: &SessionConfig,
    utilisateur: &str,
    mut invite: Option<&mut Invite<'_>>,
) -> Result<bool, String> {
    use russh::client::KeyboardInteractiveAuthResponse as R;
    let erreur = |e: russh::Error| format!("authentification interactive impossible : {e}");
    let mut connu = cfg.password.clone().filter(|m| !m.is_empty());
    let debut = client.authenticate_keyboard_interactive_start(utilisateur, None::<String>);
    let mut etape = borne(cfg, debut).await?.map_err(erreur)?;
    for _ in 0..10 {
        let prompts = match etape {
            R::Success => return Ok(true),
            R::Failure { .. } => return Ok(false),
            R::InfoRequest { prompts, .. } => prompts,
        };
        let mut reponses = Vec::new();
        for prompt in prompts {
            let reponse = match connu.take().filter(|_| !prompt.echo) {
                Some(mot_de_passe) => mot_de_passe,
                None => match invite.as_deref_mut() {
                    Some(invite) => match invite.demander(&prompt.prompt, prompt.echo).await {
                        Some(saisie) => saisie,
                        None => return Err("authentification abandonnée".to_string()),
                    },
                    None => return Ok(false),
                },
            };
            reponses.push(reponse);
        }
        let suite = client.authenticate_keyboard_interactive_respond(reponses);
        etape = borne(cfg, suite).await?.map_err(erreur)?;
    }
    Ok(false)
}

/// Propose les clés détenues par l'agent SSH du système.
async fn par_agent(
    client: &mut Handle<GestionnaireSsh>,
    utilisateur: &str,
    hash_rsa: Option<russh::keys::HashAlg>,
) -> Result<bool, String> {
    let absent = |e: russh::keys::Error| format!("agent SSH injoignable : {e}");
    #[cfg(unix)]
    let mut agent = russh::keys::agent::client::AgentClient::connect_env()
        .await
        .map_err(absent)?;
    #[cfg(windows)]
    let mut agent = russh::keys::agent::client::AgentClient::connect_named_pipe(
        r"\\.\pipe\openssh-ssh-agent",
    )
    .await
    .map_err(absent)?;
    let identites = agent.request_identities().await.map_err(absent)?;
    for identite in identites {
        let russh::keys::agent::AgentIdentity::PublicKey { key, .. } = identite else {
            continue;
        };
        let hash = hash_rsa.filter(|_| key.algorithm().is_rsa());
        if let Ok(AuthResult::Success) = client
            .authenticate_publickey_with(utilisateur, key, hash, &mut agent)
            .await
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Nom d'utilisateur effectif : la configuration, sinon l'utilisateur courant
/// (parité avec `Environment.UserName` du backend .NET).
fn utilisateur_effectif(cfg: &SessionConfig) -> String {
    if !cfg.username.is_empty() {
        return cfg.username.clone();
    }
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_default()
}
