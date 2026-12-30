//! Les volets de la vue partagée, exécutés par le moteur JavaScript de WebKit.
#![cfg(target_os = "linux")]

use javascriptcore::{Context, ContextExt, ExceptionExt, ValueExt};

const PARTAGE_JS: &str = include_str!("../web/partage.js");

fn js(expression: &str) -> String {
    let contexte = Context::new();
    contexte.evaluate(PARTAGE_JS);
    let valeur = contexte.evaluate(&format!("JSON.stringify({expression})"));
    if let Some(erreur) = contexte.exception() {
        panic!("{expression} : {:?}", erreur.message());
    }
    valeur.expect("aucune valeur").to_str().to_string()
}

#[test]
fn tous_les_scripts_de_la_page_sont_lisibles() {
    for (nom, source) in [
        ("app.js", include_str!("../web/app.js")),
        ("fichiers.js", include_str!("../web/fichiers.js")),
        ("outils.js", include_str!("../web/outils.js")),
        ("identifiants.js", include_str!("../web/identifiants.js")),
        ("partage.js", PARTAGE_JS),
        ("langue.js", include_str!("../web/langue.js")),
    ] {
        let contexte = Context::new();
        let cite = serde_json::to_string(source).unwrap();
        contexte.evaluate(&format!("new Function({cite})"));
        if let Some(erreur) = contexte.exception() {
            panic!("{nom}, ligne {} : {:?}", erreur.line_number(), erreur.message());
        }
    }
}

#[test]
fn un_changement_de_disposition_remplit_les_volets() {
    assert_eq!(js(r#"placer(["a"], 2, ["a","b","c"], "a", "a", true)"#), r#"["a","b"]"#);
    assert_eq!(js(r#"placer(["a"], 4, ["a","b"], "a", "a", true)"#), r#"["a","b",null,null]"#);
}

#[test]
fn en_reduisant_la_session_active_reste_affichee() {
    assert_eq!(js(r#"placer(["a","b"], 1, ["a","b"], "b", "b", true)"#), r#"["b"]"#);
}

#[test]
fn les_volets_gardent_leur_place() {
    assert_eq!(js(r#"placer(["c","a"], 2, ["a","b","c"], "a", "c", false)"#), r#"["c","a"]"#);
}

#[test]
fn une_session_fermee_laisse_son_volet_vide() {
    assert_eq!(js(r#"placer(["a","b"], 2, ["a","c"], "a", "a", false)"#), r#"["a",null]"#);
}

#[test]
fn une_session_choisie_prend_le_volet_vide_sinon_celui_qu_on_quitte() {
    assert_eq!(js(r#"placer(["a",null], 2, ["a","c"], "c", "a", false)"#), r#"["a","c"]"#);
    assert_eq!(js(r#"placer(["a","b"], 2, ["a","b","c"], "c", "b", false)"#), r#"["a","c"]"#);
}

#[test]
fn deposer_echange_ou_remplace() {
    assert_eq!(js(r#"deposer(["a","b"], "a", 1)"#), r#"["b","a"]"#);
    assert_eq!(js(r#"deposer(["a","b"], "c", 0)"#), r#"["c","b"]"#);
    assert_eq!(js(r#"deposer(["a",null], "a", 1)"#), r#"[null,"a"]"#);
}

#[test]
fn glisser_vers_un_bord_divise_dans_ce_sens() {
    assert_eq!(js(r#"diviser("a", "b", "droite", ["a","b"])"#), r#"{"cle":"2","cases":["a","b"]}"#);
    assert_eq!(js(r#"diviser("a", "b", "gauche", ["a","b"])"#), r#"{"cle":"2","cases":["b","a"]}"#);
    assert_eq!(js(r#"diviser("a", "b", "bas", ["a","b"])"#), r#"{"cle":"2v","cases":["a","b"]}"#);
    assert_eq!(js(r#"diviser("a", "b", "haut", ["a","b"])"#), r#"{"cle":"2v","cases":["b","a"]}"#);
}

#[test]
fn glisser_la_session_affichee_laisse_la_place_a_une_autre() {
    assert_eq!(js(r#"diviser("a", "a", "droite", ["a","b"])"#), r#"{"cle":"2","cases":["b","a"]}"#);
    assert_eq!(js(r#"diviser("a", "a", "droite", ["a"])"#), r#"{"cle":"2","cases":[null,"a"]}"#);
}

#[test]
fn seuls_les_bords_divisent() {
    assert_eq!(js("bordVise(990, 300, 1000, 600)"), r#""droite""#);
    assert_eq!(js("bordVise(500, 590, 1000, 600)"), r#""bas""#);
    assert_eq!(js("bordVise(10, 300, 1000, 600)"), r#""gauche""#);
    assert_eq!(js("bordVise(500, 5, 1000, 600)"), r#""haut""#);
    assert_eq!(js("bordVise(500, 300, 1000, 600)"), "null");
    assert_eq!(js("bordVise(1200, 300, 1000, 600)"), "null");
}

#[test]
fn un_onglet_se_range_la_ou_on_le_lache() {
    assert_eq!(js("rangInsertion([50, 150, 250], 10)"), "0");
    assert_eq!(js("rangInsertion([50, 150, 250], 200)"), "2");
    assert_eq!(js("rangInsertion([50, 150, 250], 900)"), "3");
    assert_eq!(js(r#"deplacer(["a","b","c"], "a", 3)"#), r#"["b","c","a"]"#);
    assert_eq!(js(r#"deplacer(["a","b","c"], "c", 0)"#), r#"["c","a","b"]"#);
    assert_eq!(js(r#"deplacer(["a","b","c"], "b", 1)"#), r#"["a","b","c"]"#);
    assert_eq!(js(r#"deplacer(["a","b","c"], "b", 2)"#), r#"["a","b","c"]"#);
}

/// « Fichiers » vise la session affichée, jamais le nœud resté choisi dans
/// l'arbre : on y envoie et on y supprime, la machine doit être la bonne.
#[test]
fn les_fichiers_suivent_la_session_affichee() {
    let trouver = "(id) => ({ a: { nom: 'A' }, b: { nom: 'B' } })[id] || null";
    assert_eq!(js(&format!("cibleFichiers({{ idNoeud: 'a' }}, {{ nom: 'B' }}, {trouver}).nom")), "\"A\"");
    // Connexion disparue de l'arbre : celle de la session reste la cible.
    assert_eq!(js(&format!("cibleFichiers({{ idNoeud: 'z', noeud: {{ nom: 'Z' }} }}, {{ nom: 'B' }}, {trouver}).nom")), "\"Z\"");
    // Sans session, la connexion choisie dans l'arbre.
    assert_eq!(js(&format!("cibleFichiers(null, {{ nom: 'B' }}, {trouver}).nom")), "\"B\"");
}

#[test]
fn un_transfert_montre_sa_progression() {
    let suivi = |octets: u64, total: u64| js(&format!("suiviTransfert('Envoi', 'a.iso', {octets}, {total}, 2, (o) => o + ' o')"));
    assert_eq!(suivi(250, 1000), r#"{"texte":"Envoi de a.iso — 25 % · 250 o sur 1000 o · 125 o/s","part":25}"#);
    // Tout est parti mais le PC distant n'a pas fini d'écrire.
    assert_eq!(suivi(1000, 1000), r#"{"texte":"Envoi de a.iso — finalisation…","part":100}"#);
    // Taille pas encore connue : la barre attend, sans pourcentage inventé.
    assert_eq!(suivi(250, 0), r#"{"texte":"Envoi de a.iso — 250 o · 125 o/s","part":null}"#);
}

#[test]
fn les_boutons_de_fichiers_sont_grises_quand_ils_ne_servent_pas() {
    let etat = |cote: &str, choix: u32, reste: &str| {
        js(&format!("boutonsFichiers({{ cote: '{cote}', choix: {choix}, {reste} }})"))
    };
    let pret = "connecte: true, parent: true, partages: false, droits: true, transfert: false";
    assert_eq!(etat("distant", 0, pret), r#"{"parent":true,"actualiser":true,"dossier":true,"fichier":true,"modifier":false,"renommer":false,"supprimer":false,"droits":false,"copier":false}"#);
    assert_eq!(etat("distant", 2, pret), r#"{"parent":true,"actualiser":true,"dossier":true,"fichier":true,"modifier":false,"renommer":false,"supprimer":true,"droits":true,"copier":true}"#);
    // Partage Windows : pas de droits Unix ; liste des partages : rien à y créer.
    let windows = etat("distant", 1, "connecte: true, parent: false, partages: true, droits: false, transfert: false");
    assert_eq!(windows, r#"{"parent":false,"actualiser":true,"dossier":false,"fichier":false,"modifier":true,"renommer":false,"supprimer":false,"droits":false,"copier":false}"#);
    // Un transfert à la fois ; rien tant que la connexion n'est pas établie.
    assert!(etat("local", 1, "connecte: true, parent: true, transfert: true").contains(r#""copier":false"#));
    assert!(!etat("local", 1, "connecte: false, parent: true").contains("true"));
}

/// Le thème clair effaçait le survol : les états des boutons viennent après les thèmes.
#[test]
fn les_boutons_montrent_le_survol_et_l_appui() {
    let css = include_str!("../web/app.css");
    let theme = css.rfind("body.theme-clair .btn.ghost{").expect("thème clair");
    for regle in ["body .btn.ghost:hover", "body .btn:active", "body .btn.off", "body .btn.occupe"] {
        assert!(css.find(regle).is_some_and(|i| i > theme), "{regle}");
    }
}

/// La barre d'onglets ne défile qu'en largeur : un bouton trop haut y faisait
/// apparaître une barre verticale qui ne menait nulle part.
#[test]
fn la_barre_d_onglets_ne_defile_pas_en_hauteur() {
    let css = include_str!("../web/app.css");
    let onglets = &css[css.find("  .tabs{").expect(".tabs")..];
    let onglets = &onglets[..onglets.find('}').unwrap()];
    assert!(onglets.contains("overflow-y:hidden"), "{onglets}");
    assert!(!onglets.contains(" height:36px"), "une barre horizontale y rognerait les onglets");
}

/// Au plus petit (900 × 560) comme en clair : l'arbre reste visible, rien ne sort
/// de l'écran, et la barre du haut touche les bords (aucun angle clair autour).
#[test]
fn l_affichage_tient_dans_la_petite_fenetre() {
    let css = include_str!("../web/app.css");
    for regle in [
        ".col-left .props{max-height:62%;}",
        "body .topbar{margin:0 -4px; border-radius:0;",
        "body.agrandie .topbar, body.theme-neutre .topbar{margin:0;}",
        "@media (max-width:1050px){",
        ".fic-tete b{",
    ] {
        assert!(css.contains(regle), "{regle}");
    }
}

/// Onglets alignés sur l'en-tête « Connexions » et sur la session ; l'onglet
/// affiché se détache dans tous les thèmes.
#[test]
fn les_onglets_sont_alignes_et_l_actif_se_voit() {
    let css = include_str!("../web/app.css");
    for regle in [
        "body .col-main{gap:0;}",
        "body .tabs{min-height:46px; padding-left:0;",
        "body .tabs .tab.active{background:color-mix(in srgb, var(--acc) 24%, var(--panel));",
    ] {
        assert!(css.contains(regle), "{regle}");
    }
}
