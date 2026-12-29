//! Import CSV de gestionnaires de connexions distantes — équivalent de
//! `CsvConnectionsImporter` (`src/mRemoteNG.Core/Config/Serializers/CsvConnectionsImporter.cs`).
//!
//! Format Remote Desktop Manager / mRemoteNG : en-têtes `ConnectionType, Name,
//! Group, Host, Port, CredentialUserName, CredentialDomain, CredentialPassword,
//! Description, URL, WebUrl…`. Les lignes « Dossier » et les chemins
//! « Groupe\Sous-groupe » deviennent des dossiers imbriqués.

use std::collections::HashMap;

use crate::error::CoreError;
use crate::model::{ConnectionTree, NodeInfo, Protocol};

/// Compteurs et avertissements d'un import.
#[derive(Debug, Default, Clone)]
pub struct ImportResult {
    /// Nombre de lignes de données (hors en-tête).
    pub row_count: usize,
    /// Connexions créées.
    pub connection_count: usize,
    /// Dossiers créés.
    pub folder_count: usize,
    /// Avertissements (type inconnu, port illisible…).
    pub warnings: Vec<String>,
}

/// Normalisation des en-têtes vers les clés canoniques
/// (table `CsvConnectionsImporter.HeaderAliases`, insensible à la casse).
fn alias_entete(brut: &str) -> String {
    let cle = brut.trim().trim_start_matches('\u{FEFF}').to_lowercase();
    match cle.as_str() {
        "connectiontype" => "ConnectionType",
        "name" => "Name",
        "group" | "folder" => "Group",
        "host" | "hostname" => "Host",
        "port" => "Port",
        "credentialusername" | "username" => "CredentialUserName",
        "credentialdomain" | "domain" => "CredentialDomain",
        "credentialpassword" | "password" => "CredentialPassword",
        "description" => "Description",
        "url" => "URL",
        "weburl" => "WebUrl",
        _ => brut.trim(),
    }
    .to_string()
}

/// Lit un fichier CSV en détectant l'encodage (UTF-8 avec ou sans BOM,
/// repli Windows-1252 pour les exports historiques).
pub fn lire_fichier_texte(octets: &[u8]) -> String {
    let debut = if octets.starts_with(&[0xEF, 0xBB, 0xBF]) { 3 } else { 0 };
    let corps = &octets[debut..];
    match std::str::from_utf8(corps) {
        Ok(texte) => texte.to_string(),
        Err(_) => {
            let (texte, _, _) = encoding_rs::WINDOWS_1252.decode(corps);
            texte.into_owned()
        }
    }
}

/// Parse CSV en lignes dictionnaires (en-têtes normalisées), guillemets RFC 4180.
pub fn parse_csv(contenu: &str) -> Vec<HashMap<String, String>> {
    let enregistrements = decouper_enregistrements(contenu);
    if enregistrements.is_empty() {
        return Vec::new();
    }

    let colonnes: Vec<String> = enregistrements[0].iter().map(|c| alias_entete(c)).collect();
    let mut lignes = Vec::new();
    for record in &enregistrements[1..] {
        if record.len() == 1 && record[0].trim().is_empty() {
            continue;
        }
        let mut ligne = HashMap::new();
        for (i, colonne) in colonnes.iter().enumerate() {
            if let Some(valeur) = record.get(i) {
                ligne.insert(colonne.clone(), valeur.clone());
            }
        }
        lignes.push(ligne);
    }
    lignes
}

/// Découpe le CSV en enregistrements de champs (guillemets, virgules, CRLF).
fn decouper_enregistrements(contenu: &str) -> Vec<Vec<String>> {
    let mut enregistrements = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut champ = String::new();
    let mut entre_guillemets = false;
    let caracteres: Vec<char> = contenu.chars().collect();
    let mut i = 0;

    while i < caracteres.len() {
        let c = caracteres[i];
        if entre_guillemets {
            if c == '"' {
                if i + 1 < caracteres.len() && caracteres[i + 1] == '"' {
                    champ.push('"');
                    i += 1;
                } else {
                    entre_guillemets = false;
                }
            } else {
                champ.push(c);
            }
            i += 1;
            continue;
        }
        match c {
            '"' => entre_guillemets = true,
            ',' => {
                record.push(std::mem::take(&mut champ));
            }
            '\r' => {
                if i + 1 < caracteres.len() && caracteres[i + 1] == '\n' {
                    i += 1;
                }
                record.push(std::mem::take(&mut champ));
                enregistrements.push(std::mem::take(&mut record));
            }
            '\n' => {
                record.push(std::mem::take(&mut champ));
                enregistrements.push(std::mem::take(&mut record));
            }
            _ => champ.push(c),
        }
        i += 1;
    }

    if !champ.is_empty() || !record.is_empty() {
        record.push(champ);
        enregistrements.push(record);
    }
    enregistrements
}

/// Construit un modèle d'arbre complet à partir du contenu CSV.
pub fn importer(contenu_csv: &str) -> Result<(ConnectionTree, ImportResult), CoreError> {
    let mut arbre = ConnectionTree::nouveau();
    let resultat = importer_dans(&mut arbre.racine, contenu_csv)?;
    Ok((arbre, resultat))
}

/// Ajoute le contenu du CSV dans un conteneur existant (racine, dossier…).
pub fn importer_dans(cible: &mut NodeInfo, contenu_csv: &str) -> Result<ImportResult, CoreError> {
    let mut resultat = ImportResult::default();
    let lignes = parse_csv(contenu_csv);
    resultat.row_count = lignes.len();
    if lignes.is_empty() {
        return Ok(resultat);
    }

    // Dossiers déjà créés, indexés par chemin accumulé (« A\B ») et par chemin
    // d'indices dans l'arbre (stables : on ne fait qu'ajouter en queue).
    let mut dossiers: HashMap<String, Vec<usize>> = HashMap::new();

    for ligne in &lignes {
        let type_ligne = champ(ligne, "ConnectionType").trim().to_string();
        let nom = champ(ligne, "Name").trim().to_string();
        let groupe = champ(ligne, "Group").trim().to_string();
        if nom.is_empty() && groupe.is_empty() {
            continue;
        }

        if est_type_dossier(&type_ligne) {
            // Convention RDM/mRemoteNG : le « Group » d'une ligne dossier est le
            // chemin COMPLET du dossier (« A\B ») — sinon on le traite comme parent.
            let chemin_dossier = if groupe.is_empty() {
                nom.clone()
            } else if dernier_segment(&groupe).eq_ignore_ascii_case(&nom) {
                groupe.clone()
            } else {
                combiner(&groupe, &nom)
            };
            let description = champ(ligne, "Description");
            let dossier = resoudre_dossier(cible, &chemin_dossier, &mut dossiers, &mut resultat);
            appliquer_description(dossier, &description);
            appliquer_identifiants(dossier, ligne);
            continue;
        }

        let connexion = construire_connexion(ligne, &nom, &mut resultat);
        let parent = resoudre_dossier(cible, &groupe, &mut dossiers, &mut resultat);
        parent.children.push(connexion);
        resultat.connection_count += 1;
    }

    Ok(resultat)
}

fn champ(ligne: &HashMap<String, String>, colonne: &str) -> String {
    ligne.get(colonne).cloned().unwrap_or_default()
}

fn est_type_dossier(type_ligne: &str) -> bool {
    type_ligne.eq_ignore_ascii_case("Dossier")
        || type_ligne.eq_ignore_ascii_case("Folder")
        || type_ligne.eq_ignore_ascii_case("Container")
}

fn combiner(groupe: &str, nom: &str) -> String {
    let groupe = groupe.trim().trim_matches(|c| c == '\\' || c == '/');
    let nom = nom.trim().trim_matches(|c| c == '\\' || c == '/');
    if groupe.is_empty() {
        nom.to_string()
    } else if nom.is_empty() {
        groupe.to_string()
    } else {
        format!("{groupe}\\{nom}")
    }
}

fn dernier_segment(chemin: &str) -> String {
    chemin
        .split(['\\', '/'])
        .rfind(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// Crée (ou réutilise) la chaîne de dossiers d'un chemin « A\B\C ».
///
/// Comme le C#, un chemin absent de l'index crée un **nouveau** dossier, même
/// si un frère porte déjà le même nom ; les chemins connus sont réutilisés.
fn resoudre_dossier<'a>(
    cible: &'a mut NodeInfo,
    chemin: &str,
    dossiers: &mut HashMap<String, Vec<usize>>,
    resultat: &mut ImportResult,
) -> &'a mut NodeInfo {
    let mut chemin_indices: Vec<usize> = Vec::new();
    let mut accumule = String::new();

    for segment_brut in chemin.split(['\\', '/']) {
        let segment = segment_brut.trim();
        if segment.is_empty() {
            continue;
        }
        accumule = if accumule.is_empty() {
            segment.to_string()
        } else {
            format!("{accumule}\\{segment}")
        };

        if let Some(indices) = dossiers.get(&accumule) {
            chemin_indices = indices.clone();
            continue;
        }

        // Descente jusqu'au dossier courant, puis création du sous-dossier.
        let mut courant = &mut *cible;
        for indice in &chemin_indices {
            courant = &mut courant.children[*indice];
        }
        courant.children.push(NodeInfo::dossier(segment));
        chemin_indices.push(courant.children.len() - 1);
        dossiers.insert(accumule.clone(), chemin_indices.clone());
        resultat.folder_count += 1;
    }

    let mut courant = &mut *cible;
    for indice in &chemin_indices {
        courant = &mut courant.children[*indice];
    }
    courant
}

fn appliquer_description(noeud: &mut NodeInfo, description: &str) {
    let description = description.trim();
    if !description.is_empty() {
        noeud.descr = description.to_string();
    }
}

/// Reporte les identifiants du CSV (le cas échéant) sur un nœud.
fn appliquer_identifiants(noeud: &mut NodeInfo, ligne: &HashMap<String, String>) {
    let utilisateur = champ(ligne, "CredentialUserName").trim().to_string();
    let domaine = champ(ligne, "CredentialDomain").trim().to_string();
    let mot_de_passe = champ(ligne, "CredentialPassword");
    if !utilisateur.is_empty() {
        noeud.username = utilisateur;
    }
    if !domaine.is_empty() {
        noeud.domain = domaine;
    }
    if !mot_de_passe.is_empty() {
        noeud.password = mot_de_passe;
    }
}

/// Construit une connexion à partir d'une ligne CSV.
fn construire_connexion(
    ligne: &HashMap<String, String>,
    nom: &str,
    resultat: &mut ImportResult,
) -> NodeInfo {
    let type_ligne = champ(ligne, "ConnectionType");
    let protocole = correspondre_protocole(&type_ligne, resultat);

    // Lignes « sans nom » : le nom devient l'hôte (comportement C#).
    let nom_connexion = if nom.is_empty() {
        champ(ligne, "Host").trim().to_string()
    } else {
        nom.to_string()
    };
    let mut connexion = NodeInfo::connexion(&nom_connexion);
    connexion.protocol = protocole;

    let mut hote = champ(ligne, "Host").trim().to_string();
    if hote.is_empty() {
        // Lignes « web » : l'URL est parfois portée par WebUrl/URL.
        let mut web = champ(ligne, "WebUrl").trim().to_string();
        if web.is_empty() {
            web = champ(ligne, "URL").trim().to_string();
        }
        hote = web;
    }
    connexion.hostname = hote;
    connexion.port = analyser_port(&champ(ligne, "Port"), protocole, resultat);
    connexion.username = champ(ligne, "CredentialUserName").trim().to_string();
    connexion.domain = champ(ligne, "CredentialDomain").trim().to_string();
    connexion.password = champ(ligne, "CredentialPassword");
    appliquer_description(&mut connexion, &champ(ligne, "Description"));
    connexion
}

fn analyser_port(brut: &str, protocole: Protocol, resultat: &mut ImportResult) -> i32 {
    let brut = brut.trim();
    if brut.is_empty() {
        return port_par_defaut(protocole);
    }
    if let Ok(port) = brut.parse::<i32>() {
        if (1..=65535).contains(&port) {
            return port;
        }
    }
    resultat.warnings.push(format!(
        "Port « {brut} » illisible — valeur par défaut du protocole utilisée."
    ));
    port_par_defaut(protocole)
}

/// Ports par défaut de `CsvConnectionsImporter.DefaultPort`
/// (attention : table distincte de `Protocol::default_port`, ARD vaut 3389 ici).
fn port_par_defaut(protocole: Protocol) -> i32 {
    match protocole {
        Protocol::RDP | Protocol::ARD => 3389,
        Protocol::VNC => 5900,
        Protocol::SSH1 | Protocol::SSH2 | Protocol::Terminal => 22,
        Protocol::Rlogin => 513,
        Protocol::HTTP => 80,
        Protocol::HTTPS => 443,
        _ => 23,
    }
}

/// Traduit le libellé de type (RDM/mRemoteNG) en protocole.
fn correspondre_protocole(type_ligne: &str, resultat: &mut ImportResult) -> Protocol {
    let t = type_ligne.to_lowercase();
    if t.contains("rdp") || t.contains("remote desktop") {
        return Protocol::RDP;
    }
    if t.contains("ssh1") || t.contains("ssh v1") {
        return Protocol::SSH1;
    }
    if t.contains("ssh") {
        return Protocol::SSH2;
    }
    if t.contains("telnet") {
        return Protocol::Telnet;
    }
    if t.contains("rlogin") {
        return Protocol::Rlogin;
    }
    if t.contains("raw") {
        return Protocol::RAW;
    }
    if t.contains("https") {
        return Protocol::HTTPS;
    }
    if t.contains("http") || t.contains("web") || t.contains("ilo") {
        return Protocol::HTTP;
    }
    if t.contains("vnc") {
        return Protocol::VNC;
    }
    if t.contains("ard") || t.contains("apple") {
        return Protocol::ARD;
    }
    if t.contains("powershell") {
        return Protocol::PowerShell;
    }
    if t.contains("wsl") {
        return Protocol::WSL;
    }

    if type_ligne.trim().is_empty() {
        return Protocol::RDP;
    }
    resultat
        .warnings
        .push(format!("Type « {} » inconnu — RDP utilisé par défaut.", type_ligne.trim()));
    Protocol::RDP
}
