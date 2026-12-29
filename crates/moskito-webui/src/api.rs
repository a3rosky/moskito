//! Handlers REST de l'API locale (contrat de `web/app.js`).

use moskito_core::model::Protocol;
use moskito_core::options::shorten_path;
use moskito_net::sftp::Sftp;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::Json;
use moskito_core::arbre;
use moskito_core::credential;
use moskito_core::options::AppOptions;
use serde::Deserialize;

use crate::dto::{DemandeSession, EtatJson, NoeudJson, ReponseOk};
use crate::modele::Etat;

/// Erreur renvoyée comme `{ ok: false, message }`.
fn erreur(message: impl Into<String>) -> Json<ReponseOk> {
    Json(ReponseOk { ok: false, message: Some(message.into()), action: None })
}

/// Succès simple.
fn ok() -> Json<ReponseOk> {
    Json(ReponseOk { ok: true, message: None, action: None })
}

/// `GET /api/etat` — état complet (coffre, arbre, options, message).
pub async fn etat(State(etat): State<Arc<Etat>>) -> Json<EtatJson> {
    let modele = etat.modele.lock().expect("modèle");
    let mode_stockage = if modele.options.sync_mode == moskito_core::options::SyncModeOption::Folder
        && !modele.options.sync_folder.trim().is_empty()
    {
        "dossier partagé"
    } else {
        "local"
    };
    Json(EtatJson {
        version: etat.version.clone(),
        chemin_config: modele.chemin_affiche(),
        arbre: NoeudJson::de_noeud(&modele.arbre.racine),
        options: serde_json::to_value(&modele.options).unwrap_or_default(),
        modifie: modele.modifie,
        verrouille: modele.verrouille,
        premiere_fois: modele.premiere_fois,
        mode_stockage: mode_stockage.to_string(),
        memorise: crate::modele::souvenir_valide().is_some(),
        bio: crate::modele::bio_chargee().map(|b| {
            serde_json::json!({ "actif": true, "cred_id": b.cred_id, "iv": b.iv, "blob": b.blob })
        }),
        message: if modele.message.is_empty() { None } else { Some(modele.message.clone()) },
    })
}

/// Corps de `POST /api/verrouiller`.
#[derive(Debug, Deserialize)]
pub struct DemandeDeverrouillage {
    /// Mot de passe du coffre.
    pub mot_de_passe: String,
    /// Mémoriser le mot de passe sur ce poste (30 jours).
    #[serde(default)]
    pub memoriser: bool,
}

/// `POST /api/verrouiller` — ouvre (ou crée) le coffre du fichier unique.
pub async fn verrouiller(
    State(etat): State<Arc<Etat>>,
    Json(demande): Json<DemandeDeverrouillage>,
) -> Json<ReponseOk> {
    let mut modele = etat.modele.lock().expect("modèle");
    match modele.deverrouiller(&demande.mot_de_passe) {
        Ok(_) => {
            if demande.memoriser {
                crate::modele::memoriser_mot_de_passe(&demande.mot_de_passe);
            }
            let message = modele.message.clone();
            let options = modele.options.clone();
            let mot_de_passe = modele.mot_de_passe.clone();
            drop(modele);
            // La synchro « Serveur Moskito » utilise le mot de passe du coffre.
            etat.sync.demarrer(&options, &mot_de_passe);
            Json(ReponseOk { ok: true, message: Some(message), action: None })
        }
        Err(message) => Json(ReponseOk { ok: false, message: Some(message), action: None }),
    }
}

/// Corps de `PUT /api/noeud` — mise à jour partielle d'un nœud.
#[derive(Debug, Deserialize)]
pub struct MajNoeud {
    /// Identifiant du nœud.
    pub id: String,
    /// Nom.
    #[serde(default)]
    pub nom: Option<String>,
    /// Hôte.
    #[serde(default)]
    pub hote: Option<String>,
    /// Port.
    #[serde(default)]
    pub port: Option<i32>,
    /// Utilisateur.
    #[serde(default)]
    pub utilisateur: Option<String>,
    /// Domaine.
    #[serde(default)]
    pub domaine: Option<String>,
    /// Mot de passe.
    #[serde(default)]
    pub mot_de_passe: Option<String>,
    /// Description.
    #[serde(default)]
    pub description: Option<String>,
    /// Protocole.
    #[serde(default)]
    pub protocole: Option<String>,
    /// Paramètres étendus (propriétés avancées) — remplace la map.
    #[serde(default)]
    pub params: Option<std::collections::BTreeMap<String, String>>,
}

/// `PUT /api/noeud` — applique les propriétés d'un nœud.
pub async fn maj_noeud(
    State(etat): State<Arc<Etat>>,
    Json(maj): Json<MajNoeud>,
) -> Json<ReponseOk> {
    let mut modele = etat.modele.lock().expect("modèle");
    if modele.verrouille {
        return erreur("Le coffre est verrouillé");
    }
    let memoriser = modele.options.remember_credentials;
    if !memoriser {
        if let Some(secret) = maj.mot_de_passe.as_ref().filter(|m| !m.is_empty()) {
            modele.secrets.insert(maj.id.clone(), secret.clone());
        }
    }
    let Some(noeud) = modele.noeud_mut(&maj.id) else {
        return erreur(format!("Nœud introuvable : {}", maj.id));
    };
    if let Some(nom) = maj.nom.filter(|n| !n.trim().is_empty()) {
        noeud.name = nom;
    }
    if let Some(hote) = maj.hote {
        noeud.hostname = hote;
    }
    if let Some(port) = maj.port {
        noeud.port = port;
    }
    if let Some(utilisateur) = maj.utilisateur {
        noeud.username = utilisateur;
    }
    if let Some(domaine) = maj.domaine {
        noeud.domain = domaine;
    }
    if let Some(mot_de_passe) = maj.mot_de_passe {
        // Un nouveau secret en clair remplace la référence de coffre.
        if !mot_de_passe.is_empty() && memoriser {
            noeud.password = mot_de_passe;
            if credential::source_de(&noeud.moskito_credential)
                != credential::CredentialSource::Manual
            {
                noeud.moskito_credential.clear();
            }
        }
    }
    if let Some(description) = maj.description {
        noeud.descr = description;
    }
    if let Some(protocole) = maj.protocole.filter(|p| !p.trim().is_empty()) {
        crate::dto::appliquer_protocole(noeud, &protocole);
    }
    if let Some(params) = maj.params {
        modele.appliquer_reglages(&maj.id, params);
    }
    modele.modifie = true;
    ok()
}

/// Corps des mutations d'arbre.
#[derive(Debug, Deserialize)]
pub struct MutationArbre {
    /// Identifiant du nœud concerné.
    #[serde(default)]
    pub id: Option<String>,
    /// Identifiant du dossier parent (ajout).
    #[serde(default)]
    pub parent_id: Option<String>,
    /// Vrai pour créer un dossier.
    #[serde(default)]
    pub dossier: bool,
    /// Nouveau nom (renommage).
    #[serde(default)]
    pub nom: Option<String>,
    /// Protocole de la connexion créée (défaut : RDP).
    #[serde(default)]
    pub protocole: Option<String>,
    /// Hôte de la connexion créée.
    #[serde(default)]
    pub hote: Option<String>,
    /// Port de la connexion créée (défaut : celui du protocole).
    #[serde(default)]
    pub port: Option<i32>,
    /// Sens de déplacement (monter).
    #[serde(default)]
    pub vers_le_haut: bool,
}

/// Corps de `POST /api/arbre/copier`.
#[derive(Debug, Deserialize)]
pub struct DemandeCopie {
    /// Nœud à copier.
    pub id: String,
    /// Dossier cible.
    pub parent_id: String,
}

/// `POST /api/arbre/copier` — copie un nœud, avec tous ses champs, dans un
/// dossier.
pub async fn arbre_copier(
    State(etat): State<Arc<Etat>>,
    Json(demande): Json<DemandeCopie>,
) -> Json<serde_json::Value> {
    let mut modele = etat.modele.lock().expect("modèle");
    match arbre::copier_noeud(&mut modele.arbre.racine, &demande.id, &demande.parent_id) {
        Some(id) => {
            modele.modifie = true;
            Json(serde_json::json!({ "ok": true, "id": id }))
        }
        None => Json(serde_json::json!({ "ok": false, "message": "Copie impossible" })),
    }
}

/// Corps de `POST /api/arbre/deposer` — glisser-déposer.
#[derive(Debug, Deserialize)]
pub struct DemandeDepot {
    /// Nœud déplacé.
    pub id: String,
    /// Dossier cible (la racine comprise).
    pub parent_id: String,
    /// Frère devant lequel insérer (absent = en dernier).
    #[serde(default)]
    pub avant_id: Option<String>,
}

/// `POST /api/arbre/deposer` — déplace un nœud vers un autre dossier.
pub async fn arbre_deposer(
    State(etat): State<Arc<Etat>>,
    Json(depot): Json<DemandeDepot>,
) -> Json<ReponseOk> {
    let mut modele = etat.modele.lock().expect("modèle");
    if modele.verrouille {
        return erreur("Le coffre est verrouillé");
    }
    let resultat = arbre::deposer_noeud(
        &mut modele.arbre.racine,
        &depot.id,
        &depot.parent_id,
        depot.avant_id.as_deref(),
    );
    match resultat {
        Ok(()) => {
            modele.modifie = true;
            ok()
        }
        Err(message) => erreur(message),
    }
}

/// `POST /api/arbre/ajouter` — crée un dossier ou une connexion.
pub async fn arbre_ajouter(
    State(etat): State<Arc<Etat>>,
    Json(mutation): Json<MutationArbre>,
) -> Json<serde_json::Value> {
    let mut modele = etat.modele.lock().expect("modèle");
    let parent_id = mutation
        .parent_id
        .filter(|p| !p.trim().is_empty())
        .unwrap_or_else(|| modele.arbre.racine.id.clone());
    let mut enfant = if mutation.dossier {
        let mut dossier = moskito_core::model::NodeInfo::dossier("Nouveau dossier");
        if let Some(nom) = mutation.nom.filter(|n| !n.trim().is_empty()) {
            dossier.name = nom;
        }
        dossier
    } else {
        let mut connexion = moskito_core::model::NodeInfo::connexion("Nouvelle connexion");
        if let Some(nom) = mutation.nom.filter(|n| !n.trim().is_empty()) {
            connexion.name = nom;
        }
        // Type de connexion choisi par l'utilisateur (défaut : RDP). Un type
        // inconnu est refusé : jamais de repli silencieux.
        if let Some(libelle) = mutation.protocole.as_deref().filter(|p| !p.trim().is_empty()) {
            let port = mutation.port.unwrap_or(0);
            let Some(protocole) = moskito_core::model::Protocol::depuis_libelle(libelle, port)
            else {
                return Json(serde_json::json!({
                    "ok": false, "message": format!("Type de connexion inconnu : {libelle}"),
                }));
            };
            if !protocole.est_pris_en_charge() {
                return Json(serde_json::json!({
                    "ok": false, "message": format!("Type de connexion plus pris en charge : {libelle}"),
                }));
            }
            connexion.protocol = protocole;
            connexion.port = protocole.default_port().into();
        }
        if let Some(port) = mutation.port.filter(|p| *p > 0) {
            connexion.port = port;
        }
        if let Some(hote) = mutation.hote.filter(|h| !h.trim().is_empty()) {
            connexion.hostname = hote;
        }
        if connexion.protocol == moskito_core::model::Protocol::RDP {
            connexion = crate::reglages::ecrire(
                &[&connexion],
                crate::sessions::defauts_rdp(&modele.options),
            );
        }
        connexion
    };
    enfant.id = arbre::nouvel_id();
    let json = NoeudJson::de_noeud(&enfant);
    if arbre::inserer_enfant(&mut modele.arbre.racine, &parent_id, enfant) {
        modele.modifie = true;
        Json(serde_json::json!({ "ok": true, "noeud": json }))
    } else {
        Json(serde_json::json!({ "ok": false, "message": "Dossier parent introuvable" }))
    }
}

/// `POST /api/arbre/renommer` — renomme un nœud.
pub async fn arbre_renommer(
    State(etat): State<Arc<Etat>>,
    Json(mutation): Json<MutationArbre>,
) -> Json<ReponseOk> {
    let mut modele = etat.modele.lock().expect("modèle");
    let (Some(id), Some(nom)) = (mutation.id, mutation.nom.filter(|n| !n.trim().is_empty())) else {
        return erreur("Identifiant ou nom manquant");
    };
    let Some(noeud) = modele.noeud_mut(&id) else {
        return erreur("Nœud introuvable");
    };
    noeud.name = nom;
    modele.modifie = true;
    ok()
}

/// `POST /api/arbre/supprimer` — supprime un nœud.
pub async fn arbre_supprimer(
    State(etat): State<Arc<Etat>>,
    Json(mutation): Json<MutationArbre>,
) -> Json<ReponseOk> {
    let mut modele = etat.modele.lock().expect("modèle");
    let Some(id) = mutation.id else {
        return erreur("Identifiant manquant");
    };
    if arbre::supprimer_noeud(&mut modele.arbre.racine, &id).is_some() {
        modele.modifie = true;
        ok()
    } else {
        erreur("Nœud introuvable")
    }
}

/// `POST /api/arbre/dupliquer` — duplique un nœud.
pub async fn arbre_dupliquer(
    State(etat): State<Arc<Etat>>,
    Json(mutation): Json<MutationArbre>,
) -> Json<serde_json::Value> {
    let mut modele = etat.modele.lock().expect("modèle");
    let Some(id) = mutation.id else {
        return Json(serde_json::json!({ "ok": false, "message": "Identifiant manquant" }));
    };
    match arbre::dupliquer_noeud(&mut modele.arbre.racine, &id) {
        Some(nouvel_id) => {
            modele.modifie = true;
            let noeud = modele
                .noeud(&nouvel_id)
                .map(NoeudJson::de_noeud)
                .expect("copie créée");
            Json(serde_json::json!({ "ok": true, "noeud": noeud }))
        }
        None => Json(serde_json::json!({ "ok": false, "message": "Nœud introuvable" })),
    }
}

/// `POST /api/arbre/deplacer` — déplace un nœud dans son dossier.
pub async fn arbre_deplacer(
    State(etat): State<Arc<Etat>>,
    Json(mutation): Json<MutationArbre>,
) -> Json<ReponseOk> {
    let mut modele = etat.modele.lock().expect("modèle");
    let Some(id) = mutation.id else {
        return erreur("Identifiant manquant");
    };
    if arbre::deplacer_noeud(&mut modele.arbre.racine, &id, mutation.vers_le_haut) {
        modele.modifie = true;
        ok()
    } else {
        erreur("Déplacement impossible")
    }
}

/// Corps de `POST /api/arbre/deplier` — état déplié d'un dossier.
#[derive(Debug, Deserialize)]
pub struct EtatDepliement {
    /// Identifiant du dossier.
    pub id: String,
    /// Vrai si déplié.
    pub ouvert: bool,
}

/// `POST /api/arbre/deplier` — mémorise l'état déplié d'un dossier.
pub async fn arbre_deplier(
    State(etat): State<Arc<Etat>>,
    Json(mutation): Json<EtatDepliement>,
) -> Json<ReponseOk> {
    let mut modele = etat.modele.lock().expect("modèle");
    let Some(noeud) = modele.noeud_mut(&mutation.id) else {
        return erreur("Nœud introuvable");
    };
    noeud.expanded = mutation.ouvert;
    modele.modifie = true;
    ok()
}

/// `POST /api/oublier` — efface la mémorisation et la biométrie du poste.
pub async fn oublier(State(etat): State<Arc<Etat>>) -> Json<ReponseOk> {
    crate::modele::oublier_memoire();
    let _ = etat;
    Json(ReponseOk {
        ok: true,
        message: Some("Mémorisation effacée sur ce poste".to_string()),
        action: None,
    })
}

/// `POST /api/bio` — enregistre le déverrouillage biométrique (le mot de
/// passe est chiffré côté client par la clé de l'empreinte / Hello).
#[derive(Debug, Deserialize)]
pub struct StockageBioDemande {
    /// Identifiant de la clé WebAuthn (base64).
    pub cred_id: String,
    /// Vecteur d'initialisation (base64).
    pub iv: String,
    /// Mot de passe chiffré (base64).
    pub blob: String,
}

/// `POST /api/bio` — stocke le déverrouillage biométrique.
pub async fn bio_enregistrer(Json(stockage): Json<StockageBioDemande>) -> Json<ReponseOk> {
    crate::modele::bio_enregistre(&crate::modele::StockageBio {
        cred_id: stockage.cred_id,
        iv: stockage.iv,
        blob: stockage.blob,
    });
    Json(ReponseOk {
        ok: true,
        message: Some("Déverrouillage par empreinte activé".to_string()),
        action: None,
    })
}

/// Corps de `POST /api/ouvrir` — charge un autre coffre (contenu chiffré).
#[derive(Debug, Deserialize)]
pub struct DemandeOuverture {
    /// Contenu du fichier `moskito.dat` (texte chiffré).
    pub contenu: String,
    /// Mot de passe de ce coffre.
    pub mot_de_passe: String,
}

/// `POST /api/ouvrir` — charge un autre coffre et remplace la configuration.
pub async fn ouvrir(
    State(etat): State<Arc<Etat>>,
    Json(demande): Json<DemandeOuverture>,
) -> Json<ReponseOk> {
    let mut modele = etat.modele.lock().expect("modèle");
    match modele.ouvrir_contenu(&demande.contenu, &demande.mot_de_passe) {
        Ok(message) => Json(ReponseOk { ok: true, message: Some(message), action: None }),
        Err(message) => erreur(message),
    }
}

/// Corps de `POST /api/enregistrer-sous` — chemin de la copie chiffrée.
#[derive(Debug, Deserialize)]
pub struct DemandeEnregistrement {
    /// Chemin de destination (le « ~ » est déplié côté serveur).
    pub chemin: String,
}

/// `POST /api/enregistrer-sous` — écrit une copie chiffrée du coffre.
pub async fn enregistrer_sous(
    State(etat): State<Arc<Etat>>,
    Json(demande): Json<DemandeEnregistrement>,
) -> Json<ReponseOk> {
    let modele = etat.modele.lock().expect("modèle");
    match modele.enregistrer_sous(&demande.chemin) {
        Ok(message) => Json(ReponseOk { ok: true, message: Some(message), action: None }),
        Err(message) => erreur(message),
    }
}

/// Corps de `POST /api/importer-csv`.
#[derive(Debug, Deserialize)]
pub struct DemandeImportCsv {
    /// Contenu du fichier CSV (export RDM / mRemoteNG).
    pub contenu: String,
    /// Dossier cible (vide = racine).
    #[serde(default)]
    pub parent_id: Option<String>,
}

/// Corps de `POST /api/exporter`.
#[derive(Debug, Deserialize)]
pub struct DemandeExport {
    /// Fichier à écrire.
    pub chemin: String,
    /// Mot de passe du fichier ; absent : export lisible, sans aucun secret.
    #[serde(default)]
    pub mot_de_passe: Option<String>,
}

/// `POST /api/exporter` — écrit les connexions au format `confCons.xml`.
pub async fn exporter(
    State(etat): State<Arc<Etat>>,
    Json(demande): Json<DemandeExport>,
) -> Json<ReponseOk> {
    let modele = etat.modele.lock().expect("modèle");
    match modele.exporter(&demande.chemin, demande.mot_de_passe.as_deref()) {
        Ok(message) => Json(ReponseOk {
            ok: true,
            message: Some(message),
            action: None,
        }),
        Err(message) => erreur(message),
    }
}

/// Corps de `POST /api/importer-confcons`.
#[derive(Debug, Deserialize)]
pub struct DemandeImportConfcons {
    /// Contenu du fichier.
    pub contenu: String,
    /// Mot de passe du fichier (vide : non protégé).
    #[serde(default)]
    pub mot_de_passe: String,
    /// Dossier d'accueil (vide : racine).
    #[serde(default)]
    pub parent_id: Option<String>,
}

/// `POST /api/importer-confcons` — ajoute les connexions d'un `confCons.xml`.
pub async fn importer_confcons(
    State(etat): State<Arc<Etat>>,
    Json(demande): Json<DemandeImportConfcons>,
) -> Json<serde_json::Value> {
    let mut modele = etat.modele.lock().expect("modèle");
    let resultat = modele.importer_confcons(
        &demande.contenu,
        &demande.mot_de_passe,
        demande.parent_id.as_deref(),
    );
    Json(match resultat {
        Ok(nombre) => serde_json::json!({
            "ok": true,
            "message": format!("Import terminé : {nombre} connexion(s) ajoutée(s)"),
        }),
        Err(moskito_core::error::CoreError::MotDePasseIncorrect) => serde_json::json!({
            "ok": true,
            "mot_de_passe_requis": true,
        }),
        Err(e) => serde_json::json!({ "ok": false, "message": format!("Import impossible : {e}") }),
    })
}

/// `POST /api/importer-csv` — importe un export CSV dans l'arbre.
pub async fn importer_csv(
    State(etat): State<Arc<Etat>>,
    Json(demande): Json<DemandeImportCsv>,
) -> Json<serde_json::Value> {
    let mut modele = etat.modele.lock().expect("modèle");
    match modele.importer_csv(&demande.contenu, demande.parent_id.as_deref()) {
        Ok(res) => {
            let message = if res.warnings.is_empty() {
                format!(
                    "Import CSV : {} connexion(s), {} dossier(s)",
                    res.connection_count, res.folder_count
                )
            } else {
                format!(
                    "Import CSV : {} connexion(s), {} dossier(s) — {} avertissement(s) : {}",
                    res.connection_count,
                    res.folder_count,
                    res.warnings.len(),
                    res.warnings.join(" | ")
                )
            };
            Json(serde_json::json!({
                "ok": true,
                "message": message,
                "lignes": res.row_count,
                "connexions": res.connection_count,
                "dossiers": res.folder_count,
                "avertissements": res.warnings,
            }))
        }
        Err(message) => Json(serde_json::json!({ "ok": false, "message": message })),
    }
}

/// `POST /api/options/reinitialiser` — restaure les valeurs d'usine
/// (les connexions du coffre sont conservées).
pub async fn reinitialiser_options(State(etat): State<Arc<Etat>>) -> Json<ReponseOk> {
    let mut modele = etat.modele.lock().expect("modèle");
    modele.reinitialiser_options();
    crate::journal::regler(&modele.options);
    Json(ReponseOk {
        ok: true,
        message: Some(modele.message.clone()),
        action: None,
    })
}

/// `POST /api/sync/vider-cache` — vide le cache de synchronisation local.
pub async fn sync_vider_cache(State(etat): State<Arc<Etat>>) -> Json<ReponseOk> {
    etat.sync.vider_cache();
    Json(ReponseOk {
        ok: true,
        message: Some("Cache de synchronisation vidé".to_string()),
        action: None,
    })
}

/// `POST /api/enregistrer` — écrit le coffre chiffré sur disque.
pub async fn enregistrer(State(etat): State<Arc<Etat>>) -> Json<ReponseOk> {
    let mut modele = etat.modele.lock().expect("modèle");
    match modele.enregistrer() {
        Ok(()) => {
            let message = modele.message.clone();
            drop(modele);
            etat.sync.pousser();
            Json(ReponseOk { ok: true, message: Some(message), action: None })
        }
        Err(message) => erreur(message),
    }
}

/// `PUT /api/options` — enregistre les options.
pub async fn maj_options(
    State(etat): State<Arc<Etat>>,
    Json(options): Json<AppOptions>,
) -> Json<ReponseOk> {
    let mut modele = etat.modele.lock().expect("modèle");
    let synchro_changee = modele.options.sync_mode != options.sync_mode
        || modele.options.sync_folder != options.sync_folder
        || modele.options.sync_server_url != options.sync_server_url
        || modele.options.sync_auto != options.sync_auto
        || modele.options.sync_import_on_start != options.sync_import_on_start
        || modele.options.sync_keep_conflict_backup != options.sync_keep_conflict_backup
        || modele.options.sync_check_frequency != options.sync_check_frequency;
    let emplacement_change = modele.options.sync_mode != options.sync_mode
        || modele.options.sync_folder != options.sync_folder
        || modele.options.vault_path != options.vault_path;
    modele.options = options;
    modele.options.save();
    crate::journal::regler(&modele.options);
    // Le coffre suit le stockage choisi : en mode « Dossier partagé » il est
    // écrit (déplacé) dans le dossier, sinon en local.
    let ancien = modele.chemin_fichier.clone();
    let nouveau = crate::modele::chemin_coffre(&modele.options);
    if emplacement_change && nouveau != ancien {
        if nouveau.exists() && !modele.verrouille {
            // Ne jamais écraser un autre coffre : sa version est gardée.
            let _ = std::fs::copy(&nouveau, nouveau.with_extension("dat.bak"));
        }
        modele.chemin_fichier = nouveau;
        if !modele.verrouille {
            if let Err(erreur) = modele.enregistrer() {
                return Json(ReponseOk { ok: false, message: Some(erreur), action: None });
            }
        }
        // L'ancien fichier reste en copie de sécurité (jamais supprimé), et
        // seulement si son contenu vient d'être écrit ailleurs.
        if ancien.exists() && !modele.verrouille {
            let _ = std::fs::rename(&ancien, ancien.with_extension("dat.bak"));
        }
    }
    let options = modele.options.clone();
    let mot_de_passe = modele.mot_de_passe.clone();
    drop(modele);
    if synchro_changee {
        etat.sync.demarrer(&options, &mot_de_passe);
    }
    ok()
}

/// `POST /api/coffre/fermer` — verrouille le coffre (inactivité).
pub async fn coffre_fermer(State(etat): State<Arc<Etat>>) -> Json<ReponseOk> {
    let mut modele = etat.modele.lock().expect("modèle");
    match modele.verrouiller_coffre() {
        Ok(()) => ok(),
        Err(message) => erreur(message),
    }
}

/// `GET /api/sync/etat` — état et journal de la synchronisation.
pub async fn sync_etat(State(etat): State<Arc<Etat>>) -> Json<crate::sync::EtatSync> {
    Json(etat.sync.etat())
}

/// `POST /api/sync/pousser` — demande un passage de synchronisation.
pub async fn sync_pousser(State(etat): State<Arc<Etat>>) -> Json<ReponseOk> {
    etat.sync.pousser();
    Json(ReponseOk {
        ok: true,
        message: Some("Synchronisation lancée".to_string()),
        action: None,
    })
}

/// `POST /api/sync/importer` — importe l'état distant (ou recharge le
/// fichier partagé) puis réapplique le coffre.
pub async fn sync_importer(State(etat): State<Arc<Etat>>) -> Json<ReponseOk> {
    let dossier_partage = {
        let modele = etat.modele.lock().expect("modèle");
        modele.options.sync_mode == moskito_core::options::SyncModeOption::Folder
            && !modele.options.sync_folder.trim().is_empty()
    };
    if dossier_partage {
        // Le fichier vit dans le dossier partagé : « importer » = recharger.
        let mut modele = etat.modele.lock().expect("modèle");
        return match modele.recharger() {
            Ok(()) => Json(ReponseOk { ok: true, message: Some(modele.message.clone()), action: None }),
            Err(message) => erreur(message),
        };
    }
    etat.sync.importer();
    Json(ReponseOk {
        ok: true,
        message: Some("Import lancé — rechargez le coffre pour l'appliquer".to_string()),
        action: None,
    })
}

/// `GET /api/apropos` — informations de version.
pub async fn apropos(State(etat): State<Arc<Etat>>) -> Json<serde_json::Value> {
    let modele = etat.modele.lock().expect("modèle");
    Json(serde_json::json!({
        "version": etat.version,
        "chemin_config": modele.chemin_affiche(),
        "version_confcons": "2.5 → 2.9",
    }))
}

/// `POST /api/sessions` — ouvre une session distante.
pub async fn sessions_ouvrir(
    State(etat): State<Arc<Etat>>,
    Json(demande): Json<DemandeSession>,
) -> Json<serde_json::Value> {
    let (connexion, params, via) = {
        let modele = etat.modele.lock().expect("modèle");
        if modele.verrouille {
            return Json(serde_json::json!({ "ok": false, "message": "Le coffre est verrouillé" }));
        }
        match modele.connexion_pour(&demande.id_noeud) {
            Ok(connexion) => {
                let params = crate::sessions::avec_defauts(
                    modele.reglages(&demande.id_noeud),
                    &modele.options,
                );
                // Saut d'hôte désignant une connexion enregistrée par son nom.
                let relais = params
                    .get("Ssh.SautHote")
                    .filter(|nom| {
                        params.get("Ssh.Bastion").is_some_and(|v| v == "true")
                            && modele.tunnel_par_nom(nom, &demande.id_noeud).is_ok()
                    });
                let choisi = params.get("Tunnel.Via").filter(|v| !v.trim().is_empty());
                let via = match choisi.or(relais) {
                    Some(nom) => match modele.tunnel_par_nom(nom, &demande.id_noeud) {
                        Ok(tunnel) => Some(tunnel),
                        Err(message) => {
                            return Json(serde_json::json!({ "ok": false, "message": message }))
                        }
                    },
                    None => None,
                };
                (connexion, params, via)
            }
            Err(message) => return Json(serde_json::json!({ "ok": false, "message": message })),
        }
    };
    tracing::info!(
        "ouverture {:?} : « {} » ({})",
        connexion.protocole,
        connexion.nom,
        connexion.hote
    );
    match etat.sessions.ouvrir(&connexion, &params, via) {
        Ok((session_id, type_session)) => Json(serde_json::json!({
            "ok": true,
            "session_id": session_id,
            "type": type_session.libelle(),
            "affichage": crate::sessions::affichage(&params),
        })),
        Err(message) => Json(serde_json::json!({ "ok": false, "message": message })),
    }
}

/// Demande du navigateur de fichiers.
#[derive(Debug, serde::Deserialize)]
pub struct DemandeSftp {
    pub id_noeud: String,
    /// « lister », « creer » ou « telecharger ».
    #[serde(default)]
    pub action: String,
    /// Vide à l'ouverture : le répertoire par défaut de la connexion.
    #[serde(default)]
    pub chemin: String,
}

/// Ouvre la session SFTP d'une connexion SSH, tunnel compris.
async fn ouvrir_sftp(
    etat: &Etat,
    id_noeud: &str,
) -> Result<(Sftp, Option<moskito_net::tunnel::Tunnel>, std::collections::BTreeMap<String, String>), RefusSftp> {
    let (mut config, cible, via, params) = {
        let modele = etat.modele.lock().expect("modèle");
        if modele.verrouille {
            return Err("Le coffre est verrouillé".to_string().into());
        }
        let connexion = modele.connexion_pour(id_noeud)?;
        if !matches!(connexion.protocole, Protocol::SSH1 | Protocol::SSH2) {
            return Err("Le transfert de fichiers passe par une connexion SSH".to_string().into());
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
                .map_err(|e| RefusSftp::depuis(e, &via.cible))?;
            config.host = ouvert.adresse.ip().to_string();
            config.port = ouvert.adresse.port();
            Some(ouvert)
        }
        None => None,
    };
    let sftp = Sftp::ouvrir(&config).await.map_err(|e| RefusSftp::depuis(e, &cible))?;
    Ok((sftp, tunnel, params))
}

/// Échec du SFTP, avec la question à poser s'il tient à une clé de serveur.
struct RefusSftp {
    message: String,
    question: Option<serde_json::Value>,
}

impl RefusSftp {
    fn depuis(echec: moskito_net::Echec, cible: &crate::cles::Cible) -> Self {
        let question = match &echec {
            moskito_net::Echec::Cle(refusee) => Some(cible.question(refusee)),
            moskito_net::Echec::Autre(_) => None,
        };
        RefusSftp { message: echec.to_string(), question }
    }
}

impl From<String> for RefusSftp {
    fn from(message: String) -> Self {
        RefusSftp { message, question: None }
    }
}

async fn servir_sftp(etat: &Etat, demande: DemandeSftp) -> Result<serde_json::Value, RefusSftp> {
    let (sftp, _tunnel, params) = ouvrir_sftp(etat, &demande.id_noeud).await?;
    match demande.action.as_str() {
        "creer" => sftp.creer_dossier(&demande.chemin).await?,
        "telecharger" => {
            let contenu = sftp.lire(&demande.chemin).await?;
            let chemin = crate::telechargements::enregistrer(&demande.chemin, &contenu)?;
            return Ok(serde_json::json!({ "ok": true, "enregistre": shorten_path(&chemin.to_string_lossy()) }));
        }
        _ => {}
    }
    // Dossier à afficher : celui demandé, sinon le répertoire par défaut.
    let dossier = match demande.action.as_str() {
        "creer" => demande.chemin.rsplit_once('/').map_or("/", |(d, _)| if d.is_empty() { "/" } else { d }).to_string(),
        _ if demande.chemin.is_empty() => {
            let defaut = params.get("Ssh.SftpDossier").map(String::as_str).unwrap_or("~/");
            let creer = params.get("Ssh.SftpCreer").is_some_and(|v| v == "true");
            sftp.dossier(defaut, creer).await?
        }
        _ => demande.chemin.clone(),
    };
    let entrees: Vec<serde_json::Value> = sftp
        .lister(&dossier)
        .await?
        .into_iter()
        .map(|e| serde_json::json!({ "nom": e.nom, "dossier": e.dossier, "taille": e.taille }))
        .collect();
    Ok(serde_json::json!({ "ok": true, "chemin": dossier, "entrees": entrees }))
}

/// `POST /api/sftp` — parcourir et télécharger.
pub async fn sftp(
    State(etat): State<Arc<Etat>>,
    Json(demande): Json<DemandeSftp>,
) -> Json<serde_json::Value> {
    Json(match servir_sftp(&etat, demande).await {
        Ok(reponse) => reponse,
        Err(refus) => serde_json::json!({
            "ok": false, "message": refus.message, "cle_ssh": refus.question,
        }),
    })
}

/// `POST /api/sftp/envoyer?id_noeud=…&chemin=…` — le corps est le fichier.
pub async fn sftp_envoyer(
    State(etat): State<Arc<Etat>>,
    axum::extract::Query(demande): axum::extract::Query<DemandeSftp>,
    contenu: axum::body::Bytes,
) -> Json<ReponseOk> {
    let envoi = async {
        let (sftp, _tunnel, _) =
            ouvrir_sftp(&etat, &demande.id_noeud).await.map_err(|r| r.message)?;
        sftp.ecrire(&demande.chemin, &contenu).await
    };
    match envoi.await {
        Ok(()) => ok(),
        Err(message) => erreur(message),
    }
}

/// `DELETE /api/sessions/{id}` — ferme une session.
pub async fn sessions_fermer(
    State(etat): State<Arc<Etat>>,
    Path(id): Path<String>,
) -> Json<ReponseOk> {
    etat.sessions.fermer(&id).await;
    ok()
}

/// `POST /api/fermer` — quitte l'application.
pub async fn fermer() -> Json<ReponseOk> {
    tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        std::process::exit(0);
    });
    Json(ReponseOk { ok: true, message: Some("Fermeture".to_string()), action: None })
}
