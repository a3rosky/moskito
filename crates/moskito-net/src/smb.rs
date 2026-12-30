//! Fichiers d'un PC Windows par le partage de fichiers (SMB), sans rien
//! installer sur ce PC.
//!
//! Un chemin s'écrit comme côté SFTP, le partage en premier : « /C$/Users ».
//! « / » liste les partages. Comme en SFTP, un envoi passe par un fichier
//! temporaire voisin : la cible n'est jamais tronquée.

use std::collections::HashMap;
use std::time::Duration;

use smb2::{ClientConfig, ErrorKind, RenameOptions, ShareListOptions, SmbClient, Tree};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::Mutex;

use crate::fichiers::{ARRETE, Distant, Entree, PROFONDEUR_MAX, Progression, joindre, nom_de, voisin};

/// Taille des blocs lus puis transmis.
const BLOC: usize = 1024 * 1024;

/// Ce qu'il faut pour se connecter.
#[derive(Debug, Clone)]
pub struct Acces {
    pub hote: String,
    pub port: u16,
    pub utilisateur: String,
    pub domaine: String,
    pub mot_de_passe: String,
    pub delai: Duration,
}

struct Liaison {
    client: SmbClient,
    partages: HashMap<String, Tree>,
}

/// Partage de fichiers ouvert sur un PC.
pub struct Smb {
    liaison: Mutex<Liaison>,
    utilisateur: String,
}

/// `DOMAINE\utilisateur` saisi d'un bloc : on sépare.
fn compte(utilisateur: &str, domaine: &str) -> (String, String) {
    match utilisateur.split_once('\\') {
        Some((d, u)) if domaine.is_empty() => {
            let d = if d == "." { "" } else { d };
            (u.to_string(), d.to_string())
        }
        _ => (utilisateur.to_string(), domaine.to_string()),
    }
}

/// « /C$/Users/demo » donne (« C$ », « Users/demo ») ; la racine, rien.
/// Les « . » et « .. » sont résolus ici, sans jamais sortir du partage.
fn decouper(chemin: &str) -> Result<Option<(String, String)>, String> {
    let mut morceaux: Vec<&str> = Vec::new();
    for morceau in chemin.split(['/', '\\']) {
        match morceau {
            "" | "." => {}
            ".." => {
                morceaux.pop();
            }
            m => morceaux.push(m),
        }
    }
    Ok(match morceaux.split_first() {
        Some((partage, reste)) => Some((partage.to_string(), reste.join("/"))),
        None => None,
    })
}

fn dans_un_partage(chemin: &str) -> Result<(String, String), String> {
    decouper(chemin)?.ok_or_else(|| "choisissez d'abord un partage, par exemple C$".to_string())
}

/// Un élément situé sous un partage (le partage lui-même ne se modifie pas).
fn element(chemin: &str) -> Result<(String, String), String> {
    let (partage, reste) = dans_un_partage(chemin)?;
    if reste.is_empty() {
        return Err("un partage ne se modifie pas d'ici".to_string());
    }
    Ok((partage, reste))
}

fn erreur(e: smb2::Error) -> String {
    match e.kind() {
        ErrorKind::AccessDenied => "accès refusé par le PC distant".to_string(),
        ErrorKind::NotFound => "élément introuvable".to_string(),
        ErrorKind::AlreadyExists => "un élément porte déjà ce nom".to_string(),
        ErrorKind::SharingViolation => "fichier utilisé par un programme du PC distant".to_string(),
        ErrorKind::DiskFull => "disque plein sur le PC distant".to_string(),
        _ => format!("partage Windows : {e}"),
    }
}

/// Message d'une connexion impossible, avec ce qu'il faut vérifier.
fn echec_connexion(e: smb2::Error, hote: &str, port: u16) -> String {
    match e.kind() {
        ErrorKind::AuthRequired | ErrorKind::AccessDenied => {
            "le PC distant refuse ces identifiants — vérifiez l'utilisateur, le mot de passe et le domaine".to_string()
        }
        _ => format!(
            "partage de fichiers injoignable sur {hote}:{port} — activez « Partage de fichiers et d'imprimantes » dans le pare-feu du PC distant ({e})"
        ),
    }
}

/// Secondes depuis 1970 d'une date du serveur.
fn secondes(date: smb2::pack::FileTime) -> u64 {
    date.to_system_time()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

impl Smb {
    pub async fn ouvrir(acces: &Acces) -> Result<Smb, String> {
        let (utilisateur, domaine) = compte(&acces.utilisateur, &acces.domaine);
        if utilisateur.is_empty() {
            return Err("renseignez l'utilisateur et le mot de passe de cette connexion".to_string());
        }
        let hote = if acces.hote.contains(':') { format!("[{}]", acces.hote) } else { acces.hote.clone() };
        let config = ClientConfig {
            addr: format!("{hote}:{}", acces.port),
            timeout: acces.delai,
            username: utilisateur.clone(),
            password: acces.mot_de_passe.clone(),
            domain: domaine,
            ..ClientConfig::default()
        };
        let client = tokio::time::timeout(acces.delai, SmbClient::connect(config))
            .await
            .map_err(|_| format!("délai de connexion dépassé — serveur {}:{} injoignable", acces.hote, acces.port))?
            .map_err(|e| echec_connexion(e, &acces.hote, acces.port))?;
        Ok(Smb {
            liaison: Mutex::new(Liaison { client, partages: HashMap::new() }),
            utilisateur,
        })
    }

    /// Partage ouvert une fois pour toute la session.
    async fn partage(l: &mut Liaison, nom: &str) -> Result<Tree, String> {
        if let Some(arbre) = l.partages.get(nom) {
            return Ok(arbre.clone());
        }
        let arbre = l.client.connect_share(nom).await.map_err(|e| match e.kind() {
            ErrorKind::AccessDenied if nom.ends_with('$') => format!(
                "accès refusé à {nom} : il faut un compte administrateur ; avec un compte local, autorisez aussi les partages administratifs à distance (LocalAccountTokenFilterPolicy)"
            ),
            _ => erreur(e),
        })?;
        l.partages.insert(nom.to_string(), arbre.clone());
        Ok(arbre)
    }

    /// Dossier à afficher : celui demandé, sinon le profil de l'utilisateur,
    /// sinon `C:`, sinon la liste des partages.
    pub async fn dossier(&self, chemin: &str) -> Result<String, String> {
        let chemin = chemin.trim();
        if !chemin.is_empty() && chemin != "~" {
            return Ok(match decouper(chemin)? {
                Some((partage, reste)) => joindre(&format!("/{partage}"), &reste).trim_end_matches('/').to_string(),
                None => "/".to_string(),
            });
        }
        let profil = format!("/C$/Users/{}", self.utilisateur.split('@').next().unwrap_or_default());
        for essai in [profil.as_str(), "/C$"] {
            if self.infos(essai).await.is_ok_and(|e| e.dossier) {
                return Ok(essai.to_string());
            }
        }
        Ok("/".to_string())
    }

    async fn partages(&self) -> Result<Vec<Entree>, String> {
        let mut l = self.liaison.lock().await;
        let trouves = l
            .client
            .list_shares_with(ShareListOptions::new().include_hidden(true))
            .await
            .map_err(erreur)?;
        let mut entrees: Vec<Entree> = trouves
            .into_iter()
            .map(|p| Entree { nom: p.name, dossier: true, lien: false, taille: 0, modifie: 0, droits: None })
            .collect();
        entrees.sort_by_key(|e| e.nom.to_lowercase());
        Ok(entrees)
    }

    pub async fn lire(&self, chemin: &str, maximum: u64) -> Result<Vec<u8>, String> {
        let trop = || format!("fichier de plus de {} Mo", maximum / (1024 * 1024));
        if self.infos(chemin).await?.taille > maximum {
            return Err(trop());
        }
        let mut contenu = Vec::new();
        self.recevoir(chemin, &mut contenu, &Progression::default()).await?;
        if contenu.len() as u64 > maximum {
            return Err(trop());
        }
        Ok(contenu)
    }

    pub async fn ecrire(&self, chemin: &str, contenu: &[u8]) -> Result<(), String> {
        let mut source = contenu;
        self.envoyer(chemin, &mut source, &Progression::default()).await.map(|_| ())
    }

    /// Crée un fichier vide, sans jamais en écraser un.
    pub async fn creer_fichier(&self, chemin: &str) -> Result<(), String> {
        let (partage, reste) = element(chemin)?;
        let mut l = self.liaison.lock().await;
        let arbre = Self::partage(&mut l, &partage).await?;
        let fichier = l.client.create_file_writer_exclusive(&arbre, &reste).await.map_err(erreur)?;
        fichier.finish().await.map(|_| ()).map_err(erreur)
    }

    /// Renomme ou déplace dans le même partage, sans jamais écraser.
    pub async fn renommer(&self, de: &str, vers: &str) -> Result<(), String> {
        let (partage, ancien) = element(de)?;
        let (autre, nouveau) = element(vers)?;
        if !partage.eq_ignore_ascii_case(&autre) {
            return Err("un déplacement reste dans le même partage".to_string());
        }
        let mut l = self.liaison.lock().await;
        let arbre = Self::partage(&mut l, &partage).await?;
        l.client.rename(&arbre, &ancien, &nouveau).await.map_err(erreur)
    }

    /// Supprime un fichier, un lien (pas sa cible) ou un dossier et son contenu.
    pub async fn supprimer(&self, chemin: &str) -> Result<(), String> {
        let (partage, reste) = element(chemin)?;
        let mut l = self.liaison.lock().await;
        let arbre = &mut Self::partage(&mut l, &partage).await?;
        let infos = l.client.stat(arbre, &reste).await.map_err(erreur)?;
        if infos.is_link() {
            return l.client.delete_link(arbre, &reste).await.map_err(erreur);
        }
        if !infos.is_directory {
            return l.client.delete_file(arbre, &reste).await.map_err(erreur);
        }
        // Les dossiers d'abord recensés, puis vidés du plus profond au moins profond.
        let mut dossiers = vec![(reste, 0u32)];
        let mut rang = 0;
        while rang < dossiers.len() {
            let (dossier, profondeur) = dossiers[rang].clone();
            rang += 1;
            if profondeur >= PROFONDEUR_MAX {
                return Err("dossiers trop imbriqués".to_string());
            }
            for e in l.client.list_directory(arbre, &dossier).await.map_err(erreur)? {
                if e.name == "." || e.name == ".." {
                    continue;
                }
                let enfant = format!("{dossier}/{}", e.name);
                if e.is_link() {
                    l.client.delete_link(arbre, &enfant).await.map_err(erreur)?;
                } else if e.is_directory {
                    dossiers.push((enfant, profondeur + 1));
                } else {
                    l.client.delete_file(arbre, &enfant).await.map_err(erreur)?;
                }
            }
        }
        for (dossier, _) in dossiers.into_iter().rev() {
            l.client.delete_directory(arbre, &dossier).await.map_err(erreur)?;
        }
        Ok(())
    }
}

impl Distant for Smb {
    async fn infos(&self, chemin: &str) -> Result<Entree, String> {
        let dossier = |nom: &str| Entree { nom: nom.to_string(), dossier: true, lien: false, taille: 0, modifie: 0, droits: None };
        let Some((partage, reste)) = decouper(chemin)? else { return Ok(dossier("/")) };
        let mut l = self.liaison.lock().await;
        let mut arbre = Self::partage(&mut l, &partage).await?;
        if reste.is_empty() {
            return Ok(dossier(&partage));
        }
        let i = l.client.stat(&mut arbre, &reste).await.map_err(erreur)?;
        Ok(Entree {
            nom: nom_de(chemin).to_string(),
            dossier: i.is_directory,
            lien: i.is_link(),
            taille: i.size,
            modifie: secondes(i.modified),
            droits: None,
        })
    }

    async fn lister(&self, chemin: &str) -> Result<Vec<Entree>, String> {
        let Some((partage, reste)) = decouper(chemin)? else { return self.partages().await };
        let mut l = self.liaison.lock().await;
        let mut arbre = Self::partage(&mut l, &partage).await?;
        let lus = l.client.list_directory(&mut arbre, &reste).await.map_err(erreur)?;
        let mut entrees: Vec<Entree> = lus
            .into_iter()
            .filter(|e| e.name != "." && e.name != "..")
            .map(|e| Entree {
                lien: e.is_link(),
                dossier: e.is_directory,
                taille: e.size,
                modifie: secondes(e.modified),
                droits: None,
                nom: e.name,
            })
            .collect();
        entrees.sort_by_key(|e| (!e.dossier, e.nom.to_lowercase()));
        Ok(entrees)
    }

    async fn existe(&self, chemin: &str) -> Result<bool, String> {
        match decouper(chemin)? {
            Some((partage, reste)) if !reste.is_empty() => {
                let mut l = self.liaison.lock().await;
                let mut arbre = Self::partage(&mut l, &partage).await?;
                match l.client.stat(&mut arbre, &reste).await {
                    Ok(_) => Ok(true),
                    Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
                    Err(e) => Err(erreur(e)),
                }
            }
            _ => Ok(true),
        }
    }

    async fn est_lien(&self, chemin: &str) -> bool {
        self.infos(chemin).await.is_ok_and(|e| e.lien)
    }

    async fn creer_dossier(&self, chemin: &str) -> Result<(), String> {
        let (partage, reste) = element(chemin)?;
        let mut l = self.liaison.lock().await;
        let arbre = Self::partage(&mut l, &partage).await?;
        l.client.create_directory(&arbre, &reste).await.map_err(erreur)
    }

    async fn envoyer<R>(&self, chemin: &str, source: &mut R, progression: &Progression) -> Result<u64, String>
    where
        R: AsyncRead + Unpin + Send + ?Sized,
    {
        let (partage, cible) = element(chemin)?;
        let temporaire = voisin(&cible, "moskito-part");
        // Le verrou n'est tenu que pour ouvrir : on peut naviguer pendant l'envoi.
        let (arbre, mut fichier) = {
            let mut l = self.liaison.lock().await;
            let mut arbre = Self::partage(&mut l, &partage).await?;
            if l.client.stat(&mut arbre, &cible).await.is_ok_and(|i| i.is_directory) {
                return Err("un dossier porte déjà ce nom".to_string());
            }
            let fichier = l.client.create_file_writer_exclusive(&arbre, &temporaire).await.map_err(erreur)?;
            (arbre, fichier)
        };

        let copie = async {
            let mut bloc = vec![0; BLOC];
            let mut total = 0u64;
            loop {
                if progression.arretee() {
                    return Err(ARRETE.to_string());
                }
                let lus = source.read(&mut bloc).await.map_err(|e| e.to_string())?;
                if lus == 0 {
                    return Ok(total);
                }
                fichier.write_chunk(&bloc[..lus]).await.map_err(erreur)?;
                total += lus as u64;
                progression.octets.fetch_add(lus as u64, std::sync::atomic::Ordering::Relaxed);
            }
        }
        .await;

        let resultat = match copie {
            Ok(total) => match fichier.finish().await.map_err(erreur) {
                Ok(ecrits) if ecrits == total => Ok(total),
                Ok(_) => Err("le PC distant n'a pas tout enregistré".to_string()),
                Err(e) => Err(e),
            },
            Err(e) => {
                let _ = fichier.abort().await;
                Err(e)
            }
        };
        let mut l = self.liaison.lock().await;
        let resultat = match resultat {
            Ok(total) => l
                .client
                .rename_with(&arbre, &temporaire, &cible, RenameOptions::new().replace_if_exists(true))
                .await
                .map(|()| total)
                .map_err(erreur),
            Err(e) => Err(e),
        };
        if resultat.is_err() {
            let _ = l.client.delete_file(&arbre, &temporaire).await;
        }
        resultat
    }

    async fn recevoir<W>(&self, chemin: &str, destination: &mut W, progression: &Progression) -> Result<u64, String>
    where
        W: AsyncWrite + Unpin + Send + ?Sized,
    {
        let (partage, reste) = element(chemin)?;
        let fichier = {
            let mut l = self.liaison.lock().await;
            let arbre = Self::partage(&mut l, &partage).await?;
            l.client.open_file_reader(&arbre, &reste).await.map_err(erreur)?
        };
        let taille = fichier.size();
        let mut total = 0u64;
        let resultat = async {
            while total < taille {
                if progression.arretee() {
                    return Err(ARRETE.to_string());
                }
                let lus = fichier.read_at(total, BLOC as u64).await.map_err(erreur)?;
                if lus.is_empty() {
                    return Err("le fichier a raccourci pendant la copie".to_string());
                }
                destination.write_all(&lus).await.map_err(|e| e.to_string())?;
                total += lus.len() as u64;
                progression.octets.fetch_add(lus.len() as u64, std::sync::atomic::Ordering::Relaxed);
            }
            destination.flush().await.map_err(|e| e.to_string())?;
            Ok(total)
        }
        .await;
        let _ = fichier.close().await;
        resultat
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_partage_est_le_premier_dossier_du_chemin() {
        let attendu = |p: &str, r: &str| Some((p.to_string(), r.to_string()));
        assert_eq!(decouper("/C$/Users/user-demo").unwrap(), attendu("C$", "Users/user-demo"));
        assert_eq!(decouper(r"\C$\Users\").unwrap(), attendu("C$", "Users"));
        assert_eq!(decouper("/C$").unwrap(), attendu("C$", ""));
        assert_eq!(decouper("/").unwrap(), None);
        // « .. » remonte sans jamais sortir de la racine.
        assert_eq!(decouper("/C$/Users/../Temp").unwrap(), attendu("C$", "Temp"));
        assert_eq!(decouper("/C$/../..").unwrap(), None);
        assert!(element("/C$").is_err());
        assert!(element("/").is_err());
    }

    #[test]
    fn le_domaine_peut_etre_saisi_avec_le_compte() {
        let attendu = |u: &str, d: &str| (u.to_string(), d.to_string());
        assert_eq!(compte(r"DEMO\user-demo", ""), attendu("user-demo", "DEMO"));
        assert_eq!(compte(r".\user-demo", ""), attendu("user-demo", ""));
        assert_eq!(compte("user-demo", "DEMO"), attendu("user-demo", "DEMO"));
        assert_eq!(compte("user-demo@demo.example", ""), attendu("user-demo@demo.example", ""));
    }
}
