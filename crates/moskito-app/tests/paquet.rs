//! Paquets Linux : les fichiers installés par root doivent rester lisibles par
//! tous, même si les sources du poste de construction sont en `0600` — sinon le
//! bureau ne peut pas charger l'icône.

const SCRIPT: &str = include_str!("../../../packaging/rust/build-linux.sh");

#[test]
fn les_droits_sont_normalises_avant_la_mise_en_paquet() {
    let droits = SCRIPT.find("chmod -R u=rwX,go=rX \"$TREE\"");
    let paquet = SCRIPT.find("== 3/4 paquet .deb ==");
    assert!(droits.is_some() && droits < paquet);
}

#[test]
fn les_paquets_ne_nomment_ni_le_compte_ni_la_machine_de_construction() {
    // tar enregistre le compte et le groupe de chaque fichier.
    assert!(SCRIPT.contains("tar --owner=0 --group=0 --numeric-owner -czf \"$TARBALL\""));
    // L'en-tête d'un .rpm porte le nom de la machine (BuildHost).
    assert!(SCRIPT.contains("--define \"_buildhost localhost\""));
    assert!(NFPM.contains("buildhost: localhost"));
}

const NFPM: &str = include_str!("../../../packaging/rust/nfpm.yaml");

#[test]
fn chaque_paquet_joint_la_licence_et_les_mentions_des_composants_tiers() {
    for script in [SCRIPT, NFPM, SPEC, ZIP_CROISE, ZIP_NATIF] {
        assert!(script.contains("LICENSE"));
        assert!(script.contains("THIRD-PARTY-LICENSES.txt"));
    }
}

/// Un composant ajouté à `Cargo.lock` sans ses mentions : relancer
/// `python3 tools/make-notices.py`.
#[test]
fn les_mentions_couvrent_toutes_les_dependances() {
    let mut nom = "";
    let mut version = "";
    for ligne in VERROU.lines() {
        if let Some(v) = ligne.strip_prefix("name = ") {
            nom = v.trim_matches('"');
        } else if let Some(v) = ligne.strip_prefix("version = ") {
            version = v.trim_matches('"');
        } else if ligne.starts_with("source = ") {
            let entree = format!("- {nom} {version} —");
            assert!(MENTIONS.contains(&entree), "mentions absentes : {nom} {version}");
        }
    }
}

const SPEC: &str = include_str!("../../../packaging/rust/moskito.spec");
const ZIP_CROISE: &str = include_str!("../../../packaging/rust/build-windows-cross.sh");
const ZIP_NATIF: &str = include_str!("../../../packaging/rust/build-windows.ps1");
const VERROU: &str = include_str!("../../../Cargo.lock");
const MENTIONS: &str = include_str!("../../../THIRD-PARTY-LICENSES.txt");

/// Les composants sous Apache 2.0 ne sont pas compatibles avec la seule GPL v2 :
/// le projet est « v2 ou ultérieure » et les paquets joignent la v3.
#[test]
fn la_licence_est_gpl_v2_ou_ulterieure_et_la_v3_est_jointe() {
    assert_eq!(env!("CARGO_PKG_LICENSE"), "GPL-2.0-or-later");
    assert!(SPEC.contains("License:        GPL-2.0-or-later"));
    assert!(NFPM.contains("license: GPL-2.0-or-later"));
    for script in [SCRIPT, NFPM, SPEC, ZIP_CROISE, ZIP_NATIF] {
        assert!(script.contains("GPL-3.0.txt"));
    }
}

const NSIS: &str = include_str!("../../../packaging/windows/moskito.nsi");

/// `setup.exe` s'installe sans droits d'administrateur, et le paquet croisé le
/// produit avec les mêmes fichiers que le zip.
#[test]
fn l_installateur_windows_est_construit_avec_le_zip() {
    assert!(ZIP_CROISE.contains("packaging/windows/moskito.nsi"));
    assert!(NSIS.contains("RequestExecutionLevel user"));
    assert!(NSIS.contains("\"French\"") && NSIS.contains("\"English\""));
}

/// La désinstallation retire ce qui a été posé, et rien d'autre : ni les
/// connexions de l'utilisateur, ni un dossier choisi qui contenait déjà des
/// fichiers.
#[test]
fn la_desinstallation_epargne_les_donnees() {
    let retrait = &NSIS[NSIS.find("Section \"Uninstall\"").unwrap()..];
    assert!(!retrait.contains("RMDir /r") && !retrait.contains("$APPDATA") && !retrait.contains("*"));
    for fichier in ["Moskito.exe", "WebView2Loader.dll", "LICENSE", "GPL-3.0.txt", "THIRD-PARTY-LICENSES.txt"] {
        assert!(retrait.contains(&format!("Delete \"$INSTDIR\\{fichier}\"")), "{fichier}");
    }
}
