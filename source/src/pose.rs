//! L'installeur : la même fenêtre et la même forêt que le plugin, avec le plugin et l'app à l'intérieur.
use crate::app::{langue, licences, retient_langue};
use crate::boucle::{Boucle, Hote};
use crate::params::*;
use crate::son::{Commun, Vu};
use crate::sys;
use crate::vue::scene::{CLAIRIERE_SEULE, Decor};
use crate::vue::ui::{Etape, Etat, Fait, Pose};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

/// Pourquoi rien n'a été posé, ou tout n'a pas été retiré.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Rate { Refus, Place, Abime, /** L'app est ouverte. */ Ouvert, Autre }

impl Rate {
    pub fn mots(self) -> [&'static str; 2] {
        match self {
            Rate::Refus => ["", ""],
            Rate::Place => ["The disk is full. Make some room, then try again.", "Le disque est plein. Fais de la place, puis réessaie."],
            Rate::Abime => ["This file is damaged. Download it again.", "Ce fichier est abîmé. Télécharge-le à nouveau."],
            Rate::Ouvert => ["Close the Peace Melody app, then try again.", "Ferme l'app Peace Melody, puis réessaie."],
            // un logiciel de musique ouvert n'y est pour rien : on sait remplacer un fichier qu'il tient
            Rate::Autre if cfg!(windows) => ["Your antivirus may be blocking it.\nLook at its messages, then try again.", "C'est peut-être ton antivirus qui bloque.\nRegarde ses messages, puis réessaie."],
            // le Mac protège parfois une app déjà ouverte contre les autres programmes
            Rate::Autre => ["If Peace Melody is already in Applications,\nput it in the Trash, then try again.", "Si Peace Melody est déjà dans Applications,\nmets-le à la corbeille, puis réessaie."],
        }
    }
}
impl From<std::io::Error> for Rate { fn from(e: std::io::Error) -> Rate { if e.kind() == std::io::ErrorKind::StorageFull { Rate::Place } else { Rate::Autre } } }

/// Ce que raconte le travail : l'autorisation est donnée, puis c'est fini.
enum Suite { Accord, Fini(Result<(), Rate>) }

pub struct Installeur {
    commun: Arc<Commun>,
    etat: Etat,
    /// Dossier d'essai : rien n'est changé dans l'ordinateur.
    essai: Option<PathBuf>,
    attend: Option<Receiver<Suite>>,
    /// Secondes depuis la demande : la page a le temps d'être lue, même si l'ordinateur répond tout de suite.
    depuis: f32,
    /// Où va la goutte, et sa vitesse.
    vers: f32,
    vitesse: f32,
    pub langue_choisie: bool,
}

impl Installeur {
    /// `retire` : ouvert depuis « Désinstaller » ou depuis les réglages de l'ordinateur.
    pub fn nouveau(essai: Option<PathBuf>, retire: bool, fr: bool) -> Installeur {
        let plein = sys::pose::plein();
        let deja = sys::pose::deja(essai.as_deref());
        let retire = retire || !plein;
        let v = repos(deja);
        let reste = sys::pose::reste(essai.as_deref());
        let etape = if retire && !reste { Etape::Absent } else { Etape::Attend };
        let mut i = Installeur {
            commun: Commun::nouveau(48_000.0).0, essai, attend: None, depuis: 0.0, vers: v, vitesse: 0.0, langue_choisie: false,
            etat: Etat { fr, pose: Some(Pose { etape, retire, deja, reste, maj: false, plein, v, logiciel: sys::pose::logiciel(), rate: [""; 2] }), ..Default::default() },
        };
        i.jour();
        i
    }
    fn pose(&mut self) -> &mut Pose { self.etat.pose.get_or_insert_default() }

    /// La lumière du paysage suit la goutte.
    fn jour(&mut self) {
        let v = self.pose().v;
        for (p, x) in [(NUIT, 1.0 - v), (LUMIERE, 0.35 + 0.27 * v), (DISTANCE, 0.30), (MEMOIRE, 0.10), (VENT, 0.42), (OISEAUX, 0.9 * v), (EAU, 0.0)] { self.commun.p.ecrit(p, x); }
    }


    fn lance(&mut self) {
        if self.attend.is_some() || !matches!(self.pose().etape, Etape::Attend | Etape::Refus | Etape::Rate) { return; }
        if sys::pose::ouverte() { (self.pose().etape, self.pose().rate) = (Etape::Rate, Rate::Ouvert.mots()); return; }
        let (retire, essai, fr) = (self.pose().retire, self.essai.clone(), self.etat.fr);
        self.pose().etape = Etape::Demande;
        // déjà en plein jour : la nuit retombe un peu, pour que le soleil ait quelque chose à faire
        if !retire { self.vers = self.vers.min(0.30); }
        let (tx, rx) = channel();
        (self.attend, self.depuis) = (Some(rx), 0.0);
        std::thread::spawn(move || {
            let r = sys::pose::demande(essai.as_deref(), retire, fr, &|| { let _ = tx.send(Suite::Accord); });
            let _ = tx.send(Suite::Fini(r));
        });
    }

    fn suite(&mut self, s: Suite) {
        let retire = self.pose().retire;
        let Suite::Fini(r) = s else {
            self.pose().etape = Etape::Pousse;
            self.vers = if retire { 0.30 } else { 0.70 };
            return;
        };
        self.attend = None;
        self.pose().maj = self.pose().deja == Some(false);
        // on ne croit que ce qui est vraiment sur le disque
        let deja = sys::pose::deja(self.essai.as_deref());
        self.pose().deja = deja;
        match r.and(if deja == (!retire).then_some(true) { Ok(()) } else { Err(Rate::Autre) }) {
            Ok(()) => { self.pose().etape = Etape::Pousse; self.vers = if retire { 0.0 } else { 1.0 }; }
            Err(e) => {
                self.pose().etape = if e == Rate::Refus { Etape::Refus } else { Etape::Rate };
                self.pose().rate = e.mots();
                self.vers = repos(deja);
            }
        }
    }
}

/// Place de la goutte quand rien ne se passe : en haut si cette version est là, à mi-chemin si c'en est une autre.
fn repos(deja: Option<bool>) -> f32 { match deja { Some(true) => 1.0, Some(false) => 0.42, None => 0.0 } }

impl Hote for Installeur {
    const DECORS: &'static [Decor] = &CLAIRIERE_SEULE;
    const PART: (f32, f32) = (0.62, 0.72);
    fn commun(&self) -> Arc<Commun> { self.commun.clone() }
    fn occupe(&self) -> bool { self.attend.is_some() }

    fn fait(&mut self, f: Fait) {
        let bouge = self.attend.is_some() || self.pose().etape == Etape::Pousse;
        match f {
            // la barre d'espace fait ce que propose la page
            Fait::Ecoute if matches!(self.pose().etape, Etape::Fini | Etape::Absent) => sys::quitte(),
            Fait::Installe | Fait::Ecoute => self.lance(),
            Fait::Retire(oui) if !bouge => (self.pose().retire, self.pose().etape) = (oui, Etape::Attend),
            Fait::Logiciel(k) => self.pose().logiciel = k,
            // l'app s'ouvre dans la langue choisie ici, et la garde
            Fait::Lance => { if std::mem::take(&mut self.langue_choisie) { retient_langue(self.etat.fr); } sys::pose::ouvre(self.essai.as_deref()); }
            Fait::Renonce if !bouge && self.pose().retire && self.pose().plein && self.pose().etape != Etape::Fini => self.fait(Fait::Retire(false)),
            Fait::Renonce | Fait::Quitte if !bouge => sys::quitte(),
            Fait::Langue(fr) => (self.etat.fr, self.langue_choisie) = (fr, true),
            Fait::Licences => licences(),
            _ => {}
        }
    }

    fn etat(&mut self, dt: f32, _: &[Vu]) -> &Etat {
        self.depuis += dt;
        while self.depuis > 1.0 && let Some(s) = self.attend.as_ref().and_then(|a| a.try_recv().ok()) { self.suite(s); }
        // un ressort sans rebond : la goutte part et arrive doucement, même si on change d'avis en route
        self.vitesse += (3.6 * (self.vers - self.pose().v) - 3.8 * self.vitesse) * dt;
        self.pose().v += self.vitesse * dt;
        self.jour();
        if self.attend.is_none() && self.pose().etape == Etape::Pousse && (self.vers - self.pose().v).abs() < 0.02 { self.pose().etape = Etape::Fini; }
        &self.etat
    }
}

/// Ce que l'ordinateur lance : la fenêtre, un scénario, ou le petit travail fait avec l'autorisation.
pub fn lance() {
    let a: Vec<_> = std::env::args_os().collect();
    let dit = |s: &str| a.iter().any(|x| x == s);
    if let Some(retire) = [("--pose", false), ("--retire", true)].into_iter().find(|x| dit(x.0)).map(|x| x.1) { std::process::exit(sys::pose::fait(None, retire).err().map_or(0, |e| 10 + e as i32)); }
    let essai = std::env::var_os("PM_ESSAI").map(PathBuf::from);
    let retire = dit("--enlever");
    if let Some(f) = a.iter().position(|x| x == "--scenario").and_then(|k| a.get(k + 1)) {
        // un scénario n'installe jamais rien pour de vrai
        let essai = essai.unwrap_or_else(|| std::env::temp_dir().join("Peace Melody essai"));
        // ni dans les réglages de la personne
        unsafe { std::env::set_var("PM_ESSAI", &essai); }
        crate::app::scenario::lance(f.as_ref(), Installeur::nouveau(Some(essai), retire, false), Box::new(|_, _| {}));
        return;
    }
    let fr = std::env::var("PM_LANGUE").map_or_else(|_| langue(), |l| l == "fr");
    // la langue choisie ici est celle du plugin, sauf si on vient de le retirer
    sys::seule(move || Installeur::nouveau(essai, retire, fr), |_| {}, |b: Boucle<Installeur>| if b.hote.langue_choisie && b.hote.etat.pose.is_some_and(|p| p.deja.is_some()) { retient_langue(b.hote.etat.fr) });
}
