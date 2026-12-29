//! Changement de mode de synchro (serveur ↔ dossier partagé) sans perte de
//! données : l'état local reste la référence, le premier cycle sur un nouveau
//! transport pousse l'intégralité du local, les blobs distants plus récents
//! s'appliquent selon les mêmes règles de merge (LWW sans perte). Le moteur est
//! unique : seuls les transports diffèrent. Fixtures fictives uniquement.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use moskito_sync::{
    crypto, state, FolderSyncTransport, SharedSecret, SyncBlobSpec, SyncEngine, SyncMode,
    SyncStateStore, SyncStatus, SyncTransport,
};

use common::{remove_dir, temp_dir, FakeTransport, SECRET};

fn new_engine<T: SyncTransport>(
    transport: T,
    file_path: &Path,
    state_path: &Path,
) -> SyncEngine<T, SharedSecret> {
    let state = SyncStateStore::new(state_path, &transport.key());
    let mut engine = SyncEngine::new(
        SyncMode::Folder,
        transport,
        state,
        SharedSecret::new(Some(SECRET)),
    );
    engine.add_blob(SyncBlobSpec::new("connections", file_path));
    engine
}

fn chiffre(contenu: &str) -> Vec<u8> {
    crypto::encrypt(contenu.as_bytes(), SECRET).unwrap()
}

/// Écrit un blob de dossier partagé avec un horodatage arbitraire (enveloppe du
/// protocole, comme le ferait une autre machine).
fn ecrire_blob_dossier(folder: &Path, name: &str, version: u64, updated: SystemTime, cipher: &[u8]) {
    use base64::engine::general_purpose::STANDARD as BASE64;
    use base64::Engine;

    std::fs::create_dir_all(folder).unwrap();
    let seconds = updated
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    let (y, mo, d) = civil_from_days(days);
    let json = format!(
        "{{\"version\":{version},\"updatedUtc\":\"{y:04}-{mo:02}-{d:02}T{:02}:{:02}:{:02}Z\",\"content\":\"{}\"}}",
        rest / 3600,
        (rest % 3600) / 60,
        rest % 60,
        BASE64.encode(cipher)
    );
    std::fs::write(folder.join(format!("{name}.blob")), json).unwrap();
}

/// Conversion jours → date civile (algorithme de H. Hinnant), pour les fixtures.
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

fn conflict_backups(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .unwrap()
        .filter(|entry| {
            entry
                .as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("connections.xml.conflict-")
        })
        .map(|entry| entry.unwrap().path())
        .collect()
}

// ----- Moteur sur le transport dossier -----

#[test]
fn dossier_partage_pousse_le_local_chiffre() {
    let dir = temp_dir("moskito-switch");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    let folder = dir.join("partage");
    std::fs::write(&file, "connexions v1").unwrap();

    let mut engine = new_engine(FolderSyncTransport::new(&folder), &file, &state);
    let report = engine.sync_once().unwrap();

    let read = FolderSyncTransport::new(&folder).get("connections").unwrap().unwrap();
    assert_eq!(crypto::decrypt(&read.content, SECRET).unwrap(), b"connexions v1");
    assert_eq!(report.status, SyncStatus::Idle);

    // Le fichier partagé ne contient jamais le contenu en clair.
    let brut = std::fs::read_to_string(folder.join("connections.blob")).unwrap();
    assert!(!brut.contains("connexions v1"));

    remove_dir(&dir);
}

#[test]
fn dossier_partage_deux_machines_echangent_sans_serveur() {
    let dir = temp_dir("moskito-switch");
    let folder = dir.join("partage");
    let file_a = dir.join("machine-a.xml");
    let file_b = dir.join("machine-b.xml");
    let state_a = dir.join("etat-a.json");
    let state_b = dir.join("etat-b.json");

    // La machine A pousse.
    std::fs::write(&file_a, "v1 commune").unwrap();
    new_engine(FolderSyncTransport::new(&folder), &file_a, &state_a)
        .sync_once()
        .unwrap();

    // La machine B récupère (première rencontre, pas de local).
    new_engine(FolderSyncTransport::new(&folder), &file_b, &state_b)
        .sync_once()
        .unwrap();
    assert_eq!(std::fs::read_to_string(&file_b).unwrap(), "v1 commune");

    // B modifie, A reçoit — merge identique au mode serveur.
    std::fs::write(&file_b, "v2 de B").unwrap();
    new_engine(FolderSyncTransport::new(&folder), &file_b, &state_b)
        .sync_once()
        .unwrap();
    new_engine(FolderSyncTransport::new(&folder), &file_a, &state_a)
        .sync_once()
        .unwrap();

    assert_eq!(std::fs::read_to_string(&file_a).unwrap(), "v2 de B");

    remove_dir(&dir);
}

#[test]
fn dossier_partage_fichier_abime_ignore_et_local_intact() {
    let dir = temp_dir("moskito-switch");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    let folder = dir.join("partage");
    std::fs::write(&file, "v1").unwrap();

    let mut engine = new_engine(FolderSyncTransport::new(&folder), &file, &state);
    engine.sync_once().unwrap();

    // Téléchargement interrompu du client de fichiers : repris au tour suivant.
    std::fs::write(folder.join("connections.blob"), "{\"version\":9,\"cont").unwrap();
    let report = engine.sync_once().unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "v1");
    assert_eq!(report.status, SyncStatus::Idle);

    // Le fichier redevient valide : la synchro reprend.
    ecrire_blob_dossier(&folder, "connections", 2, SystemTime::now(), &chiffre("v2 distante"));
    engine.sync_once().unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "v2 distante");

    remove_dir(&dir);
}

#[test]
fn dossier_partage_reecriture_en_place_detectee_et_sauvegardee() {
    let dir = temp_dir("moskito-switch");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    let folder = dir.join("partage");
    std::fs::write(&file, "v1").unwrap();

    let mut engine = new_engine(FolderSyncTransport::new(&folder), &file, &state);
    engine.sync_once().unwrap();

    // Un autre écrivain remplace le contenu sans coordination (même version) :
    // l'empreinte distante trahit la réécriture, la copie locale est conservée.
    ecrire_blob_dossier(&folder, "connections", 1, SystemTime::now(), &chiffre("v1 concurrente"));
    let report = engine.sync_once().unwrap();

    assert_eq!(std::fs::read_to_string(&file).unwrap(), "v1 concurrente");
    let backups = conflict_backups(&dir);
    assert_eq!(backups.len(), 1);
    assert_eq!(std::fs::read_to_string(&backups[0]).unwrap(), "v1");
    assert_eq!(report.status, SyncStatus::Conflict);

    remove_dir(&dir);
}

// ----- Changement de mode sans perte -----

#[test]
fn switch_serveur_vers_dossier_premier_cycle_pousse_tout() {
    let dir = temp_dir("moskito-switch");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    let folder = dir.join("partage");
    std::fs::write(&file, "contenu local").unwrap();

    let serveur = FakeTransport::new("server:demo");
    new_engine(serveur.clone(), &file, &state).sync_once().unwrap();
    assert_eq!(serveur.blob("connections").unwrap().0, 1);

    // Changement de mode : le local — même inchangé — est poussé en entier vers
    // le nouveau transport.
    let mut engine2 = new_engine(FolderSyncTransport::new(&folder), &file, &state);
    engine2.sync_once().unwrap();

    let read = FolderSyncTransport::new(&folder).get("connections").unwrap().unwrap();
    assert_eq!(crypto::decrypt(&read.content, SECRET).unwrap(), b"contenu local");

    remove_dir(&dir);
}

#[test]
fn switch_vers_dossier_distant_plus_recent_applique_avec_backup() {
    let dir = temp_dir("moskito-switch");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    let folder = dir.join("partage");

    // Le dossier contient déjà un blob plus récent que le fichier local (horloge
    // de la machine : le fichier vient d'être écrit, le blob est daté du futur).
    let futur = SystemTime::now() + Duration::from_secs(3600);
    ecrire_blob_dossier(&folder, "connections", 1, futur, &chiffre("v2 distante"));
    std::fs::write(&file, "v1 locale").unwrap();

    let mut engine = new_engine(FolderSyncTransport::new(&folder), &file, &state);
    let report = engine.sync_once().unwrap();

    // Le distant plus récent s'applique, la copie locale est conservée.
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "v2 distante");
    let backups = conflict_backups(&dir);
    assert_eq!(backups.len(), 1);
    assert_eq!(std::fs::read_to_string(&backups[0]).unwrap(), "v1 locale");
    assert_eq!(report.status, SyncStatus::Conflict);

    remove_dir(&dir);
}

#[test]
fn switch_vers_dossier_local_plus_recent_pousse_par_dessus_le_distant() {
    let dir = temp_dir("moskito-switch");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    let folder = dir.join("partage");

    // Le dossier contient un blob plus ancien (ancienne synchro d'une autre machine).
    let vieux = SystemTime::UNIX_EPOCH + Duration::from_secs(1_577_836_800); // 2020-01-01
    ecrire_blob_dossier(&folder, "connections", 7, vieux, &chiffre("vieux contenu"));
    std::fs::write(&file, "contenu neuf").unwrap();

    let mut engine = new_engine(FolderSyncTransport::new(&folder), &file, &state);
    let report = engine.sync_once().unwrap();

    // L'état local reste la référence : poussée complète par-dessus le distant,
    // versions monotones, aucune copie locale perdue.
    let read = FolderSyncTransport::new(&folder).get("connections").unwrap().unwrap();
    assert_eq!(read.info.version, 8);
    assert_eq!(crypto::decrypt(&read.content, SECRET).unwrap(), b"contenu neuf");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "contenu neuf");
    assert!(conflict_backups(&dir).is_empty());
    assert_eq!(report.status, SyncStatus::Idle);
    // Le contenu distant écrasé reste disponible sur ce poste.
    let copies: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains(".distant-"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect();
    assert_eq!(copies, vec!["vieux contenu".to_string()]);

    remove_dir(&dir);
}

#[test]
fn switch_retour_serveur_reprend_ou_ca_arrete() {
    let dir = temp_dir("moskito-switch");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    let folder = dir.join("partage");
    std::fs::write(&file, "v1").unwrap();

    let serveur = FakeTransport::new("server:demo");
    new_engine(serveur.clone(), &file, &state).sync_once().unwrap();

    // Mode dossier : la modification locale est poussée vers le dossier.
    std::fs::write(&file, "v2").unwrap();
    new_engine(FolderSyncTransport::new(&folder), &file, &state)
        .sync_once()
        .unwrap();
    let read = FolderSyncTransport::new(&folder).get("connections").unwrap().unwrap();
    assert_eq!(crypto::decrypt(&read.content, SECRET).unwrap(), b"v2");

    // Retour au serveur : chaque transport reprend sa propre file d'attente.
    new_engine(serveur.clone(), &file, &state).sync_once().unwrap();
    let (version, content) = serveur.blob("connections").unwrap();
    assert_eq!(version, 2);
    assert_eq!(crypto::decrypt(&content, SECRET).unwrap(), b"v2");

    remove_dir(&dir);
}

// ----- Merge identique sur les deux transports -----

/// Scénario de conflit de référence : les deux côtés modifient le même blob.
/// La règle (LWW sans perte) doit être identique quel que soit le transport.
fn verifier_conflit_lww<T: SyncTransport>(
    transport: T,
    file: &Path,
    state: &Path,
    dir: &Path,
    pousse_distant: impl FnOnce(),
) {
    std::fs::write(file, "v1").unwrap();
    let mut engine = new_engine(transport, file, state);
    engine.sync_once().unwrap();

    // L'autre machine pousse v2 pendant qu'on modifie en local.
    pousse_distant();
    std::fs::write(file, "v2 locale concurrente").unwrap();
    let report = engine.sync_once().unwrap();

    assert_eq!(std::fs::read_to_string(file).unwrap(), "v2 distante");
    let backups = conflict_backups(dir);
    assert_eq!(backups.len(), 1);
    assert_eq!(std::fs::read_to_string(&backups[0]).unwrap(), "v2 locale concurrente");
    assert_eq!(report.status, SyncStatus::Conflict);
}

#[test]
fn conflit_lww_identique_sur_le_serveur() {
    let dir = temp_dir("moskito-switch");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");

    let serveur = FakeTransport::new("server:demo");
    verifier_conflit_lww(serveur.clone(), &file, &state, &dir, || {
        serveur.set_blob("connections", 2, chiffre("v2 distante"));
    });

    remove_dir(&dir);
}

#[test]
fn conflit_lww_identique_sur_le_dossier_partage() {
    let dir = temp_dir("moskito-switch");
    let file = dir.join("connections.xml");
    let state = dir.join("sync-state.json");
    let folder = dir.join("partage");

    verifier_conflit_lww(
        FolderSyncTransport::new(&folder),
        &file,
        &state,
        &dir,
        || {
            let mut transport = FolderSyncTransport::new(&folder);
            transport.put("connections", &chiffre("v2 distante"), 1).unwrap();
        },
    );

    remove_dir(&dir);
}

// ----- État par transport conservé lors du switch -----

#[test]
fn etat_par_transport_conserve_lors_du_switch() {
    let dir = temp_dir("moskito-switch");
    let file = dir.join("connections.xml");
    let state_path = dir.join("sync-state.json");
    let folder = dir.join("partage");
    std::fs::write(&file, "v1").unwrap();

    let serveur = FakeTransport::new("server:demo");
    new_engine(serveur.clone(), &file, &state_path).sync_once().unwrap();

    // Le dossier partagé repart d'une section neuve mais l'état serveur survit.
    new_engine(FolderSyncTransport::new(&folder), &file, &state_path)
        .sync_once()
        .unwrap();
    let store = SyncStateStore::new(&state_path, "server:demo");
    let (local_hash, remote_version, _) = store.get("connections");
    assert_eq!(local_hash.as_deref(), Some(state::hash(b"v1").as_str()));
    assert_eq!(remote_version, 1);

    remove_dir(&dir);
}
