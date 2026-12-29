//! Surveillance des fichiers locaux (`FileChangeWatcher`) : debounce, une
//! notification par rafale, fichiers suivis uniquement. Fixtures fictives.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use moskito_sync::FileChangeWatcher;

use common::{remove_dir, temp_dir};

#[test]
fn ecriture_declenche_une_notification_apres_debounce() {
    let dir = temp_dir("moskito-watcher");
    let file = dir.join("connections.xml");
    std::fs::write(&file, "v1").unwrap();

    let compteur = Arc::new(AtomicUsize::new(0));
    let fil = Arc::clone(&compteur);
    let _watcher = FileChangeWatcher::new(
        [dir.clone()],
        ["connections.xml".to_string()],
        Duration::from_millis(100),
        move || {
            fil.fetch_add(1, Ordering::SeqCst);
        },
    );

    std::fs::write(&file, "v2").unwrap();
    std::thread::sleep(Duration::from_millis(600));
    assert!(compteur.load(Ordering::SeqCst) >= 1);

    remove_dir(&dir);
}

#[test]
fn rafale_d_ecritures_une_seule_notification() {
    let dir = temp_dir("moskito-watcher");
    let file = dir.join("connections.xml");
    std::fs::write(&file, "v1").unwrap();

    let compteur = Arc::new(AtomicUsize::new(0));
    let fil = Arc::clone(&compteur);
    let _watcher = FileChangeWatcher::new(
        [dir.clone()],
        ["connections.xml".to_string()],
        Duration::from_millis(200),
        move || {
            fil.fetch_add(1, Ordering::SeqCst);
        },
    );

    // Rafale : cinq écritures rapides, une seule notification ~200 ms après.
    for i in 0..5 {
        std::fs::write(&file, format!("v{i}")).unwrap();
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(600));
    let vues = compteur.load(Ordering::SeqCst);
    assert!((1..=2).contains(&vues), "notifications : {vues}");

    remove_dir(&dir);
}

#[test]
fn fichiers_non_suivis_ignores() {
    let dir = temp_dir("moskito-watcher");
    let autre = dir.join("autre.txt");
    std::fs::write(&autre, "v1").unwrap();

    let compteur = Arc::new(AtomicUsize::new(0));
    let fil = Arc::clone(&compteur);
    let _watcher = FileChangeWatcher::new(
        [dir.clone()],
        ["connections.xml".to_string()],
        Duration::from_millis(100),
        move || {
            fil.fetch_add(1, Ordering::SeqCst);
        },
    );

    std::fs::write(&autre, "v2").unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(compteur.load(Ordering::SeqCst), 0);

    remove_dir(&dir);
}
