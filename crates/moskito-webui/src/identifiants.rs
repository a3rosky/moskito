//! Identifiants enregistrés dans le coffre : les voir, les modifier, les
//! supprimer et les réutiliser dans les connexions.
//!
//! Une connexion (ou un dossier) y renvoie par `vault:<nom>` dans l'attribut
//! `MoskitoCredential` : le format `confCons.xml` ne change pas.

use moskito_core::arbre;
use moskito_core::credential::{self, CredentialSource};
use moskito_core::model::NodeInfo;
use moskito_core::vault::VaultItem;
use serde::{Deserialize, Serialize};

use crate::modele::Modele;

/// Nom d'identifiant auquel un nœud renvoie (vide sinon).
pub fn nom_reference(noeud: &NodeInfo) -> String {
    match credential::source_de(&noeud.moskito_credential) {
        CredentialSource::Vault(nom) => nom,
        _ => String::new(),
    }
}

/// Un identifiant tel que la page le voit : jamais son mot de passe.
#[derive(Debug, Serialize)]
pub struct FicheIdentifiant {
    pub nom: String,
    pub utilisateur: String,
    pub domaine: String,
    pub description: String,
    pub a_mot_de_passe: bool,
    pub utilisations: Vec<Utilisation>,
}

/// Une connexion ou un dossier qui se sert d'un identifiant.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Utilisation {
    pub id: String,
    pub nom: String,
    /// Dossiers parents, « Production / Web ».
    pub emplacement: String,
    pub dossier: bool,
    /// Faux : reçu d'un dossier parent.
    pub direct: bool,
}

/// Saisie de la fiche d'un identifiant.
#[derive(Debug, Default, Deserialize)]
pub struct SaisieIdentifiant {
    /// Nom actuel de l'identifiant modifié ; absent pour en créer un.
    #[serde(default)]
    pub ancien: Option<String>,
    pub nom: String,
    #[serde(default)]
    pub utilisateur: String,
    #[serde(default)]
    pub domaine: String,
    #[serde(default)]
    pub description: String,
    /// Absent : le mot de passe enregistré est gardé.
    #[serde(default)]
    pub mot_de_passe: Option<String>,
}

impl Modele {
    fn identifiant(&self, nom: &str) -> Option<usize> {
        self.identifiants.iter().position(|i| i.nom.eq_ignore_ascii_case(nom.trim()))
    }

    /// Fiches triées par nom, avec ce qui s'en sert.
    pub fn fiches_identifiants(&self) -> Vec<FicheIdentifiant> {
        let mut usages = Vec::new();
        self.relever_usages(&mut vec![&self.arbre.racine], &mut usages);
        let mut fiches: Vec<FicheIdentifiant> = self
            .identifiants
            .iter()
            .map(|item| FicheIdentifiant {
                nom: item.nom.clone(),
                utilisateur: item.utilisateur.clone(),
                domaine: item.domaine.clone(),
                description: item.description.clone(),
                a_mot_de_passe: !item.mot_de_passe.is_empty(),
                utilisations: usages
                    .iter()
                    .filter(|(nom, _)| item.nom.eq_ignore_ascii_case(nom))
                    .map(|(_, u): &(String, Utilisation)| Utilisation {
                        id: u.id.clone(),
                        nom: u.nom.clone(),
                        emplacement: u.emplacement.clone(),
                        dossier: u.dossier,
                        direct: u.direct,
                    })
                    .collect(),
            })
            .collect();
        fiches.sort_by_key(|f| f.nom.to_lowercase());
        fiches
    }

    fn relever_usages<'a>(&self, chemin: &mut Vec<&'a NodeInfo>, sortie: &mut Vec<(String, Utilisation)>) {
        let noeud: &'a NodeInfo = chemin[chemin.len() - 1];
        if chemin.len() > 1 {
            let propre = nom_reference(noeud);
            let (nom, direct) = if !propre.is_empty() {
                (propre, true)
            } else {
                let recu = self.source_identifiants(chemin).map(nom_reference).unwrap_or_default();
                (recu, false)
            };
            if !nom.is_empty() {
                let emplacement: Vec<&str> =
                    chemin[1..chemin.len() - 1].iter().map(|n| n.name.as_str()).collect();
                sortie.push((
                    nom,
                    Utilisation {
                        id: noeud.id.clone(),
                        nom: noeud.name.clone(),
                        emplacement: emplacement.join(" / "),
                        dossier: noeud.est_dossier(),
                        direct,
                    },
                ));
            }
        }
        for enfant in &noeud.children {
            chemin.push(enfant);
            self.relever_usages(chemin, sortie);
            chemin.pop();
        }
    }

    /// Un seul coffre : tout mot de passe saisi sur une connexion ou un
    /// dossier y a sa fiche, partagée par ceux qui ont le même utilisateur,
    /// domaine et mot de passe. La connexion garde ses champs (versions
    /// précédentes et export inchangés) et renvoie à la fiche.
    /// Renvoie vrai si quelque chose a changé.
    pub fn ranger_identifiants(&mut self) -> bool {
        let mut change = false;
        ranger(&mut self.arbre.racine, None, &mut self.identifiants, &mut change);
        if change {
            self.modifie = true;
        }
        change
    }

    /// Bouton « Héritage » : la connexion (ou le dossier) reprend les
    /// identifiants de son dossier et n'en garde aucun à elle, ou cesse de le
    /// faire. Les drapeaux sont ceux de confCons (`InheritPassword`…).
    pub fn heriter(&mut self, id: &str, actif: bool) -> Result<(), String> {
        let Some(noeud) = arbre::trouver_noeud_mut(&mut self.arbre.racine, id) else {
            return Err(format!("Nœud introuvable : {id}"));
        };
        noeud.inheritance.username = actif;
        noeud.inheritance.domain = actif;
        noeud.inheritance.password = actif;
        if actif {
            noeud.username.clear();
            noeud.domain.clear();
            noeud.password.clear();
            if matches!(
                credential::source_de(&noeud.moskito_credential),
                CredentialSource::Manual | CredentialSource::Vault(_)
            ) {
                noeud.moskito_credential.clear();
            }
            self.secrets.remove(id);
        }
        self.modifie = true;
        Ok(())
    }

    /// Avant d'appliquer des champs saisis à un nœud qui renvoie au coffre :
    /// la fiche suit s'il est seul à s'en servir ; sinon `portee` dit pour qui
    /// vaut le changement (`toutes` ou `cette`). `Err` : nombre des autres,
    /// quand la question reste à poser.
    pub fn avant_modification(
        &mut self,
        id: &str,
        utilisateur: Option<&str>,
        domaine: Option<&str>,
        mot_de_passe: Option<&str>,
        portee: Option<&str>,
    ) -> Result<(), usize> {
        let Some(noeud) = arbre::trouver_noeud_mut(&mut self.arbre.racine, id) else {
            return Ok(());
        };
        let nom = nom_reference(noeud);
        let utilisateur = utilisateur.filter(|_| !noeud.inheritance.username);
        let domaine = domaine.filter(|_| !noeud.inheritance.domain);
        let mot_de_passe = mot_de_passe.filter(|m| !m.is_empty() && !noeud.inheritance.password);
        let change = utilisateur.is_some_and(|v| v != noeud.username)
            || domaine.is_some_and(|v| v != noeud.domain)
            || mot_de_passe.is_some_and(|v| v != noeud.password);
        let Some(rang) = self.identifiant(&nom).filter(|_| change) else {
            return Ok(());
        };
        let autres = compter_references(&self.arbre.racine, &nom, id);
        if autres > 0 {
            match portee {
                Some("toutes") => {}
                Some("cette") => return Ok(()),
                _ => return Err(autres),
            }
        }
        let item = &mut self.identifiants[rang];
        if let Some(v) = utilisateur {
            item.utilisateur = v.to_string();
        }
        if let Some(v) = domaine {
            item.domaine = v.to_string();
        }
        if let Some(v) = mot_de_passe {
            item.mot_de_passe = v.to_string();
        }
        let item = item.clone();
        self.propager(&item);
        Ok(())
    }

    /// Recopie une fiche sur tout ce qui y renvoie.
    fn propager(&mut self, item: &VaultItem) {
        let secrets = &mut self.secrets;
        sur_les_references(&mut self.arbre.racine, &item.nom, &mut |n| {
            if !n.inheritance.password {
                n.password = item.mot_de_passe.clone();
            }
            if !n.inheritance.username {
                n.username = item.utilisateur.clone();
            }
            if !n.inheritance.domain {
                n.domain = item.domaine.clone();
            }
            secrets.remove(&n.id);
        });
    }

    /// Crée ou modifie un identifiant, puis enregistre le coffre.
    pub fn enregistrer_identifiant(&mut self, saisie: SaisieIdentifiant) -> Result<(), String> {
        let nom = saisie.nom.trim().to_string();
        if nom.is_empty() {
            return Err("Donnez un nom à l'identifiant".to_string());
        }
        let rang = match saisie.ancien.as_deref() {
            Some(ancien) => Some(
                self.identifiant(ancien).ok_or_else(|| format!("Identifiant introuvable : {ancien}"))?,
            ),
            None => None,
        };
        if self.identifiant(&nom).is_some_and(|autre| Some(autre) != rang) {
            return Err(format!("Un identifiant « {nom} » existe déjà"));
        }
        let avant = (self.identifiants.clone(), self.arbre.clone());
        let ancien_nom = rang.map(|r| self.identifiants[r].nom.clone());
        let mot_de_passe = match (saisie.mot_de_passe, rang) {
            (Some(mot_de_passe), _) => mot_de_passe,
            (None, Some(r)) => self.identifiants[r].mot_de_passe.clone(),
            (None, None) => String::new(),
        };
        let item = VaultItem {
            nom: nom.clone(),
            utilisateur: saisie.utilisateur.trim().to_string(),
            domaine: saisie.domaine.trim().to_string(),
            mot_de_passe,
            description: saisie.description.trim().to_string(),
        };
        match rang {
            Some(r) => self.identifiants[r] = item.clone(),
            None => self.identifiants.push(item.clone()),
        }
        // Renommé : les connexions suivent.
        if let Some(ancien) = ancien_nom.filter(|a| *a != nom) {
            remplacer_references(&mut self.arbre.racine, &ancien, &credential::ref_vault(&nom));
        }
        if rang.is_some() {
            self.propager(&item);
        }
        self.enregistrer_ou_revenir(avant)
    }

    /// Supprime un identifiant ; ce qui y renvoyait n'a plus de référence.
    pub fn supprimer_identifiant(&mut self, nom: &str) -> Result<(), String> {
        let rang = self.identifiant(nom).ok_or_else(|| format!("Identifiant introuvable : {nom}"))?;
        let avant = (self.identifiants.clone(), self.arbre.clone());
        let item = self.identifiants.remove(rang);
        // Les champs partent avec la fiche, sinon elle reviendrait.
        let secrets = &mut self.secrets;
        sur_les_references(&mut self.arbre.racine, &item.nom, &mut |n| {
            n.moskito_credential.clear();
            n.password.clear();
            n.username.clear();
            n.domain.clear();
            secrets.remove(&n.id);
        });
        self.enregistrer_ou_revenir(avant)
    }

    fn enregistrer_ou_revenir(
        &mut self,
        avant: (Vec<VaultItem>, moskito_core::model::ConnectionTree),
    ) -> Result<(), String> {
        self.modifie = true;
        if let Err(e) = self.enregistrer() {
            (self.identifiants, self.arbre) = avant;
            return Err(e);
        }
        Ok(())
    }

    pub fn secret_identifiant(&self, nom: &str) -> Option<String> {
        self.identifiant(nom).map(|r| self.identifiants[r].mot_de_passe.clone())
    }

    /// Fait renvoyer un nœud à un identifiant du coffre ; `nom` vide : retour
    /// à la saisie manuelle. Renvoie vrai si un identifiant vient d'être posé :
    /// ses champs ont alors été recopiés sur le nœud.
    pub fn choisir_identifiant(&mut self, id: &str, nom: &str) -> Result<bool, String> {
        let item = self.identifiant(nom).map(|r| self.identifiants[r].clone());
        let Some(noeud) = arbre::trouver_noeud_mut(&mut self.arbre.racine, id) else {
            return Err(format!("Nœud introuvable : {id}"));
        };
        let actuel = nom_reference(noeud);
        if nom.trim().is_empty() {
            // Détaché : la saisie qui suit remplace les champs.
            if !actuel.is_empty() {
                noeud.moskito_credential.clear();
                noeud.password.clear();
                noeud.username.clear();
                noeud.domain.clear();
                self.secrets.remove(id);
                self.modifie = true;
            }
            return Ok(false);
        }
        // Référence inchangée, même vers un identifiant disparu.
        if actuel.eq_ignore_ascii_case(nom.trim()) {
            return Ok(false);
        }
        let Some(item) = item else {
            return Err(format!("Identifiant introuvable : {nom}"));
        };
        noeud.moskito_credential = credential::ref_vault(&item.nom);
        noeud.password = item.mot_de_passe;
        noeud.username = item.utilisateur;
        noeud.domain = item.domaine;
        // Son choix prime sur ce que le dossier transmettrait.
        noeud.inheritance.password = false;
        noeud.inheritance.username = false;
        noeud.inheritance.domain = false;
        self.secrets.remove(id);
        self.modifie = true;
        Ok(true)
    }
}

fn sur_les_references(noeud: &mut NodeInfo, nom: &str, agir: &mut dyn FnMut(&mut NodeInfo)) {
    if nom_reference(noeud).eq_ignore_ascii_case(nom) {
        agir(noeud);
    }
    for enfant in &mut noeud.children {
        sur_les_references(enfant, nom, agir);
    }
}

fn compter_references(noeud: &NodeInfo, nom: &str, sauf: &str) -> usize {
    let soi = usize::from(noeud.id != sauf && nom_reference(noeud).eq_ignore_ascii_case(nom));
    soi + noeud.children.iter().map(|e| compter_references(e, nom, sauf)).sum::<usize>()
}

/// `parent` : utilisateur et domaine effectifs du dossier, pour l'héritage.
fn ranger(noeud: &mut NodeInfo, parent: Option<(&str, &str)>, items: &mut Vec<VaultItem>, change: &mut bool) {
    let effectif = |propre: &str, herite: bool, recu: Option<&str>| match recu {
        Some(recu) if herite => recu.to_string(),
        _ => propre.to_string(),
    };
    let source = credential::source_de(&noeud.moskito_credential);
    let libre = matches!(source, CredentialSource::Manual | CredentialSource::Vault(_));
    if libre && !noeud.inheritance.password {
        let nom = nom_reference(noeud);
        let rang = items.iter().position(|i| !nom.is_empty() && i.nom.eq_ignore_ascii_case(&nom));
        // Renvoi sans champs : ils sont recopiés depuis la fiche.
        if let Some(item) = rang.map(|r| &items[r]) {
            if noeud.password.is_empty() && !item.mot_de_passe.is_empty() {
                noeud.password = item.mot_de_passe.clone();
                if noeud.username.is_empty() && !noeud.inheritance.username {
                    noeud.username = item.utilisateur.clone();
                    if !noeud.inheritance.domain {
                        noeud.domain = item.domaine.clone();
                    }
                }
                *change = true;
            }
        }
        if !noeud.password.is_empty() {
            let utilisateur =
                effectif(&noeud.username, noeud.inheritance.username, parent.map(|p| p.0));
            let domaine = effectif(&noeud.domain, noeud.inheritance.domain, parent.map(|p| p.1));
            let convient = |i: &VaultItem| {
                i.mot_de_passe == noeud.password && i.utilisateur == utilisateur && i.domaine == domaine
            };
            if !rang.is_some_and(|r| convient(&items[r])) {
                let nom = match items.iter().find(|i| convient(i)) {
                    Some(item) => item.nom.clone(),
                    None => {
                        let nom = nom_libre(items, &utilisateur, &domaine, &noeud.name);
                        items.push(VaultItem {
                            nom: nom.clone(),
                            utilisateur,
                            domaine,
                            mot_de_passe: noeud.password.clone(),
                            description: String::new(),
                        });
                        nom
                    }
                };
                noeud.moskito_credential = credential::ref_vault(&nom);
                *change = true;
            }
        }
    }
    let utilisateur = effectif(&noeud.username, noeud.inheritance.username, parent.map(|p| p.0));
    let domaine = effectif(&noeud.domain, noeud.inheritance.domain, parent.map(|p| p.1));
    for enfant in &mut noeud.children {
        ranger(enfant, Some((&utilisateur, &domaine)), items, change);
    }
}

/// Nom proposé à une fiche reprise : « domaine\\utilisateur », complété du nom
/// de la connexion s'il est déjà pris.
fn nom_libre(items: &[VaultItem], utilisateur: &str, domaine: &str, connexion: &str) -> String {
    let base = match (utilisateur.trim(), domaine.trim()) {
        ("", _) => connexion.trim().to_string(),
        (u, "") => u.to_string(),
        (u, d) => format!("{d}\\{u}"),
    };
    let base = if base.is_empty() { "Identifiant".to_string() } else { base };
    let pris = |nom: &str| items.iter().any(|i| i.nom.eq_ignore_ascii_case(nom));
    if !pris(&base) {
        return base;
    }
    let precise = format!("{base} ({})", connexion.trim());
    std::iter::once(precise.clone())
        .chain((2..).map(|n| format!("{precise} {n}")))
        .find(|nom| !pris(nom))
        .unwrap_or(precise)
}

/// Remplace les références à `nom` (préfixées ou anciennes) dans l'arbre.
fn remplacer_references(noeud: &mut NodeInfo, nom: &str, reference: &str) {
    if nom_reference(noeud).eq_ignore_ascii_case(nom) {
        noeud.moskito_credential = reference.to_string();
    }
    for enfant in &mut noeud.children {
        remplacer_references(enfant, nom, reference);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modele::modele_de_test;

    fn modele(nom: &str) -> Modele {
        let mut modele = modele_de_test();
        modele.chemin_fichier = std::env::temp_dir()
            .join(format!("moskito-ident-{nom}-{}", std::process::id()))
            .join("moskito.dat");
        modele
    }

    fn saisie(nom: &str) -> SaisieIdentifiant {
        SaisieIdentifiant {
            nom: nom.to_string(),
            utilisateur: "user-demo".to_string(),
            domaine: "EXEMPLES".to_string(),
            mot_de_passe: Some("D3mo-P@ss".to_string()),
            ..Default::default()
        }
    }

    fn ajouter(parent: &mut NodeInfo, mut noeud: NodeInfo) -> String {
        noeud.id = arbre::nouvel_id();
        let id = noeud.id.clone();
        parent.children.push(noeud);
        id
    }

    #[test]
    fn une_connexion_reprend_utilisateur_domaine_et_mot_de_passe() {
        let mut modele = modele("reprise");
        modele.enregistrer_identifiant(saisie("Admin")).unwrap();
        let mut connexion = NodeInfo::connexion("serveur");
        connexion.username = "ancien".to_string();
        connexion.password = "ancien".to_string();
        let id = ajouter(&mut modele.arbre.racine, connexion);

        assert!(modele.choisir_identifiant(&id, "admin").unwrap());

        let effectifs = modele.identifiants_pour(&id).unwrap();
        assert_eq!(effectifs.utilisateur, "user-demo");
        assert_eq!(effectifs.domaine, "EXEMPLES");
        assert_eq!(effectifs.mot_de_passe, "D3mo-P@ss");
        assert!(modele.choisir_identifiant(&id, "inconnu").is_err());
    }

    #[test]
    fn un_dossier_transmet_son_identifiant() {
        let mut modele = modele("dossier");
        modele.enregistrer_identifiant(saisie("Admin")).unwrap();
        let dossier = ajouter(&mut modele.arbre.racine, NodeInfo::dossier("Production"));
        let id = ajouter(
            arbre::trouver_noeud_mut(&mut modele.arbre.racine, &dossier).unwrap(),
            NodeInfo::connexion("serveur"),
        );
        modele.choisir_identifiant(&dossier, "Admin").unwrap();

        let effectifs = modele.identifiants_pour(&id).unwrap();
        assert_eq!(effectifs.utilisateur, "user-demo");
        assert_eq!(effectifs.mot_de_passe, "D3mo-P@ss");
        let usages = &modele.fiches_identifiants()[0].utilisations;
        assert_eq!(usages.len(), 2);
        assert!(usages[0].dossier && usages[0].direct);
        assert!(!usages[1].direct);
        assert_eq!(usages[1].emplacement, "Production");

        // Son propre mot de passe l'emporte sur l'identifiant du dossier.
        arbre::trouver_noeud_mut(&mut modele.arbre.racine, &id).unwrap().password =
            "autre".to_string();
        let effectifs = modele.identifiants_pour(&id).unwrap();
        assert_eq!(effectifs.mot_de_passe, "autre");
        assert_eq!(effectifs.utilisateur, "user-demo");
    }

    #[test]
    fn renommer_suit_et_supprimer_detache() {
        let mut modele = modele("renommer");
        modele.enregistrer_identifiant(saisie("Admin")).unwrap();
        let id = ajouter(&mut modele.arbre.racine, NodeInfo::connexion("serveur"));
        modele.choisir_identifiant(&id, "Admin").unwrap();

        // Sans mot de passe saisi, celui enregistré est gardé.
        let mut renomme = saisie("Exploitation");
        renomme.ancien = Some("Admin".to_string());
        renomme.mot_de_passe = None;
        modele.enregistrer_identifiant(renomme).unwrap();
        assert_eq!(modele.identifiants_pour(&id).unwrap().mot_de_passe, "D3mo-P@ss");
        assert!(modele.enregistrer_identifiant(saisie("exploitation")).is_err());

        // La fiche envoyée à la page ne contient pas le mot de passe.
        let json = serde_json::to_string(&modele.fiches_identifiants()).unwrap();
        assert!(!json.contains("D3mo-P@ss"), "{json}");

        modele.supprimer_identifiant("Exploitation").unwrap();
        assert!(modele.identifiants.is_empty());
        let noeud = arbre::trouver_noeud_mut(&mut modele.arbre.racine, &id).unwrap();
        assert!(noeud.moskito_credential.is_empty());
    }

    /// Un coffre d'avant : les identifiants sont saisis dans les connexions.
    fn coffre_a_reprendre(nom: &str) -> (Modele, Vec<String>) {
        let mut modele = modele(nom);
        let _ = std::fs::remove_dir_all(modele.chemin_fichier.parent().unwrap());
        std::fs::create_dir_all(modele.chemin_fichier.parent().unwrap()).unwrap();
        let mut arbre = moskito_core::model::ConnectionTree::nouveau();
        let mut ids = Vec::new();
        for (serveur, mot_de_passe) in [("web", "D3mo-P@ss"), ("base", "D3mo-P@ss"), ("sauvegarde", "Autre-P@ss")] {
            let mut connexion = NodeInfo::connexion(serveur);
            connexion.username = "user-demo".to_string();
            connexion.password = mot_de_passe.to_string();
            ids.push(ajouter(&mut arbre.racine, connexion));
        }
        let mut coffre = moskito_core::coffre::Coffre { arbre, identifiants: Vec::new() };
        std::fs::write(&modele.chemin_fichier, coffre.chiffrer("D3mo-P@ss").unwrap()).unwrap();
        modele.deverrouiller("D3mo-P@ss").unwrap();
        (modele, ids)
    }

    fn mots_de_passe(modele: &Modele, ids: &[String]) -> Vec<String> {
        ids.iter()
            .map(|id| {
                let i = modele.identifiants_pour(id).unwrap();
                format!("{}:{}", i.utilisateur, i.mot_de_passe)
            })
            .collect()
    }

    const AVANT: [&str; 3] = ["user-demo:D3mo-P@ss", "user-demo:D3mo-P@ss", "user-demo:Autre-P@ss"];

    #[test]
    fn a_l_ouverture_les_identifiants_saisis_entrent_au_coffre() {
        let (modele, ids) = coffre_a_reprendre("reprise-ouverture");
        let fiches = modele.fiches_identifiants();
        let resume: Vec<(&str, usize)> =
            fiches.iter().map(|f| (f.nom.as_str(), f.utilisations.len())).collect();
        assert_eq!(resume, [("user-demo", 2), ("user-demo (sauvegarde)", 1)]);
        // Rien ne change pour les connexions, et le coffre d'avant est gardé.
        assert_eq!(mots_de_passe(&modele, &ids), AVANT);
        let copies = std::fs::read_dir(modele.chemin_fichier.parent().unwrap())
            .unwrap()
            .filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().contains("avant-identifiants"))
            .count();
        assert_eq!(copies, 1);
    }

    #[test]
    fn modifier_un_identifiant_partage_demande_pour_qui() {
        let (mut modele, ids) = coffre_a_reprendre("reprise-portee");
        let nouveau = Some("N3uf-P@ss");
        assert_eq!(modele.avant_modification(&ids[0], None, None, nouveau, None), Err(1));
        assert_eq!(mots_de_passe(&modele, &ids), AVANT);

        modele.avant_modification(&ids[0], None, None, nouveau, Some("toutes")).unwrap();
        assert_eq!(mots_de_passe(&modele, &ids)[1], "user-demo:N3uf-P@ss");

        modele.avant_modification(&ids[0], None, None, Some("Seul-P@ss"), Some("cette")).unwrap();
        modele.noeud_mut(&ids[0]).unwrap().password = "Seul-P@ss".to_string();
        modele.ranger_identifiants();
        assert_eq!(
            mots_de_passe(&modele, &ids),
            ["user-demo:Seul-P@ss", "user-demo:N3uf-P@ss", "user-demo:Autre-P@ss"]
        );
        assert_eq!(modele.identifiants.len(), 3);

        // Seule à s'en servir : la fiche suit, sans question.
        modele.avant_modification(&ids[0], None, None, Some("Encore-P@ss"), None).unwrap();
        assert_eq!(modele.identifiants.len(), 3);
    }

    #[test]
    fn un_identifiant_supprime_ne_revient_pas() {
        let (mut modele, ids) = coffre_a_reprendre("reprise-suppression");
        modele.supprimer_identifiant("user-demo").unwrap();
        assert_eq!(modele.identifiants.len(), 1);
        assert_eq!(mots_de_passe(&modele, &ids)[0], ":");
    }

    #[test]
    fn le_bouton_heritage_rend_les_identifiants_du_dossier() {
        let mut modele = modele("heritage");
        modele.enregistrer_identifiant(saisie("Admin")).unwrap();
        let dossier = ajouter(&mut modele.arbre.racine, NodeInfo::dossier("Production"));
        let mut connexion = NodeInfo::connexion("serveur");
        connexion.username = "autre-demo".to_string();
        connexion.password = "Autre-P@ss".to_string();
        let id = ajouter(arbre::trouver_noeud_mut(&mut modele.arbre.racine, &dossier).unwrap(), connexion);
        modele.choisir_identifiant(&dossier, "Admin").unwrap();

        // Avant : ses propres identifiants, et l'aperçu de ceux du dossier.
        let etat = modele.arbre_json();
        let vu = &etat.enfants[0].enfants[0];
        assert!(!vu.herite);
        let recu = vu.recu.as_ref().unwrap();
        assert_eq!((recu.dossier.as_str(), recu.utilisateur.as_str()), ("Production", "user-demo"));

        modele.heriter(&id, true).unwrap();
        let effectifs = modele.identifiants_pour(&id).unwrap();
        assert_eq!(effectifs.utilisateur, "user-demo");
        assert_eq!(effectifs.mot_de_passe, "D3mo-P@ss");
        assert!(modele.arbre_json().enfants[0].enfants[0].herite);
        assert!(!modele.ranger_identifiants(), "rien à reprendre d'un héritage");

        modele.heriter(&id, false).unwrap();
        let noeud = arbre::trouver_noeud_mut(&mut modele.arbre.racine, &id).unwrap();
        assert!(!noeud.inheritance.password && noeud.password.is_empty());
    }
}
