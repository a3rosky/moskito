//! Synchronisation multi-machines côté serveur web.
//!
//! Reprend le `SyncWorker` de l'application egui : un thread dédié pilote le
//! [`moskito_sync::SyncEngine`] (client `ureq` synchrone) et journalise les
//! changements (poussés / importés, avec dates) affichés par le panneau
//! « détail des synchronisations » de l'interface.

use std::sync::mpsc as std_mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use moskito_core::options::{AppOptions, SyncModeOption};
use moskito_sync::transport::HttpSyncTransport;
use moskito_sync::{Blob, SyncBlobSpec, SyncEngine, SyncMode, SyncReport, SharedSecret};
use serde::Serialize;

/// Un changement journalisé (panneau détail).
#[derive(Debug, Clone, Serialize)]
pub struct Changement {
    /// Sens : « pousse » ou « importe ».
    pub sens: String,
    /// Fichier concerné (connections, vault, options).
    pub fichier: String,
    /// Résumé lisible.
    pub resume: String,
    /// Date/heure ISO (UTC).
    pub date: String,
}

/// État courant de la synchronisation, renvoyé à l'UI.
#[derive(Debug, Clone, Serialize)]
pub struct EtatSync {
    /// Mode (« Off », « Server », « Folder »).
    pub mode: String,
    /// Vrai si la synchronisation est active.
    pub actif: bool,
    /// Date/heure ISO du dernier passage.
    pub dernier_passage: Option<String>,
    /// Message de statut.
    pub message: String,
    /// Derniers changements (les plus récents d'abord).
    pub changements: Vec<Changement>,
    /// Le serveur est revenu en arrière : rien n'est échangé sans décision.
    pub recul: bool,
    /// Change quand le coffre est relu : la page doit redemander l'arbre.
    pub revision: u64,
}

/// Commande envoyée au worker.
enum CommandeSync {
    /// Un passage de poussée.
    Pousser,
    /// Un import de l'état distant.
    Importer,
    /// Renvoyer la version de ce poste (retour en arrière du serveur).
    Imposer,
    /// Arrêt du worker.
    Arret,
}

/// Handle du worker de synchronisation.
#[derive(Clone)]
pub struct WorkerSync {
    commandes: Arc<Mutex<Option<std_mpsc::Sender<CommandeSync>>>>,
    journal: Arc<Mutex<Vec<Changement>>>,
    etat: Arc<Mutex<EtatSync>>,
}

impl Default for WorkerSync {
    fn default() -> Self {
        Self::nouveau()
    }
}

impl WorkerSync {
    /// Crée le worker (sans moteur — il suit les options courantes).
    pub fn nouveau() -> Self {
        WorkerSync {
            commandes: Arc::new(Mutex::new(None)),
            journal: Arc::new(Mutex::new(Vec::new())),
            etat: Arc::new(Mutex::new(EtatSync {
                mode: "Off".to_string(),
                actif: false,
                dernier_passage: None,
                message: "Synchronisation désactivée".to_string(),
                changements: Vec::new(),
                recul: false,
                revision: 0,
            })),
        }
    }

    /// Instantané pour l'UI.
    pub fn etat(&self) -> EtatSync {
        let mut etat = self.etat.lock().map(|e| e.clone()).unwrap_or_else(|_| EtatSync {
            mode: "Off".to_string(),
            actif: false,
            dernier_passage: None,
            message: String::new(),
            changements: Vec::new(),
            recul: false,
            revision: 0,
        });
        etat.changements = self.journal.lock().map(|j| j.clone()).unwrap_or_default();
        etat
    }

    /// Demande un passage de poussée (non bloquant).
    pub fn pousser(&self) {
        self.envoyer(CommandeSync::Pousser);
    }

    /// Demande un import de l'état distant (non bloquant).
    pub fn importer(&self) {
        self.envoyer(CommandeSync::Importer);
    }

    /// Demande de renvoyer la version de ce poste (non bloquant).
    pub fn imposer(&self) {
        self.envoyer(CommandeSync::Imposer);
    }

    /// Vide le cache local de synchronisation (journal + état affiché).
    /// L'état des blobs (`sync-state.json`) reste en place : la resynchro
    /// suivante reprend sans perte.
    pub fn vider_cache(&self) {
        if let Ok(mut journal) = self.journal.lock() {
            journal.clear();
        }
        if let Ok(mut etat) = self.etat.lock() {
            etat.changements.clear();
            etat.dernier_passage = None;
            etat.message = "Cache de synchronisation vidé".to_string();
        }
    }

    fn envoyer(&self, commande: CommandeSync) {
        if let Ok(garde) = self.commandes.lock() {
            if let Some(canal) = garde.as_ref() {
                let _ = canal.send(commande);
            }
        }
    }

    /// (Re)démarre le worker avec les options courantes.
    ///
    /// Le mode « Dossier partagé » ne nécessite aucun worker : le coffre vit
    /// directement dans le dossier. Le mode « Serveur Moskito » synchronise
    /// l'unique blob `moskito.dat`, chiffré avec le mot de passe du coffre.
    pub fn demarrer(&self, options: &AppOptions, mot_de_passe: &str, coffre_vide: bool) {
        // Arrêt de l'éventuel worker précédent.
        self.envoyer(CommandeSync::Arret);
        let mode = match options.sync_mode {
            SyncModeOption::Off => SyncMode::Off,
            SyncModeOption::Server => SyncMode::Server,
            SyncModeOption::Folder => SyncMode::Folder,
        };
        // Dossier partagé : le fichier est déjà partagé, rien à piloter.
        if mode == SyncMode::Folder {
            let mut etat = self.etat.lock().expect("état synchro");
            etat.mode = "Folder".to_string();
            etat.actif = true;
            etat.message = "Coffre partagé directement dans le dossier".to_string();
            return;
        }
        {
            let mut etat = self.etat.lock().expect("état synchro");
            etat.mode = match options.sync_mode {
                SyncModeOption::Off => "Off".to_string(),
                SyncModeOption::Server => "Server".to_string(),
                SyncModeOption::Folder => "Folder".to_string(),
            };
            etat.actif = mode != SyncMode::Off;
            etat.message = if mode == SyncMode::Off {
                "Synchronisation désactivée".to_string()
            } else {
                "Synchronisation active".to_string()
            };
        }
        if mode == SyncMode::Off {
            return;
        }
        let (canal, recepteur) = std_mpsc::channel();
        *self.commandes.lock().expect("canal synchro") = Some(canal);

        let journal = self.journal.clone();
        let etat = self.etat.clone();
        let dossier = options.sync_folder.clone();
        let serveur = options.sync_server_url.clone();
        let jeton = options.sync_token.clone();
        let secret = mot_de_passe.to_string();
        let periode = options.sync_auto.then(|| periode(&options.sync_check_frequency));
        // Un coffre neuf, ou « importer au démarrage » : à la première
        // rencontre, le serveur l'emporte et n'est pas écrasé.
        let distant_prioritaire = options.sync_import_on_start || coffre_vide;
        let garder_conflits = options.sync_keep_conflict_backup;
        let config_dir = AppOptions::config_dir();
        let chemin_coffre = crate::modele::chemin_coffre(options);

        thread::Builder::new()
            .name("synchro".to_string())
            .spawn(move || {
                let secret = SharedSecret::new(Some(&secret));
                let chemin = chemin_coffre.clone();
                let transport = HttpSyncTransport::new(&serveur, &jeton);
                let mut moteur = SyncEngine::new(
                    SyncMode::Server,
                    transport,
                    etat_store(&config_dir, mode, &dossier, &serveur),
                    secret,
                );
                // Un seul blob : le coffre chiffré lui-même.
                moteur.add_blob(SyncBlobSpec::new("moskito", chemin));
                moteur.garder_les_conflits(garder_conflits);
                moteur.distant_prioritaire(distant_prioritaire);
                // Un passage et non un import forcé : une modification faite
                // hors ligne est poussée, pas remplacée par l'ancienne copie.
                if distant_prioritaire {
                    consigner(moteur.sync_once(), &journal, &etat, "importe");
                }
                boucle_worker(moteur, recepteur, periode, &journal, &etat);
            })
            .expect("thread de synchronisation");
    }
}

/// « Toutes les 30 s », « Toutes les 5 min »…
fn periode(choix: &str) -> Duration {
    let mut mots = choix.split_whitespace().skip_while(|m| m.parse::<u64>().is_err());
    let nombre: u64 = mots.next().and_then(|n| n.parse().ok()).unwrap_or(30);
    let unite = if mots.next() == Some("min") { 60 } else { 1 };
    Duration::from_secs((nombre * unite).max(5))
}

/// Magasin d'état par transport (`sync-state.json`).
fn etat_store(
    config_dir: &std::path::Path,
    mode: SyncMode,
    dossier: &str,
    serveur: &str,
) -> moskito_sync::SyncStateStore {
    let cle = match mode {
        SyncMode::Folder => format!("folder:{dossier}"),
        _ => format!("server:{serveur}"),
    };
    moskito_sync::SyncStateStore::new(config_dir.join("sync-state.json"), &cle)
}

/// Boucle du worker : traite les commandes reçues.
fn boucle_worker<T: moskito_sync::SyncTransport, K: moskito_sync::KeyProvider>(
    mut moteur: SyncEngine<T, K>,
    recepteur: std_mpsc::Receiver<CommandeSync>,
    periode: Option<Duration>,
    journal: &Arc<Mutex<Vec<Changement>>>,
    etat: &Arc<Mutex<EtatSync>>,
) {
    loop {
        // Sans périodicité (synchro manuelle), on attend une demande.
        let commande = match periode {
            Some(periode) => match recepteur.recv_timeout(periode) {
                Ok(commande) => commande,
                Err(std_mpsc::RecvTimeoutError::Timeout) => CommandeSync::Pousser,
                Err(std_mpsc::RecvTimeoutError::Disconnected) => break,
            },
            None => match recepteur.recv() {
                Ok(commande) => commande,
                Err(_) => break,
            },
        };
        match commande {
            CommandeSync::Arret => break,
            CommandeSync::Imposer => {
                let rapport = moteur.imposer_local();
                consigner(rapport, journal, etat, "pousse");
            }
            CommandeSync::Pousser => {
                let rapport = moteur.sync_once();
                consigner(rapport, journal, etat, "pousse");
            }
            CommandeSync::Importer => {
                let rapport = moteur.import_remote();
                consigner(rapport, journal, etat, "importe");
            }
        }
    }
}

/// Journalise un rapport de synchronisation.
fn consigner(
    rapport: Result<SyncReport, moskito_sync::SyncError>,
    journal: &Arc<Mutex<Vec<Changement>>>,
    etat: &Arc<Mutex<EtatSync>>,
    sens_defaut: &str,
) {
    let date = maintenant_iso();
    match rapport {
        Ok(rapport) => {
            let mut changements = Vec::new();
            for fichier in &rapport.pushed {
                changements.push(Changement {
                    sens: "pousse".to_string(),
                    fichier: fichier.clone(),
                    resume: "Poussé vers le support de synchronisation".to_string(),
                    date: date.clone(),
                });
            }
            for fichier in &rapport.applied {
                changements.push(Changement {
                    sens: "importe".to_string(),
                    fichier: fichier.clone(),
                    resume: "Importé depuis le support de synchronisation".to_string(),
                    date: date.clone(),
                });
            }
            for conflit in &rapport.conflicts {
                changements.push(Changement {
                    sens: "conflit".to_string(),
                    fichier: conflit.clone(),
                    resume: "Conflit — une copie de sécurité *.conflict a été conservée".to_string(),
                    date: date.clone(),
                });
            }
            if changements.is_empty() {
                changements.push(Changement {
                    sens: sens_defaut.to_string(),
                    fichier: "—".to_string(),
                    resume: rapport.message.clone(),
                    date: date.clone(),
                });
            }
            if let Ok(mut journal) = journal.lock() {
                journal.extend(changements.iter().cloned());
                let total = journal.len();
                if total > 50 {
                    journal.drain(0..total - 50);
                }
            }
            if let Ok(mut etat) = etat.lock() {
                etat.dernier_passage = Some(date);
                etat.recul = rapport.errors.iter().any(|e| e.contains("plus ancienne"));
                etat.message = rapport.message;
            }
        }
        Err(erreur) => {
            if let Ok(mut etat) = etat.lock() {
                etat.message = format!("Synchronisation : {erreur}");
            }
        }
    }
}

/// Date/heure courante au format ISO (UTC).
fn maintenant_iso() -> String {
    let secondes = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let jours = secondes.div_euclid(86_400);
    let reste = secondes.rem_euclid(86_400);
    let (annee, mois, jour) = civil_depuis_jours(jours);
    format!(
        "{annee:04}-{mois:02}-{jour:02}T{:02}:{:02}:{:02}Z",
        reste / 3600,
        (reste % 3600) / 60,
        reste % 60
    )
}

/// Conversion jours → date civile (algorithme de Howard Hinnant).
fn civil_depuis_jours(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

/// Inutilisé — documente le type `Blob` pour la doc générée.
#[allow(dead_code)]
fn _type_blob(_b: Blob) {}

#[cfg(test)]
mod tests_periode {
    #[test]
    fn la_frequence_choisie_est_lue() {
        assert_eq!(super::periode("Toutes les 15 s").as_secs(), 15);
        assert_eq!(super::periode("Toutes les 5 min").as_secs(), 300);
    }
}
