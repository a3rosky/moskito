//! Partage de fichiers Windows : ce qui se vérifie sans serveur.

use std::time::Duration;

use moskito_net::fichiers::{Bilan, Distant, Progression, envoyer_chemin, recevoir_chemin};
use moskito_net::smb::{Acces, Smb};

fn acces(port: u16, utilisateur: &str) -> Acces {
    Acces {
        hote: "127.0.0.1".into(),
        port,
        utilisateur: utilisateur.into(),
        domaine: String::new(),
        mot_de_passe: "demo".into(),
        delai: Duration::from_secs(5),
    }
}

/// Port fermé : le message dit quoi vérifier sur le PC distant.
#[tokio::test]
async fn un_partage_injoignable_dit_quoi_verifier() {
    let port = {
        let ecoute = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        ecoute.local_addr().unwrap().port()
    };
    let message = Smb::ouvrir(&acces(port, "user-demo")).await.err().expect("refus");
    assert!(message.contains("pare-feu"), "{message}");
}

#[tokio::test]
async fn sans_utilisateur_on_le_demande() {
    let message = Smb::ouvrir(&acces(445, "")).await.err().expect("refus");
    assert!(message.contains("utilisateur"), "{message}");
}

/// Parcours complet contre un serveur d'essai, sur 127.0.0.1 : partages `C$` et
/// `Partage`, compte `user-demo` / `mot-de-passe-demo`. Sauté sans serveur :
/// `MOSKITO_SMB_ESSAI=<port> cargo test -p moskito-net --test smb`.
#[tokio::test]
async fn parcours_complet_contre_un_serveur() {
    let Some(port) = std::env::var("MOSKITO_SMB_ESSAI").ok().and_then(|p| p.parse().ok()) else {
        return;
    };
    let mut a = acces(port, "user-demo");
    a.mot_de_passe = "faux".into();
    let refus = Smb::ouvrir(&a).await.err().expect("mot de passe faux");
    assert!(refus.contains("refuse ces identifiants"), "{refus}");
    a.mot_de_passe = "mot-de-passe-demo".into();
    let smb = Smb::ouvrir(&a).await.expect("connexion");

    let partages: Vec<String> = smb.lister("/").await.expect("partages").into_iter().map(|e| e.nom).collect();
    // La casse des noms de partage est celle du serveur.
    let present = |nom: &str| partages.iter().any(|p| p.eq_ignore_ascii_case(nom));
    assert!(present("C$") && present("Partage"), "{partages:?}");
    assert!(!partages.contains(&"IPC$".to_string()), "{partages:?}");
    // Pas de profil à ce nom : on arrive sur C:.
    assert_eq!(smb.dossier("~").await.expect("dossier"), "/C$");

    let base = "/Partage/essai";
    smb.creer_dossier(base).await.expect("dossier");
    // Plus d'un bloc, et un contenu reconnaissable.
    let contenu: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
    let fichier = format!("{base}/données é.bin");
    smb.ecrire(&fichier, &contenu).await.expect("envoi");
    assert_eq!(smb.lire(&fichier, 4_000_000).await.expect("lecture"), contenu);
    // Remplacement d'un fichier présent, sans reste temporaire.
    smb.ecrire(&fichier, b"court").await.expect("remplacement");
    assert_eq!(smb.lire(&fichier, 100).await.expect("lecture"), b"court");
    let noms = |l: Vec<moskito_net::fichiers::Entree>| l.into_iter().map(|e| e.nom).collect::<Vec<_>>();
    assert_eq!(noms(smb.lister(base).await.expect("liste")), ["données é.bin"]);

    smb.creer_fichier(&format!("{base}/vide")).await.expect("fichier vide");
    assert!(smb.creer_fichier(&format!("{base}/vide")).await.is_err(), "écrasement");
    assert!(smb.renommer(&format!("{base}/vide"), &fichier).await.is_err(), "écrasement");
    smb.renommer(&format!("{base}/vide"), &format!("{base}/autre")).await.expect("renommer");
    assert!(!smb.existe(&format!("{base}/vide")).await.expect("existe"));

    // Un dossier entier, dans les deux sens.
    let local = std::env::temp_dir().join(format!("moskito-smb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&local);
    std::fs::create_dir_all(local.join("source/sous")).unwrap();
    std::fs::write(local.join("source/sous/a.txt"), b"bonjour").unwrap();
    std::fs::create_dir_all(local.join("retour")).unwrap();
    let (progression, mut bilan) = (Progression::default(), Bilan::default());
    envoyer_chemin(&smb, &local.join("source"), base, false, &progression, &mut bilan).await;
    assert_eq!((bilan.fichiers, bilan.echecs.clone()), (1, vec![]));
    recevoir_chemin(&smb, base, &local.join("retour"), false, &progression, &mut bilan).await;
    assert_eq!(bilan.echecs, Vec::<String>::new());
    assert_eq!(std::fs::read(local.join("retour/essai/source/sous/a.txt")).unwrap(), b"bonjour");
    let _ = std::fs::remove_dir_all(&local);

    smb.supprimer(base).await.expect("suppression");
    assert!(!smb.existe(base).await.expect("existe"));
    assert!(smb.supprimer("/Partage").await.is_err(), "un partage reste");
}
