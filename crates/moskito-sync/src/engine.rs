//! Moteur de synchro offline-first de Moskito — portage de `SyncEngine.cs`.
//! Un seul moteur pour tous les modes : la différence est le transport (serveur
//! Moskito ou dossier partagé) — le merge est identique.
//!
//! Les fichiers locaux font foi pour l'application : le moteur pousse les
//! modifications locales et applique les versions distantes plus récentes. Hors
//! ligne : tout reste utilisable, la file d'attente (état persisté) est rejouée
//! dès que le distant redevient joignable, avec backoff exponentiel (5 s → 5
//! min). Règle de conflit (LWW documentée) : si les deux côtés ont changé, la
//! copie locale est conservée en « \*.conflict-&lt;date&gt; » puis la version
//! distante est appliquée — aucune donnée n'est jamais perdue. Tout ce qui
//! transite est chiffré côté client (module [`crate::crypto`]) ; sans secret de
//! synchro, rien n'est synchronisé.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use crate::crypto;
use crate::iso;
use crate::state::{self, SyncStateStore};
use crate::transport::{BlobInfo, SyncTransport};
use crate::util;
use crate::{SyncBlobSpec, SyncError, SyncMode, SyncReport, SyncStateInfo, SyncStatus};

/// Fournit le secret de synchro (mot de passe maître du coffre ou phrase
/// secrète dédiée). Conservé en mémoire seulement — jamais persisté.
pub trait KeyProvider {
    /// Secret courant ; `None` ou chaîne vide = aucune synchronisation.
    fn secret(&self) -> Option<String>;
}

/// Secret de synchro partagé, remplaçable à chaud (équivalent
/// `SyncEngine.SetSecret` / `ClearSecret` côté C#).
#[derive(Clone, Default)]
pub struct SharedSecret(Arc<Mutex<Option<String>>>);

impl SharedSecret {
    /// Secret initial (vide ou `None` = pas de secret).
    pub fn new(secret: Option<&str>) -> Self {
        Self(Arc::new(Mutex::new(normalize(secret))))
    }

    /// Change le secret ; une chaîne vide le retire.
    pub fn set(&self, secret: Option<&str>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = normalize(secret);
    }

    /// Retire le secret.
    pub fn clear(&self) {
        self.set(None);
    }
}

impl KeyProvider for SharedSecret {
    fn secret(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

fn normalize(secret: Option<&str>) -> Option<String> {
    secret.filter(|value| !value.is_empty()).map(str::to_string)
}

/// Options d'exécution du moteur (intervalles réglables pour les tests).
#[derive(Debug, Clone)]
pub struct SyncEngineOptions {
    /// Périodicité du pull des versions distantes (~5 s).
    pub pull_interval: Duration,
    /// Backoff maximal entre deux tentatives hors ligne (5 min).
    pub max_backoff: Duration,
}

impl Default for SyncEngineOptions {
    fn default() -> Self {
        Self {
            pull_interval: Duration::from_secs(5),
            max_backoff: Duration::from_secs(5 * 60),
        }
    }
}

/// Issue de la synchronisation d'un blob.
enum BlobOutcome {
    Nothing,
    Pushed,
    Applied,
    Conflict,
    Error(String),
}

/// Erreur d'application d'un blob distant : transport (le passage est interrompu)
/// ou chiffrement (le fichier local reste intact).
enum ApplyError {
    Transport(SyncError),
    Crypto(SyncError),
}

/// Résultat interne d'un passage complet.
#[derive(Default)]
struct CycleOutcome {
    pushed: Vec<String>,
    applied: Vec<String>,
    errors: Vec<String>,
    conflict: bool,
    error_message: String,
}

/// Moteur de synchro offline-first : pousse les fichiers locaux modifiés,
/// applique les versions distantes plus récentes, signale les conflits (LWW +
/// backup), sans jamais perdre de donnée.
pub struct SyncEngine<T: SyncTransport, K: KeyProvider> {
    mode: SyncMode,
    transport: T,
    state: SyncStateStore,
    key_provider: K,
    blobs: Vec<SyncBlobSpec>,
    options: SyncEngineOptions,
    failures: u32,
    status: SyncStatus,
    message: String,
    conflicts: Vec<String>,
    sans_copie_de_conflit: bool,
    distant_prioritaire: bool,
}

impl<T: SyncTransport, K: KeyProvider> SyncEngine<T, K> {
    /// Constructeur imposé : `new(mode, transport, state_store, key_provider)`.
    /// Les fichiers suivis s'enregistrent avec [`SyncEngine::add_blob`] (le C#
    /// les passe au constructeur).
    pub fn new(mode: SyncMode, transport: T, state_store: SyncStateStore, key_provider: K) -> Self {
        Self {
            mode,
            transport,
            state: state_store,
            key_provider,
            blobs: Vec::new(),
            options: SyncEngineOptions::default(),
            failures: 0,
            status: SyncStatus::Idle,
            message: "Synchronisation inactive.".to_string(),
            conflicts: Vec::new(),
            sans_copie_de_conflit: false,
            distant_prioritaire: false,
        }
    }

    /// Réglage « Conserver un backup en cas de conflit » (activé par défaut).
    pub fn garder_les_conflits(&mut self, garder: bool) {
        self.sans_copie_de_conflit = !garder;
    }

    /// À la première rencontre avec un distant peuplé, le distant l'emporte
    /// quelle que soit la date du fichier local (coffre neuf, ou réglage
    /// « importer au démarrage »).
    pub fn distant_prioritaire(&mut self, oui: bool) {
        self.distant_prioritaire = oui;
    }

    /// Renvoie la version de ce poste par-dessus le distant, après en avoir
    /// gardé une copie : sortie d'un retour en arrière refusé.
    pub fn imposer_local(&mut self) -> Result<SyncReport, SyncError> {
        let Some(secret) = self.secret() else {
            return Err(SyncError::EmptySecret);
        };
        let remote = self.list_remote()?;
        let mut outcome = CycleOutcome::default();
        for index in 0..self.blobs.len() {
            let spec = self.blobs[index].clone();
            let Some(content) = util::read_local(&spec.file_path) else {
                continue;
            };
            let expected = match remote.get(&spec.name) {
                Some(info) => {
                    self.garder_le_distant(&spec, &secret)?;
                    info.version
                }
                None => 0,
            };
            let cipher = crypto::encrypt(&content, &secret)?;
            let version = self.transport.put(&spec.name, &cipher, expected)?;
            self.state.set(
                &spec.name,
                Some(&state::hash(&content)),
                version,
                Some(&state::hash(&cipher)),
            );
            outcome.pushed.push(spec.name.clone());
        }
        self.state.set_last_sync_utc(SystemTime::now());
        self.state.save();
        self.failures = 0;
        let message = "Version de ce poste renvoyée.";
        self.set_state(SyncStatus::Idle, message);
        Ok(self.report(SyncStatus::Idle, message, outcome, Vec::new()))
    }

    /// Copie « *.distant-<date> » du contenu distant avant qu'il soit écrasé,
    /// même quand les copies de conflit sont désactivées. Un distant illisible
    /// (autre mot de passe) est gardé tel quel, chiffré.
    fn garder_le_distant(&mut self, spec: &SyncBlobSpec, secret: &str) -> Result<(), SyncError> {
        let Some(blob) = self.transport.get(&spec.name)? else {
            return Ok(());
        };
        let content = crypto::decrypt(&blob.content, secret).unwrap_or(blob.content);
        self.copier(&spec.file_path, "distant", &content);
        Ok(())
    }

    /// Le distant est-il revenu en arrière depuis la dernière synchro ?
    fn recul(&mut self, name: &str, info: &BlobInfo) -> Result<Option<String>, SyncError> {
        let (_, connue, _) = self.state.get(name);
        if info.version < connue {
            return Ok(Some(format!(
                "le distant propose une version plus ancienne (v{} au lieu de v{connue}) : \
                 rien n'a été remplacé.",
                info.version
            )));
        }
        let rejoue = self
            .transport
            .get(name)?
            .is_some_and(|blob| self.state.was_replaced(name, &state::hash(&blob.content)));
        Ok(rejoue.then(|| {
            "le distant redonne une version plus ancienne que la dernière synchronisée : \
             rien n'a été remplacé."
                .to_string()
        }))
    }

    /// Déclare un fichier suivi (nom du blob distant, chemin local).
    pub fn add_blob(&mut self, spec: SyncBlobSpec) -> &mut Self {
        self.blobs.push(spec);
        self
    }

    /// Ajuste les intervalles (pull périodique, backoff).
    pub fn set_options(&mut self, options: SyncEngineOptions) {
        self.options = options;
    }

    /// Mode de synchronisation courant.
    pub fn mode(&self) -> SyncMode {
        self.mode
    }

    /// Clé d'état du transport en cours.
    pub fn transport_key(&self) -> String {
        self.transport.key()
    }

    /// Vrai si un secret de synchro est en mémoire (jamais persisté).
    pub fn has_secret(&self) -> bool {
        self.secret().is_some()
    }

    /// Nombre d'échecs consécutifs (pilote le backoff).
    pub fn failures(&self) -> u32 {
        self.failures
    }

    /// Instantané d'état courant (équivalent `SyncEngine.Current` côté C#).
    pub fn current(&self) -> SyncStateInfo {
        SyncStateInfo {
            status: self.status,
            last_sync_utc: self.state.last_sync_utc(),
            message: self.message.clone(),
            conflicts: self.conflicts.clone(),
        }
    }

    /// Copies de conflit créées depuis le démarrage (`*.conflict-<date>`).
    pub fn conflicts(&self) -> Vec<String> {
        self.conflicts.clone()
    }

    /// Délai avant la prochaine tentative : pull périodique si tout va bien,
    /// backoff exponentiel 5 s, 10 s, 20 s… plafonné sinon.
    pub fn next_delay(&self) -> Duration {
        if self.failures == 0 {
            return self.options.pull_interval;
        }
        let exponent = (self.failures - 1).min(6) as i64;
        let seconds = 5.0 * 2f64.powi(exponent as i32);
        Duration::from_secs_f64(seconds.min(self.options.max_backoff.as_secs_f64()))
    }

    /// Un passage complet : pousse les fichiers locaux modifiés, applique les
    /// versions distantes plus récentes, signale les conflits (LWW + backup).
    ///
    /// Écart avec le C# (`RunOnceAsync` avale les erreurs) : les erreurs de
    /// transport sont propagées en `Err`, l'état interne est mis à jour quand
    /// même (`Offline`/`Error`, visible via [`SyncEngine::current`]).
    pub fn sync_once(&mut self) -> Result<SyncReport, SyncError> {
        self.set_state(SyncStatus::Syncing, "Synchronisation en cours…");
        if self.mode == SyncMode::Off {
            let message = "Synchronisation inactive.";
            self.set_state(SyncStatus::Idle, message);
            return Ok(self.report(SyncStatus::Idle, message, CycleOutcome::default(), Vec::new()));
        }

        let Some(secret) = self.secret() else {
            let message = "En attente du secret de synchro (mot de passe maître ou phrase secrète).";
            self.set_state(SyncStatus::Idle, message);
            return Ok(self.report(SyncStatus::Idle, message, CycleOutcome::default(), Vec::new()));
        };

        let start = self.conflicts.len();
        match self.run_cycle(&secret) {
            Err(error) => Err(self.record_failure(error)),
            Ok(outcome) => {
                self.state.set_last_sync_utc(SystemTime::now());
                self.state.save();
                self.failures = 0;
                let conflicts = self.conflicts[start..].to_vec();
                let (status, message) = if !outcome.error_message.is_empty() {
                    (SyncStatus::Error, outcome.error_message.clone())
                } else if outcome.conflict {
                    (
                        SyncStatus::Conflict,
                        "Conflit(s) : la copie locale a été conservée en *.conflict-<date>, la version distante a été appliquée."
                            .to_string(),
                    )
                } else {
                    (SyncStatus::Idle, "Synchronisé.".to_string())
                };
                self.set_state(status, &message);
                Ok(self.report(status, &message, outcome, conflicts))
            }
        }
    }

    /// Importe l'état distant (bouton « Importer l'état distant ») : chaque blob
    /// distant est appliqué localement, la copie locale existante est toujours
    /// conservée en « \*.conflict-&lt;date&gt; » avant d'être remplacée.
    pub fn import_remote(&mut self) -> Result<SyncReport, SyncError> {
        self.set_state(SyncStatus::Syncing, "Import de l'état distant…");
        if self.mode == SyncMode::Off {
            let message = "Synchronisation inactive.";
            self.set_state(SyncStatus::Idle, message);
            return Ok(self.report(SyncStatus::Idle, message, CycleOutcome::default(), Vec::new()));
        }

        let Some(secret) = self.secret() else {
            let message = "En attente du secret de synchro (mot de passe maître ou phrase secrète).";
            self.set_state(SyncStatus::Idle, message);
            return Ok(self.report(SyncStatus::Idle, message, CycleOutcome::default(), Vec::new()));
        };

        let start = self.conflicts.len();
        match self.run_import(&secret) {
            Err(error) => Err(self.record_failure(error)),
            Ok(mut outcome) => {
                self.state.set_last_sync_utc(SystemTime::now());
                self.state.save();
                self.failures = 0;
                let conflicts = self.conflicts[start..].to_vec();
                let (status, message) = if !outcome.error_message.is_empty() {
                    (SyncStatus::Error, std::mem::take(&mut outcome.error_message))
                } else if outcome.conflict {
                    (
                        SyncStatus::Conflict,
                        "État distant importé — copies locales conservées en *.conflict-<date>."
                            .to_string(),
                    )
                } else {
                    (SyncStatus::Idle, "État distant importé.".to_string())
                };
                self.set_state(status, &message);
                Ok(self.report(status, &message, outcome, conflicts))
            }
        }
    }

    /// Importe un blob distant au fichier local : la copie locale existante est
    /// toujours conservée en « \*.conflict-&lt;date&gt; » avant d'être remplacée.
    /// Renvoie `false` si le blob n'existe pas côté distant.
    pub fn apply_remote(&mut self, name: &str) -> Result<bool, SyncError> {
        let spec = self
            .blobs
            .iter()
            .find(|blob| blob.name == name)
            .cloned()
            .ok_or_else(|| SyncError::State(format!("« {name} » n'est pas un blob suivi")))?;
        let secret = self.secret().ok_or(SyncError::EmptySecret)?;

        if self.transport.get(name)?.is_none() {
            return Ok(false); // Disparu entre-temps : rien à appliquer.
        }
        if let Some(content) = util::read_local(&spec.file_path) {
            self.backup(&spec.file_path, &content);
        }
        match self.apply_blob(&spec, &secret) {
            Ok(applied) => Ok(applied),
            Err(ApplyError::Crypto(error)) | Err(ApplyError::Transport(error)) => Err(error),
        }
    }

    // ----- Synchro d'un blob (règle de fusion, identique quel que soit le transport) -----

    fn run_cycle(&mut self, secret: &str) -> Result<CycleOutcome, SyncError> {
        let remote = self.list_remote()?;
        let mut outcome = CycleOutcome::default();
        for index in 0..self.blobs.len() {
            let spec = self.blobs[index].clone();
            match self.sync_blob(&spec, &remote, secret)? {
                BlobOutcome::Nothing => {}
                BlobOutcome::Pushed => outcome.pushed.push(spec.name.clone()),
                BlobOutcome::Applied => outcome.applied.push(spec.name.clone()),
                BlobOutcome::Conflict => {
                    outcome.conflict = true;
                    outcome.applied.push(spec.name.clone());
                }
                BlobOutcome::Error(error) => {
                    let message = format!("« {} » : {}", spec.name, error);
                    if outcome.error_message.is_empty() {
                        outcome.error_message = message.clone();
                    }
                    outcome.errors.push(message);
                }
            }
        }
        Ok(outcome)
    }

    fn run_import(&mut self, secret: &str) -> Result<CycleOutcome, SyncError> {
        let remote = self.list_remote()?;
        let mut outcome = CycleOutcome::default();
        for index in 0..self.blobs.len() {
            let spec = self.blobs[index].clone();
            if !remote.contains_key(&spec.name) {
                continue;
            }
            if let Some(content) = util::read_local(&spec.file_path) {
                self.backup(&spec.file_path, &content);
                outcome.conflict = true;
            }
            match self.apply_blob(&spec, secret) {
                Ok(_) => outcome.applied.push(spec.name.clone()),
                Err(ApplyError::Crypto(error)) => {
                    let message = format!("« {} » : impossible de déchiffrer : {error}", spec.name);
                    if outcome.error_message.is_empty() {
                        outcome.error_message = message.clone();
                    }
                    outcome.errors.push(message);
                }
                Err(ApplyError::Transport(error)) => return Err(error),
            }
        }
        Ok(outcome)
    }

    fn list_remote(&mut self) -> Result<HashMap<String, BlobInfo>, SyncError> {
        Ok(self
            .transport
            .list()?
            .into_iter()
            .map(|info| (info.name.clone(), info))
            .collect())
    }

    fn sync_blob(
        &mut self,
        spec: &SyncBlobSpec,
        remote: &HashMap<String, BlobInfo>,
        secret: &str,
    ) -> Result<BlobOutcome, SyncError> {
        let (local_hash, remote_version, remote_hash) = self.state.get(&spec.name);
        let local = util::read_local(&spec.file_path);
        let hash = local.as_ref().map(|content| state::hash(content));
        let local_changed = hash != local_hash;

        let info = match remote.get(&spec.name) {
            Some(info) => info.clone(),
            None => {
                // Pas de blob distant : on pousse le local s'il existe et a
                // changé. Les suppressions locales ne se propagent jamais
                // (règle sans perte).
                if let Some(content) = local.as_deref() {
                    if local_changed {
                        let cipher = crypto::encrypt(content, secret)?;
                        match self.transport.put(&spec.name, &cipher, 0) {
                            Ok(version) => {
                                self.state.set(
                                    &spec.name,
                                    hash.as_deref(),
                                    version,
                                    Some(&state::hash(&cipher)),
                                );
                                return Ok(BlobOutcome::Pushed);
                            }
                            // Le distant vient d'apparaître : reprise au passage suivant.
                            Err(SyncError::VersionConflict { .. }) => {
                                return Ok(BlobOutcome::Nothing)
                            }
                            Err(error) => return Err(error),
                        }
                    }
                }
                return Ok(BlobOutcome::Nothing);
            }
        };

        // « Réécrit en place » : même version mais empreinte distante différente —
        // deux écrivains sans coordination (client de fichiers qui écrase). Le
        // changement de version domine : le cas normal reste un simple pull.
        let remote_rewritten = info.version == remote_version
            && info.content_hash.is_some()
            && remote_hash.is_some()
            && info.content_hash != remote_hash;
        let remote_changed = info.version != remote_version || remote_rewritten;
        let first_encounter = remote_version == 0;

        // Serveur restauré ou rejoué : ni appliquer, ni écraser sans accord.
        if remote_changed && !first_encounter {
            if let Some(message) = self.recul(&spec.name, &info)? {
                return Ok(BlobOutcome::Error(message));
            }
        }

        if let Some(content) = local.as_deref().filter(|_| local_changed) {
            if !remote_changed {
                // Distant inchangé depuis notre dernière synchro : poussée simple.
                let cipher = crypto::encrypt(content, secret)?;
                match self.transport.put(&spec.name, &cipher, remote_version) {
                    Ok(version) => {
                        self.state.set(
                            &spec.name,
                            hash.as_deref(),
                            version,
                            Some(&state::hash(&cipher)),
                        );
                        return Ok(BlobOutcome::Pushed);
                    }
                    // Le distant a bougé malgré tout : on retombe sur le cas de conflit.
                    Err(SyncError::VersionConflict { .. }) => {}
                    Err(error) => return Err(error),
                }
            } else if first_encounter
                && !self.distant_prioritaire
                && !remote_is_newer(&spec.file_path, &info)
            {
                // Première rencontre avec un distant peuplé (changement de mode,
                // nouvelle machine) et le local est le plus récent : l'état local
                // reste la référence — poussée complète par-dessus le distant.
                self.garder_le_distant(spec, secret)?;
                let cipher = crypto::encrypt(content, secret)?;
                match self.transport.put(&spec.name, &cipher, info.version) {
                    Ok(version) => self.state.set(
                        &spec.name,
                        hash.as_deref(),
                        version,
                        Some(&state::hash(&cipher)),
                    ),
                    // Écriture concurrente : reprise au passage suivant.
                    Err(SyncError::VersionConflict { .. }) => {}
                    Err(error) => return Err(error),
                }
                return Ok(BlobOutcome::Pushed);
            }

            // Les deux côtés ont changé (ou première rencontre avec un distant
            // plus récent) : conflit LWW — backup local puis application du
            // distant. Jamais de perte : la copie locale est conservée.
            self.backup(&spec.file_path, content);
            return match self.apply_blob(spec, secret) {
                Ok(_) => Ok(BlobOutcome::Conflict),
                Err(ApplyError::Crypto(error)) => {
                    Ok(BlobOutcome::Error(format!("impossible de déchiffrer : {error}")))
                }
                Err(ApplyError::Transport(error)) => Err(error),
            };
        }

        // Local inchangé (ou absent) : le distant plus récent s'applique localement.
        if remote_changed {
            // Réécriture en place du distant : la copie locale (dernière version
            // synchronisée) est conservée avant l'application.
            if remote_rewritten {
                if let Some(content) = local.as_deref() {
                    self.backup(&spec.file_path, content);
                }
            }

            return match self.apply_blob(spec, secret) {
                Ok(_) => Ok(if remote_rewritten {
                    BlobOutcome::Conflict
                } else {
                    BlobOutcome::Applied
                }),
                Err(ApplyError::Crypto(error)) => {
                    Ok(BlobOutcome::Error(format!("impossible de déchiffrer : {error}")))
                }
                Err(ApplyError::Transport(error)) => Err(error),
            };
        }

        Ok(BlobOutcome::Nothing)
    }

    /// Applique le contenu distant (déchiffré) au fichier local, écriture
    /// atomique. En cas d'échec de déchiffrement, le fichier local n'est jamais
    /// touché. Renvoie `false` si le blob a disparu entre-temps.
    fn apply_blob(&mut self, spec: &SyncBlobSpec, secret: &str) -> Result<bool, ApplyError> {
        let Some(blob) = self.transport.get(&spec.name).map_err(ApplyError::Transport)? else {
            return Ok(false);
        };

        let plain = crypto::decrypt(&blob.content, secret).map_err(ApplyError::Crypto)?;
        util::write_atomic(&spec.file_path, &plain)
            .map_err(|e| ApplyError::Transport(SyncError::FolderUnreachable(e.to_string())))?;
        self.state.set(
            &spec.name,
            Some(&state::hash(&plain)),
            blob.info.version,
            Some(&state::hash(&blob.content)),
        );
        Ok(true)
    }

    /// Conserve la copie locale sous « fichier.conflict-AAAAJJMM-HHMMSS » (jamais
    /// écrasée). Horodatage en UTC (écart mineur avec le `DateTime.Now` local du C#).
    fn backup(&mut self, file_path: &Path, content: &[u8]) {
        if self.sans_copie_de_conflit {
            return;
        }
        self.copier(file_path, "conflict", content);
    }

    fn copier(&mut self, file_path: &Path, genre: &str, content: &[u8]) {
        let base = format!(
            "{}.{genre}-{}",
            file_path.display(),
            iso::format_compact(iso::now())
        );
        let mut target = PathBuf::from(&base);
        let mut suffix = 2;
        while target.exists() {
            target = PathBuf::from(format!("{base}-{suffix}"));
            suffix += 1;
        }

        // Échec d'écriture toléré : la copie locale d'origine reste en place.
        let _ = util::write_atomic(&target, content);
        if let Some(name) = target.file_name().map(|n| n.to_string_lossy().into_owned()) {
            self.conflicts.push(name);
        }
    }

    // ----- État -----

    fn secret(&self) -> Option<String> {
        self.key_provider.secret().filter(|value| !value.is_empty())
    }

    fn set_state(&mut self, status: SyncStatus, message: &str) {
        self.status = status;
        self.message = message.to_string();
    }

    fn record_failure(&mut self, error: SyncError) -> SyncError {
        self.failures += 1;
        match &error {
            SyncError::RemoteUnreachable(detail) => {
                self.set_state(SyncStatus::Offline, &format!("Distant injoignable : {detail}"))
            }
            SyncError::FolderUnreachable(detail) => self
                .set_state(SyncStatus::Offline, &format!("Dossier de synchro injoignable : {detail}")),
            other => self.set_state(SyncStatus::Error, &other.to_string()),
        }
        error
    }

    fn report(
        &self,
        status: SyncStatus,
        message: &str,
        outcome: CycleOutcome,
        conflicts: Vec<String>,
    ) -> SyncReport {
        SyncReport {
            status,
            message: message.to_string(),
            pushed: outcome.pushed,
            applied: outcome.applied,
            conflicts,
            errors: outcome.errors,
        }
    }
}

/// Première rencontre avec un distant peuplé : LWW par horodatage — le plus
/// récent l'emporte. La date de mise à jour distante est comparée à la dernière
/// écriture du fichier local (horloges des machines, appréciées au plus près).
/// En cas de doute, le distant l'emporte : la copie locale est de toute façon
/// conservée en « \*.conflict-&lt;date&gt; ».
fn remote_is_newer(file_path: &Path, info: &BlobInfo) -> bool {
    match std::fs::metadata(file_path).and_then(|metadata| metadata.modified()) {
        Ok(modified) => info.updated_utc > modified,
        // Fichier illisible (E/S) : considéré comme plus ancien que le distant.
        Err(_) => true,
    }
}
