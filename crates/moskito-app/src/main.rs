//! Application Moskito — binaire de l'interface web locale (1.2).
//!
//! L'interface est une page web **embarquée dans le binaire**, servie sur
//! `127.0.0.1` (port aléatoire, jeton d'accès) puis ouverte dans le
//! navigateur ou une fenêtre native. Aucune donnée ne sort de la machine.
//!
//! ```sh
//! Moskito             # interface web (ouverture automatique)
//! Moskito --serve     # serveur seul, l'URL est affichée (QA, télémétrie)
//! Moskito --self-test # contrôles de logique, sortie texte
//! ```

// Sous-système Windows « windows » : aucune fenêtre console noire parasite au
// lancement de l'interface. Les modes texte se rattachent à la console du
// parent (`ouvrir_console_parente`) — voir plus bas.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::time::Duration;

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    if arguments.iter().any(|a| a == "--self-test") {
        #[cfg(windows)]
        ouvrir_console_parente();
        match self_test() {
            Ok(messages) => {
                for message in messages {
                    println!("{message}");
                }
                println!("Self-test : OK");
                std::process::exit(0);
            }
            Err(erreur) => {
                eprintln!("Self-test : échec — {erreur}");
                std::process::exit(1);
            }
        }
    }

    #[cfg(windows)]
    if arguments.iter().any(|a| a == "--serve") {
        ouvrir_console_parente();
    }
    let sans_navigateur = arguments.iter().any(|a| a == "--serve");

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("runtime tokio");
    match runtime.block_on(moskito_webui::lancer(None)) {
        Ok(instance) => {
            let url = instance.url();
            veille::surveiller(instance.liaison());
            println!("Moskito {} — interface : {url}", moskito_webui::VERSION);
            if !sans_navigateur {
                #[cfg(feature = "fenetre")]
                if !fenetre::ouvrir(&url, instance.liaison()) {
                    eprintln!("Fenêtre native indisponible — ouverture dans le navigateur.");
                    ouvrir_navigateur(&url);
                }
                #[cfg(not(feature = "fenetre"))]
                ouvrir_navigateur(&url);
            }
            // Le serveur vit dans le runtime : on reste en veille.
            loop {
                std::thread::sleep(Duration::from_secs(3600));
            }
        }
        Err(erreur) => {
            eprintln!("Erreur au lancement : {erreur}");
            std::process::exit(1);
        }
    }
}

/// Verrouillage avec la session du poste.
mod veille;

/// Fenêtre native (webview) — voir [`fenetre`].
#[cfg(feature = "fenetre")]
mod fenetre;

/// Ouvre l'URL dans le navigateur par défaut (jamais bloquant).
fn ouvrir_navigateur(url: &str) {
    #[cfg(target_os = "linux")]
    let commande = ("xdg-open", vec![url]);
    #[cfg(target_os = "macos")]
    let commande = ("open", vec![url]);
    #[cfg(target_os = "windows")]
    let commande = ("cmd", vec!["/c", "start", "", url]);
    let _ = std::process::Command::new(commande.0).args(commande.1).spawn();
}

/// Rattache la console du processus parent (Windows, modes texte).
///
/// Le binaire est construit en sous-système « windows » : pas de console
/// allouée au lancement, donc `println!` n'irait nulle part. `AttachConsole`
/// rattache la console du lanceur (terminal, CI) : la sortie texte reste
/// visible et capturable. Sans console parente (double-clic), l'échec est
/// silencieux — le code de sortie fait foi.
#[cfg(windows)]
fn ouvrir_console_parente() {
    #[allow(non_snake_case)]
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(dwProcessId: u32) -> i32;
    }
    /// `ATTACH_PARENT_PROCESS` : la console du parent, jamais créée.
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// Contrôles de logique **sans fenêtre ni fichier** (règle de QA du projet) :
/// aller-retour confCons, coffre chiffré, mutations d'arbre, références
/// d'identifiants et enveloppe de synchronisation.
fn self_test() -> Result<Vec<String>, String> {
    use moskito_core::arbre;
    use moskito_core::confcons;
    use moskito_core::credential;
    use moskito_core::model::ConnectionTree;
    use moskito_core::vault::{VaultItem, VaultStore};
    use moskito_sync::crypto;

    let mut messages = Vec::new();

    // 1. Aller-retour confCons (v2.9).
    let mut arbre = ConnectionTree::nouveau();
    let mut connexion = moskito_core::model::NodeInfo::connexion("Connexion demo");
    connexion.id = arbre::nouvel_id();
    connexion.hostname = "127.0.0.1".to_string();
    connexion.port = 3389;
    let id_racine = arbre.racine.id.clone();
    if !arbre::inserer_enfant(&mut arbre.racine, &id_racine, connexion) {
        return Err("insertion dans l'arbre impossible".to_string());
    }
    let xml = confcons::ecrire(&arbre, &confcons::OptionsEcriture::default())
        .map_err(|e| format!("écriture confCons : {e}"))?;
    let relu = confcons::lire(&xml, moskito_core::model::MOT_DE_PASSE_DEFAUT)
        .map_err(|e| format!("lecture confCons : {e}"))?;
    if relu.trouver("Connexion demo").is_none() {
        return Err("connexion perdue à l'aller-retour confCons".to_string());
    }
    messages.push("confCons : aller-retour v2.9 OK".to_string());

    // 2. Coffre chiffré (AES-256-GCM + PBKDF2).
    let mut coffre = VaultStore::nouveau();
    coffre
        .creer("D3mo-P@ss")
        .map_err(|e| format!("création du coffre : {e}"))?;
    coffre
        .poser(VaultItem {
            nom: "compte-demo".to_string(),
            utilisateur: "user-demo".to_string(),
            domaine: String::new(),
            mot_de_passe: "motdepasse".to_string(),
            description: "test".to_string(),
        })
        .map_err(|e| format!("ajout au coffre : {e}"))?;
    let contenu = coffre.persister().map_err(|e| format!("persistance : {e}"))?;
    let mut coffre2 = VaultStore::nouveau();
    coffre2
        .deverrouiller(&contenu, "D3mo-P@ss")
        .map_err(|e| format!("déverrouillage : {e}"))?;
    if coffre2.obtenir("compte-demo").is_none() {
        return Err("identifiant perdu après déverrouillage".to_string());
    }
    messages.push("coffre : chiffrement / déverrouillage OK".to_string());

    // 3. Mutations d'arbre.
    let premier = arbre.noeuds()[0].id.clone();
    let duplique = arbre::dupliquer_noeud(&mut arbre.racine, &premier);
    let Some(duplique) = duplique else {
        return Err("duplication impossible".to_string());
    };
    if arbre::supprimer_noeud(&mut arbre.racine, &duplique).is_none() {
        return Err("suppression impossible".to_string());
    }
    messages.push("arbre : duplication / suppression OK".to_string());

    // 4. Références d'identifiants.
    if credential::source_de(&credential::ref_vault("compte-demo"))
        != credential::CredentialSource::Vault("compte-demo".to_string())
    {
        return Err("référence de coffre illisible".to_string());
    }
    messages.push("identifiants : référence vault OK".to_string());

    // 5. Enveloppe de synchronisation (MKSV1).
    let paquet = crypto::encrypt(b"contenu-demo", "phrase-secrete")
        .map_err(|e| format!("chiffrement synchro : {e}"))?;
    let clair = crypto::decrypt(&paquet, "phrase-secrete")
        .map_err(|e| format!("déchiffrement synchro : {e}"))?;
    if clair != b"contenu-demo" {
        return Err("enveloppe de synchro altérée".to_string());
    }
    messages.push("synchro : enveloppe MKSV1 OK".to_string());

    Ok(messages)
}
