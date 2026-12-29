//! État local persistant de la synchro (`sync-state.json`) — portage de
//! `SyncStateStore.cs` : par blob, l'empreinte du contenu local et la version
//! distante lors de la dernière synchro réussie. C'est la « file d'attente »
//! offline-first : un contenu local dont l'empreinte diffère de l'état sera
//! poussé dès que le réseau revient — même après redémarrage. Écriture
//! atomique (temporaire puis renommage).
//!
//! L'état est découpé **par transport** (clé d'état du transport : serveur,
//! dossier partagé…) : les numéros de version n'ont de sens que pour un
//! transport donné. Changer de mode ne touche donc jamais à l'état des autres
//! modes — l'état local reste la référence, le premier cycle sur un nouveau
//! transport pousse l'intégralité du local, et revenir à un ancien transport
//! reprend exactement où la synchro s'était arrêtée (sans perte de données).
//! Ancien format (avant les modes multiples) : section héritée « server ».

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::iso;
use crate::util;

/// État d'un blob pour un transport donné (noms de propriétés .NET exacts).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct BlobState {
    #[serde(rename = "LocalHash", alias = "localHash", default)]
    local_hash: Option<String>,
    #[serde(rename = "RemoteVersion", alias = "remoteVersion", default)]
    remote_version: u64,
    /// Empreinte du contenu distant lors de la dernière synchro (détection de
    /// réécriture en place).
    #[serde(rename = "RemoteHash", alias = "remoteHash", default)]
    remote_hash: Option<String>,
    /// Empreintes des contenus distants déjà vus puis remplacés : l'un d'eux
    /// qui revient est un retour en arrière.
    #[serde(rename = "PastHashes", default, skip_serializing_if = "Vec::is_empty")]
    past_hashes: Vec<String>,
}

/// Nombre d'anciens contenus reconnus.
const PAST_HASHES_MAX: usize = 50;

/// Section d'état d'un transport.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct TransportState {
    #[serde(rename = "LastSyncUtc", alias = "lastSyncUtc", default)]
    last_sync_utc: Option<String>,
    #[serde(rename = "Blobs", alias = "blobs", default)]
    blobs: BTreeMap<String, BlobState>,
}

/// Document `sync-state.json` : format courant (une section par transport) et
/// format hérité (section unique implicite), migré à la lecture.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct StateDoc {
    // ----- Format hérité (avant les modes multiples) : migré vers la section courante -----
    #[serde(rename = "LastSyncUtc", alias = "lastSyncUtc", default, skip_serializing_if = "Option::is_none")]
    last_sync_utc: Option<String>,
    #[serde(rename = "Blobs", alias = "blobs", default, skip_serializing_if = "Option::is_none")]
    blobs: Option<BTreeMap<String, BlobState>>,

    // ----- Format courant : une section par transport -----
    #[serde(rename = "Transports", alias = "transports", default)]
    transports: BTreeMap<String, TransportState>,
}

/// État local persistant de la synchro, par transport.
pub struct SyncStateStore {
    path: PathBuf,
    transport_key: String,
    doc: StateDoc,
}

impl SyncStateStore {
    /// Charge (ou initialise) l'état du transport `transport_key`
    /// (`SyncTransport::key` : « server:&lt;url&gt; » / « folder:&lt;chemin&gt; »).
    pub fn new(path: impl Into<PathBuf>, transport_key: &str) -> Self {
        let path = path.into();
        let mut doc = StateDoc::default();
        if let Ok(text) = fs::read_to_string(&path) {
            // État illisible : on repart d'un état vide (la resynchro est sans perte).
            if let Ok(loaded) = serde_json::from_str::<StateDoc>(&text) {
                doc = loaded;
            }
        }

        if !doc.transports.contains_key(transport_key) {
            // Section absente — migration du format hérité : les anciennes
            // versions ne connaissaient que le serveur, la section courante
            // l'adopte ; les sections des autres transports sont préservées.
            doc.transports.insert(
                transport_key.to_string(),
                TransportState {
                    last_sync_utc: doc.last_sync_utc.clone(),
                    blobs: doc.blobs.clone().unwrap_or_default(),
                },
            );
        }

        Self { path, transport_key: transport_key.to_string(), doc }
    }

    /// Chemin du fichier d'état.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Clé d'état du transport (voir `SyncTransport::key`).
    pub fn transport_key(&self) -> &str {
        &self.transport_key
    }

    /// Dernière synchro réussie (UTC) pour ce transport, persistée entre les sessions.
    pub fn last_sync_utc(&self) -> Option<SystemTime> {
        self.section().last_sync_utc.as_deref().and_then(iso::parse)
    }

    /// Mémorise la dernière synchro réussie.
    pub fn set_last_sync_utc(&mut self, time: SystemTime) {
        self.section_mut().last_sync_utc = Some(iso::format(time));
    }

    /// Empreinte locale, version distante et empreinte distante connues pour un blob.
    pub fn get(&self, name: &str) -> (Option<String>, u64, Option<String>) {
        match self.section().blobs.get(name) {
            Some(state) => (state.local_hash.clone(), state.remote_version, state.remote_hash.clone()),
            None => (None, 0, None),
        }
    }

    /// Enregistre l'état d'un blob après une synchro réussie.
    pub fn set(
        &mut self,
        name: &str,
        local_hash: Option<&str>,
        remote_version: u64,
        remote_hash: Option<&str>,
    ) {
        let mut past_hashes = Vec::new();
        if let Some(previous) = self.section().blobs.get(name) {
            past_hashes = previous.past_hashes.clone();
            past_hashes.extend(previous.remote_hash.clone());
        }
        past_hashes.retain(|h| Some(h.as_str()) != remote_hash);
        let excess = past_hashes.len().saturating_sub(PAST_HASHES_MAX);
        past_hashes.drain(..excess);
        self.section_mut().blobs.insert(
            name.to_string(),
            BlobState {
                past_hashes,
                local_hash: local_hash.map(str::to_string),
                remote_version,
                remote_hash: remote_hash.map(str::to_string),
            },
        );
    }

    /// Vrai si ce contenu distant a déjà été remplacé par un plus récent.
    pub fn was_replaced(&self, name: &str, remote_hash: &str) -> bool {
        self.section()
            .blobs
            .get(name)
            .is_some_and(|b| b.past_hashes.iter().any(|h| h == remote_hash))
    }

    /// Persiste l'état (écriture atomique). Échec non fatal : l'état sera
    /// recalculé au prochain passage.
    pub fn save(&self) {
        let Ok(json) = serde_json::to_string(&self.doc) else {
            return;
        };
        let _ = util::write_atomic(&self.path, json.as_bytes());
    }

    fn section(&self) -> &TransportState {
        self.doc
            .transports
            .get(&self.transport_key)
            .expect("section du transport initialisée à la construction")
    }

    fn section_mut(&mut self) -> &mut TransportState {
        self.doc
            .transports
            .get_mut(&self.transport_key)
            .expect("section du transport initialisée à la construction")
    }
}

/// Empreinte SHA-256 hexadécimale d'un contenu (clair local ou blob stocké) —
/// `SyncStateStore.Hash` côté C#.
pub fn hash(content: &[u8]) -> String {
    let digest = Sha256::digest(content);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}
