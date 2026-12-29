//! Client HTTP du serveur de synchro Moskito — portage de `SyncHttpClient.cs` :
//! REST + jeton Bearer, écriture conditionnelle (If-Match) avec
//! [`SyncError::VersionConflict`] en cas de version obsolète. API du serveur
//! (`src/Moskito.SyncServer`) :
//!
//! - `GET /api/blobs` → `[{"name","version","updated"}]` ;
//! - `GET /api/blobs/{name}` → contenu chiffré + `X-Blob-Version`, `ETag` ;
//! - `PUT /api/blobs/{name}` avec `If-Match` (0 = création) → nouvelle version,
//!   ou 412 avec la version courante.

use std::io::Read;
use std::time::SystemTime;

use serde::Deserialize;

use super::{Blob, BlobInfo, SyncTransport};
use crate::{iso, SyncError};

/// Durée d'attente maximale d'une requête (`SyncHttpClient` : 10 s).
const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// Métadonnées échangées avec le serveur (`BlobDto` côté C# — champs absents
/// tolérés, comme la désérialisation .NET).
#[derive(Debug, Default, Deserialize)]
struct BlobDto {
    #[serde(default, alias = "Name")]
    name: String,
    #[serde(default, alias = "Version")]
    version: u64,
    #[serde(default, alias = "Updated")]
    updated: String,
}

/// Transport HTTP (serveur Moskito, Docker ou binaire).
pub struct HttpSyncTransport {
    agent: ureq::Agent,
    base: String,
    token: String,
}

impl HttpSyncTransport {
    /// `base_url` : racine du serveur (ex. `http://127.0.0.1:5210`) ;
    /// `token` : jeton Bearer (vide = aucun en-tête d'autorisation).
    pub fn new(base_url: &str, token: &str) -> Self {
        Self {
            agent: ureq::AgentBuilder::new().timeout(TIMEOUT).build(),
            base: base_url.trim_end_matches('/').to_string(),
            token: token.to_string(),
        }
    }

    fn request(&self, request: ureq::Request) -> ureq::Request {
        if self.token.is_empty() {
            request
        } else {
            request.set("Authorization", &format!("Bearer {}", self.token))
        }
    }

    fn url_for(&self, name: &str) -> String {
        format!("{}/api/blobs/{}", self.base, name)
    }
}

impl SyncTransport for HttpSyncTransport {
    /// Chaque serveur est un distant différent : sa propre section d'état.
    fn key(&self) -> String {
        format!("server:{}", self.base)
    }

    fn list(&mut self) -> Result<Vec<BlobInfo>, SyncError> {
        let response = self
            .request(self.agent.get(&format!("{}/api/blobs", self.base)))
            .call()
            .map_err(map_ureq)?;
        let body = read_body(response)?;
        let blobs: Vec<BlobDto> = serde_json::from_str(&body)
            .map_err(|_| SyncError::RemoteUnreachable("réponse illisible du serveur de synchro.".into()))?;
        Ok(blobs.into_iter().map(|dto| to_info(dto, None)).collect())
    }

    fn get(&mut self, name: &str) -> Result<Option<Blob>, SyncError> {
        let response = match self.request(self.agent.get(&self.url_for(name))).call() {
            Ok(response) => response,
            Err(ureq::Error::Status(404, _)) => return Ok(None),
            Err(error) => return Err(map_ureq(error)),
        };

        let version = response
            .header("X-Blob-Version")
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(0);
        let updated_utc = response
            .header("Last-Modified")
            .and_then(iso::parse)
            .unwrap_or_else(SystemTime::now);
        let mut content = Vec::new();
        response
            .into_reader()
            .read_to_end(&mut content)
            .map_err(|e| SyncError::RemoteUnreachable(e.to_string()))?;

        Ok(Some(Blob {
            info: BlobInfo { name: name.to_string(), version, updated_utc, content_hash: None },
            content,
        }))
    }

    fn put(&mut self, name: &str, data: &[u8], expected_version: u64) -> Result<u64, SyncError> {
        let request = self
            .request(self.agent.put(&self.url_for(name)))
            .set("If-Match", &expected_version.to_string());

        match request.send_bytes(data) {
            Ok(response) => {
                let body = read_body(response)?;
                let dto: BlobDto = serde_json::from_str(&body).map_err(|_| {
                    SyncError::RemoteUnreachable("réponse illisible du serveur de synchro.".into())
                })?;
                Ok(dto.version)
            }
            // Le corps porte la version courante pour réconcilier sans appel supplémentaire.
            Err(ureq::Error::Status(412, response)) => {
                let current = read_body(response)
                    .ok()
                    .and_then(|body| serde_json::from_str::<BlobDto>(&body).ok())
                    .map(|dto| dto.version)
                    .unwrap_or(0);
                Err(SyncError::VersionConflict { name: name.to_string(), current_version: current })
            }
            Err(error) => Err(map_ureq(error)),
        }
    }
}

fn to_info(dto: BlobDto, content_hash: Option<String>) -> BlobInfo {
    BlobInfo {
        name: dto.name,
        version: dto.version,
        updated_utc: iso::parse(&dto.updated).unwrap_or_else(SystemTime::now),
        content_hash,
    }
}

fn read_body(response: ureq::Response) -> Result<String, SyncError> {
    response
        .into_string()
        .map_err(|e| SyncError::RemoteUnreachable(e.to_string()))
}

/// Erreur HTTP → erreur de transport (le moteur passe alors en `Offline`).
fn map_ureq(error: ureq::Error) -> SyncError {
    match error {
        ureq::Error::Status(code, _) => SyncError::RemoteUnreachable(format!("HTTP {code}")),
        ureq::Error::Transport(transport) => SyncError::RemoteUnreachable(transport.to_string()),
    }
}
