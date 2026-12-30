//! Serveur HTTP local : interface web embarquée, API REST et WebSocket.
//!
//! Tout écoute sur `127.0.0.1` avec un port aléatoire et un jeton d'accès
//! par instance (aucun accès réseau). Les fichiers de l'interface sont
//! **embarqués dans le binaire** (`web/`).

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use axum::serve::{Listener, ListenerExt};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::sync::broadcast;

use crate::api;
use crate::modele::Etat;
use crate::sessions::{ActionSession, MessageSession};

/// Page principale de l'interface.
const INDEX_HTML: &str = include_str!("../web/index.html");
/// Feuille de style.
const APP_CSS: &str = include_str!("../web/app.css");
/// Code de l'interface.
const OUTILS_JS: &str = include_str!("../web/outils.js");
const PARTAGE_JS: &str = include_str!("../web/partage.js");
const LANGUE_JS: &str = include_str!("../web/langue.js");
const IDENTIFIANTS_JS: &str = include_str!("../web/identifiants.js");
const APP_JS: &str = include_str!("../web/app.js");
const FICHIERS_JS: &str = include_str!("../web/fichiers.js");

/// Logo (servi une fois, au lieu de cinq copies en base64 dans la page).
const LOGO_PNG: &[u8] = include_bytes!("../web/logo.png");

/// Handle de serveur lancé.
pub struct Serveur {
    /// Adresse et port d'écoute.
    pub adresse: SocketAddr,
    /// Nom sous lequel ouvrir l'interface.
    pub hote: &'static str,
    /// Jeton d'accès de l'instance.
    pub jeton: String,
}

/// Jeton passé dans l'URL (WebSocket : le navigateur n'y met pas d'en-tête).
#[derive(Debug, Deserialize)]
struct Jeton {
    token: Option<String>,
}

/// Exige le jeton d'accès (`X-Moskito-Token` ou `?token=`) sur toute l'API.
///
/// L'API renvoie l'arbre **avec les mots de passe** : sans ce contrôle, tout
/// programme ou utilisateur du poste qui trouve le port pourrait les lire.
async fn exiger_jeton(
    State(etat): State<Arc<Etat>>,
    Query(url): Query<Jeton>,
    requete: Request,
    suite: Next,
) -> Response {
    let entete = requete.headers().get("x-moskito-token").and_then(|v| v.to_str().ok());
    if entete.or(url.token.as_deref()) == Some(etat.jeton.as_str()) {
        suite.run(requete).await
    } else {
        (StatusCode::FORBIDDEN, "Accès refusé").into_response()
    }
}

/// Ce qui reste permis coffre verrouillé : le déverrouiller, fermer
/// l'application, lire l'état, et suivre ou arrêter ce qui tournait déjà.
fn permis_verrouille(methode: &Method, chemin: &str) -> bool {
    matches!(
        chemin,
        "/api/etat"
            | "/api/verrou"
            | "/api/verrouiller"
            | "/api/coffre/fermer"
            | "/api/oublier"
            | "/api/fermer"
            | "/api/apropos"
            | "/api/sync/etat"
    ) || chemin.starts_with("/ws/")
        || (chemin.starts_with("/api/sessions/") && *methode == Method::DELETE)
        || (chemin.starts_with("/api/sftp/") && (*methode == Method::DELETE || *methode == Method::GET))
}

/// Coffre verrouillé, le jeton ne suffit plus : seul le mot de passe rouvre.
async fn exiger_coffre_ouvert(State(etat): State<Arc<Etat>>, requete: Request, suite: Next) -> Response {
    if etat.drapeau.load(Ordering::Relaxed) && !permis_verrouille(requete.method(), requete.uri().path()) {
        return Json(serde_json::json!({ "ok": false, "message": "Le coffre est verrouillé" })).into_response();
    }
    suite.run(requete).await
}

/// Construit le routeur de l'application.
pub fn routeur(etat: Arc<Etat>) -> Router {
    Router::new()
        .route("/api/etat", get(api::etat))
        .route("/api/noeud", put(api::maj_noeud))
        .route("/api/arbre/ajouter", post(api::arbre_ajouter))
        .route("/api/arbre/copier", post(api::arbre_copier))
        .route("/api/arbre/deposer", post(api::arbre_deposer))
        .route("/api/arbre/renommer", post(api::arbre_renommer))
        .route("/api/arbre/supprimer", post(api::arbre_supprimer))
        .route("/api/arbre/dupliquer", post(api::arbre_dupliquer))
        .route("/api/arbre/deplacer", post(api::arbre_deplacer))
        .route("/api/arbre/deplier", post(api::arbre_deplier))
        .route("/api/enregistrer", post(api::enregistrer))
        .route("/api/enregistrer-sous", post(api::enregistrer_sous))
        .route("/api/ouvrir", post(api::ouvrir))
        .route("/api/importer-csv", post(api::importer_csv))
        .route("/api/importer-confcons", post(api::importer_confcons))
        .route("/api/exporter", post(api::exporter))
        .route("/api/coffre/fermer", post(api::coffre_fermer))
        .route("/api/coffre/mot-de-passe", post(api::coffre_mot_de_passe))
        .route("/api/coffre/renforcer", post(api::coffre_renforcer))
        .route("/api/verrou", get(api::verrou))
        .route("/api/sessions/rapide", post(api::sessions_rapide))
        .route("/api/options", put(api::maj_options))
        .route("/api/options/reinitialiser", post(api::reinitialiser_options))
        .route("/api/sauvegardes", get(api::sauvegardes))
        .route("/api/sauvegardes/restaurer", post(api::restaurer_sauvegarde))
        .route("/api/sync/etat", get(api::sync_etat))
        .route("/api/sync/pousser", post(api::sync_pousser))
        .route("/api/sync/importer", post(api::sync_importer))
        .route("/api/sync/tester", post(api::sync_tester))
        .route("/api/sync/imposer", post(api::sync_imposer))
        .route("/api/sync/vider-cache", post(api::sync_vider_cache))
        .route("/api/apropos", get(api::apropos))
        .route("/api/verrouiller", post(api::verrouiller))
        .route("/api/oublier", post(api::oublier))
        .route("/api/bio", post(api::bio_enregistrer))
        .route("/api/sessions", post(api::sessions_ouvrir))
        .route("/api/sessions/{id}", delete(api::sessions_fermer))
        .route("/api/fermer", post(api::fermer))
        .route("/api/sftp", post(crate::fichiers::distant))
        .route("/api/sftp/ouvrir", post(crate::fichiers::ouvrir))
        .route("/api/sftp/{id}", delete(crate::fichiers::fermer))
        .route("/api/sftp/transfert", post(crate::fichiers::transferer))
        .route(
            "/api/sftp/transfert/{id}",
            get(crate::fichiers::avancement).delete(crate::fichiers::arreter),
        )
        .route(
            "/api/sftp/envoyer",
            post(crate::fichiers::deposer).layer(axum::extract::DefaultBodyLimit::disable()),
        )
        .route("/api/local", post(crate::fichiers::local))
        .route("/api/fichier/lire", post(crate::fichiers::lire))
        .route(
            "/api/fichier/ecrire",
            post(crate::fichiers::ecrire).layer(axum::extract::DefaultBodyLimit::max(32 * 1024 * 1024)),
        )
        .route("/api/identifiants", get(api::identifiants).post(api::identifiant_enregistrer))
        .route("/api/identifiants/supprimer", post(api::identifiant_supprimer))
        .route("/api/identifiants/secret", post(api::identifiant_secret))
        .route("/ws/session/{id}", get(ws_session))
        .route_layer(axum::middleware::from_fn_with_state(etat.clone(), exiger_coffre_ouvert))
        // Tout ce qui précède exige le jeton ; les fichiers statiques, non.
        .route_layer(axum::middleware::from_fn_with_state(etat.clone(), exiger_jeton))
        .route("/", get(index))
        .route("/app.css", get(css))
        .route("/app.js", get(js))
        .route("/fichiers.js", get(fichiers_js))
        .route("/outils.js", get(outils_js))
        .route("/partage.js", get(partage_js))
        .route("/langue.js", get(langue_js))
        .route("/identifiants.js", get(identifiants_js))
        .route("/logo.png", get(logo))
        .with_state(etat)
}

/// Scripts, images et liaisons de la page viennent de l'application seule : un
/// nom ou un message qui passerait pour du HTML ne peut rien exécuter.
const POLITIQUE_CONTENU: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
    img-src 'self' data: blob:; media-src 'self' data: blob:; connect-src 'self'; object-src 'none'; \
    base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Page principale.
async fn index() -> impl IntoResponse {
    ([(axum::http::header::CONTENT_SECURITY_POLICY, POLITIQUE_CONTENU)], Html(INDEX_HTML))
}

/// Feuille de style.
async fn css() -> impl IntoResponse {
    ([(axum::http::header::CONTENT_TYPE, "text/css; charset=utf-8")], APP_CSS)
}

/// Code de l'interface.
async fn js() -> impl IntoResponse {
    (
        [(axum::http::header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        APP_JS,
    )
}

/// Placement des sessions dans les volets.
async fn partage_js() -> impl IntoResponse {
    (
        [(axum::http::header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        PARTAGE_JS,
    )
}

/// Traduction anglaise de l'interface.
async fn langue_js() -> impl IntoResponse {
    ([(axum::http::header::CONTENT_TYPE, "application/javascript; charset=utf-8")], LANGUE_JS)
}

/// Verrou, palette et vues de l'interface.
async fn outils_js() -> impl IntoResponse {
    (
        [(axum::http::header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        OUTILS_JS,
    )
}

async fn identifiants_js() -> impl IntoResponse {
    (
        [(axum::http::header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        IDENTIFIANTS_JS,
    )
}

/// Gestionnaire de fichiers de l'interface.
async fn fichiers_js() -> impl IntoResponse {
    (
        [(axum::http::header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        FICHIERS_JS,
    )
}

/// Logo de l'application.
async fn logo() -> impl IntoResponse {
    ([(axum::http::header::CONTENT_TYPE, "image/png")], LOGO_PNG)
}

/// WebSocket d'une session (terminal, bureau distant).
async fn ws_session(
    ws: WebSocketUpgrade,
    State(etat): State<Arc<Etat>>,
    Path(id): Path<String>,
) -> Response {
    let Some(abonnement) = etat.sessions.abonner(&id) else {
        return (StatusCode::NOT_FOUND, "Session introuvable").into_response();
    };
    ws.on_upgrade(move |socket| pont_session(socket, etat, id, abonnement))
}

/// Fait le pont entre le WebSocket et la session distante.
async fn pont_session(
    socket: WebSocket,
    etat: Arc<Etat>,
    id: String,
    mut abonnement: broadcast::Receiver<MessageSession>,
) {
    let (mut sortie, mut entree) = socket.split();
    let etat_actions = etat.clone();
    let id_actions = id.clone();

    // Messages du navigateur → actions de la session.
    let mut tache_actions = tokio::spawn(async move {
        while let Some(Ok(message)) = entree.next().await {
            match message {
                Message::Text(texte) => {
                    if let Some(action) = action_depuis_json(&texte) {
                        // Coffre verrouillé : la session vit, mais plus rien
                        // n'y est tapé ni cliqué.
                        if etat_actions.drapeau.load(Ordering::Relaxed) && action.est_une_saisie() {
                            continue;
                        }
                        etat_actions.sessions.agir(&id_actions, action).await;
                    }
                }
                Message::Close(_) => {
                    etat_actions.sessions.agir(&id_actions, ActionSession::Fermer).await;
                    break;
                }
                _ => {}
            }
        }
    });

    // Événements de la session → navigateur.
    loop {
        tokio::select! {
            evenement = abonnement.recv() => match evenement {
                Ok(MessageSession::Json(valeur)) => {
                    if sortie.send(Message::Text(valeur.to_string().into())).await.is_err() {
                        break;
                    }
                    if valeur.get("t").and_then(|t| t.as_str()) == Some("fin") {
                        break;
                    }
                }
                Ok(MessageSession::Binaire(donnees)) => {
                    if sortie.send(Message::Binary(donnees.into())).await.is_err() {
                        break;
                    }
                }
                // Des images ont été sautées : l'écran est renvoyé en entier,
                // sinon des zones périmées resteraient affichées.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    etat.sessions.agir(&id, ActionSession::Rafraichir).await;
                }
                Err(_) => break,
            },
            _ = &mut tache_actions => break,
        }
    }
    tache_actions.abort();
}

/// Message JSON du navigateur → action de session.
fn action_depuis_json(texte: &str) -> Option<ActionSession> {
    let valeur: serde_json::Value = serde_json::from_str(texte).ok()?;
    match valeur.get("t")?.as_str()? {
        "saisie" => Some(ActionSession::Saisie(
            valeur.get("data")?.as_str()?.as_bytes().to_vec(),
        )),
        "visible" => Some(ActionSession::Visible(valeur.get("visible")?.as_bool()?)),
        "taille" => {
            if valeur.get("colonnes").is_some() {
                Some(ActionSession::Taille {
                    colonnes: valeur.get("colonnes")?.as_u64()? as u16,
                    lignes: valeur.get("lignes")?.as_u64()? as u16,
                })
            } else {
                Some(ActionSession::TailleRdp {
                    largeur: valeur.get("largeur")?.as_u64()? as u16,
                    hauteur: valeur.get("hauteur")?.as_u64()? as u16,
                })
            }
        }
        "souris" => Some(ActionSession::Souris {
            x: valeur.get("x")?.as_u64()? as u16,
            y: valeur.get("y")?.as_u64()? as u16,
            bouton: match valeur.get("bouton")?.as_str()? {
                "droite" => 1,
                "milieu" => 2,
                "x1" => 3,
                "x2" => 4,
                _ => 0,
            },
            presse: valeur.get("presse")?.as_bool()?,
        }),
        "deplace" => Some(ActionSession::Deplace {
            x: valeur.get("x")?.as_u64()? as u16,
            y: valeur.get("y")?.as_u64()? as u16,
        }),
        "molette" => Some(ActionSession::Molette {
            x: valeur.get("x")?.as_u64()? as u16,
            y: valeur.get("y")?.as_u64()? as u16,
            delta: valeur.get("delta")?.as_i64()? as i16,
        }),
        "touche" => Some(ActionSession::Touche {
            scancode: valeur.get("scancode")?.as_u64()? as u16,
            presse: valeur.get("presse")?.as_bool()?,
            etendue: valeur.get("etendue")?.as_bool().unwrap_or(false),
        }),
        "defiler" => Some(ActionSession::Defiler {
            lignes: valeur.get("lignes")?.as_i64()?.clamp(-1000, 1000) as i32,
        }),
        "unicode" => Some(ActionSession::Unicode {
            code: valeur.get("code")?.as_u64()? as u16,
        }),
        _ => None,
    }
}

/// Démarre le serveur sur une adresse de boucle locale, port aléatoire.
pub async fn demarrer(etat: Arc<Etat>) -> Result<Serveur, String> {
    let application = routeur(etat.clone());
    // WebAuthn (Windows Hello) exige un nom, pas une adresse. « localhost » peut
    // désigner ::1 : le même port y est pris aussi, pour qu'aucun autre
    // programme ne puisse s'y glisser et recevoir le jeton.
    let ecouteur = tokio::net::TcpListener::bind(("127.0.0.1", 0u16))
        .await
        .map_err(|e| format!("Impossible d'ouvrir le port local : {e}"))?;
    let adresse = ecouteur
        .local_addr()
        .map_err(|e| format!("Adresse locale illisible : {e}"))?;
    let mut hote = "127.0.0.1";
    if let Ok(second) = tokio::net::TcpListener::bind(("::1", adresse.port())).await {
        hote = "localhost";
        let application = application.clone();
        tokio::spawn(async move {
            if axum::serve(sans_delai(second), application).await.is_err() {
                eprintln!("Le serveur web (IPv6) s'est arrêté.");
            }
        });
    }
    let jeton = etat.jeton.clone();
    tokio::spawn(async move {
        if axum::serve(sans_delai(ecouteur), application).await.is_err() {
            eprintln!("Le serveur web s'est arrêté.");
        }
    });
    Ok(Serveur { adresse, hote, jeton })
}

/// Chaque message part aussitôt : sans cela, les petites trames (saisie, zones
/// d'écran) attendent l'accusé de réception des précédentes (algorithme de
/// Nagle).
fn sans_delai(ecouteur: tokio::net::TcpListener) -> impl Listener<Io = tokio::net::TcpStream, Addr = std::net::SocketAddr> {
    ecouteur.tap_io(|flux| {
        let _ = flux.set_nodelay(true);
    })
}

#[cfg(test)]
mod tests {
    /// Windows Hello refuse une page servie sur une adresse IP : l'interface
    /// s'ouvre sur « localhost », tenu en IPv4 comme en IPv6.
    #[tokio::test]
    async fn localhost_est_tenu_en_ipv4_et_ipv6() {
        let etat = Arc::new(Etat {
            drapeau: Default::default(),
            fichiers: Default::default(),
            modele: std::sync::Mutex::new(crate::modele::modele_de_test()),
            sessions: crate::sessions::GestionnaireSessions::nouveau(),
            sync: crate::sync::WorkerSync::nouveau(),
            jeton: "demo".to_string(),
            version: "0".to_string(),
        });
        let serveur = demarrer(etat).await.expect("serveur");
        let port = serveur.adresse.port();
        assert!(tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok());
        if serveur.hote == "localhost" {
            assert!(tokio::net::TcpStream::connect(("::1", port)).await.is_ok());
        } else {
            // Poste sans IPv6 : on reste sur l'adresse.
            assert!(tokio::net::TcpListener::bind(("::1", 0u16)).await.is_err());
        }
    }

    use super::*;

    #[tokio::test]
    async fn les_connexions_locales_ne_retiennent_pas_les_petits_messages() {
        let ecouteur = tokio::net::TcpListener::bind(("127.0.0.1", 0u16)).await.unwrap();
        let adresse = ecouteur.local_addr().unwrap();
        let mut ecouteur = sans_delai(ecouteur);
        let client = tokio::spawn(tokio::net::TcpStream::connect(adresse));
        let (flux, _) = ecouteur.accept().await;
        assert!(flux.nodelay().unwrap());
        drop(client);
    }
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Requête HTTP minimale ; renvoie la réponse brute.
    async fn requete(adresse: SocketAddr, methode: &str, chemin: &str, entete: &str, corps: &str) -> String {
        let mut flux = tokio::net::TcpStream::connect(adresse).await.unwrap();
        let texte = format!(
            "{methode} {chemin} HTTP/1.1\r\nHost: demo\r\nConnection: close\r\n{entete}\
             Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{corps}",
            corps.len()
        );
        flux.write_all(texte.as_bytes()).await.unwrap();
        let mut reponse = String::new();
        flux.read_to_string(&mut reponse).await.unwrap();
        reponse
    }

    async fn serveur_test() -> (SocketAddr, Arc<Etat>) {
        let modele = crate::modele::modele_de_test();
        let drapeau = modele.drapeau.clone();
        let etat = Arc::new(Etat {
            modele: std::sync::Mutex::new(modele),
            sessions: crate::sessions::GestionnaireSessions::nouveau(),
            sync: crate::sync::WorkerSync::nouveau(),
            version: "test".to_string(),
            jeton: "jeton-demo".to_string(),
            drapeau,
            fichiers: Default::default(),
        });
        (demarrer(etat.clone()).await.unwrap().adresse, etat)
    }

    /// Régression : seules les WebSocket vérifiaient le jeton, l'API REST
    /// donnait l'arbre et ses mots de passe à qui trouvait le port.
    #[tokio::test]
    async fn api_refusee_sans_jeton() {
        let (adresse, _etat) = serveur_test().await;
        for (methode, chemin) in [("GET", "/api/etat"), ("POST", "/api/fermer"), ("GET", "/ws/session/s1")] {
            for entete in ["", "X-Moskito-Token: faux\r\n"] {
                let r = requete(adresse, methode, chemin, entete, "").await;
                assert!(r.starts_with("HTTP/1.1 403"), "{methode} {chemin} : {r}");
            }
        }
        let bon = requete(adresse, "GET", "/api/etat", "X-Moskito-Token: jeton-demo\r\n", "").await;
        assert!(bon.starts_with("HTTP/1.1 200"));
        for chemin in ["/", "/app.css", "/app.js", "/fichiers.js", "/outils.js", "/identifiants.js", "/partage.js", "/langue.js"] {
            assert!(requete(adresse, "GET", chemin, "", "").await.starts_with("HTTP/1.1 200"));
        }
    }

    /// Régression : coffre verrouillé, « Ouvrir un fichier » chargeait un autre
    /// coffre et levait le verrou, et l'arbre ou les options restaient modifiables.
    #[tokio::test]
    async fn coffre_verrouille_refuse_toute_action() {
        use moskito_core::coffre::Coffre;

        let (adresse, etat) = serveur_test().await;
        let jeton = "X-Moskito-Token: jeton-demo\r\n";
        etat.modele.lock().unwrap().verrouiller_coffre().unwrap();

        let autre = Coffre::nouveau().chiffrer("Autre-demo1").unwrap();
        let ouvrir = serde_json::json!({ "contenu": autre, "mot_de_passe": "Autre-demo1" }).to_string();
        let options = serde_json::to_string(&etat.modele.lock().unwrap().options).unwrap();
        for (methode, chemin, corps) in [
            ("POST", "/api/ouvrir", ouvrir.as_str()),
            ("PUT", "/api/options", options.as_str()),
            ("POST", "/api/options/reinitialiser", ""),
            ("POST", "/api/arbre/ajouter", r#"{"dossier":true,"nom":"LABO"}"#),
            ("POST", "/api/bio", r#"{"cred_id":"a","iv":"b","blob":"c"}"#),
            ("GET", "/api/identifiants", ""),
            ("POST", "/api/identifiants", r#"{"nom":"demo"}"#),
            ("POST", "/api/identifiants/secret", r#"{"nom":"demo"}"#),
        ] {
            let r = requete(adresse, methode, chemin, jeton, corps).await;
            assert!(r.contains("Le coffre est verrouillé"), "{methode} {chemin} : {r}");
        }
        {
            let modele = etat.modele.lock().unwrap();
            assert!(modele.verrouille && modele.arbre.racine.children.is_empty());
        }
        for chemin in ["/api/etat", "/api/verrou", "/api/apropos", "/api/sync/etat"] {
            let r = requete(adresse, "GET", chemin, jeton, "").await;
            assert!(!r.contains("Le coffre est verrouillé\",\"ok\":false") && r.starts_with("HTTP/1.1 200"), "{chemin} : {r}");
        }
    }

    /// Régression : un nom de connexion contenant du HTML s'exécutait dans la
    /// liste des tunnels des propriétés avancées.
    #[tokio::test]
    async fn les_noms_ne_deviennent_pas_du_html() {
        assert!(APP_JS.contains(r#"data-opts="${echapper(opts.join("|"))}""#));
        // Seconde barrière : la page refuse tout script écrit dans le HTML.
        let (adresse, _etat) = serveur_test().await;
        let r = requete(adresse, "GET", "/", "", "").await;
        assert!(r.contains("content-security-policy:") && r.contains("script-src 'self';"), "{}", &r[..300]);
    }

    /// app.js est chargé en dernier : un script qui se brancherait tout seul
    /// trouverait `$` indéfini et aucun de ses boutons ne répondrait.
    #[test]
    fn l_ecran_des_identifiants_est_branche_par_app_js() {
        assert!(APP_JS.contains("\nbrancherIdentifiants();"));
        assert!(!IDENTIFIANTS_JS.contains("\nbrancherIdentifiants();"));
    }

    /// La gestion du coffre s'ouvre depuis la barre principale et à côté du
    /// choix de l'identifiant, plus par des petits liens en bas du panneau.
    #[test]
    fn le_coffre_a_des_boutons_visibles() {
        assert!(INDEX_HTML.contains("class=\"ic ic-coffre\" data-act=\"Identifiants du coffre…\""));
        assert!(INDEX_HTML.contains("class=\"champ-btn\" id=\"ident-gerer\""));
        assert!(!INDEX_HTML.contains("ident-liens"));
    }

    /// « Enregistrer » un identifiant referme la fenêtre du coffre.
    #[test]
    fn enregistrer_un_identifiant_ferme_la_fenetre() {
        assert!(IDENTIFIANTS_JS.contains("// Enregistré : la fenêtre se ferme.\n  fermerIdentifiants();"));
        assert!(INDEX_HTML.contains("id=\"f-herite\""));
    }

    /// Un menu déplié a un bord net : pas de large ombre qui laisse l'écran
    /// paraître au travers.
    #[test]
    fn les_menus_deplies_ont_un_bord_net() {
        assert!(APP_CSS.contains("body .dropdown, body .ctx, body .selmenu{"));
    }

    /// Le SFTP se voit dès l'ouverture : un bouton nommé dans la barre principale.
    #[test]
    fn le_sftp_a_un_bouton_dans_la_barre() {
        assert!(INDEX_HTML.contains("class=\"ic ic-sftp\" data-act=\"Fichiers\""));
    }

    /// Sous Linux, les barres de défilement superposées se dessinent par-dessus
    /// les menus : la page dessine les siennes, qui restent à leur place.
    #[test]
    fn les_barres_de_defilement_ne_traversent_pas_les_menus() {
        assert!(APP_CSS.contains("::-webkit-scrollbar{"));
    }

    /// Les boutons d'affichage sont de vrais boutons nommés, et une session
    /// ouverte ne leur vole pas Entrée ni Espace.
    #[test]
    fn les_boutons_de_vue_partagee_sont_utilisables_au_clavier() {
        assert!(OUTILS_JS.contains("createElement(\"button\")"));
        assert!(OUTILS_JS.contains("\"aria-label\""));
        assert!(APP_JS.contains("if (toucheDeBoutonVue(e)) return;"));
    }

    /// Régression : un mot de passe collé dans un champ partait aussi vers la
    /// session ouverte.
    #[test]
    fn un_collage_dans_un_champ_ne_part_pas_vers_la_session() {
        assert!(APP_JS.contains("if (!collageVersSession(e.target)) return;"));
        assert!(APP_JS.contains("if (!collageVersSession(document.activeElement)) return;"));
    }

    /// Régression : le « + » n'ajoutait que des connexions, et un dossier ne se
    /// créait à la racine depuis aucun menu dès qu'une entrée était choisie.
    #[test]
    fn un_dossier_se_cree_a_la_racine() {
        assert!(APP_JS.contains(r##"$("#btn-add").addEventListener("click", menuAjout);"##));
        assert!(APP_JS.contains(r##"$("#tree").addEventListener("contextmenu", ctxArbreVide);"##));
        assert!(APP_JS.contains(r#"case "Nouveau dossier à la racine": return nouvelleConnexion(true, ETAT.arbre);"#));
    }

    /// Régression : après une recherche, cliquer dans la session laissait le
    /// clavier et le collage au champ.
    #[test]
    fn cliquer_dans_une_session_quitte_le_champ() {
        assert_eq!(APP_JS.matches("quitterLeChamp();").count(), 2);
    }

    #[tokio::test]
    async fn creation_de_chaque_type_puis_depot() {
        let (adresse, etat) = serveur_test().await;
        let jeton = "X-Moskito-Token: jeton-demo\r\n";
        for (libelle, port) in [("RDP", 3389), ("SSH", 22), ("TELNET", 23)] {
            let corps = serde_json::json!({ "nom": libelle, "protocole": libelle, "port": port });
            let r = requete(adresse, "POST", "/api/arbre/ajouter", jeton, &corps.to_string()).await;
            assert!(r.contains(&format!("\"protocole\":\"{libelle}\"")), "{r}");
        }
        for libelle in ["WEB", "VNC", "TAKE CONTROL"] {
            let corps = serde_json::json!({ "nom": libelle, "protocole": libelle });
            let r = requete(adresse, "POST", "/api/arbre/ajouter", jeton, &corps.to_string()).await;
            assert!(r.contains("plus pris en charge"), "{r}");
        }
        let r = requete(adresse, "POST", "/api/arbre/ajouter", jeton, r#"{"protocole":"XYZ"}"#).await;
        assert!(r.contains("inconnu"));
        requete(adresse, "POST", "/api/arbre/ajouter", jeton, r#"{"dossier":true,"nom":"LABO"}"#).await;

        let (racine, dossier, ssh) = {
            let modele = etat.modele.lock().unwrap();
            let id = |nom: &str| {
                modele.arbre.racine.children.iter().find(|c| c.name == nom).unwrap().id.clone()
            };
            (modele.arbre.racine.id.clone(), id("LABO"), id("SSH"))
        };
        let corps = serde_json::json!({ "id": ssh, "parent_id": dossier }).to_string();
        assert!(requete(adresse, "POST", "/api/arbre/deposer", jeton, &corps).await.contains("\"ok\":true"));
        assert_eq!(etat.modele.lock().unwrap().noeud(&dossier).unwrap().children[0].id, ssh);
        let corps = serde_json::json!({ "id": racine, "parent_id": dossier }).to_string();
        assert!(requete(adresse, "POST", "/api/arbre/deposer", jeton, &corps).await.contains("\"ok\":false"));
    }

    /// Les protocoles retirés ne s'ouvrent plus, mais leurs connexions ne
    /// perdent rien : ni à la modification, ni à l'écriture du coffre.
    #[tokio::test]
    async fn connexions_de_protocole_retire_conservees() {
        use moskito_core::coffre::Coffre;
        use moskito_core::model::{NodeInfo, Protocol};

        let (adresse, etat) = serveur_test().await;
        let jeton = "X-Moskito-Token: jeton-demo\r\n";
        let retires = [
            (Protocol::VNC, 5901),
            (Protocol::HTTPS, 8443),
            (Protocol::TakeControl, 21114),
        ];
        let mut ids = Vec::new();
        for (protocole, port) in retires {
            let mut noeud = NodeInfo::connexion(protocole.as_str());
            noeud.protocol = protocole;
            noeud.port = port;
            noeud.hostname = "demo.example".to_string();
            noeud.extra = vec![("Tc.Relais".to_string(), "ws://demo.example".to_string())];
            ids.push(noeud.id.clone());
            etat.modele.lock().unwrap().arbre.racine.children.push(noeud);
        }
        for id in &ids {
            let corps = {
                let modele = etat.modele.lock().unwrap();
                let mut json = crate::dto::NoeudJson::de_noeud(modele.noeud(id).unwrap());
                json.nom = format!("{} renommée", json.nom);
                serde_json::to_string(&json).unwrap()
            };
            let r = requete(adresse, "PUT", "/api/noeud", jeton, &corps).await;
            assert!(r.contains("\"ok\":true"), "{r}");
        }
        let arbre = etat.modele.lock().unwrap().arbre.clone();
        let texte = Coffre { arbre, identifiants: Vec::new() }.chiffrer("D3mo-P@ss").unwrap();
        let relu = Coffre::dechiffrer(&texte, "D3mo-P@ss").unwrap();
        for (noeud, (protocole, port)) in relu.arbre.racine.children.iter().zip(retires) {
            assert_eq!((noeud.protocol, noeud.port), (protocole, port));
            assert!(noeud.name.ends_with("renommée"));
            assert!(noeud.extra.iter().any(|(k, v)| k == "Tc.Relais" && v == "ws://demo.example"));
        }
    }

    /// Régression : l'écran du coffre recouvrait la barre de titre, et la
    /// fenêtre ne pouvait ni être réduite, ni déplacée, ni fermée.
    #[test]
    fn le_coffre_verrouille_laisse_la_barre_de_titre() {
        let debut = APP_CSS.find("\n.verrou{").expect("règle .verrou");
        let regle = &APP_CSS[debut..debut + APP_CSS[debut..].find('}').unwrap()];
        assert!(regle.contains("top:46px"), "{regle}");
        assert!(!regle.contains("inset:0"), "{regle}");
    }

    /// Régression : « Fermer » sur l'écran du coffre ouvrait sa confirmation
    /// derrière cet écran, et la fenêtre ne se fermait pas.
    #[test]
    fn la_confirmation_passe_devant_l_ecran_du_coffre() {
        let plan = |selecteur: &str| -> u32 {
            let debut = APP_CSS.find(selecteur).expect("règle");
            let regle = &APP_CSS[debut..debut + APP_CSS[debut..].find('}').unwrap()];
            let valeur = regle.split("z-index:").nth(1).expect("z-index");
            valeur.split(';').next().unwrap().trim().parse().expect("nombre")
        };
        assert!(plan("\n#modal{") > plan("\n.verrou{"));
    }

    /// Seules les redirections que le moteur sait faire sont proposées.
    #[test]
    fn les_redirections_rdp_proposees_sont_celles_qui_marchent() {
        for present in ["PressePapier", "Imprimantes", "Lecteurs", "PortsSerie"] {
            assert!(APP_JS.contains(&format!("\"Rdp.Redir.{present}\"")), "{present}");
        }
        for present in ["RdpClipboard", "RdpAudio"] {
            assert!(INDEX_HTML.contains(&format!("data-opt=\"{present}\"")), "{present}");
        }
        for absent in ["Rdp.Redir.Webcam", "Rdp.AudioEnregistrement"] {
            assert!(!APP_JS.contains(&format!("\"{absent}\"")), "{absent}");
        }
    }

    /// Régression : la page envoyait les onglets à rouvrir sous forme de
    /// textes, le serveur refusait alors tout enregistrement des paramètres.
    #[test]
    fn les_onglets_sont_memorises_sous_la_forme_attendue() {
        let envoi = serde_json::to_value(moskito_core::options::OpenTabEntry::default()).unwrap();
        for champ in envoi.as_object().unwrap().keys() {
            assert!(APP_JS.contains(&format!("{champ}:")), "{champ}");
        }
    }

    /// Faux serveur de synchro : un coffre présent, jeton « jeton-demo ».
    async fn faux_serveur_synchro() -> String {
        use axum::http::{HeaderMap, StatusCode};
        let routes = axum::Router::new().route(
            "/api/blobs",
            axum::routing::get(|entetes: HeaderMap| async move {
                let bon = entetes.get("authorization").is_some_and(|v| v == "Bearer jeton-demo");
                if bon {
                    (StatusCode::OK, r#"[{"name":"moskito","version":3}]"#)
                } else {
                    (StatusCode::UNAUTHORIZED, "")
                }
            }),
        );
        let ecoute = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let adresse = format!("http://{}", ecoute.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(ecoute, routes).await });
        adresse
    }

    #[tokio::test]
    async fn la_synchro_par_serveur_s_essaie_avant_d_etre_enregistree() {
        let (adresse, etat) = serveur_test().await;
        let jeton = "X-Moskito-Token: jeton-demo\r\n";
        let faux = faux_serveur_synchro().await;
        let essai = |url: &str, secret: &str| serde_json::json!({ "url": url, "jeton": secret }).to_string();

        let r = requete(adresse, "POST", "/api/sync/tester", jeton, &essai(&faux, "jeton-demo")).await;
        assert!(r.contains("\"ok\":true") && r.contains("Un coffre y est déjà présent"), "{r}");
        let r = requete(adresse, "POST", "/api/sync/tester", jeton, &essai(&faux, "autre")).await;
        assert!(r.contains("Jeton refusé"), "{r}");
        let r = requete(adresse, "POST", "/api/sync/tester", jeton, &essai("demo.example", "x")).await;
        assert!(r.contains("http://"), "{r}");

        // Le jeton enregistré ne part que vers l'adresse enregistrée.
        {
            let mut modele = etat.modele.lock().unwrap();
            modele.options.sync_server_url = faux.clone();
            modele.options.sync_token = "jeton-demo".to_string();
        }
        let r = requete(adresse, "POST", "/api/sync/tester", jeton, &essai(&format!("{faux}/"), "")).await;
        assert!(r.contains("\"ok\":true"), "{r}");
        let ailleurs = faux_serveur_synchro().await;
        let r = requete(adresse, "POST", "/api/sync/tester", jeton, &essai(&ailleurs, "")).await;
        assert!(r.contains("Saisissez le jeton"), "{r}");
    }

    #[test]
    fn un_nouveau_jeton_relance_la_synchro() {
        let avant = moskito_core::options::AppOptions::default();
        let mut apres = avant.clone();
        assert!(!crate::api::synchro_changee(&avant, &apres));
        apres.sync_token = "jeton-demo".to_string();
        assert!(crate::api::synchro_changee(&avant, &apres));
    }

    #[tokio::test]
    async fn un_coffre_relu_change_la_revision_annoncee_a_la_page() {
        let (adresse, etat) = serveur_test().await;
        let jeton = "X-Moskito-Token: jeton-demo\r\n";
        let fichier = std::env::temp_dir().join(format!("moskito-revision-{}.dat", std::process::id()));
        {
            let mut modele = etat.modele.lock().unwrap();
            modele.chemin_fichier = fichier.clone();
            modele.enregistrer().unwrap();
        }
        let r = requete(adresse, "GET", "/api/sync/etat", jeton, "").await;
        assert!(r.contains("\"revision\":0"), "{r}");
        etat.modele.lock().unwrap().recharger().unwrap();
        let r = requete(adresse, "GET", "/api/sync/etat", jeton, "").await;
        assert!(r.contains("\"revision\":1"), "{r}");
        let _ = std::fs::remove_file(fichier);
    }

    /// La page propose tout ce qu'il faut pour le mode « Serveur Moskito ».
    #[test]
    fn le_serveur_de_synchro_se_configure_dans_la_page() {
        for attendu in ["data-opt=\"SyncServerUrl\"", "data-opt=\"SyncToken\"", "id=\"sync-essai\""] {
            assert!(INDEX_HTML.contains(attendu), "{attendu}");
        }
        assert!(APP_JS.contains("/api/sync/tester"));
        // Visibles quel que soit le mode : cachés, on ne les trouvait pas.
        assert!(!INDEX_HTML.contains("data-mode-sync=\"Server\""));
        // Sans action déclarée, la page annonce le bouton « non disponible ».
        assert!(INDEX_HTML.contains("id=\"sync-essai\" data-action"));
    }

    /// Régression : une empreinte de certificat débordait du dialogue.
    #[test]
    fn un_texte_long_reste_dans_le_dialogue() {
        assert!(APP_CSS.contains("#modal-text{overflow-wrap:anywhere}"));
    }

    /// Régression : sous Linux (WebKitGTK), un glisser-déposer dans l'arbre
    /// sélectionnait du texte — seule la forme préfixée y est comprise.
    #[test]
    fn la_selection_est_bloquee_aussi_sous_webkit() {
        let total = APP_CSS.matches("user-select:none").count();
        let prefixe = APP_CSS.matches("-webkit-user-select:none").count();
        // chaque règle compte une forme préfixée et une forme standard
        assert!(prefixe > 0 && total == 2 * prefixe, "{prefixe} sur {total}");
    }

    /// Régression : le gestionnaire de fichiers retient les touches de la
    /// fenêtre dès la capture ; il arrêtait aussi Entrée avant le champ de
    /// chemin, qu'on ne pouvait donc pas valider.
    #[test]
    fn entree_atteint_les_champs_de_chemin() {
        assert!(FICHIERS_JS.contains("if (!ev.target.closest(\".fic-chemin\")) ev.stopPropagation();"));
        assert!(!FICHIERS_JS.contains("\n    ev.stopPropagation();\n    if (EDITEUR)"));
    }

    /// Régression : après un verrouillage puis une réouverture, le panneau
    /// Propriétés restait vide sous le nom de la connexion.
    #[test]
    fn la_reouverture_remplit_le_panneau_des_proprietes() {
        assert!(OUTILS_JS.contains("REPRISE = SELECTION ? SELECTION.id : REPRISE;"));
        assert!(APP_JS.contains("else remplirProps(retrouve || premiereConnexion(ETAT.arbre) || ETAT.arbre);"));
    }

    /// Les réglages de la fenêtre avancée se relisent, puis partent à l'export
    /// et reviennent à l'import.
    #[tokio::test]
    async fn reglages_avances_export_et_import() {
        let (adresse, etat) = serveur_test().await;
        let jeton = "X-Moskito-Token: jeton-demo\r\n";
        let corps = r#"{"nom":"Demo","protocole":"RDP","hote":"serveur.demo.example"}"#;
        requete(adresse, "POST", "/api/arbre/ajouter", jeton, corps).await;
        let id = etat.modele.lock().unwrap().arbre.racine.children[0].id.clone();
        let corps = serde_json::json!({ "id": id, "mot_de_passe": "D3mo-secret", "params": {
            "Rdp.Gw.Mode": "Toujours", "Rdp.Gw.Serveur": "gateway.demo.example",
            "Rdp.Exp.Fond": "false", "Tunnel.Via": "rebond",
        }});
        let r = requete(adresse, "PUT", "/api/noeud", jeton, &corps.to_string()).await;
        assert!(r.contains("\"ok\":true"), "{r}");
        let r = requete(adresse, "GET", "/api/etat", jeton, "").await;
        for attendu in ["\"Rdp.Gw.Serveur\":\"gateway.demo.example\"", "\"Rdp.Exp.Fond\":\"false\""] {
            assert!(r.contains(attendu), "{attendu} : {r}");
        }
        // Tunnel désigné mais introuvable : la session n'est pas ouverte.
        let corps = serde_json::json!({ "id_noeud": id }).to_string();
        let r = requete(adresse, "POST", "/api/sessions", jeton, &corps).await;
        assert!(r.contains("Connexion tunnel introuvable"), "{r}");

        let fichier = std::env::temp_dir().join(format!("moskito-export-{}.xml", std::process::id()));
        let corps = serde_json::json!({ "chemin": fichier, "mot_de_passe": "phrase-demo" });
        let r = requete(adresse, "POST", "/api/exporter", jeton, &corps.to_string()).await;
        assert!(r.contains("Export chiffré écrit"), "{r}");
        let contenu = std::fs::read_to_string(&fichier).unwrap();
        let _ = std::fs::remove_file(&fichier);
        assert!(!contenu.contains("D3mo-secret") && !contenu.contains("serveur.demo.example"));

        let corps = serde_json::json!({ "contenu": contenu });
        let r = requete(adresse, "POST", "/api/importer-confcons", jeton, &corps.to_string()).await;
        assert!(r.contains("\"mot_de_passe_requis\":true"), "{r}");
        let corps = serde_json::json!({ "contenu": contenu, "mot_de_passe": "phrase-demo" });
        let r = requete(adresse, "POST", "/api/importer-confcons", jeton, &corps.to_string()).await;
        assert!(r.contains("1 connexion(s) ajoutée(s)"), "{r}");
        let modele = etat.modele.lock().unwrap();
        let copie = &modele.arbre.racine.children[1];
        assert_eq!(copie.password, "D3mo-secret");
        assert_eq!(copie.rd_gateway_hostname, "gateway.demo.example");
        assert_eq!(modele.reglages(&copie.id)["Rdp.Exp.Fond"], "false");
    }

    /// Régression : les interrupteurs de la fenêtre avancée envoyaient des
    /// booléens, que le serveur refuse — rien n'était enregistré.
    #[tokio::test]
    async fn la_fenetre_avancee_envoie_des_textes() {
        let (adresse, etat) = serveur_test().await;
        let jeton = "X-Moskito-Token: jeton-demo\r\n";
        let id = etat.modele.lock().unwrap().arbre.racine.id.clone();
        let corps = serde_json::json!({ "id": id, "params": { "Rdp.Exp.Fond": true } }).to_string();
        let r = requete(adresse, "PUT", "/api/noeud", jeton, &corps).await;
        assert!(!r.starts_with("HTTP/1.1 200"), "{r}");
        assert!(APP_JS.contains("= String(valeurCtrl(el))"));
    }

    /// L'export et l'import sont proposés dans le menu Fichier.
    #[test]
    fn export_et_import_au_menu() {
        for action in ["Importer des connexions", "Exporter les connexions"] {
            assert!(INDEX_HTML.contains(&format!("data-act=\"{action}\"")), "{action}");
            assert!(APP_JS.contains(&format!("case \"{action}\"")), "{action}");
        }
    }
}
