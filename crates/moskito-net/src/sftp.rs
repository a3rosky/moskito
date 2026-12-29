//! Transfert de fichiers SFTP, sur une connexion SSH ouverte pour l'occasion.

use russh::client::Handle;
use russh_sftp::client::SftpSession;

use crate::session::{Echec, SessionConfig};
use crate::ssh::{GestionnaireSsh, connecter};

/// Taille au-delà de laquelle un fichier n'est pas transféré (il passe par la
/// mémoire du programme).
pub const TAILLE_MAX: u64 = 200 * 1024 * 1024;

/// Entrée d'un dossier distant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entree {
    pub nom: String,
    pub dossier: bool,
    pub taille: u64,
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
        if creer && !self.session.try_exists(relatif).await.map_err(erreur)? {
            self.creer_dossier(relatif).await?;
        }
        let absolu = self.session.canonicalize(relatif).await.map_err(erreur)?;
        Ok(absolu.to_string())
    }

    /// Contenu d'un dossier : dossiers d'abord, puis par nom.
    pub async fn lister(&self, chemin: &str) -> Result<Vec<Entree>, String> {
        let mut entrees: Vec<Entree> = self
            .session
            .read_dir(chemin)
            .await
            .map_err(erreur)?
            .map(|e| Entree {
                nom: e.file_name().to_string(),
                dossier: e.file_type().is_dir(),
                taille: e.metadata().len(),
            })
            .collect();
        entrees.sort_by(|a, b| {
            (!a.dossier, a.nom.to_lowercase()).cmp(&(!b.dossier, b.nom.to_lowercase()))
        });
        Ok(entrees)
    }

    pub async fn lire(&self, chemin: &str) -> Result<Vec<u8>, String> {
        let taille = self.session.metadata(chemin).await.map_err(erreur)?.len();
        if taille > TAILLE_MAX {
            return Err("fichier de plus de 200 Mo : utilisez un client SFTP dédié".to_string());
        }
        self.session.read(chemin).await.map_err(erreur)
    }

    /// Crée ou remplace un fichier.
    pub async fn ecrire(&self, chemin: &str, contenu: &[u8]) -> Result<(), String> {
        use tokio::io::AsyncWriteExt;
        let mut fichier = self.session.create(chemin).await.map_err(erreur)?;
        let echec = |e: std::io::Error| format!("SFTP : {e}");
        fichier.write_all(contenu).await.map_err(echec)?;
        fichier.shutdown().await.map_err(echec)
    }

    pub async fn creer_dossier(&self, chemin: &str) -> Result<(), String> {
        self.session.create_dir(chemin).await.map_err(erreur)
    }
}

fn erreur(e: russh_sftp::client::error::Error) -> String {
    format!("SFTP : {e}")
}
