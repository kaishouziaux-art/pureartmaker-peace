//! Le son : un sample, coupé en morceaux, rejoué dans le style, le tempo et la tonalité qu'on veut.
#[path = "../../../source/src/son/effets.rs"]
#[allow(dead_code)]
mod effets;
#[cfg(test)]
mod essais;
pub mod etire;
pub mod fft;
pub mod outils;
pub mod projet;
pub mod sample;
pub mod style;
pub mod usine;
/// Les effets viennent de Peace Melody : ils cherchent leurs outils sous ce nom.
mod voix { pub use super::outils::*; }

use crate::params::*;
use effets::{Chaleur, Salle, Sortie, Souvenir};
use etire::{Morceau, etire};
use outils::{coef, svf};
use projet::{PREMIERE, Projet};
use sample::Sample;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use style::{Coup, STYLES};

/// Tout ce qu'un clavier MIDI peut dire.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ev {
    Note { touche: u8, vel: f32, canal: u8, id: i32 },
    Fin { touche: u8, canal: u8, id: i32 },
    /// Joue un morceau une fois, en entier.
    Coupe(u8),
    /// Ce qui tourne : `ARRET`, `BOUCLE` ou `ORIGINAL`.
    Joue(u8),
    /// Molette de hauteur, de -1 à 1.
    Inflexion(f32),
    Molette(f32),
    Pression(f32),
    PressionTouche(u8, f32),
    Pedale(bool),
    Expression(f32),
    /// Un bouton rotatif du clavier : son numéro MIDI et sa position.
    Bouton(u8, f32),
    Reglage(u8, f32),
    /// Les molettes et la pédale reviennent à leur place.
    Repos,
    /// Relâche tout, en douceur.
    Silence,
    /// Plus aucune touche n'est enfoncée, dit le clavier : ce que la pédale tient continue.
    Leve,
    /// Coupe tout, effets compris.
    Arrete,
}

pub const ARRET: u8 = 0;
pub const BOUCLE: u8 = 1;
pub const ORIGINAL: u8 = 2;

/// Où en est la musique du logiciel : défile-t-elle, à quel tempo, et à quel temps.
#[derive(Clone, Copy)]
pub struct Hote { pub joue: bool, pub tempo: f64, pub temps: Option<f64> }

/// Les boutons du clavier, sans rien régler : 21 à 25, ceux que la plupart envoient, et ceux que la norme MIDI réserve.
pub const BOUTONS: [u8; 128] = {
    let mut b = [255; 128];
    (b[21], b[22], b[23], b[24], b[25]) = (SWING as u8, FILTRE as u8, COULEUR as u8, REFLET as u8, VOLUME as u8);
    (b[7], b[74], b[71], b[91]) = (VOLUME as u8, FILTRE as u8, COULEUR as u8, REFLET as u8);
    b
};
/// Le canal des morceaux joués à la souris : aucun clavier ne l'a.
const SOURIS: u8 = 200;
const TOURNE: u8 = 201;

/// Tout ce que le moteur lit, calculé d'avance.
pub struct Pret { pub projet: Arc<Projet>, pub morceau: Option<Arc<Morceau>>, pub bpm: f32, pub coups: Vec<Coup>, cle: Option<Cle> }
type Cle = (usize, u64, u32, u32, i32, usize, u32);

/// Ce que le son, l'image et l'hôte partagent.
pub struct Commun {
    pub p: Valeurs,
    pub touches: [AtomicU8; 128],
    projet: Mutex<Arc<Projet>>,
    version: AtomicU64,
    /// Ce qui est prêt à jouer, et son numéro : le moteur le prend quand il change.
    pret: Mutex<Arc<Pret>>,
    fait: AtomicU64,
    /// Le fil du son ne doit jamais rendre de mémoire : on garde tout jusqu'à ce qu'il ait fini.
    vieux: Mutex<(Vec<Arc<Pret>>, Vec<Arc<Morceau>>, Vec<Arc<Sample>>)>,
    /// Le tempo du logiciel de musique, zéro s'il n'y en a pas.
    tempo: AtomicU64,
    sr: AtomicU32,
    pub niveau: AtomicU32,
    /// Ce qui tourne, et où : en temps dans la boucle.
    pub mode: AtomicU8,
    ici: AtomicU32,
    /// Le morceau qu'on entend (255 : aucun), et où on est dans la partie, en temps.
    pub coupe: AtomicU8,
    lecture: AtomicU32,
    /// Le morceau lancé à la main, tant qu'il sonne.
    pub main: AtomicU8,
    hote_joue: AtomicBool,
    vivant: AtomicU64,
    debut: Instant,
    pub boutons: [AtomicU8; 128],
    ev: SyncSender<Ev>,
}
impl Commun {
    pub fn nouveau(projet: Projet, sr: f32) -> (Arc<Commun>, Receiver<Ev>) {
        let (ev, rx) = sync_channel(2048);
        let projet = Arc::new(projet);
        let pret = Arc::new(Pret { projet: projet.clone(), morceau: None, bpm: projet.bpm, coups: vec![], cle: None });
        (Arc::new(Commun {
            p: Valeurs::default(), touches: std::array::from_fn(|_| AtomicU8::new(0)), projet: Mutex::new(projet), version: AtomicU64::new(1), pret: Mutex::new(pret), fait: AtomicU64::new(0), vieux: Mutex::default(), tempo: AtomicU64::new(0), sr: AtomicU32::new(sr.to_bits()),
            niveau: AtomicU32::new(0), mode: AtomicU8::new(ARRET), ici: AtomicU32::new(0), coupe: AtomicU8::new(255), lecture: AtomicU32::new(0), main: AtomicU8::new(255), hote_joue: AtomicBool::new(false), vivant: AtomicU64::new(0), debut: Instant::now(), boutons: BOUTONS.map(AtomicU8::new), ev,
        }), rx)
    }
    pub fn envoie(&self, e: Ev) {
        let e = if let Ev::Bouton(cc, v) = e { match self.boutons[cc as usize & 127].load(Relaxed) { 255 => return, p => { self.p.ecrit(p as usize, v); Ev::Reglage(p, v) } } } else { e };
        let _ = self.ev.try_send(e);
    }
    pub fn regle(&self, p: usize, v: f32) { self.p.ecrit(p, v); }
    pub fn projet(&self) -> Arc<Projet> { self.projet.lock().unwrap_or_else(|e| e.into_inner()).clone() }
    pub fn change(&self, f: impl FnOnce(&mut Projet)) {
        let mut g = self.projet.lock().unwrap_or_else(|e| e.into_inner());
        let mut e = (**g).clone();
        f(&mut e);
        e.version = g.version + 1;
        *g = Arc::new(e);
        self.version.fetch_add(1, Relaxed);
    }
    /// Le tempo demandé : celui du logiciel de musique si on le suit.
    pub fn tempo(&self, p: &Projet) -> f32 { let t = f64::from_bits(self.tempo.load(Relaxed)); if p.suit && (20.0..=400.0).contains(&t) { t as f32 } else { p.bpm } }
    pub fn hote_tempo(&self) -> Option<f32> { let t = f64::from_bits(self.tempo.load(Relaxed)); (t > 0.0).then_some(t as f32) }
    pub fn pret(&self) -> Arc<Pret> { self.pret.lock().unwrap_or_else(|e| e.into_inner()).clone() }
    /// Étire et coupe si quelque chose a changé. Jamais depuis le fil du son.
    pub fn prepare(&self) -> bool {
        let v = self.version.load(Relaxed);
        let (p, avant, sr) = (self.projet(), self.pret(), f32::from_bits(self.sr.load(Relaxed)));
        let bpm = self.tempo(&p);
        let cle = p.son.as_ref().map(|s| (Arc::as_ptr(s) as usize, p.debut.to_bits(), p.bpm_son.to_bits(), bpm.to_bits(), p.demi, p.mesures, sr.to_bits()));
        if cle == avant.cle && self.fait.load(Relaxed) == v { return false; }
        let morceau = if cle == avant.cle { avant.morceau.clone() } else { p.son.as_ref().map(|s| {
            let temps = sr as f64 * 60.0 / bpm as f64;
            // un peu plus long que la partie : un morceau peut déborder
            let n = (temps * (p.longueur() as f64 + 2.0)) as usize;
            Arc::new(Morceau { son: etire(s, p.debut, n, p.temps() / temps, 2f64.powf(p.demi as f64 / 12.0), sr), temps })
        }) };
        let neuf = Arc::new(Pret { coups: style::coups(p.style, &p.cases, &p.coupes), morceau: morceau.clone(), bpm, cle, projet: p.clone() });
        if let Ok(mut w) = self.vieux.lock() {
            w.0.push(neuf.clone());
            if let Some(m) = morceau { w.1.push(m); }
            if let Some(s) = &p.son { w.2.push(s.clone()); }
        }
        *self.pret.lock().unwrap_or_else(|e| e.into_inner()) = neuf;
        self.fait.store(v, Relaxed);
        drop(avant);
        true
    }
    /// Jette ce que plus personne n'utilise.
    pub fn balaie(&self) { if let Ok(mut v) = self.vieux.lock() { v.0.retain(|e| Arc::strong_count(e) > 1); v.1.retain(|e| Arc::strong_count(e) > 1); v.2.retain(|e| Arc::strong_count(e) > 1); } }
    /// Ce qu'on entend est bien ce qui est demandé.
    pub fn a_jour(&self) -> bool { let (p, q) = (self.projet(), self.pret()); p.son.is_none() || (self.fait.load(Relaxed) == self.version.load(Relaxed) && q.bpm == self.tempo(&p)) }
    pub fn volume(&self) -> f32 { f32::from_bits(self.niveau.load(Relaxed)) }
    pub fn ici(&self) -> f32 { f32::from_bits(self.ici.load(Relaxed)) }
    pub fn lecture(&self) -> f32 { f32::from_bits(self.lecture.load(Relaxed)) }
    /// Quelque chose sonne ou tourne : le bouton doit pouvoir l'arrêter.
    pub fn sonne(&self) -> bool { self.mode.load(Relaxed) != ARRET || self.main.load(Relaxed) != 255 }
    /// Le logiciel de musique n'appelle plus le moteur.
    pub fn dort(&self) -> bool { self.debut.elapsed().as_millis() as u64 > self.vivant.load(Relaxed) + 250 }
    pub fn hote_joue(&self) -> bool { self.hote_joue.load(Relaxed) && !self.dort() }
}

enum Source { Rien, Morceau(Arc<Morceau>), Brut(Arc<Sample>) }
/// Un bout de son en train de sonner.
struct Voix { s: Source, pos: f64, v: f64, /** Points avant de s'effacer. */ reste: f64, env: f32, finit: bool, force: f32, touche: u8, canal: u8, coupe: u8, tenue: bool }
impl Voix {
    fn rend(&mut self, o: &mut [[f32; 2]], plie: f64, sr: f32) {
        let (monte, baisse) = (1.0 / (0.0012 * sr), 1.0 / (0.005 * sr));
        let v = self.v * plie;
        for x in o {
            if self.reste <= 0.0 { self.finit = true; }
            self.env = if self.finit { self.env - baisse } else { (self.env + monte).min(1.0) };
            if self.env <= 0.0 { self.s = Source::Rien; return; }
            let (k, f) = (self.pos.floor(), (self.pos - self.pos.floor()) as f32);
            let k = k as isize;
            let lu = |k: isize| -> [f32; 2] { usize::try_from(k).ok().and_then(|k| match &self.s { Source::Morceau(m) => m.son.get(k).copied(), Source::Brut(s) => s.g.get(k).zip(s.d.get(k)).map(|(a, b)| [a * s.gain, b * s.gain]), Source::Rien => None }).unwrap_or([0.0; 2]) };
            let (b, g) = (lu(k), self.env * self.force);
            if f < 1e-6 { x[0] += b[0] * g; x[1] += b[1] * g; }
            else {
                let (a, c, d) = (lu(k - 1), lu(k + 1), lu(k + 2));
                for q in 0..2 { let (c1, c2, c3) = (0.5 * (c[q] - a[q]), a[q] - 2.5 * b[q] + 2.0 * c[q] - 0.5 * d[q], 0.5 * (d[q] - a[q]) + 1.5 * (b[q] - c[q])); x[q] += (((c3 * f + c2) * f + c1) * f + b[q]) * g; }
            }
            self.pos += v;
            self.reste -= v.abs();
        }
    }
    fn vit(&self) -> bool { !matches!(self.s, Source::Rien) }
}

pub struct Moteur {
    pub sr: f32,
    c: Arc<Commun>,
    rx: Receiver<Ev>,
    pret: Arc<Pret>,
    fait: u64,
    voix: Vec<Voix>,
    /// Où on est dans la boucle, en temps. Ailleurs au tour suivant, c'est un saut.
    ici: f64,
    saute: bool,
    /// Descend vite à zéro quand on arrête tout, effets compris.
    coupure: f32,
    eteint: bool,
    plie: f32,
    expression: f32,
    vol: f32,
    passe: [[[f32; 2]; 2]; 4],
    grain: ([f32; 2], f32),
    chaleur: Chaleur,
    bande: Souvenir,
    salle: Salle,
    sortie: Sortie,
    /// Arrêté pour de bon : plus rien à calculer avant le prochain son.
    muet: bool,
    /// La boucle tournait quand le logiciel s'est arrêté : elle repartira avec lui.
    arme: bool,
    /// Lancée par une note : elle part de son début, sans regarder où en est le logiciel.
    libre: bool,
    /// Le fil qui prépare les sons. Il finit avant le moteur : l'hôte peut alors décharger le plugin.
    fil: Option<(Arc<AtomicBool>, std::thread::JoinHandle<()>)>,
    sec: Vec<[f32; 2]>,
    mouille: Vec<[f32; 2]>,
}
const VOIX: usize = 24;
/// Longueur du plus grand morceau calculé d'un coup.
const BLOC: usize = 256;

impl Moteur {
    /// Le moteur, et à côté le fil qui lui prépare ses sons.
    pub fn nouveau(sr: f32) -> (Arc<Commun>, Moteur) {
        let (c, mut m) = Self::avec(sr, Projet::premier());
        let (w, fin) = (c.clone(), Arc::new(AtomicBool::new(false)));
        let f = fin.clone();
        m.fil = std::thread::Builder::new().name("PEACE chop".into()).spawn(move || while !f.load(Relaxed) { w.prepare(); w.balaie(); std::thread::sleep(Duration::from_millis(12)); }).ok().map(|t| (fin, t));
        (c, m)
    }
    pub fn avec(sr: f32, projet: Projet) -> (Arc<Commun>, Moteur) {
        let (c, rx) = Commun::nouveau(projet, sr);
        let m = Moteur {
            sr, pret: c.pret(), fait: 0, voix: (0..VOIX).map(|_| Voix { s: Source::Rien, pos: 0.0, v: 1.0, reste: 0.0, env: 0.0, finit: false, force: 1.0, touche: 0, canal: 0, coupe: 255, tenue: false }).collect(),
            ici: 0.0, saute: true, coupure: 1.0, eteint: false, plie: 0.0, expression: 1.0, vol: force(c.p.lit(VOLUME)), passe: Default::default(), grain: ([0.0; 2], 1.0), chaleur: Chaleur::default(), bande: Souvenir::nouveau(sr), salle: Salle::nouvelle(sr), sortie: Sortie::nouvelle(sr),
            muet: true, arme: false, libre: false, fil: None, sec: vec![[0.0; 2]; BLOC], mouille: vec![[0.0; 2]; BLOC], c: c.clone(), rx,
        };
        (c, m)
    }
    pub fn frequence(&mut self, sr: f32) {
        if sr == self.sr { return; }
        self.sr = sr;
        self.c.sr.store(sr.to_bits(), Relaxed);
        for v in &mut self.voix { v.s = Source::Rien; }
        self.neufs();
    }
    /// Des effets vides.
    fn neufs(&mut self) { (self.bande, self.salle, self.sortie, self.passe) = (Souvenir::nouveau(self.sr), Salle::nouvelle(self.sr), Sortie::nouvelle(self.sr), Default::default()); }
    /// Le logiciel de musique arrête ou redémarre le moteur.
    pub fn repart(&mut self) { for v in &mut self.voix { v.s = Source::Rien; } self.neufs(); self.suit(); self.dit(); }
    fn suit(&mut self) { let v = self.c.fait.load(Relaxed); if let Ok(p) = self.c.pret.try_lock() && !Arc::ptr_eq(&p, &self.pret) { self.pret = p.clone(); self.fait = v; } }
    /// Raconte à l'image ce qui sonne.
    fn dit(&self) {
        for (k, t) in self.c.touches.iter().enumerate() { t.store(self.voix.iter().any(|v| v.vit() && !v.finit && v.canal < SOURIS && v.touche as usize == k) as u8, Relaxed); }
        let vif = |f: &dyn Fn(&&Voix) -> bool| self.voix.iter().filter(|v| v.vit() && !v.finit).filter(|v| f(v)).last();
        self.c.main.store(vif(&|v| v.canal != TOURNE).map_or(255, |v| v.coupe), Relaxed);
        let v = vif(&|v| v.canal != TOURNE).or_else(|| vif(&|_| true));
        self.c.coupe.store(v.map_or(255, |v| v.coupe), Relaxed);
        let p = &self.pret.projet;
        self.c.lecture.store(v.map_or(0.0, |v| match &v.s { Source::Morceau(m) => v.pos / m.temps, Source::Brut(s) => (v.pos - p.debut) / s.temps(p.bpm_son), Source::Rien => 0.0 } as f32).to_bits(), Relaxed);
        self.c.ici.store((self.ici as f32).to_bits(), Relaxed);
    }

    fn lance(&mut self, v: Voix) {
        self.muet = false;
        // une seule voix par rôle : la nouvelle éteint l'ancienne sans claquer
        for x in self.voix.iter_mut().filter(|x| x.vit() && (x.canal == TOURNE) == (v.canal == TOURNE)) { x.finit = true; }
        let k = (0..VOIX).find(|k| !self.voix[*k].vit()).unwrap_or_else(|| (0..VOIX).min_by(|a, b| self.voix[*a].env.total_cmp(&self.voix[*b].env)).unwrap_or(0));
        self.voix[k] = v;
    }
    fn morceau(&mut self, k: usize, force: f32, touche: u8, canal: u8) {
        let (p, Some(m)) = (&self.pret.projet, &self.pret.morceau) else { return };
        let Some(a) = p.coupes.get(k) else { return };
        let v = Voix { pos: *a as f64 * m.temps, v: 1.0, reste: (p.fin(k) - a) as f64 * m.temps, s: Source::Morceau(m.clone()), env: 0.0, finit: false, force, touche, canal, coupe: k as u8, tenue: true };
        self.lance(v);
    }
    fn coup(&mut self, c: Coup, deja: f64) {
        let Some(m) = self.pret.morceau.clone() else { return };
        let t = m.temps;
        let v = 2f64.powf(c.haut as f64 / 12.0);
        let pos = if c.envers { c.ou + c.dure * v - deja } else { c.ou + deja * v } * t;
        let reste = (c.dure - deja) * t * v;
        // la suite exacte de ce qui sonne déjà : on ne recommence pas
        if !c.envers && c.haut == 0 && let Some(x) = self.voix.iter_mut().find(|x| x.canal == TOURNE && !x.finit && x.v == 1.0 && matches!(&x.s, Source::Morceau(n) if Arc::ptr_eq(n, &m)) && (x.pos - pos).abs() < 0.003 * self.sr as f64) { (x.reste, x.coupe) = (reste, c.coupe); return; }
        self.lance(Voix { pos: pos.round(), v: if c.envers { -v } else { v }, reste, s: Source::Morceau(m), env: 0.0, finit: false, force: 1.0, touche: 0, canal: TOURNE, coupe: c.coupe, tenue: true });
    }
    fn mode(&mut self, m: u8) {
        self.c.mode.store(m, Relaxed);
        (self.ici, self.saute, self.libre, self.arme) = (0.0, true, false, false);
        if m != ARRET { self.coupure = 1.0; self.eteint = false; for v in &mut self.voix { v.finit = true; } }
    }
    fn arrete(&mut self) { self.mode(ARRET); self.eteint = true; for v in &mut self.voix { v.finit = true; } }
    fn recoit(&mut self, e: Ev) {
        match e {
            Ev::Note { touche, vel, canal, .. } => {
                if self.eteint { self.eteint = false; self.coupure = 1.0; }
                let f = 0.25 + 0.75 * vel.clamp(0.0, 1.0);
                // la touche sous le premier morceau joue toute la boucle
                if touche == PREMIERE - 1 { self.mode(BOUCLE); self.libre = true; } else if touche >= PREMIERE { self.morceau((touche - PREMIERE) as usize, f, touche, canal); }
            }
            Ev::Fin { touche, canal, .. } => {
                if touche == PREMIERE - 1 { self.arrete(); }
                let coupe = cran(TENIR, self.c.p.lit(TENIR)) == 1;
                for v in self.voix.iter_mut().filter(|v| v.tenue && v.touche == touche && v.canal == canal) { v.tenue = false; if coupe { v.finit = true; } }
            }
            Ev::Coupe(k) => { if self.eteint { self.eteint = false; self.coupure = 1.0; } self.morceau(k as usize, 1.0, 0, SOURIS) }
            Ev::Joue(ARRET) | Ev::Silence | Ev::Arrete => self.arrete(),
            Ev::Joue(m) => self.mode(m),
            Ev::Inflexion(v) => self.plie = v * 2.0,
            Ev::Expression(v) => self.expression = v,
            Ev::Reglage(p, v) => self.c.p.ecrit(p as usize, v),
            Ev::Repos => (self.plie, self.expression) = (0.0, 1.0),
            Ev::Leve => for v in self.voix.iter_mut().filter(|v| v.canal < SOURIS) { v.finit = true; },
            Ev::Molette(_) | Ev::Pedale(_) | Ev::Pression(_) | Ev::PressionTouche(..) | Ev::Bouton(..) => {}
        }
    }

    /// Joue. `evs` : ce qui arrive pendant ce morceau, dans l'ordre.
    pub fn rend(&mut self, g: &mut [f32], d: &mut [f32], evs: &[(u32, Ev)], hote: Option<Hote>) {
        self.c.vivant.store(self.c.debut.elapsed().as_millis() as u64, Relaxed);
        let defile = hote.is_some_and(|h| h.joue);
        let avant = self.c.hote_joue.swap(defile, Relaxed);
        self.c.tempo.store(hote.map_or(0.0, |h| h.tempo).to_bits(), Relaxed);
        // le morceau du logiciel s'arrête : la boucle aussi
        if avant && !defile && self.c.mode.load(Relaxed) != ARRET { let a = self.c.mode.load(Relaxed) == BOUCLE && !self.libre; self.arrete(); self.arme = a; }
        if defile && !avant && std::mem::take(&mut self.arme) { self.mode(BOUCLE); }
        self.suit();
        while let Ok(e) = self.rx.try_recv() { self.recoit(e); }
        if let Some(Hote { joue: true, temps: Some(t), .. }) = hote && self.pret.projet.suit && !self.libre && self.c.mode.load(Relaxed) == BOUCLE {
            let t = t.rem_euclid(self.pret.projet.longueur() as f64);
            if (t - self.ici).abs() > 0.02 { (self.ici, self.saute) = (t, true); }
        }
        let (mut i, mut k) = (0, 0);
        while i < g.len() {
            while k < evs.len() && evs[k].0 as usize <= i { self.recoit(evs[k].1); k += 1; }
            let fin = evs.get(k).map_or(g.len(), |e| e.0 as usize).min(g.len()).min(i + BLOC);
            self.bloc(&mut g[i..fin], &mut d[i..fin]);
            i = fin;
        }
        for e in &evs[k..] { self.recoit(e.1); }
        self.dit();
    }

    /// Le prochain départ de la boucle avant `n` points : combien de points d'ici là.
    fn avance(&mut self, n: usize) -> usize {
        let (Some(m), long) = (self.pret.morceau.as_ref().map(|m| m.temps), self.pret.projet.longueur() as f64) else { return n };
        let retard = self.c.p.lit(SWING) as f64 * 0.15;
        let pret = self.pret.clone();
        let quand = |c: &Coup| c.quand + if c.faible { retard } else { 0.0 };
        if std::mem::take(&mut self.saute) {
            // on arrive au milieu : on reprend le morceau en cours là où il en serait
            if let Some(c) = pret.coups.iter().filter(|c| quand(c) < self.ici - 1e-6 && quand(c) + c.dure > self.ici + 0.01).last() { self.coup(*c, self.ici - quand(c)); }
        }
        let demi = 0.5 / m;
        for c in &pret.coups { if (quand(c) - self.ici).abs() < demi || (quand(c) - self.ici + long).abs() < demi { self.coup(*c, 0.0); } }
        // jusqu'au prochain départ, ou jusqu'au bout de la boucle
        let suite = pret.coups.iter().map(quand).filter(|q| *q > self.ici + demi).fold(long, f64::min);
        let pas = (((suite - self.ici) * m).round().max(1.0) as usize).min(n);
        self.ici += pas as f64 / m;
        if self.ici >= long - demi { self.ici = (self.ici - long).max(0.0); }
        pas
    }

    fn bloc(&mut self, g: &mut [f32], d: &mut [f32]) {
        let (n, c) = (g.len(), self.c.clone());
        let (p, dt) = (&c.p, n as f32 / self.sr);
        let mut s = std::mem::take(&mut self.sec);
        s[..n].fill([0.0; 2]);
        let plie = 2f64.powf(self.plie as f64 / 12.0);
        let mode = c.mode.load(Relaxed);
        if mode == ORIGINAL && !self.voix.iter().any(|v| v.canal == TOURNE && v.vit() && !v.finit) && let Some(x) = self.pret.projet.son.clone() {
            let p = self.pret.projet.clone();
            self.lance(Voix { pos: p.debut, v: x.sr as f64 / self.sr as f64, reste: p.temps() * p.longueur() as f64, s: Source::Brut(x), env: 0.0, finit: false, force: 1.0, touche: 0, canal: TOURNE, coupe: 255, tenue: true });
        }
        let debut = self.ici;
        if self.muet && mode == ARRET { self.sec = s; g.fill(0.0); d.fill(0.0); c.niveau.store((c.volume() * 0.8).to_bits(), Relaxed); return; }
        let mut i = 0;
        while i < n {
            let pas = if mode == BOUCLE { self.avance(n - i) } else { n - i };
            for v in self.voix.iter_mut().filter(|v| v.vit()) { v.rend(&mut s[i..i + pas], plie, self.sr); }
            i += pas;
        }
        // l'original s'écoute sans rien dessus
        let (k, style) = (if mode == ORIGINAL { 0.0 } else { p.lit(COULEUR) }, &STYLES[self.pret.projet.style].couleur);
        let s2 = &mut s[..n];
        let vers = |a: f32, b: f32| a * (b / a).powf(k);
        let (fb, fh) = filtre(p.lit(FILTRE));
        for (q, (f, haut, r)) in [(vers(20_000.0, style.bas), false, 0.7), (vers(10.0, style.haut), true, 0.7), (fb, false, 1.1), (fh, true, 1.1)].into_iter().enumerate() {
            if (!haut && f > 17_500.0) || (haut && f < 11.0) { continue; }
            let a = coef(f, r, self.sr);
            for x in s2.iter_mut() { for z in 0..2 { let (b, m) = svf(&mut self.passe[q][z], x[z], a); x[z] = if haut { x[z] - m / r - b } else { b }; } }
        }
        let grain = style.grain * k;
        if grain > 0.01 {
            // moins de points par seconde, et moins de crans
            let (pas, crans) = ((34_000.0 * (1.0 - 0.72 * grain) / self.sr).min(1.0), 2f32.powf(13.0 - 6.5 * grain));
            for x in s2.iter_mut() { self.grain.1 += pas; if self.grain.1 >= 1.0 { self.grain.1 -= 1.0; self.grain.0 = x.map(|v| (v * crans).round() / crans); } *x = self.grain.0; }
        }
        self.chaleur.traite(s2, style.chaud * k);
        let souffle = if c.sonne() { 0.5 } else { 0.0 };
        self.bande.traite(s2, style.bande * k, souffle);
        if style.pompe * k > 0.0 && mode == BOUCLE && let Some(m) = &self.pret.morceau {
            // le son s'écarte à chaque temps, comme sous un kick
            for (i, x) in s2.iter_mut().enumerate() { let t = ((debut + i as f64 / m.temps).fract()) as f32; let v = 1.0 - style.pompe * k * 0.85 * (1.0 - t / 0.55).clamp(0.0, 1.0).powi(2) * (t * 60.0).min(1.0); *x = x.map(|x| x * v); }
        }
        let eau = (p.lit(REFLET) + style.salle * k * 0.6).min(1.0);
        let m = &mut self.mouille[..n];
        self.salle.traite(s2, m, 1.15, 1.2 + 4.0 * eau, 6000.0, 18.0, 0.0);
        let but = force(p.lit(VOLUME)) * self.expression.powf(1.4);
        let mut haut = 0.0f32;
        for (x, m) in s2.iter_mut().zip(m) { self.vol += (but - self.vol) * (1.0 / (0.01 * self.sr)).min(1.0); for c in 0..2 { x[c] = (x[c] + m[c] * eau * eau * 1.5) * self.vol; } }
        self.sortie.traite(s2);
        let baisse = 1.0 / (0.012 * self.sr);
        for (k, x) in s2.iter().enumerate() { if self.eteint { self.coupure = (self.coupure - baisse).max(0.0); } (g[k], d[k]) = (x[0] * self.coupure, x[1] * self.coupure); haut = haut.max(g[k].abs()).max(d[k].abs()); }
        if self.eteint && self.coupure == 0.0 { for v in &mut self.voix { v.s = Source::Rien; } self.salle.vide(); self.bande.vide(); (self.sortie, self.passe, self.grain) = (Sortie::nouvelle(self.sr), Default::default(), ([0.0; 2], 1.0)); (self.eteint, self.coupure, self.muet) = (false, 1.0, true); }
        self.sec = s;
        let v = c.volume();
        c.niveau.store((if haut > v { haut } else { v + (haut - v) * (dt / 0.12).min(1.0) }).to_bits(), Relaxed);
    }
}

impl Drop for Moteur { fn drop(&mut self) { if let Some((fin, t)) = self.fil.take() { fin.store(true, Relaxed); let _ = t.join(); } } }

/// Le moteur, à part, avec une copie du projet : pour écrire des fichiers.
fn a_part(c: &Commun, sr: f32) -> (Arc<Commun>, Moteur) {
    let mut p = (*c.projet()).clone();
    (p.bpm, p.suit) = (c.tempo(&p), false);
    let (n, m) = Moteur::avec(sr, p);
    for i in (0..N).filter(|i| garde(*i)) { n.p.ecrit(i, c.p.lit(i)); }
    n.prepare();
    (n, m)
}
fn tourne(m: &mut Moteur, n: usize, e: Option<Ev>) -> Vec<[f32; 2]> {
    let (mut o, mut e) = (Vec::with_capacity(n), e);
    while o.len() < n {
        let t = (n - o.len()).min(BLOC);
        let (mut g, mut d) = (vec![0.0; t], vec![0.0; t]);
        m.rend(&mut g, &mut d, &e.take().map(|e| (0, e)).into_iter().collect::<Vec<_>>(), None);
        o.extend(g.into_iter().zip(d).map(|(a, b)| [a, b]));
    }
    o
}
/// La boucle, prête à tourner sans couture : le deuxième tour, avec ce qui résonne encore du premier.
pub fn rendu_boucle(c: &Commun, sr: f32) -> Vec<[f32; 2]> {
    let (n, mut m) = a_part(c, sr);
    let long = n.pret().morceau.as_ref().map_or(0, |x| (x.temps * n.projet().longueur() as f64).round() as usize);
    tourne(&mut m, long, Some(Ev::Joue(BOUCLE)));
    tourne(&mut m, long, None)
}
/// Chaque morceau, avec la couleur du style.
pub fn rendu_morceaux(c: &Commun, sr: f32) -> Vec<Vec<[f32; 2]>> {
    let (n, mut m) = a_part(c, sr);
    let (p, Some(t)) = (n.projet(), n.pret().morceau.as_ref().map(|x| x.temps)) else { return vec![] };
    (0..p.coupes.len()).map(|k| {
        let sec = ((p.fin(k) - p.coupes[k]) as f64 * t) as usize;
        let mut o = tourne(&mut m, sec + (sr * 4.0) as usize, Some(Ev::Coupe(k as u8)));
        m.repart();
        // on garde la queue, pas le silence
        let fin = o.iter().rposition(|x| x[0].abs().max(x[1].abs()) > 4e-4).unwrap_or(0).max(sec.min(o.len()) * 9 / 10) + 1;
        o.truncate(fin);
        let f = ((sr * 0.004) as usize).min(fin);
        for (k, x) in o[fin - f..].iter_mut().enumerate() { let v = 1.0 - k as f32 / f as f32; *x = x.map(|x| x * v); }
        o
    }).collect()
}
