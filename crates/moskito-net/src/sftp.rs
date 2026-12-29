//! Transfert de fichiers SFTP, sur une connexion SSH ouverte pour l'occasion.
//!
//! Aucun transfert n'écrit directement sur le fichier visé : il passe par un
//! fichier temporaire voisin, qui ne remplace la cible qu'une fois complet. Un
//! envoi ou un téléchargement interrompu ne laisse donc jamais de fichier
//! tronqué.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use russh::client::Handle;
use russh_sftp::client::SftpSession;
use russh_sftp::client::error::Error as ErreurSftp;
use russh_sftp::protocol::{FileAttributes, OpenFlags, StatusCode};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::session::{Echec, SessionConfig};
use crate::ssh::{GestionnaireSsh, connecter};

/// Taille des blocs lus avant d'être transmis.
const BLOC: usize = 64 * 1024;
/// Profondeur maximale d'un dossier parcouru (boucles de liens).
const PROFONDEUR_MAX: u32 = 64;
/// Message d'un transfert arrêté par l'utilisateur.
pub const ARRETE: &str = "transfert arrêté";

/// Entrée d'un dossier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entree {
    pub nom: String,
    pub dossier: bool,
    /// Lien symbolique (`dossier` dit alors ce qu'il désigne).
    pub lien: bool,
    pub taille: u64,
    /// Dernière modification, en secondes depuis 1970 (0 : inconnue).
    pub modifie: u64,
    /// Droits Unix (« 0o644 »), s'ils sont connus.
    pub droits: Option<u32>,
}

/// Avancement d'un transfert, lisible et interruptible depuis une autre tâche.
#[derive(Debug, Default)]
pub struct Progression {
    pub octets: AtomicU64,
    pub fichiers: AtomicU64,
    arret: AtomicBool,
    courant: Mutex<String>,
}

impl Progression {
    pub fn arreter(&self) {
        self.arret.store(true, Ordering::Relaxed);
    }

    pub fn arretee(&self) -> bool {
        self.arret.load(Ordering::Relaxed)
    }

    /// Nom du fichier en cours de transfert.
    pub fn courant(&self) -> String {
        self.courant.lock().map(|c| c.clone()).unwrap_or_default()
    }

    fn commencer(&self, nom: &str) {
        if let Ok(mut courant) = self.courant.lock() {
            *courant = nom.to_string();
        }
    }
}

/// Compte rendu d'un transfert de fichiers et de dossiers.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Bilan {
    pub fichiers: u64,
    /// Fichiers déjà présents, laissés tels quels.
    pub ignores: u64,
    /// « nom : cause » pour chaque élément non transféré.
    pub echecs: Vec<String>,
    pub arrete: bool,
}

impl Bilan {
    fn noter(&mut self, nom: &str, resultat: Result<u64, String>) {
        match resultat {
            Ok(_) => self.fichiers += 1,
            Err(e) if e == ARRETE => self.arrete = true,
            Err(e) => self.echecs.push(format!("{nom} : {e}")),
        }
    }
}

/// Session SFTP ouverte.
pub struct Sftp {
    session: SftpSession,
    // La connexion SSH doit vivre aussi longtemps que la session.
    _client: Handle<GestionnaireSsh>,
}

impl Sftp {
    /// Se connecte et ouvre le sous-système « sftp ».
    pub async fn ouvrir(cfg: &SessionConfig) -> Result<Sftp, Echec> {
        let (client, _) = connecter(cfg, None).await?;
        let refus = |e: russh::Error| format!("le serveur refuse le SFTP : {e}");
        let canal = client.channel_open_session().await.map_err(refus)?;
        canal.request_subsystem(true, "sftp").await.map_err(refus)?;
        let session = tokio::time::timeout(cfg.delai, SftpSession::new(canal.into_stream()))
            .await
            .map_err(|_| "le serveur ne répond pas au SFTP".to_string())?
            .map_err(|e| format!("le serveur refuse le SFTP : {e}"))?;
        session.set_timeout(cfg.delai.as_secs().max(30));
        Ok(Sftp {
            session,
            _client: client,
        })
    }

    /// Chemin absolu du dossier demandé : « ~ » désigne le dossier d'accueil.
    /// `creer` crée le dossier s'il n'existe pas.
    pub async fn dossier(&self, chemin: &str, creer: bool) -> Result<String, String> {
        let chemin = chemin.trim();
        let relatif = match chemin.strip_prefix('~') {
            Some(reste) => reste.trim_start_matches('/'),
            None => chemin,
        };
        let relatif = if relatif.is_empty() { "." } else { relatif };
        if creer && !self.existe(relatif).await? {
            self.creer_dossier(relatif).await?;
        }
        let absolu = self.session.canonicalize(relatif).await.map_err(erreur)?;
        Ok(absolu.to_string())
    }

    pub async fn existe(&self, chemin: &str) -> Result<bool, String> {
        self.session.try_exists(chemin).await.map_err(erreur)
    }

    /// Contenu d'un dossier : dossiers d'abord, puis par nom.
    pub async fn lister(&self, chemin: &str) -> Result<Vec<Entree>, String> {
        let lus: Vec<_> = self
            .session
            .read_dir(chemin)
            .await
            .map_err(erreur)?
            .map(|e| (e.file_name().to_string(), e.metadata()))
            .collect();
        let mut entrees = Vec::with_capacity(lus.len());
        for (nom, donnees) in lus {
            if nom == "." || nom == ".." {
                continue;
            }
            let lien = donnees.file_type().is_symlink();
            let mut entree = decrire(&nom, &donnees);
            entree.lien = lien;
            if lien {
                // Un lien vers un dossier s'ouvre comme un dossier.
                if let Ok(cible) = self.session.metadata(joindre(chemin, &nom)).await {
                    entree.dossier = cible.file_type().is_dir();
                    entree.taille = cible.len();
                }
            }
            entrees.push(entree);
        }
        entrees.sort_by(|a, b| {
            (!a.dossier, a.nom.to_lowercase()).cmp(&(!b.dossier, b.nom.to_lowercase()))
        });
        Ok(entrees)
    }

    /// Ce que désigne `chemin` (liens suivis).
    pub async fn infos(&self, chemin: &str) -> Result<Entree, String> {
        let donnees = self.session.metadata(chemin).await.map_err(erreur)?;
        Ok(decrire(nom_de(chemin), &donnees))
    }

    /// Contenu d'un fichier d'au plus `maximum` octets.
    pub async fn lire(&self, chemin: &str, maximum: u64) -> Result<Vec<u8>, String> {
        let trop = || format!("fichier de plus de {} Mo", maximum / (1024 * 1024));
        if self.infos(chemin).await?.taille > maximum {
            return Err(trop());
        }
        let fichier = self.session.open(chemin).await.map_err(erreur)?;
        let mut contenu = Vec::new();
        fichier
            .take(maximum + 1)
            .read_to_end(&mut contenu)
            .await
            .map_err(echec_io)?;
        if contenu.len() as u64 > maximum {
            return Err(trop());
        }
        Ok(contenu)
    }

    /// Crée ou remplace un fichier.
    pub async fn ecrire(&self, chemin: &str, contenu: &[u8]) -> Result<(), String> {
        let mut source = contenu;
        self.envoyer(chemin, &mut source, &Progression::default())
            .await
            .map(|_| ())
    }

    /// Envoie tout ce que donne `source` dans `chemin`, qui n'est remplacé
    /// qu'une fois l'envoi complet. Un fichier existant garde ses droits, un
    /// lien symbolique reste un lien.
    pub async fn envoyer<R>(
        &self,
        chemin: &str,
        source: &mut R,
        progression: &Progression,
    ) -> Result<u64, String>
    where
        R: AsyncRead + Unpin + ?Sized,
    {
        let cible = match self.session.symlink_metadata(chemin).await {
            Ok(d) if d.file_type().is_symlink() => self
                .session
                .canonicalize(chemin)
                .await
                .map_err(erreur)?
                .to_string(),
            _ => chemin.to_string(),
        };
        let ancien = self.session.metadata(cible.as_str()).await.ok();
        if ancien.as_ref().is_some_and(|d| d.file_type().is_dir()) {
            return Err("un dossier porte déjà ce nom".to_string());
        }
        let temporaire = voisin(&cible, "moskito-part");
        let mut fichier = self
            .session
            .open_with_flags(
                temporaire.as_str(),
                OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE,
            )
            .await
            .map_err(erreur)?;

        let copie = async {
            let mut bloc = vec![0; BLOC];
            let mut total = 0u64;
            loop {
                if progression.arretee() {
                    return Err(ARRETE.to_string());
                }
                let lus = source.read(&mut bloc).await.map_err(echec_io)?;
                if lus == 0 {
                    break;
                }
                fichier.write_all(&bloc[..lus]).await.map_err(echec_io)?;
                total += lus as u64;
                progression.octets.fetch_add(lus as u64, Ordering::Relaxed);
            }
            Ok(total)
        }
        .await;
        // La fermeture attend les accusés d'écriture : ses erreurs comptent.
        let fermeture = fichier.shutdown().await.map_err(echec_io);

        let resultat = async {
            let total = copie?;
            fermeture?;
            if self.infos(&temporaire).await?.taille != total {
                return Err("le serveur n'a pas tout enregistré".to_string());
            }
            if let Some(droits) = ancien.as_ref().and_then(|d| d.permissions) {
                // Certains serveurs refusent : le fichier reste utilisable.
                let _ = self.fixer_droits(&temporaire, droits & 0o7777).await;
            }
            self.remplacer(&temporaire, &cible, ancien.is_some()).await?;
            Ok(total)
        }
        .await;
        if resultat.is_err() {
            let _ = self.session.remove_file(temporaire.as_str()).await;
        }
        resultat
    }

    /// Met `temporaire` à la place de `cible`.
    async fn remplacer(&self, temporaire: &str, cible: &str, existe: bool) -> Result<(), String> {
        if self
            .session
            .posix_rename(temporaire, cible)
            .await
            .map_err(erreur)?
        {
            return Ok(());
        }
        if !existe {
            return self.session.rename(temporaire, cible).await.map_err(erreur);
        }
        // Serveur sans renommage « par-dessus » : l'ancien est mis de côté et
        // revient si le nouveau ne prend pas sa place.
        let ancien = voisin(cible, "moskito-ancien");
        self.session
            .rename(cible, ancien.as_str())
            .await
            .map_err(erreur)?;
        match self.session.rename(temporaire, cible).await {
            Ok(()) => {
                let _ = self.session.remove_file(ancien.as_str()).await;
                Ok(())
            }
            Err(e) => {
                let _ = self.session.rename(ancien.as_str(), cible).await;
                Err(erreur(e))
            }
        }
    }

    /// Copie le fichier distant dans `destination`.
    pub async fn recevoir<W>(
        &self,
        chemin: &str,
        destination: &mut W,
        progression: &Progression,
    ) -> Result<u64, String>
    where
        W: AsyncWrite + Unpin + ?Sized,
    {
        let mut fichier = self.session.open(chemin).await.map_err(erreur)?;
        let mut bloc = vec![0; BLOC];
        let mut total = 0u64;
        loop {
            if progression.arretee() {
                return Err(ARRETE.to_string());
            }
            let lus = fichier.read(&mut bloc).await.map_err(echec_io)?;
            if lus == 0 {
                break;
            }
            destination.write_all(&bloc[..lus]).await.map_err(echec_io)?;
            total += lus as u64;
            progression.octets.fetch_add(lus as u64, Ordering::Relaxed);
        }
        destination.flush().await.map_err(echec_io)?;
        Ok(total)
    }

    /// Envoie un fichier ou un dossier local dans le dossier distant `vers`.
    /// Un fichier déjà présent n'est remplacé que si `remplacer`.
    pub async fn envoyer_chemin(
        &self,
        local: &Path,
        vers: &str,
        remplacer: bool,
        progression: &Progression,
        bilan: &mut Bilan,
    ) {
        let mut pile = vec![(local.to_path_buf(), vers.to_string(), 0u32)];
        while let Some((local, vers, profondeur)) = pile.pop() {
            if progression.arretee() {
                bilan.arrete = true;
                return;
            }
            let Some(nom) = local.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                bilan.echecs.push("chemin local sans nom".to_string());
                continue;
            };
            let distant = joindre(&vers, &nom);
            let donnees = match tokio::fs::symlink_metadata(&local).await {
                Ok(d) => d,
                Err(e) => {
                    bilan.echecs.push(format!("{nom} : {e}"));
                    continue;
                }
            };
            // Un lien vers un dossier rencontré en route n'est pas suivi.
            if donnees.is_symlink() && local.is_dir() && profondeur > 0 {
                bilan.ignores += 1;
                continue;
            }
            if local.is_dir() {
                if profondeur >= PROFONDEUR_MAX {
                    bilan.echecs.push(format!("{nom} : dossiers trop imbriqués"));
                    continue;
                }
                let pret = match self.infos(&distant).await {
                    Ok(e) if e.dossier => Ok(()),
                    _ => self.creer_dossier(&distant).await,
                };
                if let Err(e) = pret {
                    bilan.echecs.push(format!("{nom} : {e}"));
                    continue;
                }
                match std::fs::read_dir(&local) {
                    Ok(contenu) => {
                        for enfant in contenu.flatten() {
                            pile.push((enfant.path(), distant.clone(), profondeur + 1));
                        }
                    }
                    Err(e) => bilan.echecs.push(format!("{nom} : {e}")),
                }
                continue;
            }
            if !local.is_file() {
                bilan.echecs.push(format!("{nom} : ce n'est pas un fichier"));
                continue;
            }
            if !remplacer && self.existe(&distant).await.unwrap_or(false) {
                bilan.ignores += 1;
                continue;
            }
            progression.commencer(&nom);
            let resultat = match tokio::fs::File::open(&local).await {
                Ok(mut source) => self.envoyer(&distant, &mut source, progression).await,
                Err(e) => Err(e.to_string()),
            };
            if resultat.is_ok() {
                progression.fichiers.fetch_add(1, Ordering::Relaxed);
            }
            bilan.noter(&nom, resultat);
        }
    }

    /// Télécharge un fichier ou un dossier distant dans le dossier local `vers`.
    /// Un fichier déjà présent n'est remplacé que si `remplacer`.
    pub async fn recevoir_chemin(
        &self,
        distant: &str,
        vers: &Path,
        remplacer: bool,
        progression: &Progression,
        bilan: &mut Bilan,
    ) {
        let mut pile = vec![(distant.to_string(), vers.to_path_buf(), 0u32)];
        while let Some((distant, vers, profondeur)) = pile.pop() {
            if progression.arretee() {
                bilan.arrete = true;
                return;
            }
            // Le nom vient du serveur : il ne doit pas sortir du dossier.
            let Some(nom) = nom_local(nom_de(&distant)) else {
                bilan.echecs.push("nom de fichier refusé".to_string());
                continue;
            };
            let local = vers.join(&nom);
            let infos = match self.infos(&distant).await {
                Ok(i) => i,
                Err(e) => {
                    bilan.echecs.push(format!("{nom} : {e}"));
                    continue;
                }
            };
            let lien = self
                .session
                .symlink_metadata(distant.as_str())
                .await
                .is_ok_and(|d| d.file_type().is_symlink());
            if infos.dossier {
                if lien && profondeur > 0 {
                    bilan.ignores += 1;
                    continue;
                }
                if profondeur >= PROFONDEUR_MAX {
                    bilan.echecs.push(format!("{nom} : dossiers trop imbriqués"));
                    continue;
                }
                // Jamais à travers un lien local : il mènerait ailleurs.
                if local.is_symlink() {
                    bilan.echecs.push(format!("{nom} : un lien porte ce nom"));
                    continue;
                }
                if let Err(e) = tokio::fs::create_dir_all(&local).await {
                    bilan.echecs.push(format!("{nom} : {e}"));
                    continue;
                }
                match self.lister(&distant).await {
                    Ok(entrees) => {
                        for enfant in entrees {
                            pile.push((
                                joindre(&distant, &enfant.nom),
                                local.clone(),
                                profondeur + 1,
                            ));
                        }
                    }
                    Err(e) => bilan.echecs.push(format!("{nom} : {e}")),
                }
                continue;
            }
            if !remplacer && local.symlink_metadata().is_ok() {
                bilan.ignores += 1;
                continue;
            }
            progression.commencer(&nom);
            let resultat = self.recevoir_fichier(&distant, &local, progression).await;
            if resultat.is_ok() {
                progression.fichiers.fetch_add(1, Ordering::Relaxed);
            }
            bilan.noter(&nom, resultat);
        }
    }

    /// Télécharge un fichier à sa place définitive, une fois complet.
    pub async fn recevoir_fichier(
        &self,
        distant: &str,
        local: &Path,
        progression: &Progression,
    ) -> Result<u64, String> {
        let temporaire = voisin_local(local);
        let resultat = async {
            let mut fichier = tokio::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporaire)
                .await
                .map_err(|e| format!("écriture impossible : {e}"))?;
            let total = self.recevoir(distant, &mut fichier, progression).await?;
            fichier.sync_all().await.map_err(echec_io)?;
            drop(fichier);
            tokio::fs::rename(&temporaire, local)
                .await
                .map_err(|e| format!("écriture impossible : {e}"))?;
            Ok(total)
        }
        .await;
        if resultat.is_err() {
            let _ = tokio::fs::remove_file(&temporaire).await;
        }
        resultat
    }

    pub async fn creer_dossier(&self, chemin: &str) -> Result<(), String> {
        self.session.create_dir(chemin).await.map_err(erreur)
    }

    /// Crée un fichier vide, sans jamais en écraser un.
    pub async fn creer_fichier(&self, chemin: &str) -> Result<(), String> {
        let mut fichier = self
            .session
            .open_with_flags(
                chemin,
                OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE,
            )
            .await
            .map_err(erreur)?;
        fichier.shutdown().await.map_err(echec_io)
    }

    /// Renomme ou déplace, sans jamais écraser.
    pub async fn renommer(&self, de: &str, vers: &str) -> Result<(), String> {
        if self.session.symlink_metadata(vers).await.is_ok() {
            return Err("un élément porte déjà ce nom".to_string());
        }
        self.session.rename(de, vers).await.map_err(erreur)
    }

    /// Supprime un fichier, un lien (pas sa cible) ou un dossier et son contenu.
    pub async fn supprimer(&self, chemin: &str) -> Result<(), String> {
        if matches!(chemin.trim_end_matches('/'), "" | "." | "~") {
            return Err("ce dossier ne se supprime pas".to_string());
        }
        for (chemin, dossier) in self.parcourir(chemin).await?.into_iter().rev() {
            if dossier {
                self.session.remove_dir(chemin).await.map_err(erreur)?;
            } else {
                self.session.remove_file(chemin).await.map_err(erreur)?;
            }
        }
        Ok(())
    }

    /// `chemin` puis tout ce qu'il contient, les parents avant leurs enfants ;
    /// les liens ne sont pas suivis.
    async fn parcourir(&self, chemin: &str) -> Result<Vec<(String, bool)>, String> {
        let donnees = self.session.symlink_metadata(chemin).await.map_err(erreur)?;
        let mut tous = vec![(chemin.to_string(), donnees.file_type().is_dir())];
        let mut rang = 0;
        while rang < tous.len() {
            let (courant, dossier) = tous[rang].clone();
            rang += 1;
            if !dossier {
                continue;
            }
            for enfant in self.session.read_dir(courant.as_str()).await.map_err(erreur)? {
                let nom = enfant.file_name().to_string();
                if nom == "." || nom == ".." {
                    continue;
                }
                let est_dossier = enfant.metadata().file_type().is_dir();
                tous.push((joindre(&courant, &nom), est_dossier));
            }
            if tous.len() > 100_000 {
                return Err("trop d'éléments dans ce dossier".to_string());
            }
        }
        Ok(tous)
    }

    async fn fixer_droits(&self, chemin: &str, droits: u32) -> Result<(), String> {
        let mut attributs = FileAttributes::empty();
        attributs.permissions = Some(droits);
        self.session
            .set_metadata(chemin, attributs)
            .await
            .map_err(erreur)
    }

    /// Change les droits (`chmod`) ; `recursif` descend dans les dossiers.
    pub async fn droits(&self, chemin: &str, droits: u32, recursif: bool) -> Result<(), String> {
        if droits > 0o7777 {
            return Err("droits invalides".to_string());
        }
        if !recursif {
            return self.fixer_droits(chemin, droits).await;
        }
        // Les enfants d'abord : retirer « x » à un dossier fermerait la porte.
        for (chemin, dossier) in self.parcourir(chemin).await?.into_iter().rev() {
            // Un dossier reste traversable là où il est lisible.
            let droits = if dossier {
                droits | ((droits & 0o444) >> 2)
            } else {
                droits
            };
            let lien = self
                .session
                .symlink_metadata(chemin.as_str())
                .await
                .is_ok_and(|d| d.file_type().is_symlink());
            if !lien {
                self.fixer_droits(&chemin, droits).await?;
            }
        }
        Ok(())
    }
}

fn decrire(nom: &str, donnees: &FileAttributes) -> Entree {
    Entree {
        nom: nom.to_string(),
        dossier: donnees.file_type().is_dir(),
        lien: donnees.file_type().is_symlink(),
        taille: donnees.len(),
        modifie: donnees.mtime.map_or(0, u64::from),
        droits: donnees.permissions.map(|d| d & 0o7777),
    }
}

/// `dossier/nom`, sans barre en double.
pub fn joindre(dossier: &str, nom: &str) -> String {
    format!("{}/{nom}", dossier.trim_end_matches('/'))
}

fn nom_de(chemin: &str) -> &str {
    let chemin = chemin.trim_end_matches('/');
    chemin.rsplit_once('/').map_or(chemin, |(_, nom)| nom)
}

/// Nom utilisable sur ce poste, ou rien si le nom permettrait de sortir du dossier.
pub fn nom_local(nom: &str) -> Option<String> {
    let nom = nom.rsplit(['/', '\\']).next()?;
    if matches!(nom, "" | "." | "..") {
        return None;
    }
    Some(nom.replace([':', '*', '?', '"', '<', '>', '|', '\0'], "_"))
}

/// Numéro propre à chaque fichier temporaire de ce programme.
fn numero() -> String {
    static RANG: AtomicU32 = AtomicU32::new(0);
    format!("{}-{}", std::process::id(), RANG.fetch_add(1, Ordering::Relaxed))
}

/// Fichier caché voisin de `cible`, côté serveur.
fn voisin(cible: &str, genre: &str) -> String {
    let nom: String = nom_de(cible).chars().take(100).collect();
    match cible.rsplit_once('/') {
        Some((dossier, _)) => format!("{dossier}/.{nom}.{genre}-{}", numero()),
        None => format!(".{nom}.{genre}-{}", numero()),
    }
}

fn voisin_local(cible: &Path) -> PathBuf {
    let nom: String = cible
        .file_name()
        .map(|n| n.to_string_lossy().chars().take(100).collect())
        .unwrap_or_default();
    cible.with_file_name(format!(".{nom}.moskito-part-{}", numero()))
}

fn echec_io(e: std::io::Error) -> String {
    format!("SFTP : {e}")
}

fn erreur(e: ErreurSftp) -> String {
    match e {
        ErreurSftp::Status(s) if s.status_code == StatusCode::PermissionDenied => {
            "SFTP : permission refusée".to_string()
        }
        ErreurSftp::Status(s) if s.status_code == StatusCode::NoSuchFile => {
            "SFTP : élément introuvable".to_string()
        }
        e => format!("SFTP : {e}"),
    }
}
