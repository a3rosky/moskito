//! Ce qui est commun au SFTP et au partage de fichiers Windows : les entrées
//! d'un dossier, l'avancement, et les transferts de dossiers entiers.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use tokio::io::{AsyncRead, AsyncWrite};

/// Profondeur maximale d'un dossier parcouru (boucles de liens).
pub(crate) const PROFONDEUR_MAX: u32 = 64;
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
    /// Octets à copier en tout (0 tant qu'on ne le sait pas).
    pub total: AtomicU64,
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

    pub(crate) fn commencer(&self, nom: &str) {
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

/// Système de fichiers d'une machine distante.
#[allow(async_fn_in_trait)] // Deux implémentations concrètes, pas d'objet dyn.
pub trait Distant {
    /// Ce que désigne `chemin` (liens suivis).
    async fn infos(&self, chemin: &str) -> Result<Entree, String>;
    async fn lister(&self, chemin: &str) -> Result<Vec<Entree>, String>;
    async fn existe(&self, chemin: &str) -> Result<bool, String>;
    async fn est_lien(&self, chemin: &str) -> bool;
    async fn creer_dossier(&self, chemin: &str) -> Result<(), String>;
    /// Remplace `chemin` par ce que donne `source`, une fois l'envoi complet.
    async fn envoyer<R>(&self, chemin: &str, source: &mut R, progression: &Progression) -> Result<u64, String>
    where
        R: AsyncRead + Unpin + Send + ?Sized;
    async fn recevoir<W>(&self, chemin: &str, destination: &mut W, progression: &Progression) -> Result<u64, String>
    where
        W: AsyncWrite + Unpin + Send + ?Sized;
}

/// Envoie un fichier ou un dossier local dans le dossier distant `vers`.
/// Un fichier déjà présent n'est remplacé que si `remplacer`.
pub async fn envoyer_chemin<F: Distant>(
    distant_fs: &F,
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
            let pret = match distant_fs.infos(&distant).await {
                Ok(e) if e.dossier => Ok(()),
                _ => distant_fs.creer_dossier(&distant).await,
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
        if !remplacer && distant_fs.existe(&distant).await.unwrap_or(false) {
            bilan.ignores += 1;
            continue;
        }
        progression.commencer(&nom);
        let resultat = match tokio::fs::File::open(&local).await {
            Ok(mut source) => distant_fs.envoyer(&distant, &mut source, progression).await,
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
pub async fn recevoir_chemin<F: Distant>(
    distant_fs: &F,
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
        let infos = match distant_fs.infos(&distant).await {
            Ok(i) => i,
            Err(e) => {
                bilan.echecs.push(format!("{nom} : {e}"));
                continue;
            }
        };
        let lien = distant_fs.est_lien(&distant).await;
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
            match distant_fs.lister(&distant).await {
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
        let resultat = recevoir_fichier(distant_fs, &distant, &local, progression).await;
        if resultat.is_ok() {
            progression.fichiers.fetch_add(1, Ordering::Relaxed);
        }
        bilan.noter(&nom, resultat);
    }
}

/// Télécharge un fichier à sa place définitive, une fois complet.
pub async fn recevoir_fichier<F: Distant>(
    distant_fs: &F,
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
        let total = distant_fs.recevoir(distant, &mut fichier, progression).await?;
        fichier.sync_all().await.map_err(|e| format!("écriture impossible : {e}"))?;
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

/// `dossier/nom`, sans barre en double.
pub fn joindre(dossier: &str, nom: &str) -> String {
    format!("{}/{nom}", dossier.trim_end_matches('/'))
}

pub(crate) fn nom_de(chemin: &str) -> &str {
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
pub(crate) fn numero() -> String {
    static RANG: AtomicU32 = AtomicU32::new(0);
    format!("{}-{}", std::process::id(), RANG.fetch_add(1, Ordering::Relaxed))
}

/// Fichier caché voisin de `cible`, côté serveur.
pub(crate) fn voisin(cible: &str, genre: &str) -> String {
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

/// Octets à envoyer : les fichiers, et le contenu des dossiers.
pub fn taille_locale(sources: &[PathBuf]) -> u64 {
    let mut pile: Vec<(PathBuf, u32)> = sources.iter().map(|s| (s.clone(), 0)).collect();
    let mut total = 0;
    while let Some((chemin, profondeur)) = pile.pop() {
        let Ok(donnees) = std::fs::symlink_metadata(&chemin) else { continue };
        // Comme à l'envoi : un lien vers un dossier rencontré en route n'est pas suivi.
        if chemin.is_dir() {
            if profondeur < PROFONDEUR_MAX && !(donnees.is_symlink() && profondeur > 0) {
                if let Ok(contenu) = std::fs::read_dir(&chemin) {
                    pile.extend(contenu.flatten().map(|e| (e.path(), profondeur + 1)));
                }
            }
        } else {
            total += std::fs::metadata(&chemin).map_or(0, |d| d.len());
        }
    }
    total
}

/// Octets à télécharger. Un élément illisible compte pour rien : la copie dira
/// pourquoi.
pub async fn taille_distante<F: Distant>(distant_fs: &F, sources: &[String]) -> u64 {
    let mut pile = Vec::new();
    let mut total = 0;
    for source in sources {
        match distant_fs.infos(source).await {
            Ok(e) if e.dossier => pile.push((source.clone(), 0u32)),
            Ok(e) => total += e.taille,
            Err(_) => {}
        }
    }
    while let Some((dossier, profondeur)) = pile.pop() {
        let Ok(entrees) = distant_fs.lister(&dossier).await else { continue };
        for e in entrees {
            if !e.dossier {
                total += e.taille;
            } else if !e.lien && profondeur < PROFONDEUR_MAX {
                pile.push((joindre(&dossier, &e.nom), profondeur + 1));
            }
        }
    }
    total
}
