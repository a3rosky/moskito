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
