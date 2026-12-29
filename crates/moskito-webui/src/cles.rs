//! Clés des serveurs SSH : laquelle a été acceptée, pour quel serveur, et
//! avec quelle connexion elle est enregistrée.

use moskito_net::{CleRefusee, SessionConfig};

/// Clé du serveur d'une connexion.
pub const REGLAGE_SERVEUR: &str = "Ssh.CleServeur";
/// Clé du serveur de rebond saisi en « [utilisateur@]hôte[:port] ».
pub const REGLAGE_RELAIS: &str = "Ssh.CleRelais";

/// Serveur à vérifier et réglage où ranger sa clé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cible {
    /// Connexion qui porte le réglage.
    pub noeud: String,
    pub reglage: &'static str,
    /// « hôte:port » réel, et non l'entrée locale d'un tunnel.
    pub serveur: String,
}

impl Cible {
    /// Prépare `config` à vérifier son serveur, d'après la valeur enregistrée
    /// (« hôte:port algorithme empreinte »). Une clé notée pour un autre hôte
    /// ou un autre port ne compte pas.
    pub fn nouvelle(
        config: &mut SessionConfig,
        noeud: &str,
        reglage: &'static str,
        enregistree: Option<&str>,
    ) -> Cible {
        let serveur = format!("{}:{}", config.host, config.port);
        config.cle_serveur = enregistree
            .and_then(|v| v.trim().split_once(' '))
            .filter(|(pour, _)| pour.eq_ignore_ascii_case(&serveur))
            .map(|(_, cle)| cle.to_string());
        Cible { noeud: noeud.to_string(), reglage, serveur }
    }

    /// Question à poser à l'utilisateur ; `valeur` est à enregistrer s'il accepte.
    pub fn question(&self, refusee: &CleRefusee) -> serde_json::Value {
        serde_json::json!({
            "t": "cle_ssh",
            "noeud": self.noeud,
            "reglage": self.reglage,
            "valeur": format!("{} {}", self.serveur, refusee.cle),
            "serveur": self.serveur,
            "cle": refusee.cle,
            "changee": refusee.changee,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(port: u16) -> SessionConfig {
        SessionConfig { host: "serveur.demo.example".into(), port, ..SessionConfig::default() }
    }

    #[test]
    fn la_cle_enregistree_ne_vaut_que_pour_son_serveur() {
        let enregistree = "serveur.demo.example:22 ssh-ed25519 SHA256:demo";
        let mut meme = config(22);
        Cible::nouvelle(&mut meme, "n1", REGLAGE_SERVEUR, Some(enregistree));
        assert_eq!(meme.cle_serveur.as_deref(), Some("ssh-ed25519 SHA256:demo"));
        let mut autre_port = config(2222);
        Cible::nouvelle(&mut autre_port, "n1", REGLAGE_SERVEUR, Some(enregistree));
        assert_eq!(autre_port.cle_serveur, None);
    }

    #[test]
    fn la_question_porte_de_quoi_enregistrer_la_reponse() {
        let mut c = config(22);
        let cible = Cible::nouvelle(&mut c, "n1", REGLAGE_RELAIS, None);
        let q = cible.question(&CleRefusee { cle: "ssh-ed25519 SHA256:demo".into(), changee: false });
        assert_eq!(q["noeud"], "n1");
        assert_eq!(q["reglage"], "Ssh.CleRelais");
        assert_eq!(q["valeur"], "serveur.demo.example:22 ssh-ed25519 SHA256:demo");
    }
}
