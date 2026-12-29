//! Tests de l'émulateur de terminal VT100/xterm — portage fidèle des
//! `TerminalEmulatorTests.cs` (la spécification). Les noms des tests C#
//! d'origine sont rappelés en commentaire au-dessus de chaque cas.
//!
//! Repères : `line(row)` = ligne visible (écran) ; `view_line(row)` = ligne de
//! la vue (scrollback + écran), portage direct de `GetViewLine` — les
//! assertions C# en vue sont reproduites telles quelles via `view_line`.

use moskito_terminal::{Emulator, TerminalAttributes, TerminalColor, SCROLLBACK_CAPACITY};

fn nouveau(cols: u16, rows: u16) -> Emulator {
    Emulator::new(cols, rows)
}

fn ecrire(terminal: &mut Emulator, texte: &str) {
    terminal.write_text(texte);
}

fn nourrir(terminal: &mut Emulator, texte: &str) {
    terminal.feed(texte.as_bytes());
}

// ------------------------------------------------------------------
// Texte, retours à la ligne, tabulations
// ------------------------------------------------------------------

// PrintableText_FillsScreenAndMovesCursor
#[test]
fn le_texte_remplit_lecran_et_deplace_le_curseur() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "abc");

    assert_eq!(terminal.line(0).text(), "abc");
    assert_eq!(terminal.cursor(), (3, 0, true));
}

// CarriageReturn_ReturnsToColumnZero
#[test]
fn le_retour_chariot_revient_a_la_colonne_zero() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "abcdef\rxy");

    assert_eq!(terminal.line(0).text(), "xycdef");
}

// LineFeed_MovesDownAndScrollsAtBottom
#[test]
fn le_retour_ligne_descend_et_defile_en_bas() {
    let mut terminal = nouveau(20, 3);
    ecrire(&mut terminal, "a\r\nb\r\nc\r\nd");

    // « a » est parti dans le scrollback, l'écran défile.
    assert_eq!(terminal.scrollback_line_count(), 1);
    assert_eq!(terminal.view_line(0).text(), "a");
    assert_eq!(terminal.view_line(3).text(), "d");
    // La ligne visible 0 est désormais « b » (repère écran).
    assert_eq!(terminal.line(0).text(), "b");
}

// Backspace_MovesCursorBack
#[test]
fn le_retour_arriere_recul_le_curseur() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "abc\u{8}\u{8}X");

    assert_eq!(terminal.line(0).text(), "aXc");
}

// Tab_MovesToNextTabStop
#[test]
fn la_tabulation_saute_a_la_tabulation_suivante() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "\tX");

    assert_eq!(terminal.cursor(), (9, 0, true)); // colonne 8 puis X
}

// Bell_IsIgnored
#[test]
fn la_sonnerie_est_ignoree() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "a\u{7}b");

    assert_eq!(terminal.line(0).text(), "ab");
}

// AutoWrap_DefersWrapToNextPrintable
#[test]
fn le_retour_ligne_auto_est_differe_jusquau_prochain_caractere() {
    let mut terminal = nouveau(10, 3);
    ecrire(&mut terminal, "0123456789X");

    // Le retour à la ligne est différé : « X » se cale sur la ligne suivante.
    assert_eq!(terminal.line(0).text(), "0123456789");
    assert_eq!(terminal.line(1).text(), "X");
}

// ------------------------------------------------------------------
// Curseur
// ------------------------------------------------------------------

// CursorPositioning_HAndF_AreEquivalent
#[test]
fn le_positionnement_h_et_f_sont_equivalents() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "\u{1b}[3;5H");
    assert_eq!(terminal.cursor(), (4, 2, true));

    ecrire(&mut terminal, "\u{1b}[2;2f");
    assert_eq!(terminal.cursor(), (1, 1, true));
}

// CursorMovements_AreClampedToScreen
#[test]
fn les_mouvements_de_curseur_sont_bornes_a_lecran() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "\u{1b}[3;3H");

    ecrire(&mut terminal, "\u{1b}[2A"); // 2 vers le haut : ligne 0 (pas moins)
    assert_eq!(terminal.cursor().1, 0);

    ecrire(&mut terminal, "\u{1b}[10B"); // 10 vers le bas : dernière ligne
    assert_eq!(terminal.cursor().1, 4);

    ecrire(&mut terminal, "\u{1b}[50C"); // loin à droite : dernière colonne
    assert_eq!(terminal.cursor().0, 19);

    ecrire(&mut terminal, "\u{1b}[50D"); // loin à gauche : colonne 0
    assert_eq!(terminal.cursor().0, 0);
}

// SaveRestoreCursor_BringsBackPositionAndStyle
#[test]
fn la_sauvegarde_restauration_de_curseur_retablit_position_et_style() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "\u{1b}[2;3H\u{1b}[31m\u{1b}7\u{1b}[4;4H\u{1b}[0m\u{1b}8X");

    // Le X est écrit en (1,2) : curseur restauré puis avancé d'une colonne.
    assert_eq!(terminal.cursor(), (3, 1, true));
    // Style rouge restauré avec la position.
    assert_eq!(terminal.line(1)[2].foreground, TerminalColor::Palette(1));
}

// ------------------------------------------------------------------
// Effacements
// ------------------------------------------------------------------

// EraseLine_0ClearsFromCursor
#[test]
fn leffacement_ligne_0_efface_depuis_le_curseur() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "abcdef\u{1b}[1;3H\u{1b}[K");

    assert_eq!(terminal.line(0).text(), "ab");
}

// EraseLine_1ClearsUpToCursor
#[test]
fn leffacement_ligne_1_efface_jusquau_curseur() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "abcdef\u{1b}[1;3H\u{1b}[1K");

    assert_eq!(terminal.line(0).text(), "   def");
}

// EraseLine_2ClearsWholeLine
#[test]
fn leffacement_ligne_2_efface_toute_la_ligne() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "abcdef\u{1b}[1;3H\u{1b}[2K");

    assert_eq!(terminal.line(0).text(), "");
}

// EraseDisplay_2ClearsWholeScreen
#[test]
fn leffacement_ecran_2_efface_tout_lecran() {
    let mut terminal = nouveau(20, 3);
    ecrire(&mut terminal, "un\ndeux\ntrois\u{1b}[2J");

    for row in 0..3 {
        assert_eq!(terminal.line(row).text(), "");
    }
}

// EraseDisplay_0ClearsFromCursor
#[test]
fn leffacement_ecran_0_efface_depuis_le_curseur() {
    let mut terminal = nouveau(20, 3);
    ecrire(&mut terminal, "un\r\ndeux\r\ntrois\u{1b}[2;3H\u{1b}[J");

    assert_eq!(terminal.line(0).text(), "un");
    assert_eq!(terminal.line(1).text(), "de");
    assert_eq!(terminal.line(2).text(), "");
}

// EraseDisplay_3AlsoClearsScrollback
#[test]
fn leffacement_ecran_3_efface_aussi_le_scrollback() {
    let mut terminal = nouveau(20, 3);
    ecrire(&mut terminal, "a\nb\nc\nd");
    assert!(terminal.scrollback_line_count() > 0);

    ecrire(&mut terminal, "\u{1b}[3J");
    assert_eq!(terminal.scrollback_line_count(), 0);
}

// Cas listé « J 0/1/2/3 » : le mode 1 (avant le curseur) n'a pas de test C#.
#[test]
fn leffacement_ecran_1_efface_jusquau_curseur() {
    let mut terminal = nouveau(20, 3);
    ecrire(&mut terminal, "un\r\ndeux\r\ntrois\u{1b}[2;3H\u{1b}[1J");

    assert_eq!(terminal.line(0).text(), "");
    assert_eq!(terminal.line(1).text(), "   x");
    assert_eq!(terminal.line(2).text(), "trois");
}

// ------------------------------------------------------------------
// SGR : couleurs et attributs
// ------------------------------------------------------------------

// Sgr_StandardAndBrightColors
#[test]
fn les_couleurs_sgr_standard_et_vives() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "\u{1b}[31mA\u{1b}[91mB\u{1b}[44mC\u{1b}[104mD\u{1b}[0mE");

    assert_eq!(terminal.line(0)[0].foreground, TerminalColor::Palette(1)); // rouge standard
    assert_eq!(terminal.line(0)[1].foreground, TerminalColor::Palette(9)); // rouge vif
    assert_eq!(terminal.line(0)[2].background, TerminalColor::Palette(4)); // bleu standard
    assert_eq!(terminal.line(0)[3].background, TerminalColor::Palette(12)); // bleu vif
    assert!(terminal.line(0)[4].foreground.is_default());
    assert!(terminal.line(0)[4].background.is_default());
}

// Sgr_BoldAndInverse_AreResetBy22And27
#[test]
fn le_gras_et_linverse_sgr_sont_annules_par_22_et_27() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "\u{1b}[1mG\u{1b}[22mg\u{1b}[7mI\u{1b}[27mn");

    assert!(terminal.line(0)[0]
        .attributes
        .contains(TerminalAttributes::BOLD));
    assert!(!terminal.line(0)[1]
        .attributes
        .contains(TerminalAttributes::BOLD));
    assert!(terminal.line(0)[2]
        .attributes
        .contains(TerminalAttributes::INVERSE));
    assert!(!terminal.line(0)[3]
        .attributes
        .contains(TerminalAttributes::INVERSE));
}

// Sgr_Extended256AndRgbColors
#[test]
fn les_couleurs_sgr_etendues_256_et_rvb() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "\u{1b}[38;5;208mX\u{1b}[48;2;10;20;30mY");

    assert_eq!(terminal.line(0)[0].foreground, TerminalColor::Palette(208));
    assert_eq!(
        terminal.line(0)[1].background,
        TerminalColor::Rgb(10, 20, 30)
    );
}

// ------------------------------------------------------------------
// Modes privés
// ------------------------------------------------------------------

// PrivateMode25_TogglesCursorVisibility
#[test]
fn le_mode_prive_25_bascule_la_visibilite_du_curseur() {
    let mut terminal = nouveau(20, 5);
    assert!(terminal.cursor().2);

    ecrire(&mut terminal, "\u{1b}[?25l");
    assert!(!terminal.cursor().2);

    ecrire(&mut terminal, "\u{1b}[?25h");
    assert!(terminal.cursor().2);
}

// PrivateMode1049_SwitchesToAlternateScreenAndBack
#[test]
fn le_mode_prive_1049_passe_a_lecran_alternatif_et_revient() {
    let mut terminal = nouveau(20, 3);
    ecrire(&mut terminal, "principal");

    ecrire(&mut terminal, "\u{1b}[?1049h");
    assert!(terminal.is_alternate_screen());
    assert_eq!(terminal.line(0).text(), ""); // écran alternatif vide

    ecrire(&mut terminal, "htop");
    assert_eq!(terminal.line(0).text(), "htop");

    ecrire(&mut terminal, "\u{1b}[?1049l");
    assert!(!terminal.is_alternate_screen());
    assert_eq!(terminal.line(0).text(), "principal"); // contenu restauré
}

// AlternateScreen_HasNoScrollback
#[test]
fn lecran_alternatif_na_pas_de_scrollback() {
    let mut terminal = nouveau(20, 3);
    ecrire(&mut terminal, "a\nb\nc\nd\ne"); // rempli le scrollback
    ecrire(&mut terminal, "\u{1b}[?1049h");

    // En alternatif : seules les lignes de l'écran sont affichables.
    assert_eq!(terminal.total_line_count(), 3);
}

// Cas listé « ?7 » : retour à la ligne automatique désactivable.
#[test]
fn le_mode_prive_7_desactive_le_retour_ligne_auto() {
    let mut terminal = nouveau(10, 2);
    ecrire(&mut terminal, "\u{1b}[?7l");
    ecrire(&mut terminal, "0123456789XY");

    // Sans retour ligne auto : le curseur reste sur la dernière colonne.
    assert_eq!(terminal.line(0).text(), "012345678Y");
    assert_eq!(terminal.line(1).text(), "");

    ecrire(&mut terminal, "\u{1b}[?7h");
}

// ------------------------------------------------------------------
// Défilement et scrollback
// ------------------------------------------------------------------

// Scrollback_IsCappedAt2000Lines
#[test]
fn le_scrollback_est_plafonne_a_2000_lignes() {
    let mut terminal = nouveau(20, 5);
    for i in 0..2100 {
        ecrire(&mut terminal, &format!("ligne{i}\n"));
    }

    assert_eq!(terminal.scrollback_line_count(), SCROLLBACK_CAPACITY);
}

// ScrollRegion_DecStbm_ScrollsWithinMargins
#[test]
fn la_region_de_defilement_decstbm_defile_dans_les_marges() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "\u{1b}[2;4r"); // lignes 2-4 = lignes d'index 1-3
    ecrire(&mut terminal, "\u{1b}[2;1H"); // dans la région

    ecrire(&mut terminal, "x\r\ny\r\nz\r\nw"); // 4 sauts : un défilement dans la région

    // La ligne 0 (hors région) est intacte, la région a défilé.
    assert_eq!(terminal.line(0).text(), "");
    assert_eq!(terminal.line(1).text(), "y");
    assert_eq!(terminal.line(2).text(), "z");
}

// InsertAndDeleteLines_ShiftRegionContent
#[test]
fn linsertion_et_suppression_de_lignes_decalent_le_contenu() {
    let mut terminal = nouveau(20, 4);
    ecrire(&mut terminal, "a\r\nb\r\nc");

    ecrire(&mut terminal, "\u{1b}[2;1H\u{1b}[L"); // insertion d'une ligne sur « b »
    assert_eq!(terminal.line(0).text(), "a");
    assert_eq!(terminal.line(1).text(), "");
    assert_eq!(terminal.line(2).text(), "b");

    ecrire(&mut terminal, "\u{1b}[M"); // suppression de la ligne insérée
    assert_eq!(terminal.line(1).text(), "b");
}

// Cas listé « P/@/X » : suppression, insertion et effacement de caractères
// (aucun test C# équivalent).
#[test]
fn linsertion_et_suppression_de_caracteres_decalent_la_ligne() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "abcdef");

    ecrire(&mut terminal, "\u{1b}[1;3H\u{1b}[2P"); // supprime « cd »
    assert_eq!(terminal.line(0).text(), "abef");

    ecrire(&mut terminal, "\u{1b}[1;3H\u{1b}[2@"); // insère 2 vides avant « ef »
    assert_eq!(terminal.line(0).text(), "ab  ef");

    ecrire(&mut terminal, "\u{1b}[1;1H\u{1b}[2X"); // efface « ab » sans décaler
    assert_eq!(terminal.line(0).text(), "    ef");
}

// ------------------------------------------------------------------
// UTF-8 et séquences
// ------------------------------------------------------------------

// Utf8_MultibyteSplitAcrossFeeds_IsReassembled
#[test]
fn lutf8_multioctet_coupe_entre_deux_feeds_est_reconstitue() {
    let mut terminal = nouveau(20, 5);
    let octets = "éàç".as_bytes();
    terminal.feed(&octets[..1]); // octet de tête de « é » seul (séquence coupée)
    terminal.feed(&octets[1..]);

    assert_eq!(terminal.line(0).text(), "éàç");
}

// Osc_TitleSequence_IsIgnored
#[test]
fn la_sequence_osc_de_titre_est_ignoree() {
    let mut terminal = nouveau(20, 5);
    ecrire(
        &mut terminal,
        "\u{1b}]0;mon titre\u{7}apres\u{1b}]2;autre\u{1b}\\",
    );

    assert_eq!(terminal.line(0).text(), "apres");
    assert!(terminal.take_responses().is_empty()); // aucune réponse au titre
}

// DeviceStatusReport_RespondsCursorPosition
#[test]
fn le_rapport_detat_dsr_repond_la_position_du_curseur() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "\u{1b}[3;7H\u{1b}[6n");

    assert_eq!(terminal.take_responses(), b"\x1b[3;7R");
    assert!(terminal.take_responses().is_empty()); // tampon consommé
}

// Cas listé « DA » : identité du terminal (CSI c), réponse VT102.
#[test]
fn le_rapport_d_identite_da_repond_vt102() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "\u{1b}[c");

    assert_eq!(terminal.take_responses(), b"\x1b[?6c");
}

// Requêtes OSC 10/11 (couleurs du thème, servies à vim).
#[test]
fn les_reponses_osc_de_couleur_10_et_11_sont_servies() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "\u{1b}]11;?\u{1b}\\");
    ecrire(&mut terminal, "\u{1b}]10;?\u{7}");

    assert_eq!(
        terminal.take_responses(),
        b"\x1b]11;rgb:1e1e/1e1e/1e1e\x1b\\\x1b]10;rgb:dcdc/dcdc/dcdc\x1b\\"
    );
}

// take_dirty : signalement de rendu à rafraîchir, consommé une seule fois.
#[test]
fn le_statut_de_rendu_est_signale_puis_consomme() {
    let mut terminal = nouveau(20, 5);
    assert!(!terminal.take_dirty());

    ecrire(&mut terminal, "x");
    assert!(terminal.take_dirty());
    assert!(!terminal.take_dirty());

    nourrir(&mut terminal, "y");
    assert!(terminal.take_dirty());

    terminal.resize(30, 10);
    assert!(terminal.take_dirty());
    assert!(terminal.take_size_changed());
    assert!(!terminal.take_size_changed());

    ecrire(&mut terminal, "");
    assert!(!terminal.take_dirty()); // texte vide : rien à rafraîchir
}

// ------------------------------------------------------------------
// Vue : taille, extraction de texte
// ------------------------------------------------------------------

// ResizeTerminal_ConservesContentAndReportsSize
#[test]
fn le_redimensionnement_conserve_le_contenu_et_signale_la_taille() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "bonjour");

    terminal.resize(10, 3);
    assert_eq!((terminal.cols(), terminal.rows()), (10, 3));
    assert_eq!(terminal.view_line(0).text(), "bonjour"); // contenu conservé
    assert!(terminal.take_size_changed()); // taille réémise
}

// GetViewText_ExtractsSelectionAcrossLines
#[test]
fn get_view_text_extrait_la_selection_sur_plusieurs_lignes() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "un\r\ndeux\r\ntrois");

    // Sélection « n » de la ligne 0 jusqu'au « de » de la ligne 1.
    let texte = terminal.get_view_text(1, 0, 2, 1);

    assert_eq!(texte, "n\nde");
}

// GetViewText_NormalizesReversedBounds
#[test]
fn get_view_text_normalise_les_borne_inversees() {
    let mut terminal = nouveau(20, 5);
    ecrire(&mut terminal, "abcdef");

    assert_eq!(terminal.get_view_text(3, 0, 0, 0), "abc");
}

// scrollback_text : sélection / copie intégrale (visible + scrollback).
#[test]
fn le_texte_du_scrollback_couvre_visible_et_historique() {
    let mut terminal = nouveau(20, 3);
    ecrire(&mut terminal, "a\r\nb\r\nc\r\nd");

    assert_eq!(terminal.scrollback_text(), "a\nb\nc\nd");
    // Repères : vue (scrollback + écran) vs ligne visible (écran seul).
    assert_eq!(terminal.view_line(0).text(), "a");
    assert_eq!(terminal.line(0).text(), "b");
    assert_eq!(terminal.get_view_text(0, 0, 20, 3), "b\nc\nd");
}

// ------------------------------------------------------------------
// Séquences à préfixe privé et redimensionnement
// ------------------------------------------------------------------

/// Les interfaces en ligne de commande (protocole clavier « kitty ») envoient
/// `CSI < u`, `CSI > 1 u` et `CSI ? u` : ce ne sont pas des `CSI u` de
/// restauration du curseur, sinon la suite écrase le haut de l'écran.
#[test]
fn le_protocole_clavier_kitty_ne_deplace_pas_le_curseur() {
    for sequence in ["\x1b[<u", "\x1b[>1u", "\x1b[?u", "\x1b[=5u"] {
        let mut terminal = nouveau(20, 5);
        nourrir(&mut terminal, "ancien\r\n");
        nourrir(&mut terminal, sequence);
        nourrir(&mut terminal, "neuf");

        assert_eq!(terminal.line(0).text(), "ancien", "{sequence:?}");
        assert_eq!(terminal.line(1).text(), "neuf", "{sequence:?}");
    }
}

#[test]
fn les_reglages_de_touches_ne_changent_pas_le_style() {
    let mut terminal = nouveau(20, 5);
    // `CSI > 4 m` (modifyOtherKeys) n'est pas le soulignement SGR 4.
    nourrir(&mut terminal, "\x1b[>4;2ma");

    let cellule = terminal.line(0).cell(0).unwrap();
    assert!(cellule.attributes.is_empty());
}

#[test]
fn une_sequence_a_intermediaire_nest_pas_prise_pour_une_autre() {
    let mut terminal = nouveau(20, 5);
    // `CSI 4 SP @` (défilement latéral) n'insère pas de caractères.
    nourrir(&mut terminal, "abc\r\x1b[4 @");

    assert_eq!(terminal.line(0).text(), "abc");
}

#[test]
fn leffacement_selectif_efface_aussi() {
    let mut terminal = nouveau(20, 5);
    nourrir(&mut terminal, "abcdef\r\x1b[?2K");

    assert_eq!(terminal.line(0).text(), "");
}

#[test]
fn reduire_la_hauteur_retire_dabord_les_lignes_vides_du_bas() {
    let mut terminal = nouveau(20, 10);
    nourrir(&mut terminal, "un\r\ndeux\r\n$ ");
    terminal.resize(20, 5);

    assert_eq!(terminal.scrollback_line_count(), 0);
    assert_eq!(terminal.line(0).text(), "un");
    assert_eq!(terminal.cursor(), (2, 2, true));
}

#[test]
fn redimensionner_pendant_un_plein_ecran_ajuste_aussi_lecran_principal() {
    let mut terminal = nouveau(20, 5);
    nourrir(&mut terminal, "$ \x1b[?1049h");
    terminal.resize(20, 10);
    nourrir(&mut terminal, "\x1b[?1049l\x1b[10;1Hbas");

    assert_eq!(terminal.line(0).text(), "$");
    assert_eq!(terminal.line(9).text(), "bas");
}
