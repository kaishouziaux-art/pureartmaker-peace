//! Ce que l'app et le plugin savent faire tous les deux : lire un sample, écrire la boucle et les morceaux.
use crate::fichier::{self, en_midi, en_wav};
use crate::son::projet::PREMIERE;
use crate::son::sample::Sample;
use crate::son::style::RIEN;
use crate::son::{Commun, rendu_boucle, rendu_morceaux};
use crate::sys;
use crate::vue::ui::{Etat, Fait};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

enum Suite { Son(Box<Sample>), Ecrit(PathBuf), Rate([String; 2]) }

/// « Nom du sample 142bpm Gm », sans rien qu'un nom de fichier refuse.
fn nom(c: &Commun) -> String {
    let p = c.projet();
    let n: String = p.son.as_ref().map_or("", |s| &s.nom).chars().filter(|c| !c.is_control() && !"<>:\"/\\|?*".contains(*c)).take(60).collect();
    format!("{} {:.0}bpm {}", n.trim().trim_end_matches('.'), c.tempo(&p), p.nom_ton())
}
/// Un nom encore libre dans le dossier de musique.
fn libre(nom: &str, fin: &str) -> PathBuf {
    let d = std::env::var_os("PM_ESSAI").map_or_else(sys::dossier_musique, PathBuf::from).join("PEACE Sample Maker");
    (1..100_000).map(|k| d.join(format!("{nom} {k}{fin}"))).find(|p| !p.exists()).unwrap_or_else(|| d.join(format!("{nom}{fin}")))
}
fn ecrit(p: &Path, d: Vec<u8>) -> std::io::Result<()> { if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; } std::fs::write(p, d) }
fn rate(e: std::io::Error) -> Suite { Suite::Rate([format!("Could not write the file: {e}"), format!("Impossible d'écrire le fichier : {e}")]) }

pub struct Atelier { pub commun: Arc<Commun>, pub etat: Etat, tx: Sender<Suite>, rx: Receiver<Suite>, en_route: usize, prets: Vec<Arc<Sample>>, cherche: bool, dernier: Option<PathBuf>, reste: f32 }

impl Atelier {
    pub fn nouveau(commun: Arc<Commun>) -> Atelier { let (tx, rx) = channel(); Atelier { commun, etat: Etat { fr: langue(), ..Default::default() }, tx, rx, en_route: 0, prets: vec![], cherche: false, dernier: None, reste: 0.0 } }
    pub fn dit(&mut self, en: &str, fr: &str) { self.etat.message = Some(if self.etat.fr { fr } else { en }.into()); self.etat.montre = false; self.reste = 5.0; }
    fn a_part(&mut self, f: impl FnOnce() -> Suite + Send + 'static) { self.en_route += 1; let tx = self.tx.clone(); std::thread::spawn(move || { let _ = tx.send(std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(Suite::Rate(["It did not work".into(), "Ça n'a pas marché".into()]))); }); }
    pub fn fichier(&mut self, p: PathBuf) { self.a_part(move || match fichier::lit(&p) { Ok(s) => Suite::Son(Box::new(s)), Err(e) => Suite::Rate(e.mots().map(Into::into)) }); }
    pub fn arrives(&mut self) -> Vec<Arc<Sample>> { std::mem::take(&mut self.prets) }
    pub fn cherche(&mut self) -> bool { std::mem::take(&mut self.cherche) }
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
            Fait::Exporte | Fait::Morceaux if self.en_route > 0 => {}
            Fait::Exporte | Fait::Morceaux if self.commun.projet().son.is_none() => self.dit("Open a sample first", "Ouvre d'abord un sample"),
            Fait::Exporte => {
                let c = self.commun.clone();
                self.a_part(move || { let p = libre(&nom(&c), ".wav"); ecrit(&p, en_wav(48_000, &rendu_boucle(&c, 48_000.0))).map_or_else(rate, |_| Suite::Ecrit(p)) });
            }
            Fait::Morceaux => {
                let c = self.commun.clone();
                self.a_part(move || {
                    let d = libre(&format!("{} chops", nom(&c)), "");
                    let fait = || -> std::io::Result<()> {
                        for (k, s) in rendu_morceaux(&c, 48_000.0).iter().enumerate() { ecrit(&d.join(format!("Chop {:02}.wav", k + 1)), en_wav(48_000, s))?; }
                        // la boucle en notes : la première coupe est sur la note 36
                        let p = c.projet();
                        let notes: Vec<_> = p.cases.iter().filter(|x| x.coupe != RIEN).map(|x| (x.de as f64 / 4.0, x.long as f64 / 4.0, PREMIERE + x.coupe)).collect();
                        ecrit(&d.join("Loop.mid"), en_midi(c.tempo(&p), &notes))
                    };
                    fait().map_or_else(rate, |_| Suite::Ecrit(d.clone()))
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
