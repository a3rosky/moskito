//! Serveur SSH + SFTP d'essai sur la boucle locale. Les chemins distants
//! (« /… ») désignent le dossier `racine` du disque.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use moskito_net::SessionConfig;
use russh::keys::{Algorithm, HashAlg, PrivateKey};
use russh::server::{self, Auth, ChannelOpenHandle, Msg, Session};
use russh::ChannelId;
use russh_sftp::protocol::{
    Attrs, Data, File, FileAttributes, Handle, Name, OpenFlags, Packet, SftpHandle, SftpString,
    Status, StatusCode, Version,
};
use tokio::net::TcpListener;

#[derive(Clone, Default)]
pub struct Reglages {
    /// Toute écriture au-delà de cette position échoue (disque plein, coupure).
    pub limite_ecriture: Option<u64>,
    /// Le serveur annonce « posix-rename@openssh.com ».
    pub posix_rename: bool,
}

enum Ouvert {
    Fichier(std::fs::File),
    Dossier(Option<Vec<File>>),
}

struct Sftp {
    racine: PathBuf,
    reglages: Reglages,
    ouverts: HashMap<Vec<u8>, Ouvert>,
    rang: u64,
}

fn fait(id: u32) -> Status {
    Status {
        id,
        status_code: StatusCode::Ok,
        error_message: "".into(),
        language_tag: "".into(),
    }
}

fn echec(e: std::io::Error) -> StatusCode {
    match e.kind() {
        std::io::ErrorKind::NotFound => StatusCode::NoSuchFile,
        std::io::ErrorKind::PermissionDenied => StatusCode::PermissionDenied,
        _ => StatusCode::Failure,
    }
}

impl Sftp {
    fn chemin(&self, distant: &str) -> PathBuf {
        let mut chemin = self.racine.clone();
        for morceau in distant.split('/').filter(|m| !matches!(*m, "" | "." | "..")) {
            chemin.push(morceau);
        }
        chemin
    }

    fn garder(&mut self, ouvert: Ouvert) -> String {
        self.rang += 1;
        let poignee = self.rang.to_string();
        self.ouverts.insert(poignee.clone().into_bytes(), ouvert);
        poignee
    }

    fn attributs(&self, distant: &str, suivre: bool, id: u32) -> Result<Attrs, StatusCode> {
        let chemin = self.chemin(distant);
        let donnees = if suivre {
            std::fs::metadata(chemin)
        } else {
            std::fs::symlink_metadata(chemin)
        }
        .map_err(echec)?;
        Ok(Attrs { id, attrs: FileAttributes::from(&donnees) })
    }

    fn renommer_en_ecrasant(&self, de: &str, vers: &str) -> Result<(), StatusCode> {
        std::fs::rename(self.chemin(de), self.chemin(vers)).map_err(echec)
    }
}

/// Lit une chaîne préfixée de sa longueur, comme dans le protocole SFTP.
fn chaine(octets: &mut &[u8]) -> Option<String> {
    let (longueur, reste) = octets.split_first_chunk::<4>()?;
    let n = u32::from_be_bytes(*longueur) as usize;
    let texte = String::from_utf8(reste.get(..n)?.to_vec()).ok()?;
    *octets = &reste[n..];
    Some(texte)
}

impl russh_sftp::server::Handler for Sftp {
    type Error = StatusCode;

    fn unimplemented(&self) -> StatusCode {
        StatusCode::OpUnsupported
    }

    async fn init(&mut self, _: u32, _: HashMap<String, String>) -> Result<Version, StatusCode> {
        let mut version = Version::new();
        if self.reglages.posix_rename {
            version
                .extensions
                .insert("posix-rename@openssh.com".to_string(), "1".to_string());
        }
        Ok(version)
    }

    async fn open(
        &mut self,
        id: u32,
        nom: SftpString,
        drapeaux: OpenFlags,
        _: FileAttributes,
    ) -> Result<Handle, StatusCode> {
        let mut options = std::fs::OpenOptions::new();
        options
            .read(drapeaux.contains(OpenFlags::READ))
            .write(drapeaux.contains(OpenFlags::WRITE))
            .create(drapeaux.contains(OpenFlags::CREATE))
            .truncate(drapeaux.contains(OpenFlags::TRUNCATE));
        if drapeaux.contains(OpenFlags::EXCLUDE) {
            options.create_new(true);
        }
        let fichier = options.open(self.chemin(&nom.to_string())).map_err(echec)?;
        let handle = self.garder(Ouvert::Fichier(fichier));
        Ok(Handle { id, handle: handle.into() })
    }

    async fn close(&mut self, id: u32, poignee: SftpHandle) -> Result<Status, StatusCode> {
        self.ouverts.remove(poignee.as_bytes());
        Ok(fait(id))
    }

    async fn read(&mut self, id: u32, poignee: SftpHandle, position: u64, taille: u32) -> Result<Data, StatusCode> {
        let Some(Ouvert::Fichier(fichier)) = self.ouverts.get_mut(poignee.as_bytes()) else {
            return Err(StatusCode::Failure);
        };
        fichier.seek(SeekFrom::Start(position)).map_err(echec)?;
        let mut data = vec![0; taille.min(32 * 1024) as usize];
        let lus = fichier.read(&mut data).map_err(echec)?;
        if lus == 0 {
            return Err(StatusCode::Eof);
        }
        data.truncate(lus);
        Ok(Data { id, data })
    }

    async fn write(&mut self, id: u32, poignee: SftpHandle, position: u64, data: Vec<u8>) -> Result<Status, StatusCode> {
        if self.reglages.limite_ecriture.is_some_and(|l| position + data.len() as u64 > l) {
            return Err(StatusCode::Failure);
        }
        let Some(Ouvert::Fichier(fichier)) = self.ouverts.get_mut(poignee.as_bytes()) else {
            return Err(StatusCode::Failure);
        };
        fichier.seek(SeekFrom::Start(position)).map_err(echec)?;
        fichier.write_all(&data).map_err(echec)?;
        Ok(fait(id))
    }

    async fn stat(&mut self, id: u32, chemin: SftpString) -> Result<Attrs, StatusCode> {
        self.attributs(&chemin.to_string(), true, id)
    }

    async fn lstat(&mut self, id: u32, chemin: SftpString) -> Result<Attrs, StatusCode> {
        self.attributs(&chemin.to_string(), false, id)
    }

    async fn setstat(&mut self, id: u32, chemin: SftpString, attrs: FileAttributes) -> Result<Status, StatusCode> {
        #[cfg(unix)]
        if let Some(droits) = attrs.permissions {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(
                self.chemin(&chemin.to_string()),
                std::fs::Permissions::from_mode(droits & 0o7777),
            )
            .map_err(echec)?;
        }
        #[cfg(not(unix))]
        let _ = (chemin, attrs);
        Ok(fait(id))
    }

    async fn opendir(&mut self, id: u32, chemin: SftpString) -> Result<Handle, StatusCode> {
        let mut fichiers = Vec::new();
        for entree in std::fs::read_dir(self.chemin(&chemin.to_string())).map_err(echec)? {
            let entree = entree.map_err(echec)?;
            let donnees = std::fs::symlink_metadata(entree.path()).map_err(echec)?;
            fichiers.push(File::new(
                entree.file_name().to_string_lossy().into_owned(),
                FileAttributes::from(&donnees),
            ));
        }
        let handle = self.garder(Ouvert::Dossier(Some(fichiers)));
        Ok(Handle { id, handle: handle.into() })
    }

    async fn readdir(&mut self, id: u32, poignee: SftpHandle) -> Result<Name, StatusCode> {
        let Some(Ouvert::Dossier(reste)) = self.ouverts.get_mut(poignee.as_bytes()) else {
            return Err(StatusCode::Failure);
        };
        match reste.take() {
            Some(files) => Ok(Name { id, files }),
            None => Err(StatusCode::Eof),
        }
    }

    async fn remove(&mut self, id: u32, chemin: SftpString) -> Result<Status, StatusCode> {
        std::fs::remove_file(self.chemin(&chemin.to_string())).map_err(echec)?;
        Ok(fait(id))
    }

    async fn rmdir(&mut self, id: u32, chemin: SftpString) -> Result<Status, StatusCode> {
        std::fs::remove_dir(self.chemin(&chemin.to_string())).map_err(echec)?;
        Ok(fait(id))
    }

    async fn mkdir(&mut self, id: u32, chemin: SftpString, _: FileAttributes) -> Result<Status, StatusCode> {
        std::fs::create_dir(self.chemin(&chemin.to_string())).map_err(echec)?;
        Ok(fait(id))
    }

    async fn realpath(&mut self, id: u32, chemin: SftpString) -> Result<Name, StatusCode> {
        let morceaux: Vec<String> = chemin
            .split('/')
            .filter(|m| !matches!(*m, "" | "."))
            .map(str::to_string)
            .collect();
        Ok(Name {
            id,
            files: vec![File::dummy(format!("/{}", morceaux.join("/")))],
        })
    }

    async fn rename(&mut self, id: u32, de: SftpString, vers: SftpString) -> Result<Status, StatusCode> {
        // SFTP v3 : le renommage simple n'écrase jamais.
        if self.chemin(&vers.to_string()).exists() {
            return Err(StatusCode::Failure);
        }
        self.renommer_en_ecrasant(&de.to_string(), &vers.to_string())?;
        Ok(fait(id))
    }

    async fn extended(&mut self, id: u32, demande: String, data: Vec<u8>) -> Result<Packet, StatusCode> {
        if demande != "posix-rename@openssh.com" || !self.reglages.posix_rename {
            return Err(StatusCode::OpUnsupported);
        }
        let mut octets = data.as_slice();
        let (Some(de), Some(vers)) = (chaine(&mut octets), chaine(&mut octets)) else {
            return Err(StatusCode::BadMessage);
        };
        self.renommer_en_ecrasant(&de, &vers)?;
        Ok(Packet::Status(fait(id)))
    }
}

#[derive(Clone)]
struct Serveur {
    racine: PathBuf,
    reglages: Reglages,
    canaux: Arc<Mutex<Vec<russh::Channel<Msg>>>>,
}

impl server::Handler for Serveur {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        Ok(if user == "user-demo" && password == "D3mo-P@ss" {
            Auth::Accept
        } else {
            Auth::reject()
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

    async fn subsystem_request(&mut self, id: ChannelId, nom: &str, session: &mut Session) -> Result<(), Self::Error> {
        let canal = {
            let mut canaux = self.canaux.lock().unwrap();
            let rang = canaux.iter().position(|c| c.id() == id);
            rang.map(|i| canaux.remove(i))
        };
        match canal {
            Some(canal) if nom == "sftp" => {
                session.channel_success(id)?;
                let sftp = Sftp {
                    racine: self.racine.clone(),
                    reglages: self.reglages.clone(),
                    ouverts: HashMap::new(),
                    rang: 0,
                };
                russh_sftp::server::run(canal.into_stream(), sftp).await;
            }
            _ => session.channel_failure(id)?,
        }
        Ok(())
    }
}

/// Dossier temporaire vidé à la fin de l'essai.
pub struct Dossier(pub PathBuf);

impl Dossier {
    pub fn neuf(nom: &str) -> Dossier {
        let chemin = std::env::temp_dir().join(format!("moskito-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&chemin);
        std::fs::create_dir_all(&chemin).expect("dossier");
        Dossier(chemin)
    }
}

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Démarre le serveur et renvoie la configuration qui s'y connecte.
pub async fn serveur(racine: PathBuf, reglages: Reglages) -> SessionConfig {
    let cle = PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519).expect("clé");
    let publique = cle.public_key();
    let annonce = format!(
        "{} {}",
        publique.algorithm().as_str(),
        publique.fingerprint(HashAlg::Sha256)
    );
    let modele = Serveur { racine, reglages, canaux: Default::default() };
    let conf = Arc::new(server::Config {
        keys: vec![cle],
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
    SessionConfig {
        host: "127.0.0.1".to_string(),
        port,
        username: "user-demo".to_string(),
        password: Some("D3mo-P@ss".to_string()),
        cle_serveur: Some(annonce),
        ..SessionConfig::default()
    }
}
