//! Changer d'onglet ne doit ni redemander la taille d'un bureau distant, ni
//! laisser les vues masquées recevoir des images. La page n'ayant pas de banc
//! d'essai JavaScript, ces tests gardent les règles écrites dans `app.js`.

const APP_JS: &str = include_str!("../web/app.js");

/// Corps d'une fonction de la page, jusqu'à son accolade en début de ligne.
fn corps(debut: &str) -> &'static str {
    let i = APP_JS.find(debut).unwrap_or_else(|| panic!("{debut} introuvable"));
    let fin = APP_JS[i..].find("\n}").expect("fin de fonction");
    &APP_JS[i..i + fin]
}

/// Régression : un onglet masqué mesurait 0 × 0 et demandait ce bureau au
/// serveur, puis sa vraie taille au retour.
#[test]
fn une_vue_masquee_ne_demande_pas_de_taille() {
    assert!(corps("function demanderTailleRdp(").contains("if (!r.width || !r.height) return;"));
}

#[test]
fn une_taille_deja_demandee_n_est_pas_redemandee() {
    assert!(corps("function demanderTailleRdp(").contains("if (voulue === s.rdp.demandee) return;"));
}

#[test]
fn chaque_changement_d_onglet_annonce_les_vues_affichees() {
    assert!(corps("function activerSession(").contains("annoncerVisibilite(s)"));
    assert!(corps("function annoncerVisibilite(").contains("t: \"visible\""));
    assert!(corps("function connecterRdp(").contains("annoncerVisibilite(s)"));
}
