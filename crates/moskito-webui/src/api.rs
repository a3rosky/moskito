//! Handlers REST de l'API locale (contrat de `web/app.js`).

use std::sync::Arc;
use moskito_core::model::{NodeInfo, Protocol};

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
        arbre: modele.arbre_json(),
        options: {
            // Le jeton de synchro ne part pas vers la page.
            let mut options = serde_json::to_value(&modele.options).unwrap_or_default();
            if let Some(champs) = options.as_object_mut() {
                champs.remove("SyncToken");
                champs.remove("SyncTokenChiffre");
            }
            options
        },
        modifie: modele.modifie,
        verrouille: modele.verrouille,
        premiere_fois: modele.premiere_fois,
        mode_stockage: mode_stockage.to_string(),
        memorise: crate::memoire::Memoire::du_poste().active(),
        coffre_ancien: !modele.verrouille && modele.format_ancien,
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
    match crate::sans_bloquer(|| modele.deverrouiller(&demande.mot_de_passe)) {
        Ok(_) => {
            let mut message = modele.message.clone();
            if demande.memoriser {
                if let Err(e) = crate::memoire::Memoire::du_poste().memoriser(&demande.mot_de_passe) {
                    tracing::warn!("mémorisation impossible : {e}");
                    message = "Coffre ouvert. Mot de passe non mémorisé : le trousseau du système est indisponible.".to_string();
                }
            }
            let options = modele.options.clone();
            let mot_de_passe = modele.mot_de_passe.clone();
            let coffre_vide = modele.est_vide();
            drop(modele);
            // La synchro « Serveur Moskito » utilise le mot de passe du coffre.
            etat.sync.demarrer(&options, &mot_de_passe, coffre_vide);
            Json(ReponseOk { ok: true, message: Some(message), action: None })
        }
        Err(message) => Json(ReponseOk { ok: false, message: Some(message), action: None }),
    }
}

/// Corps de `POST /api/coffre/mot-de-passe`.
#[derive(Deserialize)]
pub struct DemandeMotDePasse {
    pub ancien: String,
    pub nouveau: String,
}

/// `POST /api/coffre/mot-de-passe` — change le mot de passe du coffre.
pub async fn coffre_mot_de_passe(
    State(etat): State<Arc<Etat>>,
    Json(demande): Json<DemandeMotDePasse>,
) -> Json<ReponseOk> {
    let mut modele = etat.modele.lock().expect("modèle");
    if let Err(message) = modele.changer_mot_de_passe(&demande.ancien, &demande.nouveau) {
        return erreur(message);
    }
    // Mémorisation et empreinte gardaient l'ancien.
    crate::modele::oublier_memoire();
    let options = modele.options.clone();
    let partage = modele.coffre_partage();
    let coffre_vide = modele.est_vide();
    drop(modele);
    etat.sync.demarrer(&options, &demande.nouveau, coffre_vide);
    let mut message = "Mot de passe du coffre changé. Il sera demandé à la prochaine ouverture.".to_string();
    if partage {
        message.push_str(" Les autres postes synchronisés devront saisir le nouveau.");
    }
    Json(ReponseOk { ok: true, message: Some(message), action: None })
}

/// `POST /api/coffre/renforcer` — passe un coffre partagé au nouveau chiffrement.
pub async fn coffre_renforcer(State(etat): State<Arc<Etat>>) -> Json<ReponseOk> {
    let mut modele = etat.modele.lock().expect("modèle");
    match modele.renforcer() {
        Ok(()) => Json(ReponseOk {
            ok: true,
            message: Some("Coffre renforcé. Une copie de l'ancien est gardée à côté.".to_string()),
            action: None,
        }),
        Err(message) => erreur(message),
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
    /// Identifiant du coffre à utiliser ; vide : saisie manuelle.
    #[serde(default)]
    pub identifiant: Option<String>,
    /// Identifiant partagé modifié : « toutes » les connexions ou « cette » seule.
    #[serde(default)]
    pub portee: Option<String>,
    /// Bouton « Héritage » : reprendre ou non les identifiants du dossier.
    #[serde(default)]
    pub herite: Option<bool>,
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
    if modele.rapides.contains_key(&maj.id) {
        // Connexion rapide : seules la clé ou l'empreinte acceptées s'ajoutent.
        let noeud = modele.rapides.get_mut(&maj.id).expect("présente");
        if let Some(params) = maj.params {
            noeud.extra = params.into_iter().collect();
        }
        return ok();
    }
    if let Some(actif) = maj.herite {
        if let Err(message) = modele.heriter(&maj.id, actif) {
            return erreur(message);
        }
    }
    let herite = maj.herite == Some(true);
    // Un identifiant qui vient d'être choisi remplace les champs saisis.
    let pose = match maj.identifiant.as_deref() {
        Some(nom) => match modele.choisir_identifiant(&maj.id, nom) {
            Ok(pose) => pose,
            Err(message) => return erreur(message),
        },
        None => false,
    } || herite;
    if !pose {
        let question = modele.avant_modification(
            &maj.id,
            maj.utilisateur.as_deref(),
            maj.domaine.as_deref(),
            maj.mot_de_passe.as_deref().filter(|_| memoriser),
            maj.portee.as_deref(),
        );
        if let Err(autres) = question {
            return Json(ReponseOk {
                ok: false,
                message: Some(autres.to_string()),
                action: Some("portee".to_string()),
            });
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
    if let Some(utilisateur) = maj.utilisateur.filter(|_| !pose) {
        noeud.username = utilisateur;
    }
    if let Some(domaine) = maj.domaine.filter(|_| !pose) {
        noeud.domain = domaine;
    }
    if let Some(mot_de_passe) = maj.mot_de_passe.filter(|_| !pose) {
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
    modele.ranger_identifiants();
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

/// Faut-il relancer le worker de synchro ?
pub(crate) fn synchro_changee(avant: &AppOptions, apres: &AppOptions) -> bool {
    avant.sync_mode != apres.sync_mode
        || avant.sync_folder != apres.sync_folder
        || avant.sync_server_url != apres.sync_server_url
        || avant.sync_token != apres.sync_token
        || avant.sync_auto != apres.sync_auto
        || avant.sync_import_on_start != apres.sync_import_on_start
        || avant.sync_keep_conflict_backup != apres.sync_keep_conflict_backup
        || avant.sync_check_frequency != apres.sync_check_frequency
}

/// `PUT /api/options` — enregistre les options.
pub async fn maj_options(
    State(etat): State<Arc<Etat>>,
    Json(options): Json<AppOptions>,
) -> Json<ReponseOk> {
    let mut modele = etat.modele.lock().expect("modèle");
    let emplacement_change = modele.options.sync_mode != options.sync_mode
        || modele.options.sync_folder != options.sync_folder
        || modele.options.vault_path != options.vault_path;
    let mut options = options;
    if options.sync_token.is_empty() {
        options.sync_token = modele.options.sync_token.clone();
    }
    options.sync_token_chiffre = modele.options.sync_token_chiffre.clone();
    // Comparé une fois le jeton repris : la page ne le renvoie que s'il change.
    let synchro_changee = synchro_changee(&modele.options, &options);
    modele.options = options;
    modele.proteger_jeton();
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
    let coffre_vide = modele.est_vide();
    drop(modele);
    if synchro_changee {
        etat.sync.demarrer(&options, &mot_de_passe, coffre_vide);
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

/// `GET /api/sauvegardes` — les copies de sécurité du coffre.
pub async fn sauvegardes(State(etat): State<Arc<Etat>>) -> Json<Vec<crate::sauvegarde::Copie>> {
    let modele = etat.modele.lock().expect("modèle");
    Json(crate::sauvegarde::lister(&modele.chemin_fichier, &modele.options))
}

/// Corps de `POST /api/sauvegardes/restaurer`.
#[derive(Debug, Deserialize)]
pub struct DemandeRestauration {
    /// Nom de la copie.
    pub nom: String,
    /// Mot de passe de la copie, s'il diffère de l'actuel.
    #[serde(default)]
    pub mot_de_passe: String,
}

/// `POST /api/sauvegardes/restaurer`.
pub async fn restaurer_sauvegarde(
    State(etat): State<Arc<Etat>>,
    Json(demande): Json<DemandeRestauration>,
) -> Json<serde_json::Value> {
    use crate::modele::Restauration;
    let resultat = {
        let mut modele = etat.modele.lock().expect("modèle");
        let mdp = Some(demande.mot_de_passe.as_str()).filter(|m| !m.is_empty());
        crate::sans_bloquer(|| modele.restaurer(&demande.nom, mdp))
    };
    Json(match resultat {
        Ok(()) => {
            etat.sync.pousser();
            serde_json::json!({ "ok": true, "message": "Copie de sécurité restaurée" })
        }
        Err(Restauration::MotDePasse) => serde_json::json!({ "ok": true, "mot_de_passe_requis": true }),
        Err(Restauration::Refus(message)) => serde_json::json!({ "ok": false, "message": message }),
    })
}

/// `GET /api/sync/etat` — état et journal de la synchronisation.
pub async fn sync_etat(State(etat): State<Arc<Etat>>) -> Json<crate::sync::EtatSync> {
    let mut synchro = etat.sync.etat();
    synchro.revision = etat.modele.lock().expect("modèle").revision;
    Json(synchro)
}

/// Corps de `POST /api/sync/tester`.
#[derive(Debug, Deserialize)]
pub struct DemandeEssaiSync {
    /// Adresse saisie.
    pub url: String,
    /// Jeton saisi (vide : celui déjà enregistré pour cette adresse).
    #[serde(default)]
    pub jeton: String,
}

/// `POST /api/sync/tester` — essaie une adresse et un jeton sans rien
/// enregistrer ni échanger.
pub async fn sync_tester(
    State(etat): State<Arc<Etat>>,
    Json(demande): Json<DemandeEssaiSync>,
) -> Json<ReponseOk> {
    let url = demande.url.trim().trim_end_matches('/').to_string();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return erreur("L'adresse doit commencer par http:// ou https://".to_string());
    }
    let mut jeton = demande.jeton.trim().to_string();
    if jeton.is_empty() {
        let modele = etat.modele.lock().expect("modèle");
        if modele.options.sync_server_url.trim().trim_end_matches('/') == url {
            jeton = modele.options.sync_token.clone();
        }
    }
    if jeton.is_empty() {
        return erreur("Saisissez le jeton de ce serveur".to_string());
    }
    let adresse = url.clone();
    let essai = tokio::task::spawn_blocking(move || {
        use moskito_sync::SyncTransport as _;
        moskito_sync::HttpSyncTransport::new(&adresse, &jeton).list()
    })
    .await;
    match essai {
        Ok(Ok(blobs)) => {
            let mut message = "Serveur joignable et jeton accepté. ".to_string();
            message.push_str(if blobs.iter().any(|b| b.name == "moskito") {
                "Un coffre y est déjà présent."
            } else {
                "Aucun coffre pour l'instant."
            });
            let local = ["http://127.0.0.1", "http://localhost", "http://[::1]"];
            if url.starts_with("http://") && !local.iter().any(|l| url.starts_with(l)) {
                message.push_str(" Attention : sans https, le jeton circule en clair sur le réseau.");
            }
            Json(ReponseOk { ok: true, message: Some(message), action: None })
        }
        Ok(Err(e)) => {
            let detail = e.to_string();
            erreur(if detail.ends_with("HTTP 401") {
                "Jeton refusé par le serveur".to_string()
            } else if detail.contains(": HTTP ") {
                format!("Cette adresse ne répond pas comme un serveur de synchronisation Moskito ({detail})")
            } else {
                format!("Serveur injoignable : {detail}")
            })
        }
        Err(e) => erreur(format!("Essai impossible : {e}")),
    }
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
        message: Some("Import lancé".to_string()),
        action: None,
    })
}

/// `POST /api/sync/imposer` — renvoie la version de ce poste vers un serveur
/// revenu en arrière (le contenu distant est d'abord copié ici).
pub async fn sync_imposer(State(etat): State<Arc<Etat>>) -> Json<ReponseOk> {
    etat.sync.imposer();
    Json(ReponseOk {
        ok: true,
        message: Some("Envoi de la version de ce poste lancé".to_string()),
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

/// `GET /api/verrou` — la page sait ainsi quand le coffre s'est fermé ailleurs.
pub async fn verrou(State(etat): State<Arc<Etat>>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "ok": true,
        "verrouille": etat.drapeau.load(std::sync::atomic::Ordering::Relaxed),
    }))
}

/// Connexion à ouvrir sans l'enregistrer.
#[derive(Debug, Deserialize)]
pub struct DemandeRapide {
    pub protocole: String,
    pub hote: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub utilisateur: String,
    #[serde(default)]
    pub domaine: String,
    #[serde(default)]
    pub mot_de_passe: String,
    /// Identifiant du coffre : il fournit utilisateur, domaine et mot de passe.
    #[serde(default)]
    pub identifiant: String,
}

/// `POST /api/sessions/rapide` — prépare une connexion rapide ; la page ouvre
/// ensuite la session comme pour une connexion enregistrée.
pub async fn sessions_rapide(
    State(etat): State<Arc<Etat>>,
    Json(d): Json<DemandeRapide>,
) -> Json<serde_json::Value> {
    let protocole = match d.protocole.to_ascii_lowercase().as_str() {
        "ssh" => Protocol::SSH2,
        "telnet" => Protocol::Telnet,
        "rdp" => Protocol::RDP,
        _ => return Json(serde_json::json!({ "ok": false, "message": "Protocole inconnu" })),
    };
    let mut noeud = NodeInfo::connexion(d.hote.trim());
    noeud.protocol = protocole;
    noeud.hostname = d.hote.trim().to_string();
    noeud.port = if d.port > 0 { i32::from(d.port) } else { i32::from(protocole.default_port()) };
    noeud.username = d.utilisateur;
    noeud.domain = d.domaine;
    noeud.password = d.mot_de_passe;
    let mut modele = etat.modele.lock().expect("modèle");
    if !d.identifiant.is_empty() {
        let Some(item) = modele.identifiants.iter().find(|i| i.nom.eq_ignore_ascii_case(&d.identifiant))
        else {
            return Json(serde_json::json!({ "ok": false, "message": "Identifiant introuvable" }));
        };
        noeud.username = item.utilisateur.clone();
        noeud.domain = item.domaine.clone();
        noeud.password = item.mot_de_passe.clone();
    }
    match modele.connexion_rapide(noeud) {
        Ok(id) => {
            let mut json = serde_json::to_value(NoeudJson::de_noeud(&modele.rapides[&id])).unwrap_or_default();
            // Le mot de passe ne repart pas vers la page.
            json["mot_de_passe"] = serde_json::json!("");
            Json(serde_json::json!({ "ok": true, "noeud": json }))
        }
        Err(message) => Json(serde_json::json!({ "ok": false, "message": message })),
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

/// `GET /api/identifiants` — identifiants du coffre, sans les mots de passe.
pub async fn identifiants(State(etat): State<Arc<Etat>>) -> Json<serde_json::Value> {
    let modele = etat.modele.lock().expect("modèle");
    Json(serde_json::json!({ "identifiants": modele.fiches_identifiants() }))
}

/// Applique une modification des identifiants puis la pousse à la synchro.
fn changer_identifiants(
    etat: &Etat,
    action: impl FnOnce(&mut crate::modele::Modele) -> Result<(), String>,
) -> Json<ReponseOk> {
    let mut modele = etat.modele.lock().expect("modèle");
    if let Err(message) = action(&mut modele) {
        return erreur(message);
    }
    drop(modele);
    etat.sync.pousser();
    ok()
}

/// `POST /api/identifiants` — crée ou modifie un identifiant.
pub async fn identifiant_enregistrer(
    State(etat): State<Arc<Etat>>,
    Json(saisie): Json<crate::identifiants::SaisieIdentifiant>,
) -> Json<ReponseOk> {
    changer_identifiants(&etat, |m| m.enregistrer_identifiant(saisie))
}

/// Désigne un identifiant par son nom.
#[derive(Deserialize)]
pub struct NomIdentifiant {
    pub nom: String,
}

/// `POST /api/identifiants/supprimer`.
pub async fn identifiant_supprimer(
    State(etat): State<Arc<Etat>>,
    Json(d): Json<NomIdentifiant>,
) -> Json<ReponseOk> {
    changer_identifiants(&etat, |m| m.supprimer_identifiant(&d.nom))
}

/// `POST /api/identifiants/secret` — le mot de passe, à la demande seulement.
pub async fn identifiant_secret(
    State(etat): State<Arc<Etat>>,
    Json(d): Json<NomIdentifiant>,
) -> Json<serde_json::Value> {
    let modele = etat.modele.lock().expect("modèle");
    match modele.secret_identifiant(&d.nom) {
        Some(secret) => Json(serde_json::json!({ "ok": true, "mot_de_passe": secret })),
        None => Json(serde_json::json!({ "ok": false, "message": "Identifiant introuvable" })),
    }
}
