//! Gestionnaire de fichiers : les fichiers de ce poste d'un côté, ceux d'un
//! serveur (SFTP) de l'autre. Les transferts se font de disque à disque, sans
//! passer par la page, avec avancement et arrêt.
//!
//! Toutes les routes exigent le jeton de l'application et un coffre ouvert.

use std::collections::HashMap;
use std::path::{Path as Chemin, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::{Path, Query, State};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use moskito_core::model::Protocol;
use moskito_core::options::shorten_path;
use moskito_net::fichiers::{Distant, envoyer_chemin, joindre, recevoir_chemin, taille_distante, taille_locale};
use moskito_net::sftp::{Bilan, Entree, Progression, Sftp, nom_local};
use moskito_net::smb::{Acces, Smb};
use moskito_net::tunnel::Tunnel;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::modele::{Etat, chemin_explicite};

/// Taille maximale d'un fichier ouvert dans l'éditeur.
const TAILLE_EDITEUR: u64 = 5 * 1024 * 1024;

/// Le serveur d'en face : SFTP d'une connexion SSH, ou partage de fichiers
/// d'un PC Windows joint en RDP.
enum Serveur {
    Sftp(Sftp),
    Smb(Box<Smb>),
}

/// La même opération sur l'un ou l'autre.
macro_rules! sur {
    ($serveur:expr, $s:ident => $action:expr) => {
        match $serveur {
            Serveur::Sftp($s) => $action,
            Serveur::Smb($s) => $action,
        }
    };
}

/// Fenêtre de fichiers ouverte sur un serveur.
struct Explorateur {
    serveur: Serveur,
    // Le tunnel doit vivre aussi longtemps que la session.
    _tunnel: Option<Tunnel>,
}

struct Transfert {
    progression: Progression,
    fini: Mutex<Option<Bilan>>,
    explorateur: String,
}

/// Explorateurs et transferts en cours.
#[derive(Default)]
pub struct Gestionnaire {
    explorateurs: Mutex<HashMap<String, Arc<Explorateur>>>,
    transferts: Mutex<HashMap<String, Arc<Transfert>>>,
    rang: AtomicU64,
}

impl Gestionnaire {
    fn numero(&self, prefixe: &str) -> String {
        format!("{prefixe}{}", self.rang.fetch_add(1, Ordering::Relaxed) + 1)
    }

    fn explorateur(&self, id: &str) -> Result<Arc<Explorateur>, Refus> {
        self.explorateurs
            .lock()
            .expect("explorateurs")
            .get(id)
            .cloned()
            .ok_or_else(|| "La fenêtre de fichiers a été fermée".to_string().into())
    }
}

/// Refus d'une demande, avec la question à poser s'il tient à une clé de serveur.
pub struct Refus {
    message: String,
    question: Option<Value>,
}

impl From<String> for Refus {
    fn from(message: String) -> Self {
        Refus { message, question: None }
    }
}

impl Refus {
    fn depuis(echec: moskito_net::Echec, cible: &crate::cles::Cible) -> Self {
        let question = match &echec {
            moskito_net::Echec::Cle(refusee) => Some(cible.question(refusee)),
            moskito_net::Echec::Autre(_) => None,
        };
        Refus { message: echec.to_string(), question }
    }
}

fn repondre(resultat: Result<Value, Refus>) -> Json<Value> {
    Json(match resultat {
        Ok(mut valeur) => {
            valeur["ok"] = json!(true);
            valeur
        }
        Err(r) => json!({ "ok": false, "message": r.message, "cle_ssh": r.question }),
    })
}

/// Les fichiers ne se consultent pas quand le coffre est verrouillé.
fn exiger_coffre(etat: &Etat) -> Result<(), Refus> {
    if etat.modele.lock().expect("modèle").verrouille {
        return Err("Le coffre est verrouillé".to_string().into());
    }
    Ok(())
}

/// Ouvre le partage de fichiers du PC d'une connexion RDP, tunnel compris.
async fn ouvrir_partage(etat: &Etat, id_noeud: &str) -> Result<(Smb, Option<Tunnel>), Refus> {
    let (mut acces, via) = {
        let modele = etat.modele.lock().expect("modèle");
        let connexion = modele.connexion_pour(id_noeud)?;
        let params = crate::sessions::avec_defauts(modele.reglages(id_noeud), &modele.options);
        let via = match params.get("Tunnel.Via").filter(|v| !v.trim().is_empty()) {
            Some(nom) => Some(crate::sessions::saut(modele.tunnel_par_nom(nom, id_noeud)?)),
            None => None,
        };
        let acces = Acces {
            hote: connexion.hote.trim().to_string(),
            port: params.get("Rdp.Fichiers.Port").and_then(|p| p.parse().ok()).unwrap_or(445),
            utilisateur: connexion.identifiants.utilisateur.trim().to_string(),
            domaine: connexion.identifiants.domaine.trim().to_string(),
            mot_de_passe: connexion.identifiants.mot_de_passe.clone(),
            delai: std::time::Duration::from_secs(20),
        };
        (acces, via)
    };
    if acces.hote.is_empty() {
        return Err("Aucun hôte défini pour cette connexion".to_string().into());
    }
    let tunnel = match via {
        Some(via) => {
            let ouvert = moskito_net::tunnel::ouvrir(&via.config, &acces.hote, acces.port)
                .await
                .map_err(|e| Refus::depuis(e, &via.cible))?;
            acces.hote = ouvert.adresse.ip().to_string();
            acces.port = ouvert.adresse.port();
            Some(ouvert)
        }
        None => None,
    };
    let smb = Smb::ouvrir(&acces).await?;
    Ok((smb, tunnel))
}

/// Ouvre la session SFTP d'une connexion SSH, tunnel compris.
async fn ouvrir_sftp(
    etat: &Etat,
    id_noeud: &str,
) -> Result<(Sftp, Option<Tunnel>, std::collections::BTreeMap<String, String>), Refus> {
    let (mut config, cible, via, params) = {
        let modele = etat.modele.lock().expect("modèle");
        if modele.verrouille {
            return Err("Le coffre est verrouillé".to_string().into());
        }
        let connexion = modele.connexion_pour(id_noeud)?;
        if !matches!(connexion.protocole, Protocol::SSH1 | Protocol::SSH2) {
            return Err("Le transfert de fichiers passe par une connexion SSH ou RDP".to_string().into());
        }
        let params = crate::sessions::avec_defauts(modele.reglages(id_noeud), &modele.options);
        if params.get("Ssh.Sftp").is_some_and(|v| v == "false") {
            return Err("Le SFTP est désactivé pour cette connexion".to_string().into());
        }
        let via = match params.get("Tunnel.Via").filter(|v| !v.trim().is_empty()) {
            Some(nom) => Some(modele.tunnel_par_nom(nom, id_noeud)?),
            None => None,
        };
        let (config, cible, via) = crate::sessions::config_ssh(&connexion, &params, via)?;
        (config, cible, via, params)
    };
    let tunnel = match via {
        Some(via) => {
            let ouvert = moskito_net::tunnel::ouvrir(&via.config, &config.host, config.port)
                .await
                .map_err(|e| Refus::depuis(e, &via.cible))?;
            config.host = ouvert.adresse.ip().to_string();
            config.port = ouvert.adresse.port();
            Some(ouvert)
        }
        None => None,
    };
    let sftp = Sftp::ouvrir(&config).await.map_err(|e| Refus::depuis(e, &cible))?;
    Ok((sftp, tunnel, params))
}

#[derive(Deserialize)]
pub struct DemandeOuvrir {
    pub id_noeud: String,
}

/// `POST /api/sftp/ouvrir` — ouvre une fenêtre de fichiers sur une connexion.
pub async fn ouvrir(State(etat): State<Arc<Etat>>, Json(d): Json<DemandeOuvrir>) -> Json<Value> {
    repondre(
        async {
            exiger_coffre(&etat)?;
            let rdp = {
                let modele = etat.modele.lock().expect("modèle");
                modele.connexion_pour(&d.id_noeud)?.protocole == Protocol::RDP
            };
            let (serveur, tunnel, chemin) = if rdp {
                let (smb, tunnel) = ouvrir_partage(&etat, &d.id_noeud).await?;
                let chemin = smb.dossier("~").await?;
                (Serveur::Smb(Box::new(smb)), tunnel, chemin)
            } else {
                let (sftp, tunnel, params) = ouvrir_sftp(&etat, &d.id_noeud).await?;
                let defaut = params.get("Ssh.SftpDossier").map(String::as_str).unwrap_or("~/");
                let creer = params.get("Ssh.SftpCreer").is_some_and(|v| v == "true");
                let chemin = sftp.dossier(defaut, creer).await?;
                (Serveur::Sftp(sftp), tunnel, chemin)
            };
            let id = etat.fichiers.numero("e");
            etat.fichiers
                .explorateurs
                .lock()
                .expect("explorateurs")
                .insert(id.clone(), Arc::new(Explorateur { serveur, _tunnel: tunnel }));
            let local = crate::telechargements::dossier();
            Ok(json!({ "id": id, "chemin": chemin, "local": local.to_string_lossy() }))
        }
        .await,
    )
}

/// `DELETE /api/sftp/{id}` — ferme la fenêtre et arrête ses transferts.
pub async fn fermer(State(etat): State<Arc<Etat>>, Path(id): Path<String>) -> Json<Value> {
    etat.fichiers.explorateurs.lock().expect("explorateurs").remove(&id);
    let mut transferts = etat.fichiers.transferts.lock().expect("transferts");
    transferts.retain(|_, t| {
        if t.explorateur == id {
            t.progression.arreter();
        }
        t.explorateur != id
    });
    repondre(Ok(json!({})))
}

/// Action sur les fichiers d'un côté ou de l'autre.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct DemandeAction {
    /// Explorateur ouvert (côté serveur seulement).
    pub id: String,
    pub action: String,
    pub chemin: String,
    /// Nouveau chemin (renommer, déplacer).
    pub vers: String,
    pub droits: u32,
    pub recursif: bool,
}

fn en_json(entrees: &[Entree]) -> Vec<Value> {
    entrees
        .iter()
        .map(|e| {
            json!({
                "nom": e.nom, "dossier": e.dossier, "lien": e.lien,
                "taille": e.taille, "modifie": e.modifie, "droits": e.droits,
            })
        })
        .collect()
}

/// `POST /api/sftp` — côté serveur : lister, créer, renommer, supprimer, droits.
pub async fn distant(State(etat): State<Arc<Etat>>, Json(d): Json<DemandeAction>) -> Json<Value> {
    repondre(
        async {
            exiger_coffre(&etat)?;
            let explorateur = etat.fichiers.explorateur(&d.id)?;
            let serveur = &explorateur.serveur;
            match d.action.as_str() {
                "lister" => {
                    let chemin = match serveur {
                        Serveur::Sftp(s) => s.dossier(&d.chemin, false).await?,
                        Serveur::Smb(s) => s.dossier(&d.chemin).await?,
                    };
                    let entrees = sur!(serveur, s => s.lister(&chemin).await?);
                    return Ok(json!({ "chemin": chemin, "entrees": en_json(&entrees) }));
                }
                "creer_dossier" => sur!(serveur, s => s.creer_dossier(&d.chemin).await?),
                "creer_fichier" => sur!(serveur, s => s.creer_fichier(&d.chemin).await?),
                "renommer" => sur!(serveur, s => s.renommer(&d.chemin, &d.vers).await?),
                "supprimer" => sur!(serveur, s => s.supprimer(&d.chemin).await?),
                "droits" => match serveur {
                    Serveur::Sftp(s) => s.droits(&d.chemin, d.droits, d.recursif).await?,
                    Serveur::Smb(_) => {
                        return Err("Les droits ne se règlent pas sur un partage Windows".to_string().into());
                    }
                },
                _ => return Err("Action inconnue".to_string().into()),
            }
            Ok(json!({}))
        }
        .await,
    )
}

/// Dossier à afficher côté poste : « ~ » ou vide désignent le dossier personnel.
fn dossier_local(chemin: &str) -> PathBuf {
    if chemin.trim().is_empty() {
        chemin_explicite("~")
    } else {
        chemin_explicite(chemin)
    }
}

fn entree_locale(entree: &std::fs::DirEntry) -> Option<Entree> {
    let lien = entree.file_type().ok()?.is_symlink();
    let donnees = std::fs::metadata(entree.path())
        .or_else(|_| entree.metadata())
        .ok()?;
    #[cfg(unix)]
    let droits = {
        use std::os::unix::fs::PermissionsExt;
        Some(donnees.permissions().mode() & 0o7777)
    };
    #[cfg(not(unix))]
    let droits = None;
    Some(Entree {
        nom: entree.file_name().to_string_lossy().into_owned(),
        dossier: donnees.is_dir(),
        lien,
        taille: donnees.len(),
        modifie: secondes(&donnees),
        droits,
    })
}

fn secondes(donnees: &std::fs::Metadata) -> u64 {
    donnees
        .modified()
        .ok()
        .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

fn lister_local(chemin: &Chemin) -> Result<Vec<Entree>, String> {
    let mut entrees: Vec<Entree> = std::fs::read_dir(chemin)
        .map_err(|e| format!("Dossier illisible : {e}"))?
        .flatten()
        .filter_map(|e| entree_locale(&e))
        .collect();
    entrees.sort_by(|a, b| {
        (!a.dossier, a.nom.to_lowercase()).cmp(&(!b.dossier, b.nom.to_lowercase()))
    });
    Ok(entrees)
}

fn action_locale(d: &DemandeAction) -> Result<Value, String> {
    let chemin = dossier_local(&d.chemin);
    let echec = |e: std::io::Error| format!("{e}");
    match d.action.as_str() {
        "lister" => {
            let chemin = std::path::absolute(&chemin).map_err(echec)?;
            let parent = chemin.parent().map(|p| p.to_string_lossy().into_owned());
            return Ok(json!({
                "chemin": chemin.to_string_lossy(),
                "affiche": shorten_path(&chemin.to_string_lossy()),
                "parent": parent,
                "separateur": std::path::MAIN_SEPARATOR_STR,
                "entrees": en_json(&lister_local(&chemin)?),
            }));
        }
        "creer_dossier" => std::fs::create_dir(&chemin).map_err(echec)?,
        "creer_fichier" => {
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&chemin)
                .map_err(echec)?;
        }
        "renommer" => {
            let vers = chemin_explicite(&d.vers);
            if vers.symlink_metadata().is_ok() {
                return Err("Un élément porte déjà ce nom".to_string());
            }
            std::fs::rename(&chemin, vers).map_err(echec)?;
        }
        // Vers la corbeille du poste : rien n'est perdu sur un faux mouvement.
        "supprimer" => trash::delete(&chemin).map_err(|e| format!("Mise à la corbeille impossible : {e}"))?,
        _ => return Err("Action inconnue".to_string()),
    }
    Ok(json!({}))
}

/// `POST /api/local` — côté poste : lister, créer, renommer, mettre à la corbeille.
pub async fn local(State(etat): State<Arc<Etat>>, Json(d): Json<DemandeAction>) -> Json<Value> {
    repondre(exiger_coffre(&etat).and_then(|()| Ok(action_locale(&d)?)))
}

#[derive(Deserialize)]
pub struct DemandeTransfert {
    pub id: String,
    /// « envoi » (vers le serveur) ou « reception ».
    pub sens: String,
    pub sources: Vec<String>,
    pub destination: String,
    #[serde(default)]
    pub remplacer: bool,
}

/// `POST /api/sftp/transfert` — lance un envoi ou un téléchargement.
pub async fn transferer(State(etat): State<Arc<Etat>>, Json(d): Json<DemandeTransfert>) -> Json<Value> {
    repondre((|| {
        exiger_coffre(&etat)?;
        let explorateur = etat.fichiers.explorateur(&d.id)?;
        if d.sens != "envoi" && d.sens != "reception" {
            return Err("Sens de transfert inconnu".to_string().into());
        }
        let transfert = Arc::new(Transfert {
            progression: Progression::default(),
            fini: Mutex::new(None),
            explorateur: d.id.clone(),
        });
        let id = etat.fichiers.numero("t");
        etat.fichiers
            .transferts
            .lock()
            .expect("transferts")
            .insert(id.clone(), transfert.clone());
        let d = Arc::new(d);
        // La taille totale se compte à côté de la copie, qui n'attend pas.
        let (demande, suivi, serveur) = (d.clone(), transfert.clone(), explorateur.clone());
        let compte = tokio::spawn(async move {
            let total = if demande.sens == "envoi" {
                let sources: Vec<PathBuf> = demande.sources.iter().map(|s| chemin_explicite(s)).collect();
                tokio::task::spawn_blocking(move || taille_locale(&sources)).await.unwrap_or(0)
            } else {
                match &serveur.serveur {
                    Serveur::Sftp(s) => taille_distante(s, &demande.sources).await,
                    Serveur::Smb(s) => taille_distante(s.as_ref(), &demande.sources).await,
                }
            };
            suivi.progression.total.store(total, Ordering::Relaxed);
        });
        tokio::spawn(async move {
            let mut bilan = Bilan::default();
            for source in &d.sources {
                let progression = &transfert.progression;
                if d.sens == "envoi" {
                    let source = chemin_explicite(source);
                    match &explorateur.serveur {
                        Serveur::Sftp(s) => envoyer_chemin(s, &source, &d.destination, d.remplacer, progression, &mut bilan).await,
                        Serveur::Smb(s) => envoyer_chemin(s.as_ref(), &source, &d.destination, d.remplacer, progression, &mut bilan).await,
                    }
                } else {
                    let vers = chemin_explicite(&d.destination);
                    match &explorateur.serveur {
                        Serveur::Sftp(s) => recevoir_chemin(s, source, &vers, d.remplacer, progression, &mut bilan).await,
                        Serveur::Smb(s) => recevoir_chemin(s.as_ref(), source, &vers, d.remplacer, progression, &mut bilan).await,
                    }
                }
            }
            compte.abort();
            *transfert.fini.lock().expect("bilan") = Some(bilan);
        });
        Ok(json!({ "transfert": id }))
    })())
}

/// `GET /api/sftp/transfert/{t}` — avancement ; le bilan n'est donné qu'une fois.
pub async fn avancement(State(etat): State<Arc<Etat>>, Path(id): Path<String>) -> Json<Value> {
    let mut transferts = etat.fichiers.transferts.lock().expect("transferts");
    let Some(t) = transferts.get(&id).cloned() else {
        return repondre(Err("Transfert inconnu".to_string().into()));
    };
    let bilan = t.fini.lock().expect("bilan").clone();
    let reponse = json!({
        "octets": t.progression.octets.load(Ordering::Relaxed),
        "total": t.progression.total.load(Ordering::Relaxed),
        "fichiers": t.progression.fichiers.load(Ordering::Relaxed),
        "courant": t.progression.courant(),
        "fini": bilan.is_some(),
        "bilan": bilan.map(|b| json!({
            "fichiers": b.fichiers, "ignores": b.ignores,
            "echecs": b.echecs, "arrete": b.arrete,
        })),
    });
    if t.fini.lock().expect("bilan").is_some() {
        transferts.remove(&id);
    }
    repondre(Ok(reponse))
}

/// `DELETE /api/sftp/transfert/{t}` — arrête un transfert.
pub async fn arreter(State(etat): State<Arc<Etat>>, Path(id): Path<String>) -> Json<Value> {
    if let Some(t) = etat.fichiers.transferts.lock().expect("transferts").get(&id) {
        t.progression.arreter();
    }
    repondre(Ok(json!({})))
}

#[derive(Deserialize)]
pub struct DemandeDepot {
    pub id: String,
    /// Dossier distant qui reçoit le fichier.
    pub dossier: String,
    pub nom: String,
    #[serde(default)]
    pub remplacer: bool,
}

/// `POST /api/sftp/envoyer?id&dossier&nom` — un fichier glissé depuis le
/// gestionnaire de fichiers du système ; le corps est lu au fil de l'envoi.
pub async fn deposer(
    State(etat): State<Arc<Etat>>,
    Query(d): Query<DemandeDepot>,
    corps: axum::body::Body,
) -> Json<Value> {
    repondre(
        async {
            exiger_coffre(&etat)?;
            let explorateur = etat.fichiers.explorateur(&d.id)?;
            let nom = nom_local(&d.nom).ok_or_else(|| "Nom de fichier refusé".to_string())?;
            let chemin = joindre(&d.dossier, &nom);
            if !d.remplacer && sur!(&explorateur.serveur, s => s.existe(&chemin).await?) {
                return Err(format!("« {nom} » existe déjà").into());
            }
            let flux = futures_util::TryStreamExt::map_err(corps.into_data_stream(), std::io::Error::other);
            let mut source = tokio_util::io::StreamReader::new(flux);
            sur!(&explorateur.serveur, s => s.envoyer(&chemin, &mut source, &Progression::default()).await?);
            Ok(json!({}))
        }
        .await,
    )
}

/// Texte d'un fichier et la façon dont il est écrit.
#[derive(Debug, PartialEq, Eq)]
struct Texte {
    texte: String,
    encodage: &'static str,
    bom: bool,
    crlf: bool,
}

/// Décode un fichier texte ; `None` s'il est binaire.
fn decoder(octets: &[u8], impose: Option<&str>) -> Option<Texte> {
    let (encodage, bom, corps): (&str, bool, &[u8]) = if let Some(reste) = octets.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        ("UTF-8", true, reste)
    } else if let Some(reste) = octets.strip_prefix(&[0xFF, 0xFE]) {
        ("UTF-16LE", true, reste)
    } else if let Some(reste) = octets.strip_prefix(&[0xFE, 0xFF]) {
        ("UTF-16BE", true, reste)
    } else {
        ("", false, octets)
    };
    let encodage = match impose.filter(|_| !bom) {
        Some(e) => e,
        None if !encodage.is_empty() => encodage,
        None if std::str::from_utf8(corps).is_ok() => "UTF-8",
        None => "Windows-1252",
    };
    if !encodage.starts_with("UTF-16") && corps.contains(&0) {
        return None;
    }
    let (codec, nom) = match encodage {
        "UTF-16LE" => (encoding_rs::UTF_16LE, "UTF-16LE"),
        "UTF-16BE" => (encoding_rs::UTF_16BE, "UTF-16BE"),
        "Windows-1252" => (encoding_rs::WINDOWS_1252, "Windows-1252"),
        "ISO-8859-15" => (encoding_rs::ISO_8859_15, "ISO-8859-15"),
        _ => (encoding_rs::UTF_8, "UTF-8"),
    };
    let (texte, erreurs) = codec.decode_without_bom_handling(corps);
    if erreurs {
        return None;
    }
    let lignes = texte.matches('\n').count();
    let crlf = lignes > 0 && texte.matches("\r\n").count() * 2 > lignes;
    Some(Texte {
        texte: texte.replace("\r\n", "\n"),
        encodage: nom,
        bom,
        crlf,
    })
}

/// Recompose les octets d'un texte modifié, dans son encodage d'origine.
fn encoder(texte: &str, encodage: &str, bom: bool, crlf: bool) -> Result<Vec<u8>, String> {
    let texte = texte.replace("\r\n", "\n");
    let texte = if crlf { texte.replace('\n', "\r\n") } else { texte };
    let octets = match encodage {
        "UTF-16LE" | "UTF-16BE" => {
            let petit = encodage == "UTF-16LE";
            let mut sortie = Vec::with_capacity(texte.len() * 2 + 2);
            let marque = bom.then_some(0xFEFF);
            for unite in marque.into_iter().chain(texte.encode_utf16()) {
                sortie.extend_from_slice(&if petit { unite.to_le_bytes() } else { unite.to_be_bytes() });
            }
            sortie
        }
        "Windows-1252" | "ISO-8859-15" => {
            let codec = if encodage == "Windows-1252" {
                encoding_rs::WINDOWS_1252
            } else {
                encoding_rs::ISO_8859_15
            };
            let (octets, _, erreurs) = codec.encode(&texte);
            if erreurs {
                return Err(format!("Des caractères n'existent pas en {encodage}"));
            }
            octets.into_owned()
        }
        _ => {
            let mut sortie = if bom { vec![0xEF, 0xBB, 0xBF] } else { Vec::new() };
            sortie.extend_from_slice(texte.as_bytes());
            sortie
        }
    };
    Ok(octets)
}

fn type_image(nom: &str) -> Option<&'static str> {
    let extension = nom.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        _ => return None,
    })
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct DemandeFichier {
    pub id: String,
    /// « local » ou « distant ».
    pub cote: String,
    pub chemin: String,
    pub encodage: Option<String>,
    pub texte: String,
    pub bom: bool,
    pub crlf: bool,
    /// Taille et date à l'ouverture : un fichier changé entre-temps n'est pas
    /// écrasé sans confirmation.
    pub taille: u64,
    pub modifie: u64,
    pub forcer: bool,
}

/// Taille et date d'un fichier.
async fn releve(etat: &Etat, d: &DemandeFichier) -> Result<(u64, u64), Refus> {
    if d.cote == "local" {
        let donnees = std::fs::metadata(chemin_explicite(&d.chemin)).map_err(|e| e.to_string())?;
        if !donnees.is_file() {
            return Err("Ce n'est pas un fichier".to_string().into());
        }
        Ok((donnees.len(), secondes(&donnees)))
    } else {
        let explorateur = etat.fichiers.explorateur(&d.id)?;
        let infos = sur!(&explorateur.serveur, s => s.infos(&d.chemin).await?);
        if infos.dossier {
            return Err("Ce n'est pas un fichier".to_string().into());
        }
        Ok((infos.taille, infos.modifie))
    }
}

/// `POST /api/fichier/lire` — aperçu d'un fichier (texte ou image).
pub async fn lire(State(etat): State<Arc<Etat>>, Json(d): Json<DemandeFichier>) -> Json<Value> {
    repondre(
        async {
            exiger_coffre(&etat)?;
            let (taille, modifie) = releve(&etat, &d).await?;
            if taille > TAILLE_EDITEUR {
                return Err("Fichier de plus de 5 Mo : téléchargez-le".to_string().into());
            }
            let octets = if d.cote == "local" {
                std::fs::read(chemin_explicite(&d.chemin)).map_err(|e| e.to_string())?
            } else {
                let explorateur = etat.fichiers.explorateur(&d.id)?;
                sur!(&explorateur.serveur, s => s.lire(&d.chemin, TAILLE_EDITEUR).await?)
            };
            if let Some(mime) = type_image(&d.chemin) {
                return Ok(json!({ "image": format!("data:{mime};base64,{}", BASE64.encode(&octets)) }));
            }
            let t = decoder(&octets, d.encodage.as_deref())
                .ok_or_else(|| "Fichier binaire : pas d'aperçu".to_string())?;
            Ok(json!({
                "texte": t.texte, "encodage": t.encodage, "bom": t.bom, "crlf": t.crlf,
                "taille": taille, "modifie": modifie,
            }))
        }
        .await,
    )
}

/// Remplace un fichier de ce poste, sans jamais le tronquer.
fn ecrire_local(chemin: &Chemin, contenu: &[u8]) -> Result<(), String> {
    crate::modele::ecrire_atomique(chemin, contenu).map_err(|e| format!("Écriture impossible : {e}"))
}

/// `POST /api/fichier/ecrire` — enregistre le texte modifié.
pub async fn ecrire(State(etat): State<Arc<Etat>>, Json(d): Json<DemandeFichier>) -> Json<Value> {
    repondre(
        async {
            exiger_coffre(&etat)?;
            let actuel = releve(&etat, &d).await?;
            if !d.forcer && actuel != (d.taille, d.modifie) {
                return Ok(json!({ "conflit": true }));
            }
            let encodage = d.encodage.as_deref().unwrap_or("UTF-8");
            let octets = encoder(&d.texte, encodage, d.bom, d.crlf)?;
            if d.cote == "local" {
                ecrire_local(&chemin_explicite(&d.chemin), &octets)?;
            } else {
                let explorateur = etat.fichiers.explorateur(&d.id)?;
                sur!(&explorateur.serveur, s => s.ecrire(&d.chemin, &octets).await?);
            }
            let (taille, modifie) = releve(&etat, &d).await?;
            Ok(json!({ "taille": taille, "modifie": modifie }))
        }
        .await,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_texte_garde_son_encodage_et_ses_fins_de_ligne() {
        for (octets, encodage, bom, crlf) in [
            (b"caf\xc3\xa9\n".to_vec(), "UTF-8", false, false),
            (b"\xef\xbb\xbfun\r\ndeux\r\n".to_vec(), "UTF-8", true, true),
            (b"caf\xe9\r\n".to_vec(), "Windows-1252", false, true),
            (b"\xff\xfea\x00\n\x00".to_vec(), "UTF-16LE", true, false),
        ] {
            let lu = decoder(&octets, None).expect("texte");
            assert_eq!((lu.encodage, lu.bom, lu.crlf), (encodage, bom, crlf));
            assert_eq!(encoder(&lu.texte, lu.encodage, lu.bom, lu.crlf).unwrap(), octets);
        }
        assert_eq!(decoder(b"\x7fELF\x00\x00", None), None);
        assert!(encoder("€ ☃", "Windows-1252", false, false).is_err());
    }

    #[test]
    fn les_actions_locales_n_ecrasent_rien() {
        let dossier = std::env::temp_dir().join(format!("moskito-local-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dossier);
        std::fs::create_dir_all(&dossier).unwrap();
        let demande = |action: &str, nom: &str, vers: &str| DemandeAction {
            action: action.to_string(),
            chemin: dossier.join(nom).to_string_lossy().into_owned(),
            vers: dossier.join(vers).to_string_lossy().into_owned(),
            ..DemandeAction::default()
        };
        action_locale(&demande("creer_fichier", "a", "")).unwrap();
        action_locale(&demande("creer_dossier", "d", "")).unwrap();
        assert!(action_locale(&demande("creer_fichier", "a", "")).is_err());
        assert!(action_locale(&demande("renommer", "a", "d")).is_err());
        action_locale(&demande("renommer", "a", "b")).unwrap();
        let liste = action_locale(&demande("lister", "", "")).unwrap();
        let noms: Vec<_> = liste["entrees"].as_array().unwrap().iter().map(|e| e["nom"].clone()).collect();
        assert_eq!(noms, [json!("d"), json!("b")]);
        let _ = std::fs::remove_dir_all(&dossier);
    }
}
