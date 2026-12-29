//! # moskito-webui — interface web de Moskito
//!
//! Serveur local de l'application **Moskito 1.2** : l'interface est une page
//! web (HTML/CSS/JS) **embarquée dans le binaire**, servie sur `127.0.0.1`
//! avec un port aléatoire et un jeton d'accès par instance, puis ouverte dans
//! une fenêtre native ou le navigateur. Aucune donnée ne sort de la machine.
//!
//! - [`serveur`] : routeur HTTP (statique, API REST, WebSocket) ;
//! - [`api`] : handlers REST (arbre, propriétés, options, synchro) ;
//! - [`sessions`] : sessions distantes (terminal SSH/Telnet via
//!   [`moskito_net`], bureau RDP via [`moskito_rdp`]) ;
//! - [`modele`] : configuration, coffre chiffré, enregistrement automatique ;
//! - [`sync`] : synchronisation multi-machines ([`moskito_sync`]) ;
//! - [`dto`] : représentation JSON des données.
//!
//! Règles du projet : aucun `unsafe`, commentaires en français, zéro donnée
//! réelle (fixtures de démonstration uniquement).

#![forbid(unsafe_code)]

pub mod cles;
pub mod api;
pub mod dto;
pub mod encodage;
mod fichiers;
pub mod identifiants;
mod journal;
mod memoire;
pub mod modele;
pub mod reglages;
pub mod sauvegarde;
pub mod serveur;
pub mod sessions;
pub mod sync;
pub mod telechargements;

use std::sync::Arc;

use uuid::Uuid;

/// Version de l'application (alignée sur le paquet).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Handle d'une instance lancée.
pub struct Instance {
    /// Adresse et port du serveur local.
    pub adresse: std::net::SocketAddr,
    /// Nom sous lequel ouvrir l'interface.
    pub hote: &'static str,
    /// Jeton d'accès (à placer dans l'URL de la fenêtre).
    pub jeton: String,
    /// État partagé avec le serveur.
    etat: Arc<modele::Etat>,
}

impl Instance {
    /// URL de l'interface (avec jeton).
    pub fn url(&self) -> String {
        format!("http://{}:{}/?token={}", self.hote, self.adresse.port(), self.jeton)
    }

    /// Accès de la fenêtre native à ce qu'elle doit connaître à tout moment.
    pub fn liaison(&self) -> Liaison {
        Liaison(self.etat.clone())
    }
}

/// Démarre le moteur web : charge la configuration puis lance le serveur.
///
/// `chemin_config` force un fichier de configuration (tests, démos) ;
/// par défaut, le fichier standard de l'utilisateur est utilisé.
pub async fn lancer(chemin_config: Option<std::path::PathBuf>) -> Result<Instance, String> {
    let mut modele = modele::Modele::charger();
    if let Some(chemin) = chemin_config {
        modele.chemin_fichier = chemin;
    }
    journal::regler(&modele.options);
    tracing::info!("Moskito {VERSION} démarré");
    let jeton = Uuid::new_v4().simple().to_string();
    // La synchro démarre au déverrouillage du coffre (son mot de passe est la
    // clé de chiffrement de l'unique blob synchronisé).
    let sync = sync::WorkerSync::nouveau();
    let sessions = sessions::GestionnaireSessions::nouveau();
    let drapeau = modele.drapeau.clone();
    let etat = Arc::new(modele::Etat {
        drapeau,
        fichiers: Default::default(),
        modele: std::sync::Mutex::new(modele),
        sessions,
        sync,
        version: VERSION.to_string(),
        jeton: jeton.clone(),
    });
    // Enregistrement automatique : 2 s après toute modification (comportement
    // validé — « sauvegarde la configuration à chaque modification »).
    let etat_autosave = etat.clone();
    tokio::spawn(async move {
        loop {
            let delai = {
                let modele = etat_autosave.modele.lock().expect("modèle");
                delai_enregistrement(&modele.options.auto_save_interval)
            };
            tokio::time::sleep(delai).await;
            let resultat = {
                let mut modele = etat_autosave.modele.lock().expect("modèle");
                // Fichier changé par la synchronisation ou une autre machine :
                // relu tant qu'aucune modification locale n'attend.
                if !modele.verrouille && !modele.modifie && modele.change_sur_le_disque() {
                    if let Err(e) = modele.recharger() {
                        tracing::warn!("relecture du coffre impossible : {e}");
                    }
                }
                if modele.modifie && modele.options.auto_save {
                    Some(sans_bloquer(|| modele.enregistrer()))
                } else {
                    None
                }
            };
            if let Some(Ok(_)) = resultat {
                let auto = etat_autosave.modele.lock().expect("modèle").options.sync_auto;
                if auto {
                    etat_autosave.sync.pousser();
                }
            }
        }
    });

    let serveur = serveur::demarrer(etat.clone()).await?;
    Ok(Instance {
        adresse: serveur.adresse,
        hote: serveur.hote,
        jeton: serveur.jeton,
        etat,
    })
}

/// Lien entre la fenêtre native et l'application.
#[derive(Clone)]
pub struct Liaison(Arc<modele::Etat>);

impl Liaison {
    /// Écrit ce qui ne l'est pas encore (fermeture de la fenêtre, y compris
    /// quand l'enregistrement automatique est coupé).
    pub fn enregistrer_avant_fermeture(&self) {
        let mut modele = self.0.modele.lock().expect("modèle");
        if modele.modifie && !modele.verrouille {
            if let Err(erreur) = modele.enregistrer() {
                tracing::error!("enregistrement à la fermeture : {erreur}");
            }
        }
    }

    /// La session du poste vient d'être verrouillée : le coffre l'est aussi,
    /// sauf réglage contraire. Les sessions distantes continuent.
    pub fn verrouiller_avec_le_poste(&self) {
        let mut modele = self.0.modele.lock().expect("modèle");
        if modele.options.lock_with_session {
            if let Err(erreur) = modele.verrouiller_coffre() {
                tracing::error!("verrouillage avec le poste : {erreur}");
            }
        }
    }

    /// Réglage « Réduire dans la zone de notification ».
    pub fn reduire_en_zone(&self) -> bool {
        self.0.modele.lock().expect("modèle").options.minimize_to_tray
    }
}

/// Exécute un calcul lourd (chiffrement du coffre) sans retenir les sessions
/// servies par le même fil.
pub(crate) fn sans_bloquer<T>(travail: impl FnOnce() -> T) -> T {
    use tokio::runtime::{Handle, RuntimeFlavor};
    match Handle::try_current().map(|h| h.runtime_flavor()) {
        Ok(RuntimeFlavor::MultiThread) => tokio::task::block_in_place(travail),
        _ => travail(),
    }
}

/// « 2 s » → deux secondes.
fn delai_enregistrement(choix: &str) -> std::time::Duration {
    let secondes = choix.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(2);
    std::time::Duration::from_secs(secondes.clamp(1, 10))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_contient_le_jeton() {
        let instance = Instance {
            adresse: "127.0.0.1:8080".parse().expect("adresse"),
            hote: "127.0.0.1",
            jeton: "demo".to_string(),
            etat: Arc::new(modele::Etat {
                drapeau: Default::default(),
                fichiers: Default::default(),
                modele: std::sync::Mutex::new(modele::modele_de_test()),
                sessions: sessions::GestionnaireSessions::nouveau(),
                sync: sync::WorkerSync::nouveau(),
                version: "test".to_string(),
                jeton: "demo".to_string(),
            }),
        };
        assert_eq!(instance.url(), "http://127.0.0.1:8080/?token=demo");
    }

    #[test]
    fn version_non_vide() {
        assert!(!VERSION.is_empty());
    }
}
