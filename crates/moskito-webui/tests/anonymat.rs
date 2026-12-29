//! La page embarquée ne porte aucune donnée d'exemple ressemblant à une donnée réelle.

const PAGE: &str = include_str!("../web/index.html");

#[test]
fn la_page_n_embarque_aucun_historique_de_synchronisation_factice() {
    // Le détail des synchronisations est rempli par app.js : la page part vide.
    assert!(!PAGE.contains("class=\"sp-item\""), "ligne de synchronisation codée en dur");
    assert!(!PAGE.contains("reçu de "), "nom de poste codé en dur");
}
