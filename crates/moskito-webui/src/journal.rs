//! Journal de débogage : `moskito.log`, dans le dossier de configuration.
//!
//! « Journal de débogage » y inscrit les événements de Moskito ; « Redirection
//! des journaux RDP/SSH » ceux des moteurs de protocole. Rien n'est écrit tant
//! qu'aucun des deux n'est coché.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use moskito_core::options::AppOptions;
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_log::NormalizeEvent;
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};

/// Au-delà, le journal devient `moskito.log.1` et repart de zéro.
const TAILLE_MAX: u64 = 5 * 1024 * 1024;

#[derive(Debug, Clone, Default)]
struct Reglages {
    moskito: bool,
    moteurs: bool,
    niveau: Option<Level>,
    fichier: PathBuf,
}

/// Réglages partagés entre l'application et la couche d'écriture.
#[derive(Clone, Default)]
struct Journal(Arc<Mutex<Reglages>>);

impl Journal {
    fn regler(&self, options: &AppOptions, fichier: PathBuf) {
        let niveau = match options.log_level.as_str() {
            "Erreur" => Level::ERROR,
            "Avertissement" => Level::WARN,
            "Débogage" => Level::DEBUG,
            _ => Level::INFO,
        };
        if let Ok(mut r) = self.0.lock() {
            *r = Reglages {
                moskito: options.debug_log,
                moteurs: options.redirect_logs,
                niveau: Some(niveau),
                fichier,
            };
        }
    }

    fn ecrire(&self, niveau: Level, cible: &str, texte: &str) {
        let Ok(r) = self.0.lock() else { return };
        let interne = cible.starts_with("moskito");
        let voulu = if interne { r.moskito } else { r.moteurs };
        let Some(mut plafond) = r.niveau else { return };
        // Le détail des moteurs peut contenir des secrets : jamais au-delà
        // d'« Information ».
        if !interne && plafond > Level::INFO {
            plafond = Level::INFO;
        }
        if !voulu || niveau > plafond {
            return;
        }
        if std::fs::metadata(&r.fichier).is_ok_and(|m| m.len() > TAILLE_MAX) {
            let _ = std::fs::rename(&r.fichier, r.fichier.with_extension("log.1"));
        }
        let mut options = std::fs::OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        if let Ok(mut fichier) = options.open(&r.fichier) {
            let date = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
            let _ = writeln!(fichier, "{date} {niveau:5} {cible} : {texte}");
        }
    }
}

/// Rassemble le message et les champs d'un événement.
#[derive(Default)]
struct Texte(String);

impl Visit for Texte {
    fn record_debug(&mut self, champ: &Field, valeur: &dyn std::fmt::Debug) {
        match champ.name() {
            "message" => {
                let _ = write!(self.0, "{valeur:?}");
            }
            // Champs ajoutés par la passerelle `log` : sans intérêt ici.
            n if n.starts_with("log.") => {}
            n => {
                let _ = write!(self.0, " {n}={valeur:?}");
            }
        }
    }
}

impl<S: Subscriber> Layer<S> for Journal {
    fn on_event(&self, evenement: &Event<'_>, _: Context<'_, S>) {
        // Les bibliothèques à base de `log` (russh) sont ramenées à leur cible.
        let normalise = evenement.normalized_metadata();
        let meta = normalise.as_ref().unwrap_or_else(|| evenement.metadata());
        let mut texte = Texte::default();
        evenement.record(&mut texte);
        self.ecrire(*meta.level(), meta.target(), &texte.0);
    }
}

fn journal() -> &'static Journal {
    static JOURNAL: OnceLock<Journal> = OnceLock::new();
    JOURNAL.get_or_init(|| {
        let journal = Journal::default();
        // Sans effet si un autre collecteur est déjà en place (tests).
        let _ = tracing_log::LogTracer::init();
        let _ = tracing::subscriber::set_global_default(
            tracing_subscriber::registry().with(journal.clone()),
        );
        journal
    })
}

/// Applique les réglages de la fenêtre Paramètres.
pub fn regler(options: &AppOptions) {
    journal().regler(options, AppOptions::config_dir().join("moskito.log"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_journal_suit_les_reglages() {
        let fichier = std::env::temp_dir().join(format!("moskito-journal-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&fichier);
        let journal = Journal::default();
        let collecteur = tracing_subscriber::registry().with(journal.clone());
        let lu = || std::fs::read_to_string(&fichier).unwrap_or_default();

        tracing::subscriber::with_default(collecteur, || {
            let mut options = AppOptions::default();
            journal.regler(&options, fichier.clone());
            tracing::error!(target: "moskito_webui", "rien à écrire");
            assert_eq!(lu(), "");

            options.debug_log = true;
            options.log_level = "Avertissement".to_string();
            journal.regler(&options, fichier.clone());
            tracing::warn!(target: "moskito_webui", "session refusée");
            tracing::info!(target: "moskito_webui", "trop détaillé");
            tracing::warn!(target: "russh::client", "moteur non demandé");
            assert!(lu().contains("session refusée"), "{}", lu());
            assert!(!lu().contains("détaillé") && !lu().contains("moteur"));

            options.redirect_logs = true;
            options.log_level = "Débogage".to_string();
            journal.regler(&options, fichier.clone());
            tracing::info!(target: "russh::client", "clé acceptée");
            tracing::debug!(target: "russh::client", "détail du moteur");
            tracing::debug!(target: "moskito_webui", "détail de Moskito");
            assert!(lu().contains("clé acceptée") && lu().contains("détail de Moskito"));
            assert!(!lu().contains("détail du moteur"), "secrets possibles");
        });
        let _ = std::fs::remove_file(&fichier);
    }
}
