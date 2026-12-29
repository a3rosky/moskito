//! Corbeille (« _trash », racine uniquement) — logique pure de déplacement,
//! restauration et suppression définitive. Extrait de `moskito-ui::corbeille`
//! pour être partagé par les interfaces (egui et web) sans dépendance de rendu.


use crate::model::{NodeInfo, TreeNodeType};


/// Nom du dossier racine technique portant la corbeille (réservé).
pub const CORBEILLE_NOM: &str = "_trash";

/// Attribut technique mémorisant l'emplacement d'origine (identifiant du
/// parent) d'un élément placé dans la corbeille.
pub const ORIGINE_ATTR: &str = "MoskitoTrashOrigin";

/// Vrai si le nœud est le dossier technique de la corbeille.
pub fn est_corbeille(noeud: &NodeInfo) -> bool {
    noeud.node_type == TreeNodeType::Container && noeud.name == CORBEILLE_NOM
}

/// Dossier de la corbeille parmi les enfants de la racine (s'il existe).
pub fn dossier_corbeille(racine: &NodeInfo) -> Option<&NodeInfo> {
    racine.children.iter().find(|enfant| est_corbeille(enfant))
}

/// Nombre d'éléments dans la corbeille (libellé de bouton).
pub fn compter(racine: &NodeInfo) -> usize {
    dossier_corbeille(racine)
        .map(|corbeille| corbeille.children.len())
        .unwrap_or(0)
}

/// Vrai si le nœud `id` est dans la corbeille (dossier technique compris).
pub fn est_dans_corbeille(racine: &NodeInfo, id: &str) -> bool {
    match dossier_corbeille(racine) {
        Some(corbeille) => {
            corbeille.id == id || crate::arbre::trouver_noeud(corbeille, id).is_some()
        }
        None => false,
    }
}

/// Trouve (ou crée) le dossier de la corbeille à la racine.
fn ouvrir_corbeille(racine: &mut NodeInfo) -> &mut NodeInfo {
    let position = match racine.children.iter().position(est_corbeille) {
        Some(position) => position,
        None => {
            let mut dossier = NodeInfo::dossier(CORBEILLE_NOM);
            dossier.expanded = false;
            racine.children.push(dossier);
            racine.children.len() - 1
        }
    };
    &mut racine.children[position]
}

/// Valeur de l'attribut d'origine d'un nœud de la corbeille.
fn valeur_origine(noeud: &NodeInfo) -> Option<String> {
    noeud
        .extra
        .iter()
        .find(|(cle, _)| cle == ORIGINE_ATTR)
        .map(|(_, valeur)| valeur.clone())
}

/// Déplace le nœud `id` (et son sous-arbre) vers la corbeille. Renvoie son
/// nom ; `None` si le nœud est la racine ou déjà dans la corbeille.
pub fn vers_corbeille(racine: &mut NodeInfo, id: &str) -> Option<String> {
    if id == racine.id || est_dans_corbeille(racine, id) {
        return None;
    }
    // Emplacement d'origine : le parent du nœud (la racine en cas de nœud
    // placé à la racine de l'arbre).
    let chemin = crate::arbre::trouver_chemin(racine, id)?;
    if chemin.len() < 2 {
        return None;
    }
    let parent_id = chemin[chemin.len() - 2].id.clone();

    let mut noeud = crate::arbre::supprimer_noeud(racine, id)?;
    noeud.extra.retain(|(cle, _)| cle != ORIGINE_ATTR);
    noeud.extra.push((ORIGINE_ATTR.to_string(), parent_id));
    let nom = noeud.name.clone();
    ouvrir_corbeille(racine).children.push(noeud);
    Some(nom)
}

/// Retire l'élément `id` (enfant direct) de la corbeille et le renvoie. Le
/// dossier technique disparaît quand il devient vide.
fn supprimer_de_corbeille(racine: &mut NodeInfo, id: &str) -> Option<NodeInfo> {
    let position_corbeille = racine.children.iter().position(est_corbeille)?;
    let position = racine.children[position_corbeille]
        .children
        .iter()
        .position(|enfant| enfant.id == id)?;
    let noeud = racine.children[position_corbeille].children.remove(position);
    if racine.children[position_corbeille].children.is_empty() {
        racine.children.remove(position_corbeille);
    }
    Some(noeud)
}

/// Résultat d'une restauration (message de barre d'état).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restauration {
    /// Nom de l'élément restauré.
    pub nom: String,
    /// Libellé du dossier de destination (« Racine » ou le nom du dossier).
    pub destination: String,
}

/// Restaure l'élément `id` de la corbeille : emplacement d'origine si le
/// dossier existe encore et n'est pas dans la corbeille, sinon la racine.
pub fn restaurer(racine: &mut NodeInfo, id: &str) -> Option<Restauration> {
    let origine = {
        let corbeille = dossier_corbeille(racine)?;
        let noeud = corbeille.children.iter().find(|enfant| enfant.id == id)?;
        valeur_origine(noeud)
    };
    let mut noeud = supprimer_de_corbeille(racine, id)?;
    noeud.extra.retain(|(cle, _)| cle != ORIGINE_ATTR);
    let nom = noeud.name.clone();

    let destination = match origine {
        Some(origine_id)
            if !origine_id.is_empty()
                && origine_id != racine.id
                && crate::arbre::trouver_noeud(racine, &origine_id).is_some()
                && !est_dans_corbeille(racine, &origine_id) =>
        {
            origine_id
        }
        _ => racine.id.clone(),
    };
    crate::arbre::inserer_enfant(racine, &destination, noeud);
    let libelle = crate::arbre::trouver_noeud(racine, &destination)
        .filter(|parent| parent.id != racine.id)
        .map(|parent| parent.name.clone())
        .unwrap_or_else(|| "Racine".to_string());
    Some(Restauration { nom, destination: libelle })
}

/// Suppression définitive de l'élément `id` de la corbeille. Renvoie son nom.
pub fn supprimer_definitivement(racine: &mut NodeInfo, id: &str) -> Option<String> {
    supprimer_de_corbeille(racine, id).map(|noeud| noeud.name)
}

/// Élément de la corbeille (liste de la fenêtre).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntreeCorbeille {
    pub id: String,
    pub nom: String,
    pub est_dossier: bool,
    /// Libellé de l'emplacement d'origine (« Racine » par défaut).
    pub origine: String,
}

/// Liste des éléments de la corbeille (enfants directs du dossier technique).
pub fn entrees(racine: &NodeInfo) -> Vec<EntreeCorbeille> {
    let Some(corbeille) = dossier_corbeille(racine) else {
        return Vec::new();
    };
    corbeille
        .children
        .iter()
        .map(|noeud| {
            let origine = valeur_origine(noeud)
                .and_then(|origine_id| crate::arbre::trouver_noeud(racine, &origine_id))
                .filter(|parent| parent.id != racine.id)
                .map(|parent| parent.name.clone())
                .unwrap_or_else(|| "Racine".to_string());
            EntreeCorbeille {
                id: noeud.id.clone(),
                nom: noeud.name.clone(),
                est_dossier: noeud.est_dossier(),
                origine,
            }
        })
        .collect()
}

// ----- Fenêtre « Corbeille » -----

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ConnectionTree;

    /// Arbre de démo (données fictives — règle d'anonymisation).
    fn arbre_demo() -> (ConnectionTree, String, String) {
        let mut arbre = ConnectionTree::nouveau();
        let mut production = NodeInfo::dossier("Production");
        let mut ssh = NodeInfo::connexion("Serveur SSH");
        ssh.hostname = "demo.example".to_string();
        let ssh_id = ssh.id.clone();
        production.ajouter_enfant(ssh);
        let production_id = production.id.clone();
        arbre.racine.ajouter_enfant(production);
        (arbre, production_id, ssh_id)
    }

    #[test]
    fn deplacer_vers_la_corbeille_masque_le_noeud() {
        let (mut arbre, production_id, ssh_id) = arbre_demo();

        let nom = vers_corbeille(&mut arbre.racine, &ssh_id).expect("déplacement");
        assert_eq!(nom, "Serveur SSH");

        // Le nœud est enfant direct de `_trash`, avec son emplacement d'origine.
        let entrees = entrees(&arbre.racine);
        assert_eq!(entrees.len(), 1);
        assert_eq!(entrees[0].nom, "Serveur SSH");
        assert_eq!(entrees[0].origine, "Production");
        assert!(est_dans_corbeille(&arbre.racine, &ssh_id));
        let corbeille = dossier_corbeille(&arbre.racine).expect("dossier corbeille");
        let noeud = corbeille.children.first().expect("entrée");
        assert_eq!(valeur_origine(noeud).as_deref(), Some(production_id.as_str()));

        // Masqué de l'arbre normal (filtre vide comme filtre actif).
        let visibles = crate::arbre::ids_visibles(&arbre.racine, "");
        assert!(!visibles.contains(&ssh_id));
        assert_eq!(compter(&arbre.racine), 1);
    }

    #[test]
    fn restaurer_a_l_emplacement_d_origine() {
        let (mut arbre, _production_id, ssh_id) = arbre_demo();
        vers_corbeille(&mut arbre.racine, &ssh_id).expect("déplacement");

        let restauration = restaurer(&mut arbre.racine, &ssh_id).expect("restauration");
        assert_eq!(restauration.nom, "Serveur SSH");
        assert_eq!(restauration.destination, "Production");

        // De retour sous « Production », attribut technique retiré, corbeille
        // vidée (le dossier `_trash` disparaît).
        let chemin = crate::arbre::trouver_chemin(&arbre.racine, &ssh_id).expect("chemin");
        let noms: Vec<&str> = chemin.iter().map(|noeud| noeud.name.as_str()).collect();
        assert_eq!(noms, ["Connections", "Production", "Serveur SSH"]);
        let noeud = crate::arbre::trouver_noeud(&arbre.racine, &ssh_id).expect("noeud");
        assert!(valeur_origine(noeud).is_none());
        assert!(dossier_corbeille(&arbre.racine).is_none());
    }

    #[test]
    fn restaurer_racine_si_origine_introuvable() {
        let (mut arbre, production_id, ssh_id) = arbre_demo();
        vers_corbeille(&mut arbre.racine, &ssh_id).expect("déplacement ssh");
        // Le dossier d'origine est lui-même déplacé dans la corbeille.
        vers_corbeille(&mut arbre.racine, &production_id).expect("déplacement dossier");

        let restauration = restaurer(&mut arbre.racine, &ssh_id).expect("restauration");
        assert_eq!(restauration.destination, "Racine");
        let chemin = crate::arbre::trouver_chemin(&arbre.racine, &ssh_id).expect("chemin");
        assert_eq!(chemin.len(), 2); // racine → nœud
    }

    #[test]
    fn restaurer_racine_sans_attribut_d_origine() {
        // Élément placé dans `_trash` sans attribut (fichier réécrit par le
        // .NET) : repli sur la racine.
        let (mut arbre, _production_id, ssh_id) = arbre_demo();
        vers_corbeille(&mut arbre.racine, &ssh_id).expect("déplacement");
        let corbeille = dossier_corbeille(&arbre.racine).expect("corbeille");
        let noeud_id = corbeille.children[0].id.clone();
        let corbeille = ouvrir_corbeille(&mut arbre.racine);
        corbeille.children[0].extra.clear();

        let restauration = restaurer(&mut arbre.racine, &noeud_id).expect("restauration");
        assert_eq!(restauration.destination, "Racine");
    }

    #[test]
    fn suppression_definitive() {
        let (mut arbre, _production_id, ssh_id) = arbre_demo();
        vers_corbeille(&mut arbre.racine, &ssh_id).expect("déplacement");

        let nom = supprimer_definitivement(&mut arbre.racine, &ssh_id).expect("suppression");
        assert_eq!(nom, "Serveur SSH");
        assert!(crate::arbre::trouver_noeud(&arbre.racine, &ssh_id).is_none());
        assert!(entrees(&arbre.racine).is_empty());
        assert!(dossier_corbeille(&arbre.racine).is_none()); // dossier vidé
    }

    #[test]
    fn deplacement_dossier_conserve_le_sous_arbre() {
        let (mut arbre, production_id, _ssh_id) = arbre_demo();
        vers_corbeille(&mut arbre.racine, &production_id).expect("déplacement");

        let corbeille = dossier_corbeille(&arbre.racine).expect("corbeille");
        let dossier = &corbeille.children[0];
        assert!(dossier.est_dossier());
        assert_eq!(dossier.children.len(), 1);
        assert_eq!(dossier.children[0].hostname, "demo.example");
    }

    #[test]
    fn refus_racine_corbeille_et_double_deplacement() {
        let (mut arbre, _production_id, ssh_id) = arbre_demo();
        let racine_id = arbre.racine.id.clone();

        assert!(vers_corbeille(&mut arbre.racine, &racine_id).is_none());
        vers_corbeille(&mut arbre.racine, &ssh_id).expect("déplacement");
        // Déjà dans la corbeille : refus. Et le dossier `_trash` ne se déplace
        // pas vers lui-même.
        assert!(vers_corbeille(&mut arbre.racine, &ssh_id).is_none());
        let corbeille_id = dossier_corbeille(&arbre.racine).expect("corbeille").id.clone();
        assert!(vers_corbeille(&mut arbre.racine, &corbeille_id).is_none());
        // Un élément inconnu : rien à déplacer.
        assert!(vers_corbeille(&mut arbre.racine, "introuvable").is_none());
        assert_eq!(compter(&arbre.racine), 1);
    }

    #[test]
    fn entrees_vides_sans_corbeille() {
        let (arbre, _production_id, _ssh_id) = arbre_demo();
        assert!(entrees(&arbre.racine).is_empty());
        assert_eq!(compter(&arbre.racine), 0);
        assert!(!est_dans_corbeille(&arbre.racine, "introuvable"));
    }

    #[test]
    fn persistance_confcons_aller_retour() {
        // Le dossier `_trash` (container ordinaire) et l'attribut technique
        // d'origine survivent à un aller-retour `confCons.xml` v2.9 : le format
        // reste lisible par le .NET (compatibilité préservée).
        use crate::confcons::{reader, writer, OptionsEcriture};
        let (mut arbre, _production_id, ssh_id) = arbre_demo();
        vers_corbeille(&mut arbre.racine, &ssh_id).expect("déplacement");

        let xml = writer::ecrire(&arbre, &OptionsEcriture::default()).expect("écriture");
        assert!(xml.contains(CORBEILLE_NOM));
        assert!(xml.contains(ORIGINE_ATTR));

        let mut relu = reader::lire(&xml, "").expect("lecture");
        let entrees = entrees(&relu.racine);
        assert_eq!(entrees.len(), 1);
        assert_eq!(entrees[0].nom, "Serveur SSH");
        assert_eq!(entrees[0].origine, "Production");
        // Restauration possible après rechargement.
        let restauration = restaurer(&mut relu.racine, &ssh_id).expect("restauration");
        assert_eq!(restauration.destination, "Production");
    }
}
