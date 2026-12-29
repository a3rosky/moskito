//! État de synchronisation (`sync-state.json`) : sections par transport,
//! migration de l'ancien format, empreintes, persistance atomique.
//! Fixtures fictives uniquement.

mod common;

use moskito_sync::state::hash;
use moskito_sync::SyncStateStore;

use common::{remove_dir, temp_dir};

#[test]
fn migration_ancien_format() {
    let dir = temp_dir("moskito-state");
    let path = dir.join("sync-state.json");

    // Format antérieur aux modes multiples : une seule section implicite.
    std::fs::write(
        &path,
        "{\"LastSyncUtc\":\"2026-01-01T00:00:00Z\",\"Blobs\":{\"connections\":{\"LocalHash\":\"abc\",\"RemoteVersion\":5}}}",
    )
    .unwrap();

    let store = SyncStateStore::new(&path, "server:demo");
    let (local_hash, remote_version, remote_hash) = store.get("connections");
    assert_eq!(local_hash.as_deref(), Some("abc"));
    assert_eq!(remote_version, 5);
    assert_eq!(remote_hash, None);
    assert!(store.last_sync_utc().is_some());

    // La migration est persistée et lisible par la suite.
    store.save();
    let reloaded = SyncStateStore::new(&path, "server:demo");
    assert_eq!(reloaded.get("connections").1, 5);

    remove_dir(&dir);
}

#[test]
fn sections_independantes_par_transport() {
    let dir = temp_dir("moskito-state");
    let path = dir.join("sync-state.json");

    let mut serveur = SyncStateStore::new(&path, "server:demo");
    serveur.set("connections", Some("hash-serveur"), 3, Some("empreinte-3"));
    serveur.save();

    // Un nouveau transport repart d'une section neuve (premier cycle = poussée complète).
    let dossier = SyncStateStore::new(&path, "folder:demo");
    let (local_hash, remote_version, _) = dossier.get("connections");
    assert_eq!(local_hash, None);
    assert_eq!(remote_version, 0);

    // Revenir à un ancien transport reprend exactement où la synchro s'était arrêtée.
    let serveur2 = SyncStateStore::new(&path, "server:demo");
    let (local_hash2, remote_version2, remote_hash2) = serveur2.get("connections");
    assert_eq!(local_hash2.as_deref(), Some("hash-serveur"));
    assert_eq!(remote_version2, 3);
    assert_eq!(remote_hash2.as_deref(), Some("empreinte-3"));

    remove_dir(&dir);
}

#[test]
fn etat_illisible_repart_dun_etat_vide() {
    let dir = temp_dir("moskito-state");
    let path = dir.join("sync-state.json");
    std::fs::write(&path, "pas du json").unwrap();

    let store = SyncStateStore::new(&path, "server:demo");
    assert_eq!(store.get("connections"), (None, 0, None));

    remove_dir(&dir);
}

#[test]
fn ecriture_atomique_sans_temporaire_residuel() {
    let dir = temp_dir("moskito-state");
    let path = dir.join("sync-state.json");

    let mut store = SyncStateStore::new(&path, "server:demo");
    store.set("connections", Some("hash"), 1, Some("empreinte"));
    store.save();

    assert!(path.exists());
    assert!(std::fs::read_dir(&dir).unwrap().all(|entry| {
        !entry.unwrap().file_name().to_string_lossy().ends_with(".tmp")
    }));

    remove_dir(&dir);
}

#[test]
fn empreinte_sha256_hexadecimale() {
    // Vecteur figé SHA-256 de « abc ».
    assert_eq!(
        hash(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}
