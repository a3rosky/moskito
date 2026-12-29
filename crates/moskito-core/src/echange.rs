//! Export et import des connexions au format `confCons.xml`.
//!
//! Un export qui contient les mots de passe est **toujours** chiffré en entier
//! par un mot de passe choisi ; un export lisible n'en contient **aucun**.

use crate::arbre;
use crate::confcons::{self, OptionsEcriture};
use crate::credential::{self, CredentialSource};
use crate::error::CoreError;
use crate::model::{ConnectionTree, NodeInfo, MOT_DE_PASSE_DEFAUT};
use crate::vault::VaultItem;

/// Itérations PBKDF2 d'un export chiffré. Le format en impose le même nombre à
/// chaque champ chiffré : davantage rendrait l'export et l'import interminables.
pub const ITERATIONS_EXPORT: u32 = 100_000;

/// Vrai si un attribut libre porte un secret.
fn est_secret(cle: &str) -> bool {
    let cle = cle.to_ascii_lowercase();
    ["motdepasse", "password", "passphrase", "token"]
        .iter()
        .any(|m| cle.contains(m))
}

fn parcourir(noeud: &mut NodeInfo, action: &mut dyn FnMut(&mut NodeInfo)) {
    action(noeud);
    for enfant in &mut noeud.children {
        parcourir(enfant, action);
    }
}

/// Les identifiants nommés n'existent pas chez mRemoteNG : utilisateur,
/// domaine et, avec `secrets`, mot de passe sont recopiés sur ce qui y renvoie.
fn recopier_identifiants(racine: &mut NodeInfo, identifiants: &[VaultItem], secrets: bool) {
    parcourir(racine, &mut |n| {
        let CredentialSource::Vault(nom) = credential::source_de(&n.moskito_credential) else {
            return;
        };
        let Some(item) = identifiants.iter().find(|i| i.nom.eq_ignore_ascii_case(&nom)) else {
            return;
        };
        if n.username.is_empty() {
            n.username = item.utilisateur.clone();
            n.domain = item.domaine.clone();
        }
        if secrets && n.password.is_empty() {
            n.password = item.mot_de_passe.clone();
        }
    });
}

/// Contenu du fichier exporté. Avec `mot_de_passe`, les secrets sont gardés et
/// le fichier est chiffré ; sans, il est lisible et tous les secrets sont ôtés.
pub fn exporter(
    source: &ConnectionTree,
    identifiants: &[VaultItem],
    mot_de_passe: Option<&str>,
) -> Result<String, CoreError> {
    let mut copie = source.clone();
    match mot_de_passe {
        Some("") => return Err(CoreError::MotDePasseVide),
        Some(mot_de_passe) => {
            copie.mot_de_passe_maitre = mot_de_passe.to_string();
            recopier_identifiants(&mut copie.racine, identifiants, true);
        }
        None => {
            copie.mot_de_passe_maitre = MOT_DE_PASSE_DEFAUT.to_string();
            recopier_identifiants(&mut copie.racine, identifiants, false);
            parcourir(&mut copie.racine, &mut |n| {
                n.password.clear();
                n.rd_gateway_password.clear();
                n.rd_gateway_access_token.clear();
                n.vnc_proxy_password.clear();
                n.extra.retain(|(cle, _)| !est_secret(cle));
            });
        }
    }
    confcons::ecrire(
        &copie,
        &OptionsEcriture {
            chiffrement_fichier_complet: mot_de_passe.is_some(),
            iterations_kdf: if mot_de_passe.is_some() {
                ITERATIONS_EXPORT
            } else {
                OptionsEcriture::default().iterations_kdf
            },
        },
    )
}

/// Ajoute au dossier `cible` les connexions d'un fichier `confCons.xml`, sans
/// rien remplacer. Renvoie le nombre de connexions ajoutées.
///
/// `mot_de_passe` vide : fichier non protégé. Sinon l'erreur
/// [`CoreError::MotDePasseIncorrect`] le réclame.
pub fn importer(
    cible: &mut NodeInfo,
    contenu: &str,
    mot_de_passe: &str,
) -> Result<usize, CoreError> {
    let essai = if mot_de_passe.is_empty() {
        MOT_DE_PASSE_DEFAUT
    } else {
        mot_de_passe
    };
    let lu = confcons::lire(contenu.trim_start_matches('\u{feff}'), essai)?;
    let mut connexions = 0;
    for mut noeud in lu.racine.children {
        parcourir(&mut noeud, &mut |n| {
            // Identifiants neufs : importer deux fois ne crée pas de doublons d'id.
            n.id = arbre::nouvel_id();
            if !n.est_dossier() {
                connexions += 1;
            }
        });
        // Au sommet du fichier rien n'est hérité ; le dossier d'accueil ne doit
        // pas changer les valeurs importées.
        noeud.inheritance = crate::model::Inheritance::new();
        cible.children.push(noeud);
    }
    Ok(connexions)
}
