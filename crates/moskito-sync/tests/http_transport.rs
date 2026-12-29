//! Transport HTTP (client REST du serveur de synchro) : authentification
//! Bearer, métadonnées, lecture avec version, écriture conditionnelle
//! If-Match (détection de conflit). Le faux serveur local reproduit l'API de
//! `src/Moskito.SyncServer` (`GET /api/blobs`, `GET/PUT /api/blobs/{name}`) sur
//! 127.0.0.1, port aléatoire — aucune UI. Fixtures fictives uniquement.

mod common;

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use moskito_sync::{
    crypto, is_valid_name, state, HttpSyncTransport, SharedSecret, SyncBlobSpec, SyncEngine,
    SyncError, SyncMode, SyncStateStore, SyncStatus, SyncTransport,
};

use common::{remove_dir, temp_dir, SECRET};

// ----- Faux serveur Moskito (API REST identique à SyncServerHost.cs) -----

#[derive(Clone, Default)]
struct BlobStocke {
    version: u64,
    updated: String,
    content: Vec<u8>,
}

struct FauxServeur {
    url: String,
    blobs: Arc<Mutex<HashMap<String, BlobStocke>>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

impl FauxServeur {
    fn demarrer(token: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let blobs = Arc::new(Mutex::new(HashMap::new()));
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));

        let thread_blobs = Arc::clone(&blobs);
        let thread_stop = Arc::clone(&stop);
        let token = token.to_string();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if thread_stop.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                if let Ok(mut stream) = stream {
                    traiter(&mut stream, &thread_blobs, &token);
                }
            }
        });

        Self { url: format!("http://{address}"), blobs, stop }
    }

    fn client(&self, token: &str) -> HttpSyncTransport {
        HttpSyncTransport::new(&self.url, token)
    }

    fn version(&self, name: &str) -> Option<u64> {
        self.blobs.lock().unwrap().get(name).map(|blob| blob.version)
    }

    fn content(&self, name: &str) -> Option<Vec<u8>> {
        self.blobs.lock().unwrap().get(name).map(|blob| blob.content.clone())
    }
}

impl Drop for FauxServeur {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        // Réveille la boucle d'acceptation.
        let _ = TcpStream::connect(self.url.trim_start_matches("http://"));
    }
}

fn maintenant_iso() -> String {
    let seconds = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    format!("{}Z", iso_de_secondes(seconds))
}

/// Date ISO minimale pour les fixtures (jour civil approximé par `time`).
fn iso_de_secondes(seconds: u64) -> String {
    // Conversion exacte jour civil ↔ secondes (algorithme de H. Hinnant).
    fn civil_from_days(z: i64) -> (i64, u32, u32) {
        let z = z + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = (z - era * 146_097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe as i64 + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        (if m <= 2 { y + 1 } else { y }, m, d)
    }

    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    let (y, mo, d) = civil_from_days(days);
    format!(
        "{y:04}-{mo:02}-{d:02}T{:02}:{:02}:{:02}",
        rest / 3600,
        (rest % 3600) / 60,
        rest % 60
    )
}

/// Traitement d'une requête HTTP/1.1 minimale (routing du serveur Moskito).
fn traiter(stream: &mut TcpStream, blobs: &Arc<Mutex<HashMap<String, BlobStocke>>>, token: &str) {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let mut request = Vec::new();
    let mut buffer = [0u8; 1024];
    let header_end = loop {
        let Ok(read) = stream.read(&mut buffer) else {
            return;
        };
        if read == 0 {
            return;
        }
        request.extend_from_slice(&buffer[..read]);
        if let Some(position) = position(&request, b"\r\n\r\n") {
            break position + 4;
        }
        if request.len() > 65_536 {
            return;
        }
    };

    let head = String::from_utf8_lossy(&request[..header_end]).into_owned();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let path = parts.next().unwrap_or_default().to_string();

    let mut content_length = 0usize;
    let mut authorization = String::new();
    let mut if_match = String::new();
    for line in lines {
        if let Some((key, value)) = line.split_once(':') {
            let value = value.trim().to_string();
            match key.trim().to_ascii_lowercase().as_str() {
                "content-length" => content_length = value.parse().unwrap_or(0),
                "authorization" => authorization = value,
                "if-match" => if_match = value,
                _ => {}
            }
        }
    }

    let mut body = request[header_end..].to_vec();
    while body.len() < content_length {
        let Ok(read) = stream.read(&mut buffer) else {
            return;
        };
        if read == 0 {
            break;
        }
        body.extend_from_slice(&buffer[..read]);
    }
    body.truncate(content_length);

    // ----- Routage (identique à SyncServerHost.cs) -----

    if method == "GET" && path == "/health" {
        return repondre(stream, "200 OK", "text/plain", b"ok", &[]);
    }
    if !path.starts_with("/api") {
        return repondre(stream, "404 Not Found", "text/plain", b"", &[]);
    }
    if authorization != format!("Bearer {token}") {
        return repondre(
            stream,
            "401 Unauthorized",
            "text/plain",
            "Jeton Bearer manquant ou invalide.".as_bytes(),
            &[],
        );
    }

    if method == "GET" && path == "/api/blobs" {
        let stock = blobs.lock().unwrap();
        let mut noms: Vec<&String> = stock.keys().collect();
        noms.sort();
        let elements: Vec<String> = noms
            .iter()
            .map(|nom| {
                let blob = &stock[*nom];
                format!(
                    "{{\"name\":\"{nom}\",\"version\":{},\"updated\":\"{}\"}}",
                    blob.version, blob.updated
                )
            })
            .collect();
        let json = format!("[{}]", elements.join(","));
        return repondre(stream, "200 OK", "application/json", json.as_bytes(), &[]);
    }

    if let Some(name) = path.strip_prefix("/api/blobs/") {
        if !is_valid_name(name) {
            return repondre(
                stream,
                "400 Bad Request",
                "application/json",
                "{\"error\":\"Nom de blob invalide.\"}".as_bytes(),
                &[],
            );
        }

        if method == "GET" {
            let stock = blobs.lock().unwrap();
            let Some(blob) = stock.get(name) else {
                return repondre(stream, "404 Not Found", "text/plain", b"", &[]);
            };
            let headers = [
                ("ETag", format!("\"{}\"", blob.version)),
                ("X-Blob-Version", blob.version.to_string()),
                ("Last-Modified", blob.updated.clone()),
            ];
            let content = blob.content.clone();
            return repondre(
                stream,
                "200 OK",
                "application/octet-stream",
                &content,
                &headers,
            );
        }

        if method == "PUT" {
            // If-Match : version attendue (0 = création), « * » = existence exigée.
            let mut expected: Option<u64> = None;
            if !if_match.is_empty() {
                let value = if_match.trim().trim_matches('"');
                if value == "*" {
                    if !blobs.lock().unwrap().contains_key(name) {
                        return echec_precondition(stream, name, 0);
                    }
                } else if let Ok(version) = value.parse::<u64>() {
                    expected = Some(version);
                } else {
                    return repondre(
                        stream,
                        "400 Bad Request",
                        "application/json",
                        "{\"error\":\"En-tête If-Match invalide.\"}".as_bytes(),
                        &[],
                    );
                }
            }

            let mut stock = blobs.lock().unwrap();
            let courante = stock.get(name).map(|blob| blob.version).unwrap_or(0);
            if let Some(expected) = expected {
                if (expected == 0 && courante > 0) || (expected != 0 && courante != expected) {
                    return echec_precondition(stream, name, courante);
                }
            }

            let version = courante + 1;
            let updated = maintenant_iso();
            stock.insert(
                name.to_string(),
                BlobStocke { version, updated: updated.clone(), content: body },
            );
            let json = format!("{{\"name\":\"{name}\",\"version\":{version},\"updated\":\"{updated}\"}}");
            return repondre(stream, "200 OK", "application/json", json.as_bytes(), &[]);
        }
    }

    repondre(stream, "404 Not Found", "text/plain", b"", &[])
}

/// Réponse 412 avec la version courante (le client s'en sert pour réconcilier).
fn echec_precondition(stream: &mut TcpStream, name: &str, current: u64) {
    let json = format!("{{\"name\":\"{name}\",\"version\":{current}}}");
    repondre(stream, "412 Precondition Failed", "application/json", json.as_bytes(), &[]);
}

fn repondre(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
    headers: &[(&str, String)],
) {
    let mut response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (key, value) in headers {
        response.push_str(&format!("{key}: {value}\r\n"));
    }
    response.push_str("\r\n");
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn position(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

// ----- Tests du client HTTP -----

#[test]
fn api_sans_jeton_renvoie_401() {
    let serveur = FauxServeur::demarrer("jeton-demo");
    let mut client = serveur.client("");
    let error = client.list().unwrap_err();
    assert!(matches!(error, SyncError::RemoteUnreachable(_)), "{error:?}");
}

#[test]
fn api_mauvais_jeton_renvoie_401() {
    let serveur = FauxServeur::demarrer("jeton-demo");
    let mut client = serveur.client("faux-jeton");
    assert!(matches!(client.list(), Err(SyncError::RemoteUnreachable(_))));
}

#[test]
fn put_creation_puis_get_retourne_contenu_et_version() {
    let serveur = FauxServeur::demarrer("jeton-demo");
    let mut client = serveur.client("jeton-demo");

    assert_eq!(client.put("connections", b"contenu-v1", 0).unwrap(), 1);

    let read = client.get("connections").unwrap().unwrap();
    assert_eq!(read.content, b"contenu-v1");
    assert_eq!(read.info.version, 1);
    // Le client HTTP ne fournit pas d'empreinte (comme le C#).
    assert!(read.info.content_hash.is_none());
}

#[test]
fn if_match_obsolete_renvoie_412_avec_la_version_courante() {
    let serveur = FauxServeur::demarrer("jeton-demo");
    let mut client = serveur.client("jeton-demo");

    client.put("vault", b"v1", 0).unwrap();
    assert_eq!(client.put("vault", b"v2", 1).unwrap(), 2);

    let conflict = client.put("vault", b"v3", 1).unwrap_err();
    assert!(matches!(
        conflict,
        SyncError::VersionConflict { current_version: 2, .. }
    ));

    // La version obsolète n'a pas été appliquée.
    assert_eq!(client.get("vault").unwrap().unwrap().content, b"v2");
}

#[test]
fn creation_deux_fois_renvoie_412() {
    let serveur = FauxServeur::demarrer("jeton-demo");
    let mut client = serveur.client("jeton-demo");

    client.put("options", b"v1", 0).unwrap();
    let conflict = client.put("options", b"v2", 0).unwrap_err();
    assert!(matches!(
        conflict,
        SyncError::VersionConflict { current_version: 1, .. }
    ));
}

#[test]
fn get_inconnu_retourne_none() {
    let serveur = FauxServeur::demarrer("jeton-demo");
    let mut client = serveur.client("jeton-demo");
    assert!(client.get("jamais-cree").unwrap().is_none());
}

#[test]
fn nom_invalide_renvoie_400() {
    let serveur = FauxServeur::demarrer("jeton-demo");
    let mut client = serveur.client("jeton-demo");
    assert!(matches!(
        client.put("NomInvalide", b"v1", 0),
        Err(SyncError::RemoteUnreachable(_))
    ));
}

#[test]
fn list_retourne_les_metadonnees() {
    let serveur = FauxServeur::demarrer("jeton-demo");
    let mut client = serveur.client("jeton-demo");

    client.put("connections", b"a", 0).unwrap();
    client.put("vault", b"b", 0).unwrap();

    let list = client.list().unwrap();
    assert_eq!(list.len(), 2);
    assert!(list.iter().any(|info| info.name == "connections" && info.version == 1));
    assert!(list.iter().any(|info| info.name == "vault" && info.version == 1));
}

#[test]
fn state_key_distingue_les_serveurs() {
    let premier = HttpSyncTransport::new("http://127.0.0.1:5210", "jeton-demo");
    let meme = HttpSyncTransport::new("http://127.0.0.1:5210/", "jeton-demo");
    let autre = HttpSyncTransport::new("http://127.0.0.1:5211", "jeton-demo");

    assert!(premier.key().starts_with("server:"));
    assert_eq!(premier.key(), meme.key());
    assert_ne!(premier.key(), autre.key());
}

// ----- Cycle complet du moteur contre le faux serveur -----

#[test]
fn cycle_du_moteur_pousse_et_applique_via_http() {
    let serveur = FauxServeur::demarrer("jeton-demo");
    let dir = temp_dir("moskito-http");

    // La machine A pousse son fichier chiffré.
    let file_a = dir.join("machine-a.xml");
    let state_a = dir.join("etat-a.json");
    std::fs::write(&file_a, "v1 commune").unwrap();
    let mut engine_a = SyncEngine::new(
        SyncMode::Server,
        serveur.client("jeton-demo"),
        SyncStateStore::new(&state_a, &format!("server:{}", serveur.url)),
        SharedSecret::new(Some(SECRET)),
    );
    engine_a.add_blob(SyncBlobSpec::new("connections", &file_a));
    let report = engine_a.sync_once().unwrap();
    assert_eq!(report.status, SyncStatus::Idle);

    // Le serveur ne voit que du chiffré.
    let stocke = serveur.content("connections").unwrap();
    assert!(!common::contains(&stocke, "v1 commune".as_bytes()));
    assert_eq!(crypto::decrypt(&stocke, SECRET).unwrap(), b"v1 commune");

    // La machine B récupère.
    let file_b = dir.join("machine-b.xml");
    let state_b = dir.join("etat-b.json");
    let mut engine_b = SyncEngine::new(
        SyncMode::Server,
        serveur.client("jeton-demo"),
        SyncStateStore::new(&state_b, &format!("server:{}", serveur.url)),
        SharedSecret::new(Some(SECRET)),
    );
    engine_b.add_blob(SyncBlobSpec::new("connections", &file_b));
    engine_b.sync_once().unwrap();
    assert_eq!(std::fs::read_to_string(&file_b).unwrap(), "v1 commune");

    // B modifie, A reçoit.
    std::fs::write(&file_b, "v2 de B").unwrap();
    engine_b.sync_once().unwrap();
    engine_a.sync_once().unwrap();
    assert_eq!(std::fs::read_to_string(&file_a).unwrap(), "v2 de B");
    assert_eq!(serveur.version("connections"), Some(2));

    // Empreintes locales suivies dans l'état.
    let store = SyncStateStore::new(&state_a, &format!("server:{}", serveur.url));
    assert_eq!(store.get("connections").1, 2);
    assert!(store.get("connections").2.is_some());
    assert_eq!(
        store.get("connections").0.as_deref(),
        Some(state::hash(b"v2 de B").as_str())
    );

    remove_dir(&dir);
}
