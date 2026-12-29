//! Représentation JSON des données envoyées à l'interface web.
//!
//! Le format suit le contrat de l'UI (`web/app.js`) : un nœud de l'arbre est
//! un objet `NoeudJson`, les paramètres étendus (propriétés avancées) sont la
//! map `params` — stockée telle quelle dans les attributs `extra` du format
//! confCons (aller-retour garanti, aucun champ XML inventé).

use crate::reglages;
use std::collections::BTreeMap;

use moskito_core::arbre;
use moskito_core::model::{NodeInfo, Protocol};
use serde::{Deserialize, Serialize};

/// Nœud de l'arbre (connexion ou dossier) sérialisé pour l'UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoeudJson {
    /// Identifiant unique (guid confCons).
    pub id: String,
    /// Nom affiché.
    pub nom: String,
    /// Vrai pour un dossier.
    pub dossier: bool,
    /// Protocole (`RDP`, `SSH`… — vide pour un dossier).
    pub protocole: String,
    /// Connexion web chiffrée (HTTPS).
    #[serde(default)]
    pub securise: bool,
    /// Hôte ou adresse IP.
    pub hote: String,
    /// Port TCP.
    pub port: i32,
    /// Utilisateur.
    pub utilisateur: String,
    /// Domaine (RDP).
    pub domaine: String,
    /// Mot de passe (en mémoire ; jamais écrit en clair dans la configuration).
    pub mot_de_passe: String,
    /// Nom de l'identifiant du coffre auquel le nœud renvoie (vide sinon).
    #[serde(default)]
    pub identifiant: String,
    /// Vrai si ses identifiants viennent d'un dossier.
    #[serde(default)]
    pub herite: bool,
    /// Ce que les dossiers lui donnent ou lui donneraient.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recu: Option<Recu>,
    /// Description.
    pub description: String,
    /// Dossier déplié dans l'arbre.
    pub deplie: bool,
    /// Paramètres étendus (propriétés avancées, libres).
    pub params: BTreeMap<String, String>,
    /// Enfants (dossiers et connexions).
    pub enfants: Vec<NoeudJson>,
}

impl NoeudJson {
    /// Convertit un nœud du modèle en JSON (récursif).
    pub fn de_noeud(noeud: &NodeInfo) -> Self {
        Self::depuis_chemin(&mut vec![noeud])
    }

    /// `chemin` : des ancêtres connus jusqu'au nœud (réglages hérités).
    pub fn depuis_chemin<'a>(chemin: &mut Vec<&'a NodeInfo>) -> Self {
        let noeud: &'a NodeInfo = chemin[chemin.len() - 1];
        let dossier = noeud.est_dossier();
        NoeudJson {
            id: noeud.id.clone(),
            nom: noeud.name.clone(),
            dossier,
            protocole: if dossier { String::new() } else { noeud.protocol.libelle().to_string() },
            securise: noeud.protocol == Protocol::HTTPS,
            hote: noeud.hostname.clone(),
            port: noeud.port,
            utilisateur: noeud.username.clone(),
            domaine: noeud.domain.clone(),
            mot_de_passe: noeud.password.clone(),
            identifiant: crate::identifiants::nom_reference(noeud),
            herite: false,
            recu: None,
            description: noeud.descr.clone(),
            deplie: noeud.expanded,
            params: if dossier {
                noeud.extra.iter().cloned().collect()
            } else {
                reglages::lire(chemin)
            },
            enfants: noeud
                .children
                .iter()
                .map(|enfant| {
                    chemin.push(enfant);
                    let json = NoeudJson::depuis_chemin(chemin);
                    chemin.pop();
                    json
                })
                .collect(),
        }
    }

    /// Applique les champs présents dans la charge utile au nœud du modèle.
    pub fn appliquer(&self, noeud: &mut NodeInfo) {
        if !self.nom.is_empty() {
            noeud.name = self.nom.clone();
        }
        noeud.hostname = self.hote.clone();
        noeud.port = self.port;
        noeud.username = self.utilisateur.clone();
        noeud.domain = self.domaine.clone();
        noeud.password = self.mot_de_passe.clone();
        noeud.descr = self.description.clone();
        appliquer_protocole(noeud, &self.protocole);
        if self.dossier {
            noeud.extra = self.params.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        } else {
            let appliques = reglages::ecrire(&[noeud], self.params.clone());
            *noeud = appliques;
        }
    }

    /// Construit un nouveau nœud (identifiants renouvelés, récursif) à partir
    /// du JSON — sert au collage d'un nœud copié/coupé.
    pub fn vers_noeud(&self) -> NodeInfo {
        let mut noeud = if self.dossier {
            NodeInfo::dossier(&self.nom)
        } else {
            NodeInfo::connexion(&self.nom)
        };
        noeud.id = arbre::nouvel_id();
        self.appliquer(&mut noeud);
        noeud.children = self.enfants.iter().map(NoeudJson::vers_noeud).collect();
        noeud
    }
}

/// Identifiants reçus d'un dossier (sans le mot de passe).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Recu {
    /// Dossier qui les fournit.
    pub dossier: String,
    /// Utilisateur.
    pub utilisateur: String,
    /// Domaine.
    pub domaine: String,
}

/// Applique un libellé de protocole à une connexion. Un libellé inchangé ne
/// touche à rien : SSH1 et HTTPS ne deviennent pas SSH2 et HTTP.
pub fn appliquer_protocole(noeud: &mut NodeInfo, libelle: &str) {
    if noeud.est_dossier() || libelle.trim().eq_ignore_ascii_case(noeud.protocol.libelle()) {
        return;
    }
    if let Some(protocole) = Protocol::depuis_libelle(libelle, noeud.port) {
        noeud.protocol = protocole;
    }
}

/// Réponse de `GET /api/etat`.
#[derive(Debug, Serialize)]
pub struct EtatJson {
    /// Version de l'application.
    pub version: String,
    /// Chemin du fichier de configuration (affiché avec « ~ »).
    pub chemin_config: String,
    /// Racine de l'arbre des connexions.
    pub arbre: NoeudJson,
    /// Options de l'application (format `options.json`).
    pub options: serde_json::Value,
    /// Vrai si la configuration a des modifications non enregistrées.
    pub modifie: bool,
    /// Vrai si le coffre est verrouillé (mot de passe demandé).
    pub verrouille: bool,
    /// Vrai si aucun coffre n'existe encore (création).
    pub premiere_fois: bool,
    /// Mode de stockage du coffre : « local » ou « dossier partagé ».
    pub mode_stockage: String,
    /// Vrai si le mot de passe est mémorisé sur ce poste (30 jours).
    pub memorise: bool,
    /// Vrai si le coffre ouvert est au format d'avant la 1.5.3.
    pub coffre_ancien: bool,
    /// Déverrouillage biométrique disponible (empreinte / Hello).
    pub bio: Option<serde_json::Value>,
    /// Message d'état éventuel (erreur de chargement…).
    pub message: Option<String>,
}

/// Réponse simple `{ ok, … }`.
#[derive(Debug, Serialize)]
pub struct ReponseOk {
    /// Succès.
    pub ok: bool,
    /// Message destiné à l'utilisateur.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Action attendue de l'UI (« mot_de_passe_identifiants »…).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
}

/// Corps de `POST /api/sessions`.
#[derive(Debug, Deserialize)]
pub struct DemandeSession {
    /// Identifiant du nœud à ouvrir.
    pub id_noeud: String,
}
