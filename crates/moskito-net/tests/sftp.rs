//! SFTP contre un serveur d'essai sur la boucle locale.

mod commun;

use commun::{Dossier, Reglages, serveur};
use moskito_net::fichiers::{taille_distante, taille_locale};
use moskito_net::sftp::{ARRETE, Bilan, Progression, Sftp, nom_local};

#[tokio::test]
async fn un_envoi_interrompu_laisse_le_fichier_distant_intact() {
    let base = Dossier::neuf("envoi-coupe");
    std::fs::write(base.0.join("demo.txt"), b"ancien contenu").unwrap();
    let reglages = Reglages { limite_ecriture: Some(64 * 1024), posix_rename: true };
    let sftp = Sftp::ouvrir(&serveur(base.0.clone(), reglages).await).await.expect("sftp");

    let envoi = sftp.ecrire("/demo.txt", &vec![7u8; 500_000]).await;

    assert!(envoi.is_err(), "l'échec doit être signalé");
    assert_eq!(std::fs::read(base.0.join("demo.txt")).unwrap(), b"ancien contenu");
    let restes: Vec<_> = std::fs::read_dir(&base.0).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(restes, ["demo.txt"], "aucun fichier temporaire ne reste");
}

async fn ouvert(base: &Dossier, posix_rename: bool) -> Sftp {
    let reglages = Reglages { limite_ecriture: None, posix_rename };
    Sftp::ouvrir(&serveur(base.0.clone(), reglages).await).await.expect("sftp")
}

fn noms(dossier: &std::path::Path) -> Vec<String> {
    let mut noms: Vec<String> = std::fs::read_dir(dossier)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    noms.sort();
    noms
}

#[tokio::test]
async fn un_fichier_est_remplace_avec_ou_sans_renommage_par_dessus() {
    for posix_rename in [true, false] {
        let base = Dossier::neuf(if posix_rename { "rempl-posix" } else { "rempl-v3" });
        std::fs::write(base.0.join("demo.txt"), b"ancien").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(base.0.join("demo.txt"), std::fs::Permissions::from_mode(0o640)).unwrap();
        }
        let sftp = ouvert(&base, posix_rename).await;
        let contenu: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        sftp.ecrire("/demo.txt", &contenu).await.expect("envoi");
        assert_eq!(sftp.lire("/demo.txt", 1_000_000).await.expect("lecture"), contenu);
        assert!(sftp.lire("/demo.txt", 1000).await.is_err());
        assert_eq!(noms(&base.0), ["demo.txt"]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let droits = std::fs::metadata(base.0.join("demo.txt")).unwrap().permissions().mode();
            assert_eq!(droits & 0o777, 0o640);
        }
    }
}

#[tokio::test]
async fn un_envoi_arrete_ne_touche_pas_le_fichier() {
    let base = Dossier::neuf("envoi-arrete");
    std::fs::write(base.0.join("demo.txt"), b"ancien").unwrap();
    let sftp = ouvert(&base, true).await;
    let progression = Progression::default();
    progression.arreter();
    let mut source: &[u8] = b"nouveau";
    assert_eq!(sftp.envoyer("/demo.txt", &mut source, &progression).await, Err(ARRETE.to_string()));
    assert_eq!(noms(&base.0), ["demo.txt"]);
    assert_eq!(std::fs::read(base.0.join("demo.txt")).unwrap(), b"ancien");
}

#[tokio::test]
async fn des_dossiers_entiers_vont_et_viennent_sans_rien_ecraser_de_soi_meme() {
    let base = Dossier::neuf("arbre-distant");
    let local = Dossier::neuf("arbre-local");
    std::fs::create_dir_all(local.0.join("projet/sous")).unwrap();
    std::fs::write(local.0.join("projet/a.txt"), b"a").unwrap();
    std::fs::write(local.0.join("projet/sous/b.txt"), b"bb").unwrap();
    let sftp = ouvert(&base, true).await;

    let progression = Progression::default();
    let mut bilan = Bilan::default();
    sftp.envoyer_chemin(&local.0.join("projet"), "/", false, &progression, &mut bilan).await;
    assert_eq!((bilan.fichiers, bilan.ignores, bilan.echecs.len()), (2, 0, 0), "{bilan:?}");
    assert_eq!(std::fs::read(base.0.join("projet/sous/b.txt")).unwrap(), b"bb");

    // Sans « remplacer », ce qui existe reste.
    std::fs::write(local.0.join("projet/a.txt"), b"neuf").unwrap();
    let mut bilan = Bilan::default();
    sftp.envoyer_chemin(&local.0.join("projet"), "/", false, &progression, &mut bilan).await;
    assert_eq!((bilan.fichiers, bilan.ignores), (0, 2));
    assert_eq!(std::fs::read(base.0.join("projet/a.txt")).unwrap(), b"a");
    let mut bilan = Bilan::default();
    sftp.envoyer_chemin(&local.0.join("projet"), "/", true, &progression, &mut bilan).await;
    assert_eq!(bilan.fichiers, 2);
    assert_eq!(std::fs::read(base.0.join("projet/a.txt")).unwrap(), b"neuf");

    let recu = Dossier::neuf("arbre-recu");
    let mut bilan = Bilan::default();
    sftp.recevoir_chemin("/projet", &recu.0, false, &progression, &mut bilan).await;
    assert_eq!((bilan.fichiers, bilan.echecs.len()), (2, 0), "{bilan:?}");
    assert_eq!(std::fs::read(recu.0.join("projet/sous/b.txt")).unwrap(), b"bb");
    assert_eq!(noms(&recu.0.join("projet")), ["a.txt", "sous"]);
}

/// La barre de progression a besoin de la taille totale, dans les deux sens.
#[tokio::test]
async fn la_taille_a_copier_est_connue_dossiers_compris() {
    let base = Dossier::neuf("taille");
    let sftp = ouvert(&base, true).await;
    sftp.creer_dossier("/d").await.unwrap();
    sftp.creer_dossier("/d/sous").await.unwrap();
    sftp.ecrire("/d/a", b"12345").await.unwrap();
    sftp.ecrire("/d/sous/b", b"123").await.unwrap();
    assert_eq!(taille_distante(&sftp, &["/d".to_string(), "/d/a".to_string()]).await, 13);
    assert_eq!(taille_locale(&[base.0.join("d")]), 8);
}

#[tokio::test]
async fn creer_renommer_droits_et_supprimer() {
    let base = Dossier::neuf("operations");
    let sftp = ouvert(&base, true).await;
    sftp.creer_dossier("/d").await.unwrap();
    sftp.creer_fichier("/d/vide.txt").await.unwrap();
    assert!(sftp.creer_fichier("/d/vide.txt").await.is_err());
    sftp.creer_fichier("/autre.txt").await.unwrap();
    assert!(sftp.renommer("/autre.txt", "/d/vide.txt").await.is_err(), "rien n'est écrasé");
    sftp.renommer("/autre.txt", "/d/autre.txt").await.unwrap();

    let liste = sftp.lister("/d").await.unwrap();
    assert_eq!(liste.iter().map(|e| e.nom.as_str()).collect::<Vec<_>>(), ["autre.txt", "vide.txt"]);
    assert!(liste.iter().all(|e| !e.dossier && e.modifie > 0));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let droits = |c: &str| std::fs::metadata(base.0.join(c)).unwrap().permissions().mode() & 0o777;
        sftp.droits("/d/vide.txt", 0o600, false).await.unwrap();
        assert_eq!(droits("d/vide.txt"), 0o600);
        sftp.droits("/d", 0o640, true).await.unwrap();
        assert_eq!((droits("d"), droits("d/autre.txt")), (0o750, 0o640));
        std::os::unix::fs::symlink(base.0.join("garde.txt"), base.0.join("d/lien")).unwrap();
        std::fs::write(base.0.join("garde.txt"), b"garde").unwrap();
    }

    assert!(sftp.supprimer("/").await.is_err());
    sftp.supprimer("/d").await.unwrap();
    assert!(!base.0.join("d").exists());
    #[cfg(unix)]
    assert!(base.0.join("garde.txt").exists(), "la cible d'un lien reste");
}

#[test]
fn un_nom_venu_du_serveur_ne_sort_pas_du_dossier() {
    assert_eq!(nom_local("..\\..\\demo.txt").as_deref(), Some("demo.txt"));
    assert_eq!(nom_local("/srv/demo.txt").as_deref(), Some("demo.txt"));
    assert_eq!(nom_local(".."), None);
    assert_eq!(nom_local("a/.."), None);
}
