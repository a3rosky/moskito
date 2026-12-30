//! Tests du tampon de pixels : extraction/application RGBA, rectangles de mise
//! à jour, fusion et limitation de débit (~30 im/s).

use std::time::{Duration, Instant};

use moskito_rdp::frame::{
    CollecteurMaj, ErreurFrame, FrameBuffer, INTERVALLE_TRAME, OCTETS_PAR_PIXEL, Rectangle, ajuster_taille,
    appliquer_rgba, extraire_rgba,
};

// ----- Rectangles -----

#[test]
fn rectangle_inclusif_convertit_les_coordonnees() {
    // Coin bas droit inclusif (2,3) → (3 × 4) pixels.
    let rect = Rectangle::inclusif(10, 20, 12, 23);
    assert_eq!(rect, Rectangle::new(10, 20, 3, 4));
}

#[test]
fn rectangle_vide() {
    assert!(Rectangle::new(0, 0, 0, 5).est_vide());
    assert!(Rectangle::new(0, 0, 5, 0).est_vide());
    assert!(!Rectangle::new(0, 0, 1, 1).est_vide());
}

#[test]
fn rectangle_fusion_boite_englobante() {
    let a = Rectangle::new(10, 10, 5, 5);
    let b = Rectangle::new(20, 2, 5, 5);
    assert_eq!(a.fusionner(&b), Rectangle::new(10, 2, 15, 13));
    assert_eq!(b.fusionner(&a), Rectangle::new(10, 2, 15, 13));
}

#[test]
fn rectangle_fusion_ignore_le_vide() {
    let a = Rectangle::new(10, 10, 5, 5);
    let vide = Rectangle::new(0, 0, 0, 0);
    assert_eq!(a.fusionner(&vide), a);
    assert_eq!(vide.fusionner(&a), a);
}

#[test]
fn rectangle_restreint_a_la_surface() {
    let rect = Rectangle::new(8, 8, 10, 10);
    assert_eq!(rect.restreindre(12, 12), Some(Rectangle::new(8, 8, 4, 4)));
    // Rogné quand le rectangle déborde partiellement…
    assert_eq!(rect.restreindre(20, 9), Some(Rectangle::new(8, 8, 10, 1)));
    // …et vide s'il est entièrement hors surface.
    assert_eq!(rect.restreindre(8, 20), None);
    assert_eq!(rect.restreindre(20, 8), None);
}

// ----- Extraction / application RGBA -----

/// Image de test 4 × 3 avec un pas de ligne de 20 octets (4 px × 4 octets de
/// données + 4 octets de remplissage par ligne).
fn image_test() -> (Vec<u8>, usize) {
    let pas = 20;
    let mut image = vec![0u8; pas * 3];
    for ligne in 0..3 {
        for colonne in 0..4 {
            let debut = ligne * pas + colonne * OCTETS_PAR_PIXEL;
            // Couleur reconnaissable : R = x, G = y, B = 7, A = 255.
            image[debut] = colonne as u8;
            image[debut + 1] = ligne as u8;
            image[debut + 2] = 7;
            image[debut + 3] = 255;
        }
    }
    (image, pas)
}

#[test]
fn extraction_rgba_compacte_les_lignes() {
    let (image, pas) = image_test();
    let pixels = extraire_rgba(&image, pas, &Rectangle::new(1, 1, 2, 2)).unwrap();
    // Compact : 2 × 2 × 4 = 16 octets, sans le remplissage du pas de ligne.
    assert_eq!(pixels.len(), 16);
    // Pixel (1,1) : R = 1, G = 1.
    assert_eq!(&pixels[0..4], &[1, 1, 7, 255]);
    // Pixel (2,1) : R = 2, G = 1.
    assert_eq!(&pixels[4..8], &[2, 1, 7, 255]);
    // Pixel (1,2) : R = 1, G = 2.
    assert_eq!(&pixels[8..12], &[1, 2, 7, 255]);
    // Pixel (2,2) : R = 2, G = 2.
    assert_eq!(&pixels[12..16], &[2, 2, 7, 255]);
}

#[test]
fn extraction_rgba_image_complete() {
    let (image, pas) = image_test();
    let pixels = extraire_rgba(&image, pas, &Rectangle::new(0, 0, 4, 3)).unwrap();
    assert_eq!(pixels.len(), 4 * 3 * 4);
    // Premier et dernier pixel de l'image.
    assert_eq!(&pixels[0..4], &[0, 0, 7, 255]);
    assert_eq!(&pixels[44..48], &[3, 2, 7, 255]);
}

#[test]
fn extraction_rgba_hors_limite() {
    let (image, pas) = image_test();
    // Rectangle plus large que le pas de ligne.
    assert!(extraire_rgba(&image, pas, &Rectangle::new(0, 0, 6, 1)).is_none());
    // Rectangle débordant de la dernière ligne.
    assert!(extraire_rgba(&image, pas, &Rectangle::new(0, 2, 1, 2)).is_none());
    assert!(extraire_rgba(&image, pas, &Rectangle::new(0, 5, 1, 1)).is_none());
}

#[test]
fn extraction_rgba_rectangle_vide() {
    let (image, pas) = image_test();
    assert_eq!(extraire_rgba(&image, pas, &Rectangle::new(1, 1, 0, 3)), Some(Vec::new()));
}

#[test]
fn application_rgba_est_l_inverse_de_extraction() {
    let (mut image, pas) = image_test();
    let rect = Rectangle::new(1, 1, 2, 2);
    let origine = extraire_rgba(&image, pas, &rect).unwrap();
    // Inverse les couleurs dans le tampon compact.
    let inverse: Vec<u8> = origine.iter().map(|octet| 255 - octet).collect();
    appliquer_rgba(&mut image, pas, &rect, &inverse).unwrap();
    assert_eq!(extraire_rgba(&image, pas, &rect).unwrap(), inverse);
    // Le reste de l'image est inchangé.
    assert_eq!(extraire_rgba(&image, pas, &Rectangle::new(0, 0, 1, 3)).unwrap()[0..4], [0, 0, 7, 255]);
}

#[test]
fn application_rgba_refuse_taille_invalide() {
    let (mut image, pas) = image_test();
    let erreur = appliquer_rgba(&mut image, pas, &Rectangle::new(1, 1, 2, 2), &[0; 15]).unwrap_err();
    assert_eq!(
        erreur,
        ErreurFrame::TailleInvalide {
            fournis: 15,
            attendus: 16
        }
    );
}

#[test]
fn application_rgba_refuse_hors_limite() {
    let (mut image, pas) = image_test();
    let erreur = appliquer_rgba(&mut image, pas, &Rectangle::new(0, 2, 1, 2), &[0; 8]).unwrap_err();
    assert!(matches!(erreur, ErreurFrame::HorsLimite(_)));
}

// ----- FrameBuffer -----

#[test]
fn framebuffer_taille() {
    let tampon = FrameBuffer::new(4, 3);
    assert_eq!(tampon.largeur(), 4);
    assert_eq!(tampon.hauteur(), 3);
    assert_eq!(tampon.pixels().len(), 4 * 3 * OCTETS_PAR_PIXEL);
    assert_eq!(tampon.pas(), 16);
}

#[test]
fn framebuffer_appliquer_puis_extraire() {
    let mut tampon = FrameBuffer::new(4, 3);
    let rect = Rectangle::new(1, 1, 2, 2);
    let pixels = vec![9u8; 2 * 2 * OCTETS_PAR_PIXEL];
    tampon.appliquer(&rect, &pixels).unwrap();
    assert_eq!(tampon.pixels_rect(&rect).unwrap(), pixels);
    // Un coin non touché reste nul.
    assert_eq!(tampon.pixels_rect(&Rectangle::new(0, 0, 1, 1)).unwrap(), vec![0; 4]);
}

#[test]
fn framebuffer_appliquer_hors_limite() {
    let mut tampon = FrameBuffer::new(4, 3);
    let erreur = tampon
        .appliquer(&Rectangle::new(3, 2, 2, 1), &[0; 8])
        .unwrap_err();
    assert!(matches!(erreur, ErreurFrame::HorsLimite(_)));
}

#[test]
fn framebuffer_redimensionner() {
    let mut tampon = FrameBuffer::new(4, 3);
    tampon.redimensionner(6, 2);
    assert_eq!(tampon.largeur(), 6);
    assert_eq!(tampon.hauteur(), 2);
    assert_eq!(tampon.pixels().len(), 6 * 2 * OCTETS_PAR_PIXEL);
}

// ----- Collecteur de mises à jour -----

#[test]
fn collecteur_fusionne_les_rectangles_voisins() {
    let mut collecteur = CollecteurMaj::new(Duration::ZERO);
    collecteur.ajouter(Rectangle::new(0, 0, 20, 10));
    collecteur.ajouter(Rectangle::new(20, 0, 20, 10));
    assert_eq!(collecteur.vider(Instant::now()), [Rectangle::new(0, 0, 40, 10)]);
    assert!(collecteur.est_vide());
    assert!(collecteur.vider(Instant::now()).is_empty());
}

/// Régression : deux petits changements éloignés renvoyaient tout l'écran.
#[test]
fn collecteur_garde_separes_les_rectangles_eloignes() {
    let coin = Rectangle::new(0, 0, 16, 16);
    let horloge = Rectangle::new(1800, 1060, 100, 20);
    let mut collecteur = CollecteurMaj::new(Duration::ZERO);
    collecteur.ajouter(coin);
    collecteur.ajouter(horloge);
    assert_eq!(collecteur.vider(Instant::now()), [coin, horloge]);
}

#[test]
fn collecteur_borne_le_nombre_de_zones_sans_rien_perdre() {
    let mut collecteur = CollecteurMaj::new(Duration::ZERO);
    let ajoutes: Vec<_> = (0..20u16).map(|i| Rectangle::new(i * 90, i * 50, 10, 10)).collect();
    ajoutes.iter().for_each(|&r| collecteur.ajouter(r));
    let zones = collecteur.vider(Instant::now());
    assert!(zones.len() <= 4, "{zones:?}");
    for r in ajoutes {
        assert!(zones.iter().any(|z| z.fusionner(&r) == *z), "{r:?} perdu");
    }
}

#[test]
fn collecteur_limine_le_debit() {
    let mut collecteur = CollecteurMaj::new(INTERVALLE_TRAME);
    collecteur.ajouter(Rectangle::new(0, 0, 2, 2));
    let depart = Instant::now();
    // Première émission immédiate.
    assert_eq!(collecteur.vider(depart), [Rectangle::new(0, 0, 2, 2)]);
    // Deuxième mise à jour : trop tôt, elle reste en attente.
    collecteur.ajouter(Rectangle::new(5, 5, 2, 2));
    assert!(collecteur.vider(depart).is_empty());
    assert!(!collecteur.est_vide());
    // Après l'intervalle (~30 im/s), elle part.
    assert_eq!(collecteur.vider(depart + INTERVALLE_TRAME), [Rectangle::new(5, 5, 2, 2)]);
}

#[test]
fn collecteur_vider_sans_delai() {
    let mut collecteur = CollecteurMaj::new(INTERVALLE_TRAME);
    collecteur.ajouter(Rectangle::new(1, 1, 1, 1));
    assert_eq!(collecteur.vider_sans_delai(), [Rectangle::new(1, 1, 1, 1)]);
    assert!(collecteur.vider_sans_delai().is_empty());
}

#[test]
fn collecteur_ignore_les_rectangles_vides() {
    let mut collecteur = CollecteurMaj::default();
    collecteur.ajouter(Rectangle::new(3, 3, 0, 5));
    assert!(collecteur.est_vide());
}

// ----- Ajustement de taille -----

#[test]
fn ajuster_taille_largeur_paire() {
    assert_eq!(ajuster_taille(801, 601), (800, 601));
    assert_eq!(ajuster_taille(800, 600), (800, 600));
}

#[test]
fn ajuster_taille_bornees() {
    assert_eq!(ajuster_taille(100, 100), (200, 200));
    assert_eq!(ajuster_taille(10_000, 10_000), (8192, 8192));
}
