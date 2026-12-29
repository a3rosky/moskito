//! Modèle d'état du serveur web : **coffre unique** (`moskito.dat`),
//! configuration, options et enregistrement automatique.
//!
//! Conception « simple et efficace » :
//! - un seul fichier chiffré contient les connexions **et** les identifiants ;
//! - il vit **en local** (synchro désactivée) ou **dans le dossier partagé**
//!   (mode Dossier partagé) — il est alors partagé tel quel par les machines ;
//! - le mot de passe du coffre est demandé **à chaque ouverture** du programme ;
//! - tout mot de passe saisi dans une connexion vit dans le fichier chiffré :
//!   plus jamais ressaisi pour ouvrir une session.
//!
//! Migration : les anciens `connections.xml` + `vault.enc` sont importés
//! automatiquement au premier déverrouillage (copies conservées en `.bak`).

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use moskito_core::arbre;
use moskito_core::coffre::{Coffre, NOM_FICHIER};
use moskito_core::confcons;
use moskito_core::credential::{self, CredentialSource};
use moskito_core::model::{ConnectionTree, NodeInfo, Protocol, MOT_DE_PASSE_DEFAUT};
use moskito_core::options::{shorten_path, AppOptions, SyncModeOption};
use moskito_core::vault::VaultItem;

use crate::dto::NoeudJson;

/// Résultat du déverrouillage du coffre.
pub enum SortieDeverrouillage {
    /// Coffre créé (première utilisation ou migration).
    Cree,
    /// Coffre existant déverrouillé.
    Deverrouille,
}

/// Modèle complet manipulé par l'API (protégé par un mutex).
pub struct Modele {
    /// Arbre des connexions (mots de passe inclus — le coffre est chiffré).
    pub arbre: ConnectionTree,
    /// Identifiants nommés (hérités des anciens coffres).
    pub identifiants: Vec<VaultItem>,
    /// Mot de passe du coffre (mémorisé après déverrouillage).
    pub mot_de_passe: String,
    /// Vrai tant que le coffre n'est pas ouvert.
    pub verrouille: bool,
    /// Vrai si aucun fichier n'existe encore (création proposée).
    pub premiere_fois: bool,
    /// Chemin du coffre (`moskito.dat` — local ou dossier partagé).
    pub chemin_fichier: PathBuf,
    /// Date du fichier sur disque lors du dernier chargement/écriture.
    pub dernier_chargement: Option<SystemTime>,
    /// Vrai si des modifications ne sont pas encore écrites.
    pub modifie: bool,
    /// Dernier message destiné à l'utilisateur.
    pub message: String,
    /// Options de l'application (`options.json`, locales à la machine).
    pub options: AppOptions,
    /// Mots de passe saisis mais non enregistrés (réglage « mémoriser » coupé),
    /// gardés le temps de l'exécution.
    pub secrets: std::collections::HashMap<String, String>,
}

impl Modele {
    /// Charge les options et localise le coffre (sans le déverrouiller).
    pub fn charger() -> Self {
        let options = AppOptions::load();
        let chemin_fichier = chemin_coffre(&options);
        let existe = chemin_fichier.exists();
        // Le fichier unique n'existe pas encore : le bouton propose la création
        // (une ancienne configuration est alors importée automatiquement).
        let premiere_fois = !existe;
        let message = if existe || chemin_legacy().exists() {
            String::new()
        } else {
            "Première utilisation : créez le mot de passe du coffre.".to_string()
        };
        let mut modele = Modele {
            arbre: ConnectionTree::nouveau(),
            identifiants: Vec::new(),
            mot_de_passe: String::new(),
            verrouille: true,
            premiere_fois,
            chemin_fichier,
            dernier_chargement: None,
            modifie: false,
            message,
            options,
            secrets: Default::default(),
        };
        // Mémorisation encore valide : le coffre s'ouvre tout seul.
        if let Some(mdp) = souvenir_valide() {
            let _ = modele.deverrouiller(&mdp);
        }
        modele
    }

    /// Chemin du coffre affiché (« ~ » pour le répertoire personnel).
    pub fn chemin_affiche(&self) -> String {
        shorten_path(&self.chemin_fichier.to_string_lossy())
    }

    /// Ouvre (ou crée) le coffre avec le mot de passe donné.
    pub fn deverrouiller(&mut self, mot_de_passe: &str) -> Result<SortieDeverrouillage, String> {
        if mot_de_passe.is_empty() {
            return Err("Le mot de passe ne peut pas être vide".to_string());
        }
        if self.chemin_fichier.exists() {
            let contenu = std::fs::read_to_string(&self.chemin_fichier)
                .map_err(|e| format!("Coffre illisible : {e}"))?;
            let coffre = Coffre::dechiffrer(&contenu, mot_de_passe)
                .map_err(|_| "Mot de passe incorrect".to_string())?;
            self.arbre = coffre.arbre;
            self.identifiants = coffre.identifiants;
            self.mot_de_passe = mot_de_passe.to_string();
            self.verrouille = false;
            self.modifie = false;
            self.dernier_chargement = date_fichier(&self.chemin_fichier);
            self.message = format!("Coffre ouvert : {}", self.chemin_affiche());
            Ok(SortieDeverrouillage::Deverrouille)
        } else {
            // Première utilisation : migration de l'ancienne configuration
            // puis création du coffre.
            self.arbre = ConnectionTree::nouveau();
            self.identifiants = Vec::new();
            let migre = self.migrer_legacy();
            self.arbre.mot_de_passe_maitre = mot_de_passe.to_string();
            self.mot_de_passe = mot_de_passe.to_string();
            self.verrouille = false;
            self.modifie = true;
            match self.enregistrer() {
                Ok(()) => {
                    self.message = if migre {
                        "Ancienne configuration importée dans le coffre.".to_string()
                    } else {
                        format!("Coffre créé : {}", self.chemin_affiche())
                    };
                    Ok(SortieDeverrouillage::Cree)
                }
                Err(erreur) => Err(erreur),
            }
        }
    }

    /// Importe les anciens fichiers (`connections.xml` + `vault.enc`) s'ils
    /// existent à côté du coffre. Renvoie vrai si une migration a eu lieu.
    fn migrer_legacy(&mut self) -> bool {
        let legacy = chemin_legacy();
        if !legacy.exists() {
            return false;
        }
        let contenu = std::fs::read_to_string(&legacy).unwrap_or_default();
        if contenu.trim().is_empty() {
            return false;
        }
        let Ok(mut arbre) = confcons::lire(&contenu, MOT_DE_PASSE_DEFAUT) else {
            return false; // fichier protégé par un autre mot de passe : on n'y touche pas
        };
        // Résolution des anciennes références de coffre (`vault:<nom>`) en
        // mots de passe en clair : tout vit désormais dans le fichier unique.
        let items = charger_legacy_items();
        resoudre_references(&mut arbre.racine, &items);
        arbre.mot_de_passe_maitre = self.mot_de_passe.clone();
        self.arbre = arbre;
        // Les anciens fichiers sont conservés en copie de sécurité.
        let _ = std::fs::rename(&legacy, legacy.with_extension("xml.bak"));
        let vault = AppOptions::vault_path();
        if vault.exists() {
            let _ = std::fs::rename(&vault, vault.with_extension("enc.bak"));
        }
        true
    }

    /// Écrit le coffre chiffré sur disque (avec gestion des conflits).
    pub fn enregistrer(&mut self) -> Result<(), String> {
        if self.verrouille {
            return Err("Le coffre est verrouillé".to_string());
        }
        // Fichier modifié par une autre machine depuis notre lecture :
        // on conserve sa version en *.conflict avant d'écrire.
        if let Some(disque) = date_fichier(&self.chemin_fichier) {
            if self.dernier_chargement != Some(disque) {
                let secours = self.chemin_fichier.with_file_name(format!(
                    "{NOM_FICHIER}.conflict-{}",
                    horodatage_compact()
                ));
                let _ = std::fs::copy(&self.chemin_fichier, &secours);
            }
        }
        let mut coffre = Coffre {
            arbre: self.arbre.clone(),
            identifiants: self.identifiants.clone(),
        };
        let contenu = coffre
            .chiffrer(&self.mot_de_passe)
            .map_err(|e| format!("Chiffrement impossible : {e}"))?;
        if let Some(parent) = self.chemin_fichier.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        ecrire_atomique(&self.chemin_fichier, contenu.as_bytes())
            .map_err(|e| format!("Écriture impossible : {e}"))?;
        if self.options.backup_on_save {
            if let Err(e) = crate::sauvegarde::copier(&self.chemin_fichier, &self.options) {
                tracing::warn!("copie de sauvegarde impossible : {e}");
            }
        }
        self.modifie = false;
        self.dernier_chargement = date_fichier(&self.chemin_fichier);
        self.message = format!("Coffre enregistré : {}", self.chemin_affiche());
        Ok(())
    }

    /// Vrai si le fichier a été réécrit depuis notre dernière lecture.
    pub fn change_sur_le_disque(&self) -> bool {
        date_fichier(&self.chemin_fichier).is_some_and(|d| Some(d) != self.dernier_chargement)
    }

    /// Recharge le coffre depuis le disque (import d'une modification externe).
    pub fn recharger(&mut self) -> Result<(), String> {
        if self.verrouille {
            return Err("Le coffre est verrouillé".to_string());
        }
        let contenu = std::fs::read_to_string(&self.chemin_fichier)
            .map_err(|e| format!("Coffre illisible : {e}"))?;
        let coffre = Coffre::dechiffrer(&contenu, &self.mot_de_passe)
            .map_err(|_| "Mot de passe incorrect".to_string())?;
        self.arbre = coffre.arbre;
        self.identifiants = coffre.identifiants;
        self.modifie = false;
        self.dernier_chargement = date_fichier(&self.chemin_fichier);
        self.message = "Coffre rechargé depuis le disque.".to_string();
        Ok(())
    }

    /// Charge un **autre** coffre depuis son contenu chiffré (Fichier >
    /// Ouvrir un fichier…) et remplace la configuration courante.
    pub fn ouvrir_contenu(&mut self, contenu: &str, mot_de_passe: &str) -> Result<String, String> {
        if mot_de_passe.is_empty() {
            return Err("Le mot de passe ne peut pas être vide".to_string());
        }
        let coffre = Coffre::dechiffrer(contenu, mot_de_passe)
            .map_err(|_| "Fichier illisible ou mot de passe incorrect".to_string())?;
        self.arbre = coffre.arbre;
        self.identifiants = coffre.identifiants;
        self.mot_de_passe = mot_de_passe.to_string();
        self.verrouille = false;
        self.premiere_fois = false;
        self.modifie = true;
        self.message = "Coffre chargé — il remplace la configuration courante.".to_string();
        Ok(self.message.clone())
    }

    /// Écrit une copie chiffrée du coffre vers un chemin libre
    /// (« Enregistrer sous… » / « Exporter ») — le coffre courant n'est pas
    /// déplacé. Le « ~ » est déplié en répertoire personnel.
    pub fn enregistrer_sous(&self, chemin: &str) -> Result<String, String> {
        if self.verrouille {
            return Err("Le coffre est verrouillé".to_string());
        }
        let chemin = chemin_explicite(chemin);
        let mut coffre = Coffre {
            arbre: self.arbre.clone(),
            identifiants: self.identifiants.clone(),
        };
        let contenu = coffre
            .chiffrer(&self.mot_de_passe)
            .map_err(|e| format!("Chiffrement impossible : {e}"))?;
        if let Some(parent) = chemin.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        ecrire_atomique(&chemin, contenu.as_bytes())
            .map_err(|e| format!("Écriture impossible : {e}"))?;
        Ok(format!(
            "Copie chiffrée écrite : {}",
            shorten_path(&chemin.to_string_lossy())
        ))
    }

    /// Exporte les connexions vers un fichier `confCons.xml`. Avec un mot de
    /// passe, les secrets sont gardés et le fichier chiffré ; sans, aucun
    /// secret n'est écrit.
    pub fn exporter(&self, chemin: &str, mot_de_passe: Option<&str>) -> Result<String, String> {
        if self.verrouille {
            return Err("Le coffre est verrouillé".to_string());
        }
        let chemin = chemin_explicite(chemin);
        if chemin == self.chemin_fichier {
            return Err("Ce chemin est celui du coffre : choisissez un autre fichier".to_string());
        }
        let contenu =
            moskito_core::echange::exporter(&self.arbre, &self.identifiants, mot_de_passe)
                .map_err(|e| format!("Export impossible : {e}"))?;
        if let Some(parent) = chemin.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        ecrire_atomique(&chemin, contenu.as_bytes())
            .map_err(|e| format!("Écriture impossible : {e}"))?;
        let nature = if mot_de_passe.is_some() {
            "Export chiffré écrit"
        } else {
            "Export sans mot de passe écrit"
        };
        Ok(format!("{nature} : {}", shorten_path(&chemin.to_string_lossy())))
    }

    /// Ajoute les connexions d'un fichier `confCons.xml` (`parent_id` vide =
    /// racine) sans remplacer l'existant.
    pub fn importer_confcons(
        &mut self,
        contenu: &str,
        mot_de_passe: &str,
        parent_id: Option<&str>,
    ) -> Result<usize, moskito_core::error::CoreError> {
        use moskito_core::error::CoreError;
        if self.verrouille {
            return Err(CoreError::Coffre("le coffre est verrouillé".to_string()));
        }
        let racine_id = self.arbre.racine.id.clone();
        let cible_id = parent_id
            .filter(|p| !p.trim().is_empty())
            .unwrap_or(&racine_id);
        let cible = arbre::trouver_noeud_mut(&mut self.arbre.racine, cible_id)
            .filter(|n| n.est_dossier() || n.id == racine_id)
            .ok_or_else(|| CoreError::Coffre("dossier parent introuvable".to_string()))?;
        let deja = cible.children.len();
        let nombre = moskito_core::echange::importer(cible, contenu, mot_de_passe)?;
        cible.children[deja..].iter_mut().for_each(crate::reglages::figer_redirections);
        self.modifie = true;
        Ok(nombre)
    }

    /// Importe un export CSV (Remote Desktop Manager / mRemoteNG) dans un
    /// dossier (`parent_id` vide = racine).
    pub fn importer_csv(
        &mut self,
        contenu: &str,
        parent_id: Option<&str>,
    ) -> Result<moskito_core::csv::ImportResult, String> {
        if self.verrouille {
            return Err("Le coffre est verrouillé".to_string());
        }
        let racine_id = self.arbre.racine.id.clone();
        let cible_id = parent_id
            .filter(|p| !p.trim().is_empty())
            .unwrap_or(&racine_id);
        let Some(cible) = arbre::trouver_noeud_mut(&mut self.arbre.racine, cible_id) else {
            return Err("Dossier parent introuvable".to_string());
        };
        let resultat = moskito_core::csv::importer_dans(cible, contenu)
            .map_err(|e| format!("Import CSV impossible : {e}"))?;
        self.modifie = true;
        Ok(resultat)
    }

    /// Réinitialise les réglages aux valeurs d'usine — les connexions (dans le
    /// coffre) sont conservées. L'emplacement du coffre est gardé tel quel pour
    /// ne jamais « perdre » le fichier.
    pub fn reinitialiser_options(&mut self) {
        let mode = self.options.sync_mode;
        let dossier = self.options.sync_folder.clone();
        let coffre = self.options.vault_path.clone();
        self.options = AppOptions::default();
        self.options.vault_path = coffre;
        self.options.sync_mode = mode;
        self.options.sync_folder = dossier;
        self.options.save();
        self.message = "Réglages réinitialisés (emplacement du coffre conservé).".to_string();
    }

    /// Vrai si le fichier a changé sur disque depuis notre lecture.
    pub fn modifie_externe(&self) -> bool {
        match (date_fichier(&self.chemin_fichier), self.dernier_chargement) {
            (Some(disque), Some(notre)) => disque != notre,
            (Some(_), None) => true,
            _ => false,
        }
    }

    /// Trouve un nœud par identifiant.
    pub fn noeud(&self, id: &str) -> Option<&NodeInfo> {
        arbre::trouver_noeud(&self.arbre.racine, id)
    }

    /// Trouve un nœud par identifiant (mutable).
    pub fn noeud_mut(&mut self, id: &str) -> Option<&mut NodeInfo> {
        arbre::trouver_noeud_mut(&mut self.arbre.racine, id)
    }

    /// Réglages d'une connexion, héritage compris.
    pub fn reglages(&self, id: &str) -> std::collections::BTreeMap<String, String> {
        arbre::trouver_chemin(&self.arbre.racine, id)
            .map(|chemin| crate::reglages::lire(&chemin))
            .unwrap_or_default()
    }

    /// Applique les réglages renvoyés par l'interface.
    pub fn appliquer_reglages(
        &mut self,
        id: &str,
        params: std::collections::BTreeMap<String, String>,
    ) {
        let Some(chemin) = arbre::trouver_chemin(&self.arbre.racine, id) else {
            return;
        };
        // Un dossier s'écrit comme une connexion : ses attributs natifs sont
        // ceux que ses connexions héritent.
        let nouveau = crate::reglages::ecrire(&chemin, params);
        if let Some(noeud) = arbre::trouver_noeud_mut(&mut self.arbre.racine, id) {
            *noeud = nouveau;
            self.modifie = true;
        }
    }

    /// Connexion SSH désignée comme tunnel par la connexion `pour`.
    pub fn tunnel_par_nom(&self, nom: &str, pour: &str) -> Result<ConfigTunnel, String> {
        fn chercher<'a>(n: &'a NodeInfo, nom: &str) -> Option<&'a NodeInfo> {
            if !n.est_dossier() && n.name.eq_ignore_ascii_case(nom) {
                return Some(n);
            }
            n.children.iter().find_map(|e| chercher(e, nom))
        }
        let noeud = chercher(&self.arbre.racine, nom.trim())
            .ok_or_else(|| format!("Connexion tunnel introuvable : {nom}"))?;
        if noeud.id == pour {
            return Err("Une connexion ne peut pas être son propre tunnel".to_string());
        }
        let connexion = self.connexion_pour(&noeud.id)?;
        if !matches!(connexion.protocole, Protocol::SSH1 | Protocol::SSH2) {
            return Err(format!("La connexion tunnel « {nom} » n'est pas une connexion SSH"));
        }
        let clef = noeud
            .extra
            .iter()
            .find(|(k, v)| k == "Ssh.Clef" && !v.trim().is_empty())
            .map(|(_, v)| PathBuf::from(v));
        let cle_serveur = noeud
            .extra
            .iter()
            .find(|(k, _)| k == crate::cles::REGLAGE_SERVEUR)
            .map(|(_, v)| v.clone());
        Ok(ConfigTunnel { connexion, clef, cle_serveur })
    }

    /// Applique une mise à jour partielle envoyée par l'UI.
    pub fn mettre_a_jour(&mut self, maj: &NoeudJson) -> Result<(), String> {
        let Some(noeud) = arbre::trouver_noeud_mut(&mut self.arbre.racine, &maj.id) else {
            return Err(format!("Nœud introuvable : {}", maj.id));
        };
        maj.appliquer(noeud);
        self.modifie = true;
        Ok(())
    }

    /// Verrouille le coffre : les modifications sont écrites, puis les
    /// connexions et le mot de passe quittent la mémoire.
    pub fn verrouiller_coffre(&mut self) -> Result<(), String> {
        if self.verrouille {
            return Ok(());
        }
        if self.modifie {
            self.enregistrer()?;
        }
        self.arbre = ConnectionTree::nouveau();
        self.identifiants.clear();
        self.mot_de_passe.clear();
        self.secrets.clear();
        self.verrouille = true;
        self.message = "Coffre verrouillé après inactivité.".to_string();
        Ok(())
    }

    /// Identifiants effectifs d'une connexion (héritage dossier → connexion,
    /// puis référence `vault:<nom>` éventuelle).
    pub fn identifiants_pour(&self, id: &str) -> Result<Identifiants, String> {
        let chemin = arbre::trouver_chemin(&self.arbre.racine, id)
            .ok_or_else(|| format!("Nœud introuvable : {id}"))?;
        let noeud = chemin.last().copied().unwrap();
        if noeud.est_dossier() {
            return Err("Ce nœud est un dossier".to_string());
        }
        let mut utilisateur =
            NodeInfo::valeur_effective(&chemin, |n| n.username.as_str(), |h| h.username)
                .to_string();
        let mut domaine =
            NodeInfo::valeur_effective(&chemin, |n| n.domain.as_str(), |h| h.domain).to_string();
        let mut mot_de_passe =
            NodeInfo::valeur_effective(&chemin, |n| n.password.as_str(), |h| h.password)
                .to_string();
        // Champ laissé vide : repris du dossier, si le réglage le permet.
        if self.options.inherit_folder_credentials {
            let dossiers = dossiers_qui_transmettent(&chemin);
            let trouver = |champ: fn(&NodeInfo) -> &String| {
                dossiers.iter().map(|d| champ(d)).find(|v| !v.is_empty()).cloned()
            };
            if utilisateur.is_empty() {
                utilisateur = trouver(|n| &n.username).unwrap_or_default();
            }
            if domaine.is_empty() {
                domaine = trouver(|n| &n.domain).unwrap_or_default();
            }
            if mot_de_passe.is_empty() {
                mot_de_passe = trouver(|n| &n.password).unwrap_or_default();
            }
        }
        if let Some(secret) = self.secrets.get(id) {
            mot_de_passe = secret.clone();
        }
        let reference = NodeInfo::valeur_effective(
            &chemin,
            |n| n.moskito_credential.as_str(),
            |h| h.password,
        )
        .to_string();
        if let CredentialSource::Vault(nom) = credential::source_de(&reference) {
            if mot_de_passe.is_empty() {
                if let Some(item) = self.identifiants.iter().find(|i| i.nom.eq_ignore_ascii_case(&nom)) {
                    mot_de_passe = item.mot_de_passe.clone();
                }
            }
        }
        Ok(Identifiants {
            utilisateur,
            domaine,
            mot_de_passe,
        })
    }

    /// Connexion effective (héritage compris) prête à être ouverte.
    pub fn connexion_pour(&self, id: &str) -> Result<ConnexionEffective, String> {
        let chemin = arbre::trouver_chemin(&self.arbre.racine, id)
            .ok_or_else(|| format!("Nœud introuvable : {id}"))?;
        let noeud = chemin.last().copied().unwrap();
        let identifiants = self.identifiants_pour(id)?;
        let port = NodeInfo::valeur_effective(&chemin, |n| n.port, |h| h.port);
        let protocole = NodeInfo::valeur_effective(&chemin, |n| n.protocol, |h| h.protocol);
        Ok(ConnexionEffective {
            id: noeud.id.clone(),
            nom: noeud.name.clone(),
            hote: noeud.hostname.clone(),
            port,
            protocole,
            identifiants,
        })
    }
}

/// Dossiers dont une connexion peut reprendre les identifiants, du plus proche
/// au plus éloigné, selon les réglages « Héritage » de chaque dossier.
fn dossiers_qui_transmettent<'a>(chemin: &[&'a NodeInfo]) -> Vec<&'a NodeInfo> {
    let coupe = |n: &NodeInfo, cle: &str| n.extra.iter().any(|(k, v)| k == cle && v == "false");
    let mut retenus = Vec::new();
    // chemin : racine, dossiers…, connexion.
    for (rang, dossier) in chemin.iter().rev().skip(1).enumerate() {
        let cle = if rang == 0 {
            "Dossier.TransmetConnexions"
        } else {
            "Dossier.TransmetSousDossiers"
        };
        if !coupe(dossier, cle) {
            retenus.push(*dossier);
        }
        if coupe(dossier, "Dossier.HeriteParent") {
            break;
        }
    }
    retenus
}

/// Identifiants résolus d'une connexion.
pub struct Identifiants {
    /// Utilisateur.
    pub utilisateur: String,
    /// Domaine (RDP).
    pub domaine: String,
    /// Mot de passe.
    pub mot_de_passe: String,
}

/// Connexion résolue prête à être ouverte.
pub struct ConnexionEffective {
    /// Identifiant du nœud.
    pub id: String,
    /// Nom de la connexion.
    pub nom: String,
    /// Hôte.
    pub hote: String,
    /// Port TCP.
    pub port: i32,
    /// Protocole.
    pub protocole: Protocol,
    /// Identifiants résolus (héritage + coffre).
    pub identifiants: Identifiants,
}

/// Connexion SSH servant de tunnel à une autre.
pub struct ConfigTunnel {
    /// Connexion SSH résolue.
    pub connexion: ConnexionEffective,
    /// Clé privée de cette connexion, le cas échéant.
    pub clef: Option<PathBuf>,
    /// Clé de serveur enregistrée avec cette connexion.
    pub cle_serveur: Option<String>,
}

/// Chemin du coffre : dossier partagé si la synchro y est configurée, sinon
/// le répertoire de configuration local.
pub fn chemin_coffre(options: &AppOptions) -> PathBuf {
    if options.sync_mode == SyncModeOption::Folder && !options.sync_folder.trim().is_empty() {
        PathBuf::from(options.sync_folder.trim()).join(NOM_FICHIER)
    } else if !options.vault_path.trim().is_empty() {
        chemin_explicite(&options.vault_path)
    } else {
        AppOptions::config_dir().join(NOM_FICHIER)
    }
}

/// Déplie le « ~ » initial en répertoire personnel (`HOME`, sinon
/// `USERPROFILE`) — l'inverse de `shorten_path`.
pub fn chemin_explicite(chemin: &str) -> PathBuf {
    let chemin = chemin.trim();
    if chemin == "~" || chemin.starts_with("~/") || chemin.starts_with("~\\") {
        let maison = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_default();
        let reste = chemin[1..].trim_start_matches(['/', '\\']);
        return PathBuf::from(maison).join(reste);
    }
    PathBuf::from(chemin)
}

/// Ancien fichier de configuration (migration).
fn chemin_legacy() -> PathBuf {
    AppOptions::connections_path()
}

/** Durée de mémorisation du mot de passe sur ce poste. */
pub const DUREE_SOUVENIR_SECONDES: u64 = 30 * 24 * 3600;

/// Mémorisation du mot de passe dans le profil utilisateur (30 jours).
///
/// La mémorisation est **optionnelle** et demandée explicitement par
/// l'utilisateur. Le mot de passe est obscurci (jamais en clair) et assorti
/// d'une date d'expiration ; `oublier()` l'efface à tout moment.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct Souvenir {
    /// Date d'expiration (secondes depuis l'époque).
    pub expire: u64,
    /// Mot de passe obscurci (base64).
    pub mdp: String,
}

/// Fichier de mémorisation (profil utilisateur).
fn chemin_souvenir() -> PathBuf {
    AppOptions::config_dir().join("souvenir.json")
}

/// Fichier de déverrouillage biométrique (empreinte / Hello).
fn chemin_bio() -> PathBuf {
    AppOptions::config_dir().join("bio.json")
}

/// Obscurcit un secret (pas un chiffrement — contre la lecture accidentelle).
fn obscurcir(secret: &str) -> String {
    use std::fmt::Write;
    let mut sortie = String::with_capacity(secret.len() * 2);
    for (i, octet) in secret.as_bytes().iter().enumerate() {
        let _ = write!(sortie, "{:02x}", octet ^ [0x5A, 0x3C, 0xA7, 0x11][i % 4]);
    }
    sortie
}

/// Restitue un secret obscurci.
fn eclaircir(obscurci: &str) -> String {
    let octets: Vec<u8> = (0..obscurci.len())
        .step_by(2)
        .filter_map(|i| u8::from_str_radix(&obscurci[i..i + 2], 16).ok())
        .collect();
    let clair = octets
        .iter()
        .enumerate()
        .map(|(i, o)| o ^ [0x5A, 0x3C, 0xA7, 0x11][i % 4])
        .collect();
    // Le secret est de l'UTF-8 : le relire octet par octet abîmait les accents.
    String::from_utf8(clair).unwrap_or_default()
}

/// Écrit un fichier privé (lisible du seul utilisateur) sans jamais laisser de
/// version tronquée : fichier temporaire voisin, puis renommage.
fn ecrire_atomique(chemin: &Path, contenu: &[u8]) -> std::io::Result<()> {
    use std::io::Write;

    // Un lien symbolique est suivi, pas remplacé.
    let cible = std::fs::canonicalize(chemin).unwrap_or_else(|_| chemin.to_path_buf());
    let chemin = cible.as_path();
    let mut nom = chemin.file_name().unwrap_or_default().to_os_string();
    nom.push(format!(".{}.tmp", std::process::id()));
    let temporaire = chemin.with_file_name(nom);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let resultat = (|| {
        let mut fichier = options.open(&temporaire)?;
        // Un fichier existant garde ses droits (dossier partagé à plusieurs).
        if let Ok(existant) = std::fs::metadata(chemin) {
            fichier.set_permissions(existant.permissions())?;
        }
        fichier.write_all(contenu)?;
        fichier.sync_all()?;
        std::fs::rename(&temporaire, chemin)
    })();
    if resultat.is_err() {
        let _ = std::fs::remove_file(&temporaire);
    }
    resultat
}

/// Enregistre le mot de passe pour `DUREE_SOUVENIR_SECONDES` sur ce poste.
pub fn memoriser_mot_de_passe(mot_de_passe: &str) {
    let expire = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
        + DUREE_SOUVENIR_SECONDES;
    let souvenir = Souvenir {
        expire,
        mdp: obscurcir(mot_de_passe),
    };
    if let Ok(json) = serde_json::to_string(&souvenir) {
        if let Some(parent) = chemin_souvenir().parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = ecrire_atomique(&chemin_souvenir(), json.as_bytes());
    }
}

/// Renvoie le mot de passe mémorisé s'il est encore valide.
pub fn souvenir_valide() -> Option<String> {
    let contenu = std::fs::read_to_string(chemin_souvenir()).ok()?;
    let souvenir: Souvenir = serde_json::from_str(&contenu).ok()?;
    let maintenant = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if souvenir.expire > maintenant {
        Some(eclaircir(&souvenir.mdp))
    } else {
        None
    }
}

/// Efface toute mémorisation (mot de passe et déverrouillage biométrique).
pub fn oublier_memoire() {
    let _ = std::fs::remove_file(chemin_souvenir());
    let _ = std::fs::remove_file(chemin_bio());
}

/// Empreinte de déverrouillage biométrique stockée côté poste.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct StockageBio {
    /// Identifiant de la clé WebAuthn (base64).
    pub cred_id: String,
    /// Vecteur d'initialisation AES-GCM (base64).
    pub iv: String,
    /// Mot de passe chiffré par la clé biométrique (base64).
    pub blob: String,
}

/// Charge le déverrouillage biométrique s'il existe.
pub fn bio_chargee() -> Option<StockageBio> {
    let contenu = std::fs::read_to_string(chemin_bio()).ok()?;
    serde_json::from_str(&contenu).ok()
}

/// Enregistre le déverrouillage biométrique.
pub fn bio_enregistre(stockage: &StockageBio) {
    if let Ok(json) = serde_json::to_string(stockage) {
        if let Some(parent) = chemin_bio().parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = ecrire_atomique(&chemin_bio(), json.as_bytes());
    }
}

/// Remplace, dans tout le sous-arbre, les références `vault:<nom>` par le mot
/// de passe correspondant.
fn resoudre_references(noeud: &mut NodeInfo, items: &[VaultItem]) {
    if noeud.password.is_empty() {
        if let CredentialSource::Vault(nom) = credential::source_de(&noeud.moskito_credential) {
            if let Some(item) = items.iter().find(|i| i.nom.eq_ignore_ascii_case(&nom)) {
                noeud.password = item.mot_de_passe.clone();
                noeud.moskito_credential.clear();
            }
        }
    }
    for enfant in &mut noeud.children {
        resoudre_references(enfant, items);
    }
}

/// Ancien coffre `vault.enc` (migration).
fn charger_legacy_items() -> Vec<VaultItem> {
    let contenu = std::fs::read_to_string(AppOptions::vault_path()).unwrap_or_default();
    let mut coffre = moskito_core::vault::VaultStore::nouveau();
    if coffre.deverrouiller(&contenu, MOT_DE_PASSE_DEFAUT).is_err() {
        return Vec::new();
    }
    coffre.items().to_vec()
}

/// Date de modification d'un fichier.
fn date_fichier(chemin: &Path) -> Option<SystemTime> {
    std::fs::metadata(chemin).ok().and_then(|m| m.modified().ok())
}

/// Horodatage compact pour les copies de conflit.
fn horodatage_compact() -> String {
    let s = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{s}")
}

/// État global partagé entre les handlers.
pub struct Etat {
    /// Modèle (coffre, options).
    pub modele: Mutex<Modele>,
    /// Gestionnaire de sessions distantes.
    pub sessions: crate::sessions::GestionnaireSessions,
    /// Worker de synchronisation (mode Serveur Moskito).
    pub sync: crate::sync::WorkerSync,
    /// Version de l'application.
    pub version: String,
    /// Jeton d'accès de l'instance.
    pub jeton: String,
}

/// Modèle isolé (jamais écrit sur disque par ces tests).
#[cfg(test)]
pub(crate) fn modele_de_test() -> Modele {
    Modele {
        arbre: ConnectionTree::nouveau(),
        identifiants: Vec::new(),
        mot_de_passe: "D3mo-P@ss".to_string(),
        verrouille: false,
        premiere_fois: true,
        chemin_fichier: std::env::temp_dir().join("moskito-test-inexistant.dat"),
        dernier_chargement: None,
        modifie: false,
        message: String::new(),
        options: AppOptions {
            // Pas de copies de sauvegarde pendant les tests.
            backup_on_save: false,
            ..AppOptions::default()
        },
        secrets: Default::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::modele_de_test as modele_test;

    #[test]
    fn ouvrir_contenu_remplace_la_configuration() {
        let mut modele = modele_test();
        modele.arbre.racine.name = "Ancien".to_string();
        let mut source = modele_test();
        source.arbre.racine.name = "Nouveau".to_string();
        source.arbre.racine.children.push(NodeInfo::connexion("Demo"));
        let mut coffre = Coffre {
            arbre: source.arbre.clone(),
            identifiants: Vec::new(),
        };
        let contenu = coffre.chiffrer("D3mo-P@ss").expect("chiffrement");

        modele.ouvrir_contenu(&contenu, "D3mo-P@ss").expect("ouverture");
        assert_eq!(modele.arbre.racine.name, "Nouveau");
        assert_eq!(modele.arbre.racine.children.len(), 1);
        assert!(modele.modifie);
        assert!(!modele.verrouille);
    }

    #[test]
    fn ouvrir_contenu_mauvais_mot_de_passe_refuse() {
        let mut modele = modele_test();
        let mut source = modele_test();
        let mut coffre = Coffre {
            arbre: source.arbre.clone(),
            identifiants: Vec::new(),
        };
        let contenu = coffre.chiffrer("D3mo-P@ss").expect("chiffrement");
        assert!(source.ouvrir_contenu(&contenu, "autre").is_err());
        assert!(modele.ouvrir_contenu("n'importe quoi", "D3mo-P@ss").is_err());
    }

    #[test]
    fn enregistrer_sous_ecrit_une_copie_chargeable() {
        let mut modele = modele_test();
        modele.arbre.racine.children.push(NodeInfo::connexion("Demo"));
        let dossier = std::env::temp_dir().join(format!("moskito-test-{}", std::process::id()));
        let chemin = dossier.join("copie.dat");

        let message = modele
            .enregistrer_sous(&chemin.to_string_lossy())
            .expect("écriture");
        assert!(message.contains("copie"));
        assert!(chemin.exists());

        // La copie est un coffre valide, déchiffrable avec le même mot de passe.
        let contenu = std::fs::read_to_string(&chemin).expect("lecture");
        let copie = Coffre::dechiffrer(&contenu, "D3mo-P@ss").expect("déchiffrement");
        assert_eq!(copie.arbre.racine.children.len(), 1);
        let _ = std::fs::remove_dir_all(&dossier);
    }

    #[test]
    fn la_cle_ssh_acceptee_survit_a_l_enregistrement() {
        let mut modele = modele_test();
        let mut connexion = NodeInfo::connexion("SSH local");
        connexion.id = "n-ssh".to_string();
        modele.arbre.racine.children.push(connexion);
        let valeur = "127.0.0.1:22 ssh-ed25519 SHA256:demo";
        let params = [("Ssh.CleServeur".to_string(), valeur.to_string())].into();
        modele.appliquer_reglages("n-ssh", params);

        let mut coffre = Coffre { arbre: modele.arbre.clone(), identifiants: Vec::new() };
        let contenu = coffre.chiffrer("D3mo-P@ss").expect("chiffrement");
        let relu = Coffre::dechiffrer(&contenu, "D3mo-P@ss").expect("déchiffrement");
        let chemin = arbre::trouver_chemin(&relu.arbre.racine, "n-ssh").expect("nœud");
        assert_eq!(
            crate::reglages::lire(&chemin).get("Ssh.CleServeur").map(String::as_str),
            Some(valeur)
        );
    }

    #[test]
    fn importer_csv_dans_le_modele() {
        let mut modele = modele_test();
        let csv = "ConnectionType,Name,Group,Host,Port\n\
RDP,Demo RDP,LABO,127.0.0.1,3389\n\
SSH2,Demo SSH,,demo.example,22\n";
        let res = modele.importer_csv(csv, None).expect("import");
        assert_eq!(res.connection_count, 2);
        assert!(modele.modifie);
        let labo = modele
            .arbre
            .racine
            .children
            .iter()
            .find(|e| e.name == "LABO")
            .expect("LABO");
        assert!(labo.children.iter().any(|e| e.name == "Demo RDP"));
    }

    #[test]
    fn les_redirections_d_un_confcons_importe_sont_reprises() {
        use moskito_core::model::{RdpDiskDrives, RdpSounds};
        let mut source = modele_test().arbre.clone();
        let mut dossier = NodeInfo::dossier("Exemples");
        dossier.redirect_disk_drives = RdpDiskDrives::All;
        dossier.redirect_printers = true;
        dossier.redirect_ports = true;
        dossier.redirect_sound = RdpSounds::BringToThisComputer;
        // Connexion qui hérite tout du dossier.
        let mut heritiere = NodeInfo::connexion("Heritiere");
        heritiere.inheritance.redirect_disk_drives = true;
        heritiere.inheritance.redirect_printers = true;
        heritiere.inheritance.redirect_ports = true;
        heritiere.inheritance.redirect_sound = true;
        heritiere.inheritance.redirect_clipboard = true;
        // Connexion qui a ses propres choix.
        let mut propre = NodeInfo::connexion("Propre");
        propre.redirect_clipboard = true;
        propre.redirect_disk_drives = RdpDiskDrives::Custom;
        propre.redirect_disk_drives_custom = "C,D".to_string();
        dossier.children.push(heritiere);
        dossier.children.push(propre);
        source.racine.children.push(dossier);
        let fichier = moskito_core::echange::exporter(&source, &[], None).expect("export");

        let mut modele = modele_test();
        modele.importer_confcons(&fichier, "", None).expect("import");
        // Réglages généraux opposés à ceux du fichier : le fichier l'emporte.
        let options = moskito_core::options::AppOptions {
            rdp_clipboard: true,
            rdp_audio: false,
            ..Default::default()
        };
        let importe = modele.arbre.racine.children.last().expect("dossier");
        let reglages = |rang: usize| {
            crate::sessions::avec_defauts(modele.reglages(&importe.children[rang].id), &options)
        };

        let heritiere = reglages(0);
        assert_eq!(heritiere["Rdp.Redir.PressePapier"], "false");
        assert_eq!(heritiere["Rdp.Audio"], "Rediriger sur le poste");
        assert_eq!(heritiere["Rdp.Redir.Lecteurs"], "true");
        assert_eq!(heritiere["Rdp.Redir.Imprimantes"], "true");
        assert_eq!(heritiere["Rdp.Redir.PortsSerie"], "true");

        let propre = reglages(1);
        assert_eq!(propre["Rdp.Redir.PressePapier"], "true");
        assert_eq!(propre["Rdp.Audio"], "Ne pas rediriger");
        assert_eq!(propre["Rdp.Redir.Lecteurs"], "true");
        assert_eq!(propre["Rdp.Redir.Lettres"], "C,D");
        assert!(!propre.contains_key("Rdp.Redir.Imprimantes"));
    }

    #[test]
    fn une_redirection_importee_se_modifie_sur_le_dossier_et_la_connexion() {
        let mut modele = modele_test();
        let mut dossier = NodeInfo::dossier("Exemples");
        dossier.redirect_printers = true;
        let mut enfant = NodeInfo::connexion("Demo");
        enfant.inheritance.redirect_printers = true;
        let (id_dossier, id) = (dossier.id.clone(), enfant.id.clone());
        dossier.children.push(enfant);
        modele.arbre.racine.children.push(dossier);

        // Le dossier : décocher doit tenir, et la connexion qui en hérite suit.
        let mut params = modele.reglages(&id_dossier);
        params.insert("Rdp.Redir.Imprimantes".to_string(), "false".to_string());
        modele.appliquer_reglages(&id_dossier, params);
        assert_eq!(modele.reglages(&id_dossier)["Rdp.Redir.Imprimantes"], "false");
        assert_eq!(modele.reglages(&id)["Rdp.Redir.Imprimantes"], "false");
        assert!(!modele.noeud(&id_dossier).expect("dossier").redirect_printers);
        assert_eq!(modele.noeud(&id_dossier).expect("dossier").children.len(), 1);

        // La connexion : son choix va dans l'attribut natif, sans héritage.
        let mut params = modele.reglages(&id);
        params.insert("Rdp.Redir.Imprimantes".to_string(), "true".to_string());
        modele.appliquer_reglages(&id, params);
        let noeud = modele.noeud(&id).expect("connexion");
        assert!(noeud.redirect_printers && !noeud.inheritance.redirect_printers);
    }

    #[test]
    fn importer_csv_verrouille_refuse() {
        let mut modele = modele_test();
        modele.verrouille = true;
        assert!(modele.importer_csv("ConnectionType,Name\n", None).is_err());
    }

    #[test]
    fn chemin_explicite_deplie_le_tilde() {
        let maison = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_default();
        assert_eq!(
            chemin_explicite("~/Config/copie.dat"),
            PathBuf::from(&maison).join("Config/copie.dat")
        );
        assert_eq!(chemin_explicite("/tmp/absolu.dat"), PathBuf::from("/tmp/absolu.dat"));
    }

    #[test]
    fn reinitialiser_options_conserve_le_stockage() {
        // Redirige le répertoire de config vers un dossier temporaire pour ne
        // jamais écrire dans le profil réel pendant les tests.
        let dossier = std::env::temp_dir().join(format!("moskito-opt-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dossier);
        std::env::set_var("APPDATA", &dossier);

        let mut modele = modele_test();
        modele.options.theme = "Gaming Néon".to_string();
        modele.options.sync_mode = SyncModeOption::Folder;
        modele.options.sync_folder = "~/Partage".to_string();
        modele.reinitialiser_options();
        assert_eq!(modele.options.theme, AppOptions::default().theme);
        assert_eq!(modele.options.sync_mode, SyncModeOption::Folder);
        assert_eq!(modele.options.sync_folder, "~/Partage");

        std::env::remove_var("APPDATA");
        let _ = std::fs::remove_dir_all(&dossier);
    }

    /// Régression : un mot de passe mémorisé contenant des accents était relu
    /// abîmé, et le coffre ne s'ouvrait plus tout seul.
    #[test]
    fn mot_de_passe_memorise_avec_accents() {
        for secret in ["été-Noël-€", "D3mo-P@ss", ""] {
            assert_eq!(eclaircir(&obscurcir(secret)), secret);
        }
    }

    #[test]
    fn ecriture_atomique_remplace_et_reste_privee() {
        let dossier = std::env::temp_dir().join(format!("moskito-atom-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        let chemin = dossier.join("moskito.dat");
        ecrire_atomique(&chemin, b"un").unwrap();
        ecrire_atomique(&chemin, b"deux").unwrap();
        assert_eq!(std::fs::read(&chemin).unwrap(), b"deux");
        assert_eq!(std::fs::read_dir(&dossier).unwrap().count(), 1, "aucun temporaire restant");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&chemin).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dossier);
    }
}
