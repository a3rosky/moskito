//! Le thème est enregistré sous le libellé de sa carte : chaque libellé doit
//! être reconnu au redémarrage, sinon l'interface revient au thème par défaut.

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");

/// Couples (identifiant, libellé) des cartes de thème des paramètres.
fn cartes() -> Vec<(&'static str, &'static str)> {
    INDEX_HTML
        .lines()
        .filter_map(|ligne| {
            let id = ligne.split("data-theme=\"").nth(1)?.split('"').next()?;
            let nom = ligne.split("class=\"tn\">").nth(1)?.split('<').next()?;
            Some((id, nom))
        })
        .collect()
}

#[test]
fn chaque_libelle_de_theme_est_reconnu() {
    let cartes = cartes();
    assert!(!cartes.is_empty(), "aucune carte de thème trouvée");
    for (id, nom) in cartes {
        let cle = nom.to_lowercase();
        // soit le libellé est l'identifiant, soit app.js le traduit
        let traduit = APP_JS.contains(&format!("\"{cle}\": \"{id}\""));
        assert!(cle == id || traduit, "thème « {nom} » non reconnu au démarrage");
    }
}

/// Les libellés enregistrés par les versions précédentes restent reconnus.
#[test]
fn les_anciens_themes_enregistres_sont_repris() {
    for ancien in ["\"nuit sobre\": \"sobre\"", "\"sombre\": \"sobre\"", "\"gaming néon\": \"gaming\""] {
        assert!(APP_JS.contains(ancien), "{ancien}");
    }
    // « Clair » et « Terminal » portent le nom de leur identifiant.
    assert!(APP_JS.contains("const THEMES = [\"clair\""));
}

/// Les thèmes sombres le déclarent au moteur d'affichage, sinon les barres de
/// défilement restent blanches.
#[test]
fn les_themes_sombres_ont_des_barres_de_defilement_sombres() {
    let css = include_str!("../web/app.css");
    assert!(css.contains(
        "body.theme-sobre, body.theme-gaming, body.theme-terminal{color-scheme:dark;}"
    ));
}

/// Fenêtre agrandie : la marge de l'interface dessinait un bord tout autour.
#[test]
fn une_fenetre_agrandie_n_a_pas_de_marge() {
    assert!(include_str!("../web/app.css").contains("body.agrandie .app{ padding:0; }"));
    assert!(APP_JS.contains("window.addEventListener(\"resize\", marquerAgrandie);"));
}
