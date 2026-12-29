//! Tests de construction des commandes SSH — **sans vrai serveur** : les
//! requêtes (PTY, variables d'environnement, ordre d'ouverture) sont
//! construites et vérifiées telles quelles. Fixtures fictives uniquement.

use moskito_net::ssh::{
    commandes_ouverture, variables_environnement, CommandeSsh, DemandePty,
    HAUTEUR_CARACTERE_PX, LARGEUR_CARACTERE_PX,
};
use moskito_net::{SessionConfig, SessionEvent};

/// Configuration de démonstration (valeurs fictives).
fn config_demo() -> SessionConfig {
    SessionConfig {
        host: "demo.example".to_string(),
        port: 2222,
        username: "user-demo".to_string(),
        password: Some("mot-de-passe-demo".to_string()),
        key_files: vec![],
        term: "xterm-256color".to_string(),
        cols: 120,
        rows: 40,
        ..SessionConfig::default()
    }
}

#[test]
fn demande_pty_reflete_la_grille_et_le_type_de_terminal() {
    let demande = DemandePty::depuis("xterm-256color", 120, 40);
    assert_eq!(demande.term, "xterm-256color");
    assert_eq!(demande.colonnes, 120);
    assert_eq!(demande.lignes, 40);
    // Taille en pixels : colonnes × 8, lignes × 16 (parité .NET).
    assert_eq!(demande.largeur_px, 120 * LARGEUR_CARACTERE_PX);
    assert_eq!(demande.hauteur_px, 40 * HAUTEUR_CARACTERE_PX);
}

#[test]
fn redimensionnement_recalcule_la_grille_entiere() {
    let mut demande = DemandePty::depuis("xterm-256color", 80, 24);
    demande.redimensionner(132, 43);
    assert_eq!(
        (
            demande.colonnes,
            demande.lignes,
            demande.largeur_px,
            demande.hauteur_px
        ),
        (132, 43, 132 * LARGEUR_CARACTERE_PX, 43 * HAUTEUR_CARACTERE_PX)
    );
}

#[test]
fn variables_environnement_portent_term() {
    let variables = variables_environnement(&config_demo());
    assert_eq!(
        variables,
        vec![("TERM".to_string(), "xterm-256color".to_string())]
    );
}

#[test]
fn sequence_ouverture_ordonnee_pty_env_shell() {
    let sequence = commandes_ouverture(&config_demo());
    assert_eq!(sequence.len(), 3);

    // 1. PTY avec la taille de la configuration.
    match &sequence[0] {
        CommandeSsh::PseudoTerminal(demande) => {
            assert_eq!(demande.term, "xterm-256color");
            assert_eq!((demande.colonnes, demande.lignes), (120, 40));
        }
        autre => panic!("une requête PTY était attendue, trouvé : {autre:?}"),
    }

    // 2. Variables d'environnement.
    assert_eq!(
        sequence[1],
        CommandeSsh::Variable {
            nom: "TERM".to_string(),
            valeur: "xterm-256color".to_string(),
        }
    );

    // 3. Shell, toujours en dernier.
    assert_eq!(sequence[2], CommandeSsh::Shell);
}

#[test]
fn sequence_ouverture_suit_le_term_de_la_configuration() {
    let config = SessionConfig {
        term: "vt100".to_string(),
        cols: 80,
        rows: 24,
        ..config_demo()
    };
    let sequence = commandes_ouverture(&config);
    match &sequence[0] {
        CommandeSsh::PseudoTerminal(demande) => {
            assert_eq!(demande.term, "vt100");
            assert_eq!((demande.colonnes, demande.lignes), (80, 24));
        }
        autre => panic!("une requête PTY était attendue, trouvé : {autre:?}"),
    }
    assert_eq!(
        sequence[1],
        CommandeSsh::Variable {
            nom: "TERM".to_string(),
            valeur: "vt100".to_string(),
        }
    );
}

#[test]
fn connect_sans_runtime_emet_erreur_puis_fermeture() {
    // Hors runtime tokio : la session ne démarre pas, mais l'UI reçoit quand
    // même une erreur et une fermeture exploitables.
    let (poignee, mut evenements) = moskito_net::ssh::SshSession::connect(config_demo());
    assert!(!poignee.is_connected());

    assert!(matches!(
        evenements.try_recv(),
        Ok(SessionEvent::Error(_))
    ));
    assert!(matches!(
        evenements.try_recv(),
        Ok(SessionEvent::Closed { .. })
    ));
    assert!(evenements.try_recv().is_err());
}
