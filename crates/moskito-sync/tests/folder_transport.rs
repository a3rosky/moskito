//! Transport « dossier partagé » : round-trip des blobs chiffrés, versions
//! monotones, écriture conditionnelle (If-Match), lecture tolérante des
//! fichiers en cours d'écriture (repris au tour suivant), écriture atomique.
//! Fixtures fictives uniquement.

mod common;

use moskito_sync::state::hash;
use moskito_sync::{FolderSyncTransport, SyncError, SyncTransport};

use common::{remove_dir, temp_dir};

/// Contenu factice d'un blob (paquet opaque, ici sans chiffrement réel).
fn blob(content: &str) -> Vec<u8> {
    let mut data = b"MKSV1-factice-".to_vec();
    data.extend_from_slice(content.as_bytes());
    data
}

#[test]
fn creation_puis_lecture_round_trip() {
    let dir = temp_dir("moskito-folder");
    let mut transport = FolderSyncTransport::new(&dir);
    let content = blob("connexions v1");

    let created = transport.put("connections", &content, 0).unwrap();
    assert_eq!(created, 1);

    let read = transport.get("connections").unwrap().unwrap();
    assert_eq!(read.content, content);
    assert_eq!(read.info.version, 1);
    assert_eq!(read.info.content_hash.as_deref(), Some(hash(&content).as_str()));

    let list = transport.list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "connections");
    assert_eq!(list[0].version, 1);

    remove_dir(&dir);
}

#[test]
fn blob_inconnu_retourne_none() {
    let dir = temp_dir("moskito-folder");
    let mut transport = FolderSyncTransport::new(&dir);
    assert!(transport.get("connections").unwrap().is_none());
    assert!(transport.list().unwrap().is_empty());

    remove_dir(&dir);
}

#[test]
fn versions_monotones() {
    let dir = temp_dir("moskito-folder");
    let mut transport = FolderSyncTransport::new(&dir);
    transport.put("connections", &blob("v1"), 0).unwrap();
    assert_eq!(transport.put("connections", &blob("v2"), 1).unwrap(), 2);
    assert_eq!(transport.put("connections", &blob("v3"), 2).unwrap(), 3);
    assert_eq!(transport.get("connections").unwrap().unwrap().info.version, 3);

    remove_dir(&dir);
}

#[test]
fn if_match_zero_creation_seule_refuse_lecrasement() {
    let dir = temp_dir("moskito-folder");
    let mut transport = FolderSyncTransport::new(&dir);
    transport.put("connections", &blob("v1"), 0).unwrap();

    let conflict = transport.put("connections", &blob("v2"), 0).unwrap_err();
    assert!(matches!(
        conflict,
        SyncError::VersionConflict { current_version: 1, .. }
    ));

    // Le contenu initial n'a pas été touché.
    assert_eq!(transport.get("connections").unwrap().unwrap().content, blob("v1"));

    remove_dir(&dir);
}

#[test]
fn if_match_obsolete_conflit_avec_la_version_courante() {
    let dir = temp_dir("moskito-folder");
    let mut transport = FolderSyncTransport::new(&dir);
    transport.put("connections", &blob("v1"), 0).unwrap();

    let conflict = transport.put("connections", &blob("v2"), 5).unwrap_err();
    assert!(matches!(
        conflict,
        SyncError::VersionConflict { current_version: 1, .. }
    ));

    remove_dir(&dir);
}

#[test]
fn fichier_en_ecriture_ignore_puis_repris_au_tour_suivant() {
    let dir = temp_dir("moskito-folder");
    let mut transport = FolderSyncTransport::new(&dir);
    transport.put("options", &blob("options v1"), 0).unwrap();

    // Un client de fichiers télécharge encore « connections » : contenu partiel.
    std::fs::write(
        dir.join("connections.blob"),
        "{\"version\":3,\"updatedUtc\":\"2026-01-01T00:00:00Z\",\"cont",
    )
    .unwrap();

    let list = transport.list().unwrap();
    assert_eq!(list.len(), 1); // seulement « options »
    assert!(transport.get("connections").unwrap().is_none());

    // Le téléchargement se termine : le blob devient visible au tour suivant.
    transport.put("connections", &blob("connections v3"), 0).unwrap();
    let list = transport.list().unwrap();
    assert_eq!(list.len(), 2);
    assert!(list.iter().any(|info| info.name == "connections" && info.version == 1));

    remove_dir(&dir);
}

#[test]
fn fichier_partiel_base64_tronque_ignore() {
    let dir = temp_dir("moskito-folder");
    let mut transport = FolderSyncTransport::new(&dir);
    std::fs::write(
        dir.join("connections.blob"),
        "{\"version\":2,\"updatedUtc\":\"2026-01-01T00:00:00Z\",\"content\":\"pas-du-base64!\"}",
    )
    .unwrap();

    assert!(transport.list().unwrap().is_empty());
    assert!(transport.get("connections").unwrap().is_none());

    remove_dir(&dir);
}

#[test]
fn fichiers_temporaires_et_parasites_ignores() {
    let dir = temp_dir("moskito-folder");
    let mut transport = FolderSyncTransport::new(&dir);
    std::fs::write(dir.join("connections.blob.abcdef.tmp"), "{}").unwrap();
    std::fs::write(dir.join(".DS_Store"), "parasite").unwrap();
    std::fs::write(dir.join("desktop.ini"), "parasite").unwrap();
    std::fs::write(dir.join("notes.txt"), "parasite").unwrap();

    assert!(transport.list().unwrap().is_empty());

    remove_dir(&dir);
}

#[test]
fn ecriture_atomique_aucun_temporaire_residuel() {
    let dir = temp_dir("moskito-folder");
    let mut transport = FolderSyncTransport::new(&dir);
    transport.put("connections", &blob("v1"), 0).unwrap();
    transport.put("connections", &blob("v2"), 1).unwrap();

    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter(|entry| {
            entry.as_ref().unwrap().file_name().to_string_lossy().ends_with(".tmp")
        })
        .collect();
    assert!(leftovers.is_empty());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);

    remove_dir(&dir);
}

#[test]
fn dossier_inexistant_liste_vide_puis_cree_a_ecriture() {
    let dir = temp_dir("moskito-folder");
    let missing = dir.join("dossier-inexistant");
    let mut transport = FolderSyncTransport::new(&missing);

    assert!(transport.list().unwrap().is_empty());

    transport.put("connections", &blob("v1"), 0).unwrap();
    assert!(missing.join("connections.blob").exists());

    remove_dir(&dir);
}

#[test]
fn nom_invalide_refuse() {
    let dir = temp_dir("moskito-folder");
    let mut transport = FolderSyncTransport::new(&dir);

    for name in ["invalide/chemin", "../evil", "UPPER", ""] {
        assert!(matches!(
            transport.put(name, &blob("x"), 0),
            Err(SyncError::InvalidName(_))
        ));
        assert!(transport.get(name).unwrap().is_none());
    }

    remove_dir(&dir);
}

#[test]
fn state_key_distingue_les_dossiers() {
    let dir = temp_dir("moskito-folder");
    let first = FolderSyncTransport::new(dir.join("dossier-a"));
    let second = FolderSyncTransport::new(dir.join("dossier-b"));
    let same = FolderSyncTransport::new(dir.join("dossier-a"));

    assert_ne!(first.key(), second.key());
    assert_eq!(first.key(), same.key());
    assert!(first.key().starts_with("folder:"));

    remove_dir(&dir);
}
