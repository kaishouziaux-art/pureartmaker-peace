//! Ce que l'app et le plugin savent faire tous les deux : lire des sons, garder le mélange, l'exporter.
use crate::fichier::{self, en_wav};
use crate::son::echantillon::Echantillon;
use crate::son::{Commun, rendu};
use crate::sys;
use crate::vue::ui::{Etat, Fait};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

enum Suite { Son(Box<Echantillon>), Ecrit(PathBuf), Rate([String; 2]) }

/// La touche du son qu'on garde ou qu'on exporte : le do du milieu.
const TOUCHE: u8 = 60;

pub struct Atelier { pub commun: Arc<Commun>, pub etat: Etat, tx: Sender<Suite>, rx: Receiver<Suite>, en_route: usize, prets: Vec<Arc<Echantillon>>, cherche: bool, dernier: Option<PathBuf>, reste: f32 }

impl Atelier {
    pub fn nouveau(commun: Arc<Commun>) -> Atelier { let (tx, rx) = channel(); Atelier { commun, etat: Etat { fr: langue(), ..Default::default() }, tx, rx, en_route: 0, prets: vec![], cherche: false, dernier: None, reste: 0.0 } }
    pub fn dit(&mut self, en: &str, fr: &str) { self.etat.message = Some(if self.etat.fr { fr } else { en }.into()); self.etat.montre = false; self.reste = 5.0; }
    fn a_part(&mut self, f: impl FnOnce() -> Suite + Send + 'static) { self.en_route += 1; let tx = self.tx.clone(); std::thread::spawn(move || { let _ = tx.send(std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(Suite::Rate(["It did not work".into(), "Ça n'a pas marché".into()]))); }); }
    pub fn fichier(&mut self, p: PathBuf) { self.a_part(move || match fichier::lit(&p) { Ok(s) => Suite::Son(Box::new(s)), Err(e) => Suite::Rate(e.mots().map(Into::into)) }); }
    pub fn arrives(&mut self) -> Vec<Arc<Echantillon>> { std::mem::take(&mut self.prets) }
    pub fn cherche(&mut self) -> bool { std::mem::take(&mut self.cherche) }
    pub fn plein(&mut self) { self.dit("The pond is full: remove a sound first", "L'étang est plein : retire d'abord un son"); }
    /// À faire avant chaque image.
    pub fn avance(&mut self, dt: f32) {
        while let Ok(s) = self.rx.try_recv() {
            self.en_route -= 1;
            match s {
                Suite::Son(s) => self.prets.push(Arc::new(*s)),
                Suite::Ecrit(p) => { let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned(); self.dit(&format!("{n} is ready"), &format!("{n} est prêt")); self.etat.montre = true; self.reste = 12.0; self.dernier = Some(p); }
                Suite::Rate([en, fr]) => self.dit(&en, &fr),
            }
        }
        self.etat.travaille = self.en_route > 0;
        self.reste -= dt;
        if self.reste <= 0.0 { self.etat.message = None; }
    }
    pub fn occupe(&self) -> bool { self.en_route > 0 }
    /// Vrai si c'était pour lui.
    pub fn fait(&mut self, f: &Fait) -> bool {
        match f {
            Fait::Ouvre => self.cherche = true,
            Fait::Garde | Fait::Exporte if self.en_route > 0 => {}
            Fait::Garde | Fait::Exporte if self.commun.etang().feuilles.iter().all(Option::is_none) => self.dit("Add a sound first", "Ajoute d'abord un son"),
            Fait::Garde => {
                let (c, fr) = (self.commun.clone(), self.etat.fr);
                let e = c.etang();
                if e.feuilles.iter().all(Option::is_some) { self.plein(); return true; }
                let nom = (1..).map(|k| format!("{} {k}", if fr { "Mélange" } else { "Blend" })).find(|n| e.feuilles.iter().flatten().all(|f| f.son.nom != *n)).unwrap_or_default();
                self.a_part(move || {
                    let (g, d) = rendu(&c, TOUCHE, 48_000.0, true).into_iter().map(|x| (x[0], x[1])).unzip();
                    Echantillon::nouveau(&nom, 48_000.0, g, d, Some(TOUCHE as f32)).map_or(Suite::Rate(["Nothing to keep".into(), "Rien à garder".into()]), |s| Suite::Son(Box::new(s)))
                });
            }
            Fait::Exporte => {
                let (c, fr) = (self.commun.clone(), self.etat.fr);
                self.a_part(move || {
                    let d = std::env::var_os("PM_ESSAI").map_or_else(sys::dossier_musique, PathBuf::from).join("PEACE Sample Maker");
                    let s = en_wav(48_000, &rendu(&c, TOUCHE, 48_000.0, false));
                    let p = (1..10_000).map(|k| d.join(format!("PEACE Sample Maker {} {k}.wav", if fr { "Do" } else { "C" }))).find(|p| !p.exists()).unwrap_or_else(|| d.join("PEACE Sample Maker.wav"));
                    match std::fs::create_dir_all(&d).and_then(|_| std::fs::write(&p, s)) { Ok(_) => Suite::Ecrit(p), Err(e) => Suite::Rate([format!("Could not write the file: {e}"), format!("Impossible d'écrire le fichier : {e}")]) }
                });
            }
            Fait::Montre => if let Some(p) = &self.dernier { sys::montre_fichier(p); },
            Fait::Licences => licences(),
            _ => return false,
        }
        true
    }
}

/// Réglages gardés d'une fois sur l'autre. PM_ESSAI=dossier : un essai a les siens, jamais ceux de la personne.
pub fn memoire(nom: &str) -> PathBuf { std::env::var_os("PM_ESSAI").map_or_else(sys::dossier_reglages, PathBuf::from).join("Pure Art Maker").join(nom) }
const REGLAGES: &str = "PEACE Sample Maker.txt";
pub fn souvenir(cle: &str) -> Option<String> { std::fs::read_to_string(memoire(REGLAGES)).ok()?.lines().find_map(|l| l.split_once('=').filter(|x| x.0 == cle).map(|x| x.1.to_string())) }
pub fn retient(cle: &str, v: &str) {
    let f = memoire(REGLAGES);
    let t: String = std::fs::read_to_string(&f).unwrap_or_default().lines().filter(|l| l.split_once('=').is_none_or(|x| x.0 != cle)).map(|l| format!("{l}\n")).collect();
    if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
    let _ = std::fs::write(f, format!("{t}{cle}={v}\n"));
}
/// La langue choisie, sinon celle de l'ordinateur.
pub fn langue() -> bool { std::env::var("PM_LANGUE").ok().or_else(|| souvenir("langue")).map_or_else(sys::francais, |l| l == "fr") }
pub fn retient_langue(fr: bool) { retient("langue", if fr { "fr" } else { "en" }); }
pub fn licences() {
    let f = memoire("PEACE Sample Maker - Licences.txt");
    if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
    if std::fs::write(&f, include_str!("../installateur/Licences.txt")).is_ok() { sys::ouvre_fichier(&f); }
}
