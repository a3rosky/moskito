//! Rendu du terminal : garde-fous sur la géométrie des cellules et le dessin
//! des caractères de bloc (QR codes affichés par les outils en ligne de commande).

const APP_JS: &str = include_str!("../web/app.js");

/// Un QR code en demi-blocs n'est lisible que si chaque moitié de cellule est
/// carrée, sur un nombre entier de pixels physiques (sinon des liserés).
#[test]
fn les_cellules_sont_deux_fois_plus_hautes_que_larges() {
    assert!(APP_JS.contains("return { largCar: px / dpr, hautCar: 2 * px / dpr };"));
}

#[test]
fn les_quadrants_sont_peints_comme_les_demi_blocs() {
    for code in 0x2596..=0x259F_u32 {
        let attendu = format!("\"\\u{code:04x}\":");
        assert!(APP_JS.contains(&attendu), "{attendu}");
    }
}

/// Chaque caractère est posé sur sa colonne : un glyphe de repli plus large ne
/// doit pas décaler la suite de la ligne.
#[test]
fn le_texte_est_dessine_colonne_par_colonne() {
    assert!(APP_JS.contains("ctx.fillText(ch, cx, y + pos);"));
    assert!(!APP_JS.contains("ctx.fillText(texte,"));
}

/// Un onglet masqué mesure 0 × 0 : il ne doit pas annoncer une taille inventée
/// au serveur ; un changement de largeur sans redimensionner la fenêtre
/// (colonne repliée) doit, lui, être annoncé.
#[test]
fn la_taille_suit_le_canvas_visible() {
    assert!(APP_JS.contains("new ResizeObserver(s.term.surRedim)"));
    assert!(APP_JS.contains("if (!canvas.clientWidth) return;"));
}
