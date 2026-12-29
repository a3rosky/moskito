//! Petit générateur de fichier `confCons.xml` de démonstration (aucune UI).
//!
//! Sert à vérifier manuellement la compatibilité « fichier écrit par le Rust,
//! relu par Moskito .NET » :
//!
//! ```sh
//! cargo run -p moskito-core --example ecrire_demo /tmp/moskito-demo.xml
//! # puis, hors dépôt, avec le bâti .NET de vérification :
//! #   probe read /tmp/moskito-demo.xml D3mo-P@ss
//! ```
//!
//! Données 100 % fictives (valeurs de démonstration du projet).

use moskito_core::confcons::{ecrire, OptionsEcriture};
use moskito_core::model::{ConnectionTree, NodeInfo, MOT_DE_PASSE_DEFAUT};
use moskito_core::Protocol;

fn main() {
    let chemin = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/moskito-demo.xml".to_string());

    let mut arbre = ConnectionTree::nouveau();

    let mut exemples = NodeInfo::dossier("Exemples");
    exemples.descr = "Dossier de démonstration".to_string();

    let mut ssh_local = NodeInfo::connexion("SSH local");
    ssh_local.hostname = "127.0.0.1".to_string();
    ssh_local.port = 22;
    ssh_local.protocol = Protocol::SSH2;
    ssh_local.username = "user-demo".to_string();
    ssh_local.password = "D3mo-P@ss".to_string();

    let mut rdp_local = NodeInfo::connexion("RDP local");
    rdp_local.hostname = "192.0.2.10".to_string();
    rdp_local.port = 3389;
    rdp_local.domain = "MONDOMAINE".to_string();
    rdp_local.username = "user-demo".to_string();
    rdp_local.password = "D3mo-P@ss!".to_string();

    exemples.children.push(ssh_local);
    exemples.children.push(rdp_local);
    arbre.racine.children.push(exemples);

    // Mot de passe maître de démonstration ; « mR3m » pour un fichier non protégé.
    let maitre = std::env::args().nth(2).unwrap_or_else(|| MOT_DE_PASSE_DEFAUT.to_string());
    arbre.mot_de_passe_maitre = maitre;

    let options = OptionsEcriture::default();
    match ecrire(&arbre, &options) {
        Ok(xml) => {
            std::fs::write(&chemin, xml).expect("écriture du fichier de démonstration");
            eprintln!("Fichier écrit : {chemin}");
        }
        Err(e) => {
            eprintln!("Erreur : {e}");
            std::process::exit(1);
        }
    }
}
