//! Redirections RDP : presse-papiers (texte), son, lecteurs, imprimante et
//! ports série.

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use ironrdp_cliprdr::backend::{ClipboardMessage, CliprdrBackend};
use ironrdp_cliprdr::pdu::{
    ClipboardFormat, ClipboardFormatId, ClipboardGeneralCapabilityFlags, FileContentsRequest,
    FileContentsResponse, FormatDataRequest, FormatDataResponse, LockDataId,
    OwnedFormatDataResponse,
};
use ironrdp_cliprdr::{CliprdrClient, CliprdrSvcMessages};
use ironrdp_rdpdr::{NoopRdpdrBackend, Rdpdr};
use ironrdp_rdpsnd::client::{Rdpsnd, RdpsndClientHandler};
use ironrdp_rdpsnd::pdu::{AudioFormat, AudioFormatFlags, PitchPdu, VolumePdu, WaveFormat};
use tokio::sync::mpsc;

use crate::RdpEvent;

/// Ce que la session distante partage avec ce poste.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Redirections {
    /// Texte copié d'un côté, collé de l'autre.
    pub presse_papiers: bool,
    /// Le son du poste distant est joué ici.
    pub son: bool,
    /// Lecteurs : sous Windows toutes les lettres, ailleurs un dossier.
    pub lecteurs: bool,
    /// Dossier partagé à la place (vide : le dossier personnel sous Linux).
    pub dossier: Option<String>,
    /// Imprimante par défaut de ce poste.
    pub imprimante: bool,
    /// Ports série (Windows seulement).
    pub ports_serie: bool,
    /// Sous Windows, les seules lettres à partager (fichier importé).
    pub lettres: Option<String>,
}

impl Redirections {
    /// Vrai si la lettre de lecteur fait partie de celles à partager.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn lettre_voulue(&self, lettre: char) -> bool {
        self.lettres
            .as_ref()
            .is_none_or(|l| l.to_ascii_uppercase().contains(lettre))
    }
}

/// Accès au presse-papiers de ce poste.
pub trait PressePapiers: Send {
    fn lire(&mut self) -> Option<String>;
    fn ecrire(&mut self, texte: &str);
}

/// Presse-papiers du système.
struct Systeme(arboard::Clipboard);

impl PressePapiers for Systeme {
    fn lire(&mut self) -> Option<String> {
        self.0.get_text().ok()
    }

    fn ecrire(&mut self, texte: &str) {
        let _ = self.0.set_text(texte);
    }
}

/// État partagé entre le canal CLIPRDR et la boucle de session.
pub struct Partage {
    local: Box<dyn PressePapiers>,
    /// Dernier texte vu : évite de renvoyer au serveur ce qu'il vient d'envoyer.
    dernier: Option<String>,
    pret: bool,
}

impl Partage {
    pub fn nouveau(local: Box<dyn PressePapiers>) -> Self {
        Self {
            local,
            dernier: None,
            pret: false,
        }
    }

    /// Le texte local a-t-il changé depuis le dernier passage ?
    pub fn a_change(&mut self) -> bool {
        if !self.pret {
            return false;
        }
        let texte = self.local.lire();
        let change = texte.is_some() && texte != self.dernier;
        if change {
            self.dernier = texte;
        }
        change
    }
}

/// Formats annoncés : le texte Unicode.
pub fn formats_texte() -> Vec<ClipboardFormat> {
    vec![ClipboardFormat::new(ClipboardFormatId::CF_UNICODETEXT)]
}

/// Canal CLIPRDR : les demandes sont déposées dans `messages`, la boucle de
/// session les transmet.
pub struct CanalPressePapiers {
    partage: Arc<Mutex<Partage>>,
    messages: mpsc::UnboundedSender<ClipboardMessage>,
}

impl CanalPressePapiers {
    pub fn nouveau(
        partage: Arc<Mutex<Partage>>,
        messages: mpsc::UnboundedSender<ClipboardMessage>,
    ) -> Self {
        Self { partage, messages }
    }

    fn envoyer(&self, message: ClipboardMessage) {
        let _ = self.messages.send(message);
    }
}

impl std::fmt::Debug for CanalPressePapiers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CanalPressePapiers")
    }
}

ironrdp_core::impl_as_any!(CanalPressePapiers);

impl CliprdrBackend for CanalPressePapiers {
    fn temporary_directory(&self) -> &str {
        ""
    }

    fn client_capabilities(&self) -> ClipboardGeneralCapabilityFlags {
        ClipboardGeneralCapabilityFlags::USE_LONG_FORMAT_NAMES
    }

    fn on_ready(&mut self) {
        if let Ok(mut p) = self.partage.lock() {
            p.pret = true;
        }
    }

    fn on_request_format_list(&mut self) {
        let texte = self.partage.lock().ok().and_then(|mut p| {
            p.dernier = p.local.lire();
            p.dernier.clone()
        });
        let formats = if texte.is_some() {
            formats_texte()
        } else {
            Vec::new()
        };
        self.envoyer(ClipboardMessage::SendInitiateCopy(formats));
    }

    fn on_process_negotiated_capabilities(&mut self, _: ClipboardGeneralCapabilityFlags) {}

    fn on_remote_copy(&mut self, formats: &[ClipboardFormat]) {
        if formats
            .iter()
            .any(|f| f.id == ClipboardFormatId::CF_UNICODETEXT)
        {
            self.envoyer(ClipboardMessage::SendInitiatePaste(
                ClipboardFormatId::CF_UNICODETEXT,
            ));
        }
    }

    fn on_format_data_request(&mut self, request: FormatDataRequest) {
        let texte = (request.format == ClipboardFormatId::CF_UNICODETEXT)
            .then(|| self.partage.lock().ok().and_then(|mut p| p.local.lire()))
            .flatten();
        self.envoyer(ClipboardMessage::SendFormatData(match texte {
            // Le serveur attend des fins de ligne Windows.
            Some(t) => OwnedFormatDataResponse::new_unicode_string(&fins_windows(&t)),
            None => OwnedFormatDataResponse::new_error(),
        }));
    }

    fn on_format_data_response(&mut self, response: FormatDataResponse<'_>) {
        if response.is_error() {
            return;
        }
        if let (Ok(texte), Ok(mut p)) = (response.to_unicode_string(), self.partage.lock()) {
            let texte = fins_locales(&texte);
            p.local.ecrire(&texte);
            p.dernier = Some(texte);
        }
    }

    fn on_file_contents_request(&mut self, _: FileContentsRequest) {}
    fn on_file_contents_response(&mut self, _: FileContentsResponse<'_>) {}
    fn on_lock(&mut self, _: LockDataId) {}
    fn on_unlock(&mut self, _: LockDataId) {}
}

/// Exécute sur le canal une demande déposée par [`CanalPressePapiers`].
pub(crate) fn appliquer(
    canal: &mut CliprdrClient,
    message: ClipboardMessage,
) -> Option<CliprdrSvcMessages<ironrdp_cliprdr::Client>> {
    match message {
        ClipboardMessage::SendInitiateCopy(formats) => canal.initiate_copy(&formats),
        ClipboardMessage::SendInitiatePaste(format) => canal.initiate_paste(format),
        ClipboardMessage::SendFormatData(donnees) => canal.submit_format_data(donnees),
        _ => return None,
    }
    .ok()
}

fn fins_windows(texte: &str) -> String {
    texte.replace("\r\n", "\n").replace('\n', "\r\n")
}

fn fins_locales(texte: &str) -> String {
    if cfg!(windows) {
        texte.to_string()
    } else {
        texte.replace("\r\n", "\n")
    }
}

/// Canal son : le PCM reçu est remonté à l'appelant, qui le joue.
#[derive(Debug)]
struct Son {
    formats: Vec<AudioFormat>,
    evenements: mpsc::Sender<RdpEvent>,
}

fn pcm(frequence: u32) -> AudioFormat {
    AudioFormat {
        format: WaveFormat::PCM,
        n_channels: 2,
        n_samples_per_sec: frequence,
        n_avg_bytes_per_sec: frequence * 4,
        n_block_align: 4,
        bits_per_sample: 16,
        data: None,
    }
}

impl RdpsndClientHandler for Son {
    fn get_flags(&self) -> AudioFormatFlags {
        AudioFormatFlags::ALIVE
    }

    fn get_formats(&self) -> &[AudioFormat] {
        &self.formats
    }

    fn wave(&mut self, format: &AudioFormat, _ts: u32, data: Cow<'_, [u8]>) {
        // Interface saturée : mieux vaut perdre un bloc que retarder l'image.
        let _ = self.evenements.try_send(RdpEvent::Son {
            frequence: format.n_samples_per_sec,
            canaux: format.n_channels,
            pcm: data.into_owned(),
        });
    }

    fn set_volume(&mut self, _: VolumePdu) {}
    fn set_pitch(&mut self, _: PitchPdu) {}
    fn close(&mut self) {}
}

/// Canaux statiques à brancher sur le connecteur.
#[derive(Default)]
pub(crate) struct Canaux {
    pub presse_papiers: Option<CliprdrClient>,
    pub son: Option<Rdpsnd>,
    pub peripheriques: Option<Rdpdr>,
}

/// Côté boucle de session du presse-papiers.
pub(crate) struct Suivi {
    pub partage: Arc<Mutex<Partage>>,
    pub messages: mpsc::UnboundedReceiver<ClipboardMessage>,
}

/// Prépare les canaux demandés ; les avertissements disent ce qui n'a pas pu
/// être partagé.
pub(crate) fn preparer(
    r: &Redirections,
    evenements: &mpsc::Sender<RdpEvent>,
) -> (Canaux, Option<Suivi>, Vec<String>) {
    let mut canaux = Canaux::default();
    let mut suivi = None;
    let mut avertissements = Vec::new();

    if r.presse_papiers {
        match arboard::Clipboard::new() {
            Ok(systeme) => {
                let partage = Arc::new(Mutex::new(Partage::nouveau(Box::new(Systeme(systeme)))));
                let (tx, messages) = mpsc::unbounded_channel();
                let canal = CanalPressePapiers::nouveau(Arc::clone(&partage), tx);
                canaux.presse_papiers = Some(CliprdrClient::new(Box::new(canal)));
                suivi = Some(Suivi { partage, messages });
            }
            Err(e) => avertissements.push(format!("Presse-papiers non partagé : {e}")),
        }
    }
    if r.son {
        canaux.son = Some(Rdpsnd::new(Box::new(Son {
            formats: vec![pcm(44_100), pcm(48_000)],
            evenements: evenements.clone(),
        })));
    }
    let mut r = r.clone();
    // Des lettres Windows ne désignent rien ailleurs : ne pas partager à leur
    // place tout le dossier personnel.
    if cfg!(not(windows)) && r.lecteurs && r.dossier.is_none() && r.lettres.is_some() {
        r.lecteurs = false;
        avertissements.push(
            "Lecteurs non partagés : le choix porte sur des lettres Windows, indiquez un dossier partagé"
                .to_string(),
        );
    }
    let r = &r;
    if r.lecteurs || r.imprimante || r.ports_serie {
        match peripheriques(r) {
            Ok(rdpdr) => canaux.peripheriques = Some(rdpdr),
            Err(e) => avertissements.push(format!("Périphériques non partagés : {e}")),
        }
    }
    // Les serveurs Windows n'envoient le son que si le canal des périphériques
    // est aussi annoncé.
    if canaux.son.is_some() && canaux.peripheriques.is_none() {
        canaux.peripheriques = Some(Rdpdr::new(Box::new(NoopRdpdrBackend), "Moskito".to_string()));
    }
    (canaux, suivi, avertissements)
}

fn assembler(produit: ironrdp_rdpdr::RdpdrBackendProduct) -> Rdpdr {
    let imprimantes = produit.printers().to_vec();
    let ports = produit.ports().to_vec();
    let (moteur, lecteurs) = produit.into_parts();
    let mut rdpdr = Rdpdr::new(moteur, "Moskito".to_string());
    if !lecteurs.is_empty() {
        rdpdr = rdpdr.with_drives(Some(lecteurs.into_iter().map(|l| l.into_parts()).collect()));
    }
    for imprimante in imprimantes {
        rdpdr = rdpdr.with_redirected_printer(imprimante);
    }
    for port in ports {
        rdpdr = rdpdr.with_port(port);
    }
    rdpdr
}

/// Dossier à partager : celui demandé, sinon le dossier personnel.
#[cfg_attr(windows, allow(dead_code))]
fn dossier_partage(r: &Redirections) -> Result<PathBuf, String> {
    let dossier = r
        .dossier
        .clone()
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .ok_or("dossier personnel introuvable")?;
    if !dossier.is_dir() {
        return Err(format!("le dossier {} n'existe pas", dossier.display()));
    }
    Ok(dossier)
}

#[cfg(unix)]
fn peripheriques(r: &Redirections) -> Result<Rdpdr, String> {
    use ironrdp_rdpdr::RdpdrBackendFactory as _;
    use ironrdp_rdpdr_native::backend::NixRdpdrBackendFactory;
    use ironrdp_rdpdr_native::printer::PrintTarget;

    let dossier = if r.lecteurs {
        Some(dossier_partage(r)?)
    } else {
        None
    };
    let base = dossier
        .as_ref()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut usine = NixRdpdrBackendFactory::new(base);
    if dossier.is_some() {
        usine = usine.with_drive(1, "Moskito".to_string());
    }
    if r.imprimante {
        usine = usine.with_printer("Moskito".to_string(), PrintTarget::DefaultPrinter);
    }
    usine
        .build_rdpdr_backend()
        .map(assembler)
        .map_err(|e| e.to_string())
}

#[cfg(windows)]
fn peripheriques(r: &Redirections) -> Result<Rdpdr, String> {
    use ironrdp_rdpdr::RdpdrBackendFactory as _;
    use ironrdp_rdpdr_native::{
        LogicalDrive, LogicalDriveSet, RedirectedDrive, WindowsPortRedirection,
        WindowsRdpdrBackendFactory,
    };

    let mut lecteurs = Vec::new();
    if r.lecteurs {
        if r.dossier.is_some() {
            let dossier = dossier_partage(r)?;
            lecteurs.push(
                RedirectedDrive::new(1, "Moskito", dossier, false).map_err(|e| e.to_string())?,
            );
        } else {
            let presents = LogicalDriveSet::present();
            lecteurs.extend(
                ('A'..='Z')
                    .filter_map(LogicalDrive::from_letter)
                    .filter(|l| presents.contains(*l) && r.lettre_voulue(l.letter()))
                    .map(LogicalDrive::redirected_drive),
            );
        }
    }
    let mut usine = WindowsRdpdrBackendFactory::from_drives(lecteurs)
        .map_err(|e| e.to_string())?
        .with_default_printer(r.imprimante);
    if r.ports_serie {
        usine = usine.with_port_redirection(WindowsPortRedirection::all());
    }
    usine
        .build_rdpdr_backend()
        .map(assembler)
        .map_err(|e| e.to_string())
}

/// Échanges réels de protocole entre nos canaux et leur pendant serveur, les
/// PDU passant encodés d'un côté à l'autre.
#[cfg(test)]
mod tests {
    use super::*;
    use ironrdp_cliprdr::CliprdrServer;
    use ironrdp_svc::{SvcMessage, SvcProcessor};

    #[derive(Clone, Default)]
    struct Faux(Arc<Mutex<Option<String>>>);

    impl PressePapiers for Faux {
        fn lire(&mut self) -> Option<String> {
            self.0.lock().unwrap().clone()
        }
        fn ecrire(&mut self, texte: &str) {
            *self.0.lock().unwrap() = Some(texte.to_string());
        }
    }

    #[derive(Debug, Default)]
    struct Recu {
        annonces: usize,
        demandes: usize,
        texte: Option<String>,
    }

    #[derive(Debug)]
    struct Serveur(Arc<Mutex<Recu>>);

    ironrdp_core::impl_as_any!(Serveur);

    impl CliprdrBackend for Serveur {
        fn temporary_directory(&self) -> &str {
            ""
        }
        fn client_capabilities(&self) -> ClipboardGeneralCapabilityFlags {
            ClipboardGeneralCapabilityFlags::USE_LONG_FORMAT_NAMES
        }
        fn on_ready(&mut self) {}
        fn on_request_format_list(&mut self) {}
        fn on_process_negotiated_capabilities(&mut self, _: ClipboardGeneralCapabilityFlags) {}
        fn on_remote_copy(&mut self, _: &[ClipboardFormat]) {
            self.0.lock().unwrap().annonces += 1;
        }
        fn on_format_data_request(&mut self, _: FormatDataRequest) {
            self.0.lock().unwrap().demandes += 1;
        }
        fn on_format_data_response(&mut self, response: FormatDataResponse<'_>) {
            self.0.lock().unwrap().texte = response.to_unicode_string().ok();
        }
        fn on_file_contents_request(&mut self, _: FileContentsRequest) {}
        fn on_file_contents_response(&mut self, _: FileContentsResponse<'_>) {}
        fn on_lock(&mut self, _: LockDataId) {}
        fn on_unlock(&mut self, _: LockDataId) {}
    }

    struct Banc {
        client: CliprdrClient,
        serveur: CliprdrServer,
        messages: mpsc::UnboundedReceiver<ClipboardMessage>,
        partage: Arc<Mutex<Partage>>,
        local: Faux,
        recu: Arc<Mutex<Recu>>,
    }

    impl Banc {
        fn vers_client(&mut self, envois: Vec<SvcMessage>) {
            for envoi in envois {
                let octets = envoi.encode_unframed_pdu().unwrap();
                let reponses = self.client.process(&octets).unwrap();
                self.vers_serveur(reponses);
            }
            while let Ok(message) = self.messages.try_recv() {
                let envois = appliquer(&mut self.client, message).expect("demande acceptée");
                self.vers_serveur(envois.into());
            }
        }

        fn vers_serveur(&mut self, envois: Vec<SvcMessage>) {
            for envoi in envois {
                let octets = envoi.encode_unframed_pdu().unwrap();
                let reponses = self.serveur.process(&octets).unwrap();
                self.vers_client(reponses);
            }
        }
    }

    #[test]
    fn le_texte_passe_dans_les_deux_sens() {
        let local = Faux::default();
        *local.0.lock().unwrap() = Some("première ligne\nseconde".to_string());
        let partage = Arc::new(Mutex::new(Partage::nouveau(Box::new(local.clone()))));
        let (tx, messages) = mpsc::unbounded_channel();
        let recu = Arc::new(Mutex::new(Recu::default()));
        let canal = CanalPressePapiers::nouveau(Arc::clone(&partage), tx);
        let mut banc = Banc {
            client: CliprdrClient::new(Box::new(canal)),
            serveur: CliprdrServer::new(Box::new(Serveur(Arc::clone(&recu)))),
            messages,
            partage,
            local,
            recu,
        };

        // Ouverture du canal : le client annonce son texte.
        let ouverture = banc.serveur.start().unwrap();
        banc.vers_client(ouverture);
        assert_eq!(banc.recu.lock().unwrap().annonces, 1);

        // Collage sur le serveur de ce qui est copié ici.
        let demande = banc
            .serveur
            .initiate_paste(ClipboardFormatId::CF_UNICODETEXT)
            .unwrap();
        banc.vers_client(demande.into());
        assert_eq!(
            banc.recu.lock().unwrap().texte.as_deref(),
            Some("première ligne\r\nseconde")
        );

        // Copie sur le serveur, collage ici.
        let annonce = banc.serveur.initiate_copy(&formats_texte()).unwrap();
        banc.vers_client(annonce.into());
        assert_eq!(banc.recu.lock().unwrap().demandes, 1);
        let donnees = OwnedFormatDataResponse::new_unicode_string("depuis le serveur");
        let reponse = banc.serveur.submit_format_data(donnees).unwrap();
        banc.vers_client(reponse.into());
        assert_eq!(banc.local.lire().as_deref(), Some("depuis le serveur"));
        assert!(!banc.partage.lock().unwrap().a_change(), "pas d'écho");

        // Nouvelle copie ici : elle est détectée puis annoncée.
        banc.local.ecrire("autre chose");
        assert!(banc.partage.lock().unwrap().a_change());
        let annonce = banc.client.initiate_copy(&formats_texte()).unwrap();
        banc.vers_serveur(annonce.into());
        assert_eq!(banc.recu.lock().unwrap().annonces, 2);
    }

    #[test]
    fn le_son_negocie_remonte_en_pcm() {
        use ironrdp_rdpsnd::pdu::{
            ServerAudioFormatPdu, ServerAudioOutputPdu, TrainingPdu, Version, Wave2Pdu,
        };
        let (tx, mut evenements) = mpsc::channel(4);
        let r = Redirections {
            son: true,
            ..Redirections::default()
        };
        let (canaux, _, avertissements) = preparer(&r, &tx);
        assert!(avertissements.is_empty());
        // Sans ce canal, les serveurs Windows n'envoient pas le son.
        assert!(canaux.peripheriques.is_some());
        let mut son = canaux.son.unwrap();

        let envois = [
            ServerAudioOutputPdu::AudioFormat(ServerAudioFormatPdu {
                version: Version::V8,
                formats: vec![pcm(44_100)],
            }),
            ServerAudioOutputPdu::Training(TrainingPdu {
                timestamp: 1,
                data: Vec::new(),
            }),
            ServerAudioOutputPdu::Wave2(Wave2Pdu {
                timestamp: 2,
                format_no: 0,
                block_no: 1,
                audio_timestamp: 3,
                data: Cow::Owned(vec![1, 2, 3, 4]),
            }),
        ];
        for envoi in envois {
            let octets = ironrdp_core::encode_vec(&envoi).unwrap();
            son.process(&octets).unwrap();
        }
        assert_eq!(
            evenements.try_recv().unwrap(),
            RdpEvent::Son {
                frequence: 44_100,
                canaux: 2,
                pcm: vec![1, 2, 3, 4],
            }
        );
    }

    #[test]
    fn des_lettres_choisies_ne_partagent_pas_autre_chose() {
        let r = Redirections {
            lecteurs: true,
            lettres: Some("c,D".to_string()),
            ..Redirections::default()
        };
        assert!(r.lettre_voulue('C') && r.lettre_voulue('D') && !r.lettre_voulue('E'));
        if cfg!(not(windows)) {
            let (tx, _rx) = mpsc::channel(1);
            let (canaux, _, avertissements) = preparer(&r, &tx);
            assert!(canaux.peripheriques.is_none());
            assert!(avertissements[0].contains("lettres Windows"), "{avertissements:?}");
        }
    }

    #[test]
    fn les_lecteurs_demandent_un_dossier_existant() {
        let mut r = Redirections {
            lecteurs: true,
            dossier: Some(env!("CARGO_MANIFEST_DIR").to_string()),
            ..Redirections::default()
        };
        let (tx, _rx) = mpsc::channel(1);
        let (canaux, _, avertissements) = preparer(&r, &tx);
        assert!(canaux.peripheriques.is_some() && avertissements.is_empty());

        r.dossier = Some("/dossier/absent/Exemples".to_string());
        let (canaux, _, avertissements) = preparer(&r, &tx);
        assert!(canaux.peripheriques.is_none());
        assert!(avertissements[0].contains("n'existe pas"), "{avertissements:?}");
    }
}
