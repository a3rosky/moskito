//! Lanceurs d'outils système par plateforme : RDP, VNC et navigateur.
//!
//! - **RDP** : sous Windows, `mstsc /v:hôte:port` en ligne de commande —
//!   **jamais de fichier .rdp** (les fichiers non signés déclenchent
//!   l'avertissement « éditeur inconnu ») — avec identifiants pré-posés dans le
//!   Gestionnaire d'identifiants (`cmdkey TERMSRV/<hôte>`), purgés par la
//!   fonction de nettoyage portée par le handle [`Child`] ; sous Linux,
//!   FreeRDP (`xfreerdp3`/`xfreerdp`) avec `/cert:ignore` et
//!   `/dynamic-resolution` ;
//! - **URL** : ouverture par l'outil du système (`cmd /c start`, équivalent
//!   ShellExecute, sous Windows ; `xdg-open` ailleurs).
//!
//! Les constructeurs de commandes ([`mstsc_command`], [`cmdkey_save_command`],
//! [`xfreerdp_command`]…) sont **purs** et testables sur toutes les
//! plateformes ; seuls les lanceurs choisissent l'outil réel de la plateforme
//! courante.

use std::path::{Path, PathBuf};
use std::process::{Child as StdChild, Command, ExitStatus, Stdio};

use thiserror::Error;

/// Erreur de lancement d'un outil système.
#[derive(Debug, Error)]
pub enum LaunchError {
    /// L'outil demandé est absent du PATH (ou inaccessible).
    #[error("outil introuvable : {0}")]
    ToolNotFound(String),

    /// Le processus a refusé de démarrer.
    #[error("impossible de lancer l'outil : {0}")]
    SpawnFailed(String),

    /// Cible invalide (hôte vide, URL vide…).
    #[error("cible invalide : {0}")]
    InvalidTarget(String),

    /// Plateforme non prise en charge pour ce protocole.
    #[error("plateforme non prise en charge : {0}")]
    UnsupportedPlatform(String),
}

/// Commande à lancer : programme + arguments (jamais de chaîne unique à
/// ré-exploser — chaque argument est transmis tel quel au processus).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    /// Programme à exécuter (nom ou chemin).
    pub program: String,
    /// Arguments, dans l'ordre.
    pub args: Vec<String>,
}

impl CommandSpec {
    /// Construit une spécification de commande.
    pub fn new(program: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            program: program.into(),
            args,
        }
    }

    /// Convertit en commande prête à lancer (entrée fermée, sorties héritées).
    pub fn to_command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.args(&self.args);
        command.stdin(Stdio::null());
        command
    }
}

/// Handle de processus lancé : le processus système **et** la fonction de
/// nettoyage éventuelle (identifiants RDP pré-posés via `cmdkey`), exécutée à
/// la destruction du handle ou via [`Child::cleanup`].
pub struct Child {
    process: StdChild,
    cleanup: Option<Box<dyn FnOnce()>>,
}

impl Child {
    /// Enveloppe un processus avec une fonction de nettoyage optionnelle.
    pub fn new(process: StdChild, cleanup: Option<Box<dyn FnOnce()>>) -> Self {
        Self { process, cleanup }
    }

    /// Identifiant du processus.
    pub fn id(&self) -> u32 {
        self.process.id()
    }

    /// Accès au processus système.
    pub fn process(&self) -> &StdChild {
        &self.process
    }

    /// Accès mutable au processus système.
    pub fn process_mut(&mut self) -> &mut StdChild {
        &mut self.process
    }

    /// État du processus sans bloquer.
    pub fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        self.process.try_wait()
    }

    /// Attend la fin du processus.
    pub fn wait(&mut self) -> std::io::Result<ExitStatus> {
        self.process.wait()
    }

    /// Tue le processus.
    pub fn kill(&mut self) -> std::io::Result<()> {
        self.process.kill()
    }

    /// Retire et retourne la fonction de nettoyage sans l'exécuter (le
    /// lancement de l'outil peut alors être délégué à un gestionnaire de
    /// session qui nettoiera lui-même).
    pub fn take_cleanup(&mut self) -> Option<Box<dyn FnOnce()>> {
        self.cleanup.take()
    }

    /// Exécute la fonction de nettoyage maintenant (idempotent).
    pub fn cleanup(&mut self) {
        if let Some(nettoyage) = self.cleanup.take() {
            nettoyage();
        }
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        self.cleanup();
    }
}

// ----- Construction de commandes (pure, testable sur toutes les plateformes) -----

/// Taille de la fenêtre RDP en mode fenêtré (`/w` `/h` de mstsc).
pub const RDP_FENETRE_LARGEUR: u16 = 1280;
pub const RDP_FENETRE_HAUTEUR: u16 = 800;

/// Commande `mstsc /v:hôte:port` — ligne de commande uniquement, jamais de
/// fichier `.rdp`.
///
/// Sans `/f`, mstsc ouvre une **fenêtre** de taille fixée par `/w` et `/h` :
/// sans ces options, mstsc reprend la dernière géométrie mémorisée (parfois
/// plein écran). `/f` n'est ajouté que si la connexion demande le plein écran.
pub fn mstsc_command(host: &str, port: u16, plein_ecran: bool) -> CommandSpec {
    let mut args = vec![format!("/v:{host}:{port}")];
    if plein_ecran {
        args.push("/f".to_string());
    } else {
        args.push(format!("/w:{RDP_FENETRE_LARGEUR}"));
        args.push(format!("/h:{RDP_FENETRE_HAUTEUR}"));
    }
    CommandSpec::new("mstsc", args)
}

/// Commande `cmdkey` pré-posant les identifiants RDP pour `TERMSRV/<host>`
/// (le compte est `DOMAINE\utilisateur` si un domaine est fourni).
pub fn cmdkey_save_command(
    host: &str,
    username: &str,
    password: &str,
    domain: Option<&str>,
) -> CommandSpec {
    let compte = match domain.map(str::trim).filter(|d| !d.is_empty()) {
        Some(domaine) => format!("{domaine}\\{username}"),
        None => username.to_string(),
    };
    CommandSpec::new(
        "cmdkey",
        vec![
            format!("/generic:TERMSRV/{host}"),
            format!("/user:{compte}"),
            format!("/pass:{password}"),
        ],
    )
}

/// Commande `cmdkey` purgeant les identifiants RDP de `TERMSRV/<host>`
/// (fin de session).
pub fn cmdkey_delete_command(host: &str) -> CommandSpec {
    CommandSpec::new("cmdkey", vec![format!("/delete:TERMSRV/{host}")])
}

/// Commande FreeRDP (`/v:hôte:port`, identifiants optionnels, `/cert:ignore`
/// et `/dynamic-resolution`). Le programme est un nom par défaut : le lanceur
/// y substitue le binaire réellement trouvé (`xfreerdp3` ou `xfreerdp`).
pub fn xfreerdp_command(
    host: &str,
    port: u16,
    username: Option<&str>,
    password: Option<&str>,
    domain: Option<&str>,
    plein_ecran: bool,
) -> CommandSpec {
    let mut args = vec![format!("/v:{host}:{port}")];
    if let Some(utilisateur) = username.map(str::trim).filter(|u| !u.is_empty()) {
        args.push(format!("/u:{utilisateur}"));
        if let Some(domaine) = domain.map(str::trim).filter(|d| !d.is_empty()) {
            args.push(format!("/d:{domaine}"));
        }
    }
    if let Some(mot_de_passe) = password.map(str::trim).filter(|p| !p.is_empty()) {
        args.push(format!("/p:{mot_de_passe}"));
    }
    // Certificat : /cert:ignore accepte sans vérification (overrule total).
    // /cert:tofu refusait la connexion si l'empreinte du serveur avait changé.
    args.push("/cert:ignore".to_string());
    // Redimensionnement dynamique : la session suit la taille de la fenêtre.
    args.push("/dynamic-resolution".to_string());
    if plein_ecran {
        args.push("/f".to_string());
    }
    CommandSpec::new("xfreerdp3", args)
}

/// Commande d'ouverture d'URL sous Unix (`xdg-open`).
pub fn xdg_open_command(url: &str) -> CommandSpec {
    CommandSpec::new("xdg-open", vec![url.to_string()])
}

/// Commande d'ouverture d'URL sous Windows (`cmd /c start`, équivalent
/// ShellExecute sans appels natifs — le titre vide protège les URL entre
/// guillemets).
pub fn windows_start_command(url: &str) -> CommandSpec {
    CommandSpec::new(
        "cmd",
        vec![
            "/c".to_string(),
            "start".to_string(),
            String::new(),
            url.to_string(),
        ],
    )
}

// ----- Lanceurs (choix de l'outil de la plateforme courante) -----

/// Lance une session RDP.
///
/// * Windows : identifiants pré-posés via `cmdkey` (si un utilisateur est
///   fourni) puis `mstsc` en fenêtre (`/w` `/h`), ou `/f` si `plein_ecran` ;
///   la fonction de purge des identifiants est portée par le handle [`Child`] (exécutée à sa destruction, ou
///   récupérable via [`Child::take_cleanup`]).
/// * Linux : FreeRDP (`xfreerdp3` ou `xfreerdp`) avec `/cert:ignore`,
///   `/dynamic-resolution` et `/f` seulement si `plein_ecran`.
#[cfg(windows)]
pub fn launch_rdp(
    host: &str,
    port: u16,
    username: Option<&str>,
    password: Option<&str>,
    domain: Option<&str>,
    plein_ecran: bool,
) -> Result<Child, LaunchError> {
    valider_hote(host)?;

    let mut nettoyage: Option<Box<dyn FnOnce()>> = None;
    if let Some(utilisateur) = username.map(str::trim).filter(|u| !u.is_empty()) {
        let mot_de_passe = password.unwrap_or("");
        // cmdkey : identifiants enregistrés pour TERMSRV/<hôte> — mstsc les
        // utilise silencieusement ; purgés à la fin de la session.
        let _ = cmdkey_save_command(host, utilisateur, mot_de_passe, domain)
            .to_command()
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let hote = host.to_string();
        nettoyage = Some(Box::new(move || {
            let _ = cmdkey_delete_command(&hote)
                .to_command()
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }));
    }

    let spec = mstsc_command(host, port, plein_ecran);
    let programme = trouver_executable(&["mstsc"])
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "mstsc".to_string());
    let process = lancer(&CommandSpec::new(programme, spec.args))?;
    Ok(Child::new(process, nettoyage))
}

/// Lance une session RDP via FreeRDP (`xfreerdp3` ou `xfreerdp`).
#[cfg(not(windows))]
pub fn launch_rdp(
    host: &str,
    port: u16,
    username: Option<&str>,
    password: Option<&str>,
    domain: Option<&str>,
    plein_ecran: bool,
) -> Result<Child, LaunchError> {
    valider_hote(host)?;

    let spec = xfreerdp_command(host, port, username, password, domain, plein_ecran);
    let programme = trouver_executable(&["xfreerdp3", "xfreerdp"])
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "xfreerdp3".to_string());
    let process = lancer(&CommandSpec::new(programme, spec.args))?;
    Ok(Child::new(process, None))
}

/// Ouvre une URL avec l'outil du système : ShellExecute (via `cmd /c start`)
/// sous Windows, `xdg-open` ailleurs. Le processus est détaché (aucun zombie :
/// un fils d'attente le récolte).
pub fn launch_url(url: &str) -> Result<(), LaunchError> {
    if url.trim().is_empty() {
        return Err(LaunchError::InvalidTarget("URL vide".to_string()));
    }

    let spec = if cfg!(windows) {
        windows_start_command(url)
    } else {
        xdg_open_command(url)
    };
    let mut process = lancer(&spec)?;
    std::thread::spawn(move || {
        let _ = process.wait();
    });
    Ok(())
}

// ----- Petits utilitaires -----

fn valider_hote(host: &str) -> Result<(), LaunchError> {
    if host.trim().is_empty() {
        return Err(LaunchError::InvalidTarget("hôte vide".to_string()));
    }
    Ok(())
}

fn lancer(spec: &CommandSpec) -> Result<StdChild, LaunchError> {
    spec.to_command().spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            LaunchError::ToolNotFound(spec.program.clone())
        } else {
            LaunchError::SpawnFailed(format!("{} : {e}", spec.program))
        }
    })
}

/// Premier exécutable présent dans le PATH parmi `names`, sinon `None`.
pub fn trouver_executable(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var("PATH").ok()?;
    for repertoire in std::env::split_paths(&path) {
        if repertoire.as_os_str().is_empty() {
            continue;
        }
        if let Some(hit) = premier_present(&repertoire, names) {
            return Some(hit);
        }
    }
    None
}

fn premier_present(directory: &Path, names: &[&str]) -> Option<PathBuf> {
    for name in names {
        let candidate = directory.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}
