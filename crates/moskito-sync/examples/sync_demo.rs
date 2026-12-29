//! Démonstration du moteur de synchro : deux « machines » échangent un fichier
//! via un dossier partagé temporaire (cycle complet, conflit, merge sans perte).
//!
//! ```sh
//! ~/.cargo/bin/cargo run -p moskito-sync --example sync_demo
//! ```
//!
//! Données de démonstration uniquement.

use std::fs;
use std::path::PathBuf;

use moskito_sync::{
    crypto, FolderSyncTransport, SharedSecret, SyncBlobSpec, SyncEngine, SyncMode, SyncStateStore,
    SyncTransport,
};

const SECRET: &str = "D3mo-P@ss";

fn main() {
    let demo = std::env::temp_dir().join(format!(
        "moskito-sync-demo-{}",
        std::process::id()
    ));
    let partage = demo.join("partage");
    let machine_a = demo.join("machine-a");
    let machine_b = demo.join("machine-b");
    fs::create_dir_all(&machine_a).expect("dossier machine A");
    fs::create_dir_all(&machine_b).expect("dossier machine B");
    println!("Dossier de démonstration : {}", demo.display());

    // ----- Machine A : première synchro (poussée chiffrée) -----
    let fichier_a = machine_a.join("connections.xml");
    fs::write(&fichier_a, "<Connections>connexions v1</Connections>").expect("fichier A");
    let mut a = moteur(&partage, &fichier_a, &machine_a.join("etat.json"), SyncMode::Folder);
    afficher("A — cycle 1", &a.sync_once().expect("cycle A1"));

    // Le fichier partagé reste opaque (enveloppe MKSV1).
    let brut = fs::read_to_string(partage.join("connections.blob")).unwrap_or_default();
    println!("Fichier partagé lisible en clair ? {}", brut.contains("connexions v1"));

    // ----- Machine B : première rencontre (pull) -----
    let fichier_b = machine_b.join("connections.xml");
    let mut b = moteur(&partage, &fichier_b, &machine_b.join("etat.json"), SyncMode::Folder);
    afficher("B — cycle 1 (pull)", &b.sync_once().expect("cycle B1"));
    println!("B a reçu : {:?}", fs::read_to_string(&fichier_b).unwrap_or_default());

    // ----- Conflit : les deux côtés modifient -----
    fs::write(&fichier_a, "<Connections>version de A</Connections>").expect("fichier A v2");
    fs::write(&fichier_b, "<Connections>version de B</Connections>").expect("fichier B v2");
    afficher("A — cycle 2 (poussée)", &a.sync_once().expect("cycle A2"));
    afficher("B — cycle 2 (conflit LWW)", &b.sync_once().expect("cycle B2"));
    println!("Copies de conflit de B : {:?}", b.conflicts());
    println!(
        "Contenu final côté B (la copie locale est conservée en *.conflict-*) : {:?}",
        fs::read_to_string(&fichier_b).unwrap_or_default()
    );

    // ----- Retour de A : convergence (la version de B est en *.conflict-*) -----
    afficher("A — cycle 3 (convergence)", &a.sync_once().expect("cycle A3"));
    println!("Contenu final côté A : {:?}", fs::read_to_string(&fichier_a).unwrap_or_default());
    println!(
        "Aucune donnée perdue : la version de B reste lisible dans {:?}",
        b.conflicts()
    );

    // ----- Démonstration du chiffrement côté client -----
    let paquet = crypto::encrypt(b"contenu confidentiel", SECRET).expect("chiffrement");
    println!(
        "Paquet MKSV1 : {} octets, le clair n'y apparaît pas : {}",
        paquet.len(),
        !paquet.windows(16).any(|window| window == b"contenu confiden")
    );

    let _ = fs::remove_dir_all(&demo);
    println!("Démonstration terminée.");
}

fn moteur(
    partage: &PathBuf,
    fichier: &PathBuf,
    etat: &PathBuf,
    mode: SyncMode,
) -> SyncEngine<FolderSyncTransport, SharedSecret> {
    let transport = FolderSyncTransport::new(partage);
    let store = SyncStateStore::new(etat, &transport.key());
    let mut engine = SyncEngine::new(mode, transport, store, SharedSecret::new(Some(SECRET)));
    engine.add_blob(SyncBlobSpec::new("connections", fichier));
    engine
}

fn afficher(etape: &str, rapport: &moskito_sync::SyncReport) {
    println!(
        "{etape} : {:?} — {} [poussés : {:?}, appliqués : {:?}, conflits : {:?}]",
        rapport.status, rapport.message, rapport.pushed, rapport.applied, rapport.conflicts
    );
}
