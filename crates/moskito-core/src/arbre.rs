//! Arbre de connexions — logique pure (filtre, état déplié, mutations par
//! identifiant). Extrait de `moskito-ui::tree` pour être partagé par les
//! interfaces (egui et web) sans dépendance de rendu — **pure et testée**.
//!
//! Les tests historiques vivent dans `moskito-ui`.


use std::collections::{HashMap, HashSet};


use crate::model::NodeInfo;


/// Action demandée par l'arbre (boutons ou menu contextuel), traitée par
/// [`crate::app::MoskitoApp`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeAction {
    /// Ouvrir une session sur la connexion (double-clic, Ouvrir).
    Open(String),
    /// Éditer le nœud (connexion ou dossier).
    Edit(String),
    /// Ajouter une connexion dans le dossier.
    AddConnection(String),
    /// Ajouter un dossier dans le dossier.
    AddFolder(String),
    /// Dupliquer le nœud.
    Duplicate(String),
    /// Supprimer le nœud (confirmation demandée par l'app).
    Delete(String),
    /// Monter le nœud dans son dossier.
    MoveUp(String),
    /// Descendre le nœud dans son dossier.
    MoveDown(String),
    /// Ouvrir la fenêtre « Corbeille » (éléments supprimés).
    OpenTrash,
}

// ----- Logique pure : recherche -----

/// Vrai si le nœud correspond au filtre (nom, hôte ou utilisateur).
pub fn node_matches(node: &NodeInfo, filtre: &str) -> bool {
    let filtre = filtre.trim().to_lowercase();
    if filtre.is_empty() {
        return true;
    }
    node.name.to_lowercase().contains(&filtre)
        || node.hostname.to_lowercase().contains(&filtre)
        || node.username.to_lowercase().contains(&filtre)
}

/// Identifiants des nœuds à afficher pour un filtre donné.
///
/// Règle identique à `MainViewModel.ApplySearchFilter` : un dossier qui
/// correspond affiche **tous** ses descendants ; sinon un nœud reste visible
/// s'il correspond ou si un descendant est visible. Le dossier technique de la
/// corbeille (`_trash`, racine uniquement) et son contenu sont toujours
/// masqués (voir [`crate::corbeille`]).
pub fn ids_visibles(racine: &NodeInfo, filtre: &str) -> HashSet<String> {
    let mut visibles = HashSet::new();
    let filtre = filtre.trim();
    if filtre.is_empty() {
        collecter_tous(racine, &mut visibles, 0);
        return visibles;
    }
    filtrer(racine, filtre, &mut visibles, 0);
    visibles
}

/// Vrai si l'enfant est visible à ce niveau : le dossier technique de la
/// corbeille n'est masqué qu'à la racine (un dossier utilisateur nommé
/// `_trash` ailleurs reste affiché).
pub fn enfant_visible(enfant: &NodeInfo, niveau: usize) -> bool {
    !(niveau == 0 && crate::corbeille::est_corbeille(enfant))
}

fn collecter_tous(noeud: &NodeInfo, visibles: &mut HashSet<String>, niveau: usize) {
    visibles.insert(noeud.id.clone());
    for enfant in &noeud.children {
        if !enfant_visible(enfant, niveau) {
            continue;
        }
        collecter_tous(enfant, visibles, niveau + 1);
    }
}

fn filtrer(noeud: &NodeInfo, filtre: &str, visibles: &mut HashSet<String>, niveau: usize) -> bool {
    let correspond = node_matches(noeud, filtre);
    if correspond && noeud.est_dossier() {
        // Un dossier correspondant affiche tous ses descendants.
        collecter_tous(noeud, visibles, niveau);
        return true;
    }

    let mut enfant_visible_filtre = false;
    for enfant in &noeud.children {
        if !enfant_visible(enfant, niveau) {
            continue;
        }
        enfant_visible_filtre |= filtrer(enfant, filtre, visibles, niveau + 1);
    }

    let visible = correspond || enfant_visible_filtre;
    if visible {
        visibles.insert(noeud.id.clone());
    }
    visible
}

/// Nombre de connexions (feuilles non dossiers) visibles — synthèse de la
/// barre d'état (« N connexion(s) affichée(s) »).
pub fn compter_connexions_visibles(racine: &NodeInfo, visibles: &HashSet<String>) -> usize {
    if !visibles.contains(&racine.id) {
        return 0;
    }
    if !racine.est_dossier() {
        return 1;
    }
    racine
        .children
        .iter()
        .map(|enfant| compter_connexions_visibles(enfant, visibles))
        .sum()
}

/// Synthèse de recherche (« N connexion(s) affichée(s) », vide sans filtre).
pub fn resume_recherche(filtre: &str, visibles: usize) -> String {
    if filtre.trim().is_empty() {
        String::new()
    } else {
        format!("{visibles} connexion(s) affichée(s)")
    }
}

// ----- Logique pure : état déplié/replié (persisté) -----

/// Chemin de noms d'un nœud (« A/B », format `TreeExpandedState` du .NET).
fn chemin_noms(noeud: &NodeInfo, parents: &mut Vec<String>) -> String {
    parents.push(noeud.name.clone());
    parents.join("/")
}

/// Collecte les chemins des dossiers dépliés (« A/B ») séparés par « | ».
///
/// Tous les dossiers dépliés sont mémorisés, même ceux qui ne contiennent
/// que des connexions : sinon un dossier de connexions se replie à chaque
/// réouverture. (Le `.NET` n'en collectait que les contenants — ses chemins
/// supplémentaires sont sans effet `ApplyExpanded`, rétrocompatible.)
pub fn collect_expanded_state(racine: &NodeInfo, ouverts: &HashSet<String>) -> String {
    let mut chemins = Vec::new();
    let mut parents = Vec::new();
    collect_expanded(racine, ouverts, &mut parents, &mut chemins, 0);
    chemins.join("|")
}

fn collect_expanded(
    noeud: &NodeInfo,
    ouverts: &HashSet<String>,
    parents: &mut Vec<String>,
    chemins: &mut Vec<String>,
    niveau: usize,
) {
    let chemin = chemin_noms(noeud, parents);
    if ouverts.contains(&noeud.id) && noeud.est_dossier() {
        chemins.push(chemin.clone());
    }
    for enfant in &noeud.children {
        // La corbeille (dossier technique de racine) n'est jamais mémorisée.
        if !enfant_visible(enfant, niveau) {
            continue;
        }
        collect_expanded(enfant, ouverts, parents, chemins, niveau + 1);
    }
    parents.pop();
}

/// Analyse un `TreeExpandedState` (« A/B|C ») en ensemble de chemins.
pub fn parse_expanded_state(state: &str) -> HashSet<String> {
    state
        .split('|')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Identifiants à déplier d'après l'état mémorisé.
///
/// Un nœud reste déplié s'il est dans l'état ou s'il est un ancêtre d'un
/// chemin mémorisé (règle `MainViewModel.ApplyExpanded`).
pub fn expanded_ids_from_state(racine: &NodeInfo, state: &str) -> HashSet<String> {
    let ouverts = parse_expanded_state(state);
    let mut ids = HashSet::new();
    let mut parents = Vec::new();
    expanded_ids(racine, &ouverts, &mut parents, &mut ids, 0);
    ids
}

fn expanded_ids(
    noeud: &NodeInfo,
    ouverts: &HashSet<String>,
    parents: &mut Vec<String>,
    ids: &mut HashSet<String>,
    niveau: usize,
) {
    let chemin = chemin_noms(noeud, parents);
    let est_ancetre = ouverts
        .iter()
        .any(|p| p.to_lowercase().starts_with(&format!("{}/", chemin.to_lowercase())));
    if ouverts
        .iter()
        .any(|p| p.eq_ignore_ascii_case(&chemin))
        || est_ancetre
    {
        ids.insert(noeud.id.clone());
    }
    for enfant in &noeud.children {
        if !enfant_visible(enfant, niveau) {
            continue;
        }
        expanded_ids(enfant, ouverts, parents, ids, niveau + 1);
    }
    parents.pop();
}

// ----- Logique pure : mutations par identifiant -----

/// Génère un identifiant de nœud neuf (format Guid .NET).
pub fn nouvel_id() -> String {
    NodeInfo::default().id
}

/// Nœud (sous-arbre) portant cet identifiant.
pub fn trouver_noeud<'a>(racine: &'a NodeInfo, id: &str) -> Option<&'a NodeInfo> {
    if racine.id == id {
        return Some(racine);
    }
    racine.children.iter().find_map(|c| trouver_noeud(c, id))
}

/// Chemin d'ancêtres du nœud portant cet identifiant : la racine en tête, le
/// nœud lui-même en queue — format attendu par `NodeInfo::valeur_effective`
/// (résolution de l'héritage dossier → connexion).
pub fn trouver_chemin<'a>(racine: &'a NodeInfo, id: &str) -> Option<Vec<&'a NodeInfo>> {
    if racine.id == id {
        return Some(vec![racine]);
    }
    racine
        .children
        .iter()
        .find_map(|c| trouver_chemin(c, id))
        .map(|mut chemin| {
            chemin.insert(0, racine);
            chemin
        })
}

/// Nœud mutable portant cet identifiant.
pub fn trouver_noeud_mut<'a>(racine: &'a mut NodeInfo, id: &str) -> Option<&'a mut NodeInfo> {
    if racine.id == id {
        return Some(racine);
    }
    racine
        .children
        .iter_mut()
        .find_map(|c| trouver_noeud_mut(c, id))
}

/// Parent du nœud portant cet identifiant (None pour la racine).
pub fn trouver_parent_mut<'a>(racine: &'a mut NodeInfo, id: &str) -> Option<&'a mut NodeInfo> {
    if racine.children.iter().any(|c| c.id == id) {
        return Some(racine);
    }
    racine
        .children
        .iter_mut()
        .find_map(|c| trouver_parent_mut(c, id))
}

/// Insère un enfant dans le dossier `parent_id`.
pub fn inserer_enfant(racine: &mut NodeInfo, parent_id: &str, enfant: NodeInfo) -> bool {
    match trouver_noeud_mut(racine, parent_id) {
        Some(parent) => {
            parent.children.push(enfant);
            true
        }
        None => false,
    }
}

/// Retire le nœud `id` et le renvoie (None si introuvable ou racine).
pub fn supprimer_noeud(racine: &mut NodeInfo, id: &str) -> Option<NodeInfo> {
    let parent = trouver_parent_mut(racine, id)?;
    let position = parent.children.iter().position(|c| c.id == id)?;
    Some(parent.children.remove(position))
}

/// Duplique le nœud `id` (sous-arbre cloné, identifiants régénérés, nom
/// suffixé « (copie) »). Renvoie l'identifiant du clone.
pub fn dupliquer_noeud(racine: &mut NodeInfo, id: &str) -> Option<String> {
    let source = trouver_noeud(racine, id)?.clone();
    let mut copie = source;
    copie.id = nouvel_id();
    copie.name = format!("{} (copie)", copie.name);
    regenerer_ids(&mut copie);
    let nouveau_id = copie.id.clone();
    let parent = trouver_parent_mut(racine, id)?;
    let position = parent.children.iter().position(|c| c.id == id)?;
    parent.children.insert(position + 1, copie);
    Some(nouveau_id)
}

fn regenerer_ids(noeud: &mut NodeInfo) {
    noeud.id = nouvel_id();
    for enfant in &mut noeud.children {
        regenerer_ids(enfant);
    }
}

/// Monte ou descend le nœud parmi ses frères. Vrai si le déplacement a eu lieu.
pub fn deplacer_noeud(racine: &mut NodeInfo, id: &str, vers_le_haut: bool) -> bool {
    let Some(parent) = trouver_parent_mut(racine, id) else {
        return false;
    };
    let Some(position) = parent.children.iter().position(|c| c.id == id) else {
        return false;
    };
    if vers_le_haut {
        if position == 0 {
            return false;
        }
        parent.children.swap(position, position - 1);
        true
    } else {
        if position + 1 >= parent.children.len() {
            return false;
        }
        parent.children.swap(position, position + 1);
        true
    }
}

/// Dépose le nœud `id` dans le dossier `parent_id` (glisser-déposer), juste
/// avant le frère `avant`, ou en dernier si `avant` est absent.
///
/// L'arbre reste intact en cas d'erreur : cible introuvable ou qui n'est pas un
/// dossier, racine déplacée, dossier déposé dans lui-même ou sa descendance.
pub fn deposer_noeud(
    racine: &mut NodeInfo,
    id: &str,
    parent_id: &str,
    avant: Option<&str>,
) -> Result<(), &'static str> {
    if id == racine.id {
        return Err("La racine ne peut pas être déplacée");
    }
    let source = trouver_noeud(racine, id).ok_or("Élément introuvable")?;
    if trouver_noeud(source, parent_id).is_some() {
        return Err("Un dossier ne peut pas être déplacé dans lui-même");
    }
    let cible = trouver_noeud(racine, parent_id).ok_or("Dossier cible introuvable")?;
    if !cible.est_dossier() {
        return Err("La cible n'est pas un dossier");
    }
    // Déposé juste avant lui-même : il garde sa place.
    if avant == Some(id) {
        return Ok(());
    }

    let noeud = supprimer_noeud(racine, id).ok_or("Élément introuvable")?;
    let parent = trouver_noeud_mut(racine, parent_id).ok_or("Dossier cible introuvable")?;
    let position = avant
        .and_then(|a| parent.children.iter().position(|c| c.id == a))
        .unwrap_or(parent.children.len());
    parent.children.insert(position, noeud);
    Ok(())
}

/// Copie le nœud `id` (tous ses champs, identifiants renouvelés) à la fin du
/// dossier `parent_id`. Renvoie l'identifiant de la copie.
pub fn copier_noeud(racine: &mut NodeInfo, id: &str, parent_id: &str) -> Option<String> {
    let mut copie = trouver_noeud(racine, id)?.clone();
    regenerer_ids(&mut copie);
    let nouveau = copie.id.clone();
    let parent = trouver_noeud_mut(racine, parent_id).filter(|p| p.est_dossier())?;
    parent.children.push(copie);
    Some(nouveau)
}

/// Cible d'insertion des actions : le dossier sélectionné, sinon le parent de
/// la connexion sélectionnée, sinon la racine.
pub fn cible_insertion(racine: &NodeInfo, selection: Option<&str>) -> String {
    let Some(id) = selection else {
        return racine.id.clone();
    };
    let Some(noeud) = trouver_noeud(racine, id) else {
        return racine.id.clone();
    };
    if noeud.est_dossier() {
        return noeud.id.clone();
    }
    // Connexion sélectionnée : son parent reçoit les nouveaux nœuds.
    trouver_parent_ref(racine, id)
        .map(|parent| parent.id.clone())
        .unwrap_or_else(|| racine.id.clone())
}

/// Parent (par référence) du nœud portant cet identifiant.
fn trouver_parent_ref<'a>(noeud: &'a NodeInfo, id: &str) -> Option<&'a NodeInfo> {
    if noeud.children.iter().any(|c| c.id == id) {
        return Some(noeud);
    }
    noeud
        .children
        .iter()
        .find_map(|enfant| trouver_parent_ref(enfant, id))
}

/// Nombre de descendants d'un nœud (message de confirmation de suppression).
pub fn compter_descendants(noeud: &NodeInfo) -> usize {
    noeud.children.len()
        + noeud
            .children
            .iter()
            .map(compter_descendants)
            .sum::<usize>()
}

/// Aligne l'attribut `Expanded` des nœuds sur l'état explicite de la vue :
/// le XML reste cohérent avec ce que l'utilisateur voit, et le repli par
/// défaut d'un nœud jamais rencontré suit la même règle.
pub fn synchroniser_attr_expanded(noeud: &mut NodeInfo, etats: &HashMap<String, bool>) {
    if let Some(&ouvert) = etats.get(&noeud.id) {
        noeud.expanded = ouvert;
    }
    for enfant in &mut noeud.children {
        synchroniser_attr_expanded(enfant, etats);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// racine ── A ── A1 ── c1
    ///        ├─ B
    ///        └─ c2
    fn arbre() -> NodeInfo {
        let avec_id = |mut n: NodeInfo, id: &str| {
            n.id = id.to_string();
            n
        };
        let mut racine = avec_id(NodeInfo::dossier("Racine"), "racine");
        let mut a = avec_id(NodeInfo::dossier("A"), "A");
        let mut a1 = avec_id(NodeInfo::dossier("A1"), "A1");
        a1.children.push(avec_id(NodeInfo::connexion("c1"), "c1"));
        a.children.push(a1);
        racine.children.push(a);
        racine.children.push(avec_id(NodeInfo::dossier("B"), "B"));
        racine.children.push(avec_id(NodeInfo::connexion("c2"), "c2"));
        racine
    }

    fn enfants(racine: &NodeInfo, id: &str) -> Vec<String> {
        trouver_noeud(racine, id).unwrap().children.iter().map(|c| c.id.clone()).collect()
    }

    #[test]
    fn depose_dans_un_dossier_et_a_la_racine() {
        let mut r = arbre();
        deposer_noeud(&mut r, "c2", "B", None).unwrap();
        assert_eq!(enfants(&r, "B"), ["c2"]);
        // Un dossier part avec son contenu.
        deposer_noeud(&mut r, "A1", "racine", None).unwrap();
        assert_eq!(enfants(&r, "racine"), ["A", "B", "A1"]);
        assert_eq!(enfants(&r, "A1"), ["c1"]);
    }

    #[test]
    fn depose_a_une_position_precise() {
        let mut r = arbre();
        deposer_noeud(&mut r, "c2", "racine", Some("A")).unwrap();
        assert_eq!(enfants(&r, "racine"), ["c2", "A", "B"]);
        deposer_noeud(&mut r, "c2", "racine", Some("B")).unwrap();
        assert_eq!(enfants(&r, "racine"), ["A", "c2", "B"]);
        deposer_noeud(&mut r, "c2", "racine", Some("c2")).unwrap();
        assert_eq!(enfants(&r, "racine"), ["A", "c2", "B"]);
    }

    #[test]
    fn depots_interdits_sans_perte() {
        let mut r = arbre();
        for (id, parent) in
            [("A", "A"), ("A", "A1"), ("racine", "B"), ("c1", "c2"), ("c1", "absent"), ("x", "B")]
        {
            assert!(deposer_noeud(&mut r, id, parent, None).is_err(), "{id} → {parent}");
        }
        assert_eq!(enfants(&r, "racine"), ["A", "B", "c2"]);
        assert_eq!(enfants(&r, "A1"), ["c1"]);
    }

    #[test]
    fn copie_avec_tous_les_champs() {
        let mut r = arbre();
        trouver_noeud_mut(&mut r, "c1").unwrap().moskito_credential = "vault:demo".to_string();
        let id = copier_noeud(&mut r, "A1", "B").unwrap();
        assert_ne!(id, "A1");
        let copie = &trouver_noeud(&r, &id).unwrap().children[0];
        assert_eq!(copie.moskito_credential, "vault:demo");
        assert_ne!(copie.id, "c1");
    }
}
