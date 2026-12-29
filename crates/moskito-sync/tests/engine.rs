//! Moteur de synchro offline-first : poussée des modifications locales, pull
//! des versions distantes, conflits LWW (backup `*.conflict-<date>`), file
//! d'attente hors ligne, secret obligatoire — jamais de perte de données.
//! Fixtures fictives uniquement.

mod common;

use moskito_sync::{
    crypto, state, SharedSecret, SyncBlobSpec, SyncEngine, SyncError, SyncMode, SyncStateStore,
    SyncStatus, SyncTransport,
};

use common::{contains, remove_dir, temp_dir, FakeTransport, SECRET};

fn new_engine(
    transport: FakeTransport,
    file_path: &std::path::Path,
    state_path: &std::path::Path,
    with_secret: bool,
) -> SyncEngine<FakeTransport, SharedSecret> {
    let state = SyncStateStore::new(state_path, &transport.key());
    let secret = SharedSecret::new(with_secret.then_some(SECRET));
    let mut engine = SyncEngine::new(SyncMode::Server, transport, state, secret);
    engine.add_blob(SyncBlobSpec::new("connections", file_path));
    engine
}

// ----- Poussée -----

#[test]
fn premiere_synchro_pousse_le_local_chiffre() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    std::fs::write(&file, "connexions v1").unwrap();

    let transport = FakeTransport::new("default");
    let mut engine = new_engine(transport.clone(), &file, &state, true);
    let report = engine.sync_once().unwrap();

    let (version, content) = transport.blob("connections").unwrap();
    assert_eq!(version, 1);
    assert_eq!(crypto::decrypt(&content, SECRET).unwrap(), b"connexions v1");
    assert_eq!(report.status, SyncStatus::Idle);
    assert_eq!(report.pushed, vec!["connections".to_string()]);

    remove_dir(&dir);
}

#[test]
fn modification_locale_re_poussee() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    std::fs::write(&file, "v1").unwrap();

    let transport = FakeTransport::new("default");
    let mut engine = new_engine(transport.clone(), &file, &state, true);
    engine.sync_once().unwrap();

    std::fs::write(&file, "v2").unwrap();
    engine.sync_once().unwrap();

    let (version, content) = transport.blob("connections").unwrap();
    assert_eq!(version, 2);
    assert_eq!(crypto::decrypt(&content, SECRET).unwrap(), b"v2");

    remove_dir(&dir);
}

#[test]
fn le_distant_ne_voit_jamais_le_contenu_en_clair() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    std::fs::write(&file, "mot-de-passe-demo-caché").unwrap();

    let transport = FakeTransport::new("default");
    let mut engine = new_engine(transport.clone(), &file, &state, true);
    engine.sync_once().unwrap();

    let (_, stored) = transport.blob("connections").unwrap();
    assert!(
        !contains(&stored, "mot-de-passe-demo".as_bytes()),
        "Fragment en clair détecté dans le blob distant."
    );

    remove_dir(&dir);
}

// ----- Pull -----

#[test]
fn version_distante_plus_recente_appliquee_en_local() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    std::fs::write(&file, "v1 locale").unwrap();

    let transport = FakeTransport::new("default");
    let mut engine = new_engine(transport.clone(), &file, &state, true);
    engine.sync_once().unwrap();

    // Une autre machine pousse v2.
    transport.set_blob("connections", 2, crypto::encrypt("v2 distante".as_bytes(), SECRET).unwrap());
    let report = engine.sync_once().unwrap();

    assert_eq!(std::fs::read_to_string(&file).unwrap(), "v2 distante");
    assert_eq!(report.status, SyncStatus::Idle);
    assert_eq!(report.applied, vec!["connections".to_string()]);

    remove_dir(&dir);
}

#[test]
fn import_remote_remplace_le_local_mais_sauvegarde_la_copie_locale() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    std::fs::write(&file, "v1 locale").unwrap();

    let transport = FakeTransport::new("default");
    let mut engine = new_engine(transport.clone(), &file, &state, true);
    engine.sync_once().unwrap();

    transport.set_blob("connections", 2, crypto::encrypt("v2 distante".as_bytes(), SECRET).unwrap());
    std::fs::write(&file, "v3 locale non poussée").unwrap();
    engine.import_remote().unwrap();

    assert_eq!(std::fs::read_to_string(&file).unwrap(), "v2 distante");
    let backups: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter(|entry| {
            entry
                .as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("connections.xml.conflict-")
        })
        .collect();
    assert_eq!(backups.len(), 1);
    let backup = backups[0].as_ref().unwrap().path();
    assert_eq!(std::fs::read_to_string(backup).unwrap(), "v3 locale non poussée");

    remove_dir(&dir);
}

#[test]
fn apply_remote_importe_un_seul_blob() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    std::fs::write(&file, "local").unwrap();

    let transport = FakeTransport::new("default");
    let mut engine = new_engine(transport.clone(), &file, &state, true);
    engine.sync_once().unwrap();

    transport.set_blob("connections", 2, crypto::encrypt("distant".as_bytes(), SECRET).unwrap());
    assert!(engine.apply_remote("connections").unwrap());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "distant");

    // Blob jamais déposé : rien à appliquer (erreur « blob non suivi »).
    transport.set_blob("vault", 1, crypto::encrypt("coffre".as_bytes(), SECRET).unwrap());
    assert!(matches!(
        engine.apply_remote("jamais-suivi"),
        Err(SyncError::State(_))
    ));

    remove_dir(&dir);
}

// ----- Conflits -----

#[test]
fn conflit_deux_cotes_modifies_backup_local_puis_distant_applique() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    std::fs::write(&file, "v1").unwrap();

    let transport = FakeTransport::new("default");
    let mut engine = new_engine(transport.clone(), &file, &state, true);
    engine.sync_once().unwrap();

    // L'autre machine pousse v2 pendant qu'on modifie en local.
    transport.set_blob("connections", 2, crypto::encrypt("v2 distante".as_bytes(), SECRET).unwrap());
    std::fs::write(&file, "v2 locale concurrente").unwrap();
    let report = engine.sync_once().unwrap();

    // LWW documenté : le distant s'applique, la copie locale est conservée.
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "v2 distante");
    let backups: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter(|entry| {
            entry
                .as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("connections.xml.conflict-")
        })
        .collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(
        std::fs::read_to_string(backups[0].as_ref().unwrap().path()).unwrap(),
        "v2 locale concurrente"
    );
    assert_eq!(report.status, SyncStatus::Conflict);
    assert_eq!(engine.conflicts().len(), 1);

    remove_dir(&dir);
}

#[test]
fn conflit_ne_perd_jamais_la_copie_locale() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    std::fs::write(&file, "précieux").unwrap();

    let transport = FakeTransport::new("default");
    let mut engine = new_engine(transport.clone(), &file, &state, true);
    engine.sync_once().unwrap();

    transport.set_blob("connections", 2, crypto::encrypt("autre".as_bytes(), SECRET).unwrap());
    std::fs::write(&file, "précieux modifié").unwrap();
    engine.sync_once().unwrap();

    // Toutes les données locales restent lisibles quelque part.
    let contents: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter(|entry| {
            entry
                .as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("connections.xml")
        })
        .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect();
    assert!(contents.iter().any(|text| text == "précieux modifié"));

    remove_dir(&dir);
}

#[test]
fn suppression_locale_ne_se_propage_jamais() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    std::fs::write(&file, "v1").unwrap();

    let transport = FakeTransport::new("default");
    let mut engine = new_engine(transport.clone(), &file, &state, true);
    engine.sync_once().unwrap();

    std::fs::remove_file(&file).unwrap();
    engine.sync_once().unwrap();

    // Le blob distant survit à la suppression locale.
    let (version, content) = transport.blob("connections").unwrap();
    assert_eq!(version, 1);
    assert_eq!(crypto::decrypt(&content, SECRET).unwrap(), b"v1");

    remove_dir(&dir);
}

// ----- Offline-first -----

#[test]
fn hors_ligne_etat_offline_puis_reprise_avec_la_file_d_attente() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    std::fs::write(&file, "v1").unwrap();

    let transport = FakeTransport::new("default");
    let mut engine = new_engine(transport.clone(), &file, &state, true);

    transport.set_offline(true);
    assert!(matches!(engine.sync_once(), Err(SyncError::RemoteUnreachable(_))));
    assert_eq!(engine.current().status, SyncStatus::Offline);
    assert!(transport.is_empty());

    // Le réseau revient : la modification en attente est poussée.
    transport.set_offline(false);
    std::fs::write(&file, "v2 en attente").unwrap();
    let report = engine.sync_once().unwrap();

    let (_, content) = transport.blob("connections").unwrap();
    assert_eq!(crypto::decrypt(&content, SECRET).unwrap(), b"v2 en attente");
    assert_eq!(report.status, SyncStatus::Idle);

    remove_dir(&dir);
}

#[test]
fn file_d_attente_persistee_entre_les_sessions() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    std::fs::write(&file, "v1").unwrap();

    let transport = FakeTransport::new("default");
    let mut first = new_engine(transport.clone(), &file, &state, true);
    transport.set_offline(true);
    assert!(first.sync_once().is_err());
    drop(first); // état sauvegardé sur disque le cas échéant

    transport.set_offline(false);
    std::fs::write(&file, "v2 persistante").unwrap();
    let mut second = new_engine(transport.clone(), &file, &state, true);
    second.sync_once().unwrap();

    let (_, content) = transport.blob("connections").unwrap();
    assert_eq!(crypto::decrypt(&content, SECRET).unwrap(), b"v2 persistante");

    remove_dir(&dir);
}

// ----- Secret -----

#[test]
fn sans_secret_rien_nest_synchronise() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    std::fs::write(&file, "données sensibles").unwrap();

    let transport = FakeTransport::new("default");
    let mut engine = new_engine(transport.clone(), &file, &state, false);
    let report = engine.sync_once().unwrap();

    assert!(transport.is_empty());
    assert_eq!(report.status, SyncStatus::Idle);
    assert!(engine.current().message.contains("secret"));

    remove_dir(&dir);
}

#[test]
fn secret_incorrect_necrase_jamais_le_local() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    std::fs::write(&file, "contenu local").unwrap();

    let transport = FakeTransport::new("default");
    let mut engine = new_engine(transport.clone(), &file, &state, true);
    engine.sync_once().unwrap();

    // Le distant est chiffré avec un autre secret : le local doit rester intact.
    transport.set_blob("connections", 2, crypto::encrypt("distant".as_bytes(), "autre-secret").unwrap());
    let report = engine.sync_once().unwrap();

    assert_eq!(std::fs::read_to_string(&file).unwrap(), "contenu local");
    assert_eq!(report.status, SyncStatus::Error);
    assert!(!report.errors.is_empty());

    remove_dir(&dir);
}

// ----- Mode désactivé et backoff -----

#[test]
fn mode_desactive_ne_touche_a_rien() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    std::fs::write(&file, "v1").unwrap();

    let transport = FakeTransport::new("default");
    let state_store = SyncStateStore::new(&state, &transport.key());
    let mut engine = SyncEngine::new(
        SyncMode::Off,
        transport.clone(),
        state_store,
        SharedSecret::new(Some(SECRET)),
    );
    engine.add_blob(SyncBlobSpec::new("connections", &file));

    let report = engine.sync_once().unwrap();
    assert!(transport.is_empty());
    assert_eq!(report.status, SyncStatus::Idle);
    assert_eq!(report.message, "Synchronisation inactive.");

    remove_dir(&dir);
}

#[test]
fn backoff_exponentiel_plafonne() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");

    let transport = FakeTransport::new("default");
    let mut engine = new_engine(transport.clone(), &file, &state, true);
    transport.set_offline(true);

    assert_eq!(engine.next_delay(), std::time::Duration::from_secs(5)); // pull périodique
    engine.sync_once().unwrap_err();
    assert_eq!(engine.next_delay(), std::time::Duration::from_secs(5));
    engine.sync_once().unwrap_err();
    assert_eq!(engine.next_delay(), std::time::Duration::from_secs(10));
    for _ in 0..10 {
        engine.sync_once().unwrap_err();
    }
    assert_eq!(engine.next_delay(), std::time::Duration::from_secs(300)); // plafond 5 min

    remove_dir(&dir);
}

// ----- Empreinte distante (réécriture en place) -----

#[test]
fn empreinte_locale_suivie_par_l_etat() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state_path = dir.join("sync-state.json");
    std::fs::write(&file, "v1").unwrap();

    let transport = FakeTransport::new("default");
    let mut engine = new_engine(transport.clone(), &file, &state_path, true);
    engine.sync_once().unwrap();

    // L'état mémorise l'empreinte du clair local et celle du blob chiffré.
    let store = SyncStateStore::new(&state_path, &transport.key());
    let (local_hash, remote_version, remote_hash) = store.get("connections");
    assert_eq!(local_hash.as_deref(), Some(state::hash(b"v1").as_str()));
    assert_eq!(remote_version, 1);
    assert!(remote_hash.is_some());

    remove_dir(&dir);
}

// ----- Retours en arrière et copies -----

/// Un serveur restauré (version plus petite) ne doit pas remplacer le local.
#[test]
fn une_version_distante_plus_ancienne_n_est_pas_appliquee() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    std::fs::write(&file, "v1").unwrap();
    let transport = FakeTransport::new("default");
    let mut engine = new_engine(transport.clone(), &file, &state, true);
    engine.sync_once().unwrap();
    let (_, ancien) = transport.blob("connections").unwrap();
    std::fs::write(&file, "v2").unwrap();
    engine.sync_once().unwrap();

    transport.set_blob("connections", 1, ancien);
    let report = engine.sync_once().unwrap();

    assert_eq!(std::fs::read_to_string(&file).unwrap(), "v2");
    assert_eq!(report.status, SyncStatus::Error);
    assert!(report.message.contains("plus ancienne"), "{}", report.message);
}

/// Un ancien contenu redonné sous un numéro plus grand est reconnu.
#[test]
fn un_ancien_contenu_rejoue_n_est_pas_applique() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    std::fs::write(&file, "v1").unwrap();
    let transport = FakeTransport::new("default");
    let mut engine = new_engine(transport.clone(), &file, &state, true);
    engine.sync_once().unwrap();
    let (_, ancien) = transport.blob("connections").unwrap();
    std::fs::write(&file, "v2").unwrap();
    engine.sync_once().unwrap();

    transport.set_blob("connections", 9, ancien);
    let report = engine.sync_once().unwrap();

    assert_eq!(std::fs::read_to_string(&file).unwrap(), "v2");
    assert_eq!(report.status, SyncStatus::Error);
    remove_dir(&dir);
}

/// Sortie d'un retour en arrière : renvoyer la version de ce poste.
#[test]
fn imposer_le_local_sort_du_retour_en_arriere_sans_rien_perdre() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    std::fs::write(&file, "v2").unwrap();
    let transport = FakeTransport::new("default");
    let mut engine = new_engine(transport.clone(), &file, &state, true);
    engine.sync_once().unwrap();
    transport.set_blob("connections", 0, crypto::encrypt(b"restaure", SECRET).unwrap());

    engine.imposer_local().unwrap();

    let (_, pousse) = transport.blob("connections").unwrap();
    assert_eq!(crypto::decrypt(&pousse, SECRET).unwrap(), b"v2");
    assert_eq!(engine.sync_once().unwrap().status, SyncStatus::Idle);
    let garde = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().contains(".distant-"));
    assert!(garde);
    remove_dir(&dir);
}

#[test]
fn distant_prioritaire_un_coffre_neuf_n_ecrase_rien() {
    let dir = temp_dir("moskito-engine");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    let folder = dir.join("partage");
    let mut autre = moskito_sync::transport::FolderSyncTransport::new(&folder);
    autre.put("connections", &crypto::encrypt(b"vrai coffre", SECRET).unwrap(), 0).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(30));
    std::fs::write(&file, "coffre neuf").unwrap();

    let mut engine = SyncEngine::new(
        SyncMode::Folder,
        moskito_sync::transport::FolderSyncTransport::new(&folder),
        SyncStateStore::new(&state, "folder:demo"),
        SharedSecret::new(Some(SECRET)),
    );
    engine.add_blob(SyncBlobSpec::new("connections", &file));
    engine.distant_prioritaire(true);
    engine.sync_once().unwrap();

    assert_eq!(std::fs::read_to_string(&file).unwrap(), "vrai coffre");
    remove_dir(&dir);
}
