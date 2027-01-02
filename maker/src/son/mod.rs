//! Le son : des échantillons sur un étang, et une goutte qui les fond en un seul.
pub mod echantillon;
#[path = "../../../source/src/son/effets.rs"]
#[allow(dead_code)]
mod effets;
#[cfg(test)]
mod essais;
pub mod etang;
pub mod fft;
pub mod fonte;
pub mod usine;
pub mod voix;

use crate::params::*;
use effets::{Salle, Sortie};
use etang::{Etang, PLACES, Point};
use fonte::{Parts, Plan};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use voix::{Jeu, Voix};

/// Tout ce qu'un clavier MIDI peut dire.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ev {
    Note { touche: u8, vel: f32, canal: u8, id: i32 },
    Fin { touche: u8, canal: u8, id: i32 },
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

/// La musique du logiciel défile-t-elle ?
#[derive(Clone, Copy)]
pub struct Hote { pub joue: bool }

/// Les boutons du clavier, sans rien régler : 21 à 27, ceux que la plupart envoient, et ceux que la norme MIDI réserve.
pub const BOUTONS: [u8; 128] = {
    let mut b = [255; 128];
    (b[21], b[22], b[23], b[24], b[25], b[26], b[27]) = (X as u8, Y as u8, DUREE as u8, ATTAQUE as u8, RELACHE as u8, REFLET as u8, VOLUME as u8);
    (b[7], b[71], b[72], b[73], b[74], b[91]) = (VOLUME as u8, Y as u8, RELACHE as u8, ATTAQUE as u8, X as u8, REFLET as u8);
    b
};
const VOIX: usize = 10;

/// Ce que le son, l'image et l'hôte partagent.
pub struct Commun {
    pub p: Valeurs,
    pub touches: [AtomicU8; 128],
    /// Ce qui est sur l'eau. Le son en prend une copie légère quand `version` change.
    etang: Mutex<Arc<Etang>>,
    version: AtomicU64,
    /// Les vieux étangs : le fil du son ne doit jamais rendre de mémoire, l'image s'en charge.
    vieux: Mutex<Vec<Arc<Etang>>>,
    /// Le volume, et où est la goutte de la dernière note, pour l'image.
    pub niveau: AtomicU32,
    pub goutte: [AtomicU32; 2],
    /// Notes jouées depuis le début, et la force de la dernière.
    pub notes: AtomicU32,
    pub frappe: AtomicU32,
    pub joue: AtomicBool,
    hote_joue: AtomicBool,
    vivant: AtomicU64,
    debut: Instant,
    pub boutons: [AtomicU8; 128],
    ev: SyncSender<Ev>,
}
impl Commun {
    pub fn nouveau(etang: Etang) -> (Arc<Commun>, Receiver<Ev>) {
        let (ev, rx) = sync_channel(2048);
        (Arc::new(Commun {
            p: Valeurs::default(), touches: std::array::from_fn(|_| AtomicU8::new(0)), etang: Mutex::new(Arc::new(etang)), version: AtomicU64::new(1), vieux: Mutex::default(), niveau: AtomicU32::new(0), goutte: [0.5f32, 0.5].map(|v| AtomicU32::new(v.to_bits())),
            notes: AtomicU32::new(0), frappe: AtomicU32::new(0), joue: AtomicBool::new(false), hote_joue: AtomicBool::new(false), vivant: AtomicU64::new(0), debut: Instant::now(), boutons: BOUTONS.map(AtomicU8::new), ev,
        }), rx)
    }
    pub fn envoie(&self, e: Ev) {
        let e = if let Ev::Bouton(cc, v) = e { match self.boutons[cc as usize & 127].load(Relaxed) { 255 => return, p => { self.p.ecrit(p as usize, v); Ev::Reglage(p, v) } } } else { e };
        let _ = self.ev.try_send(e);
    }
    pub fn regle(&self, p: usize, v: f32) { self.p.ecrit(p, v); }
    pub fn etang(&self) -> Arc<Etang> { self.etang.lock().unwrap_or_else(|e| e.into_inner()).clone() }
    /// Change ce qui est sur l'eau.
    pub fn change(&self, f: impl FnOnce(&mut Etang)) {
        let mut g = self.etang.lock().unwrap_or_else(|e| e.into_inner());
        let mut e = (**g).clone();
        f(&mut e);
        e.version += 1;
        let avant = std::mem::replace(&mut *g, Arc::new(e));
        self.version.fetch_add(1, Relaxed);
        drop(g);
        if let Ok(mut v) = self.vieux.lock() { v.push(avant); v.retain(|e| Arc::strong_count(e) > 1); }
    }
    /// Jette ce que plus personne n'utilise.
    pub fn balaie(&self) { if let Ok(mut v) = self.vieux.lock() { v.retain(|e| Arc::strong_count(e) > 1); } }
    pub fn volume(&self) -> f32 { f32::from_bits(self.niveau.load(Relaxed)) }
    pub fn place(&self) -> Point { [0, 1].map(|k| f32::from_bits(self.goutte[k].load(Relaxed))) }
    /// Le logiciel de musique n'appelle plus le moteur.
    pub fn dort(&self) -> bool { self.debut.elapsed().as_millis() as u64 > self.vivant.load(Relaxed) + 250 }
    pub fn hote_joue(&self) -> bool { self.hote_joue.load(Relaxed) && !self.dort() }
}

pub struct Moteur {
    pub sr: f32,
    c: Arc<Commun>,
    rx: Receiver<Ev>,
    plan: Plan,
    voix: Vec<Voix>,
    etang: Arc<Etang>,
    version: u64,
    sons: [Option<Arc<echantillon::Echantillon>>; PLACES],
    /// Où est la goutte : elle glisse vers la main sans saut.
    pos: Point,
    plie: f32,
    molette: f32,
    vibre: f32,
    expression: f32,
    pedale: bool,
    vol: f32,
    salle: Salle,
    sortie: Sortie,
    sec: Vec<[f32; 2]>,
    mouille: Vec<[f32; 2]>,
    /// Ne garde que le son lui-même : ni réverbe, ni volume, ni garde-fou.
    pub nu: bool,
}
/// Longueur du plus grand morceau calculé d'un coup.
const BLOC: usize = 256;

impl Moteur {
    pub fn nouveau(sr: f32) -> (Arc<Commun>, Moteur) { Self::avec(sr, Etang::premier()) }
    pub fn avec(sr: f32, etang: Etang) -> (Arc<Commun>, Moteur) {
        let (c, rx) = Commun::nouveau(etang);
        let plan = Plan::nouveau(sr);
        let m = Moteur {
            sr, voix: (0..VOIX).map(|_| Voix::nouvelle(&plan)).collect(), plan, etang: Default::default(), version: 0, sons: Default::default(), pos: [0.5; 2], plie: 0.0, molette: 0.0, vibre: 0.0, expression: 1.0, pedale: false, vol: 0.0,
            salle: Salle::nouvelle(sr), sortie: Sortie::nouvelle(sr), sec: vec![[0.0; 2]; BLOC], mouille: vec![[0.0; 2]; BLOC], nu: false, c: c.clone(), rx,
        };
        (c, m)
    }
    pub fn frequence(&mut self, sr: f32) {
        if sr == self.sr { return; }
        (self.sr, self.plan) = (sr, Plan::nouveau(sr));
        self.voix = (0..VOIX).map(|_| Voix::nouvelle(&self.plan)).collect();
        (self.salle, self.sortie) = (Salle::nouvelle(sr), Sortie::nouvelle(sr));
    }
    /// Le logiciel de musique arrête ou redémarre le moteur.
    pub fn repart(&mut self) { for v in &mut self.voix { v.active = false; } (self.salle, self.pedale) = (Salle::nouvelle(self.sr), false); self.dit_touches(); self.suit_etang(); self.pos = [self.c.p.lit(X), self.c.p.lit(Y)]; }
    fn dit_touches(&self) { for (k, t) in self.c.touches.iter().enumerate() { t.store(self.voix.iter().filter(|v| v.active && v.tenue && v.touche as usize == k).map(|v| (v.vel * 127.0) as u8).max().unwrap_or(0), Relaxed); } }

    fn suit_etang(&mut self) {
        let v = self.c.version.load(Relaxed);
        if v != self.version && let Ok(e) = self.c.etang.try_lock() {
            self.version = v;
            self.etang = e.clone();
            for (s, f) in self.sons.iter_mut().zip(&self.etang.feuilles) { *s = f.as_ref().map(|f| f.son.clone()); }
        }
    }
    fn recoit(&mut self, e: Ev) {
        match e {
            Ev::Note { touche, vel, canal, id } => {
                for v in self.voix.iter_mut().filter(|v| v.active && v.touche == touche && v.canal == canal && v.force()) { (v.tenue, v.pedale) = (false, false); }
                // une place libre, sinon la note relâchée la plus faible, sinon la plus vieille
                let k = (0..VOIX).min_by(|&a, &b| { let c = |k: usize| { let v = &self.voix[k]; if !v.active { -2.0 } else if !v.force() { v.volume() - 1.0 } else { 1.0 + 1.0 / (1.0 + v.age as f32) } }; c(a).total_cmp(&c(b)) }).unwrap_or(0);
                self.voix[k].demarre(&self.plan, touche, vel.clamp(0.0, 1.0).powf(1.3) * 0.94 + 0.06, canal, id);
                self.c.notes.fetch_add(1, Relaxed);
                self.c.frappe.store(vel.to_bits(), Relaxed);
            }
            Ev::Fin { touche, canal, id } => for v in self.voix.iter_mut().filter(|v| v.tenue && v.touche == touche && v.canal == canal && (id == -1 || v.id == -1 || v.id == id)) { v.tenue = false; v.pedale = self.pedale; },
            Ev::Inflexion(v) => self.plie = v * 2.0,
            Ev::Molette(v) => self.molette = v,
            Ev::Pedale(p) => { self.pedale = p; if !p { for v in &mut self.voix { v.pedale = false; } } }
            Ev::Expression(v) => self.expression = v,
            Ev::Reglage(p, v) => self.c.p.ecrit(p as usize, v),
            Ev::Repos => { (self.plie, self.molette, self.expression) = (0.0, 0.0, 1.0); self.recoit(Ev::Pedale(false)); }
            Ev::Silence => for v in &mut self.voix { (v.tenue, v.pedale) = (false, false); },
            Ev::Leve => for v in self.voix.iter_mut().filter(|v| v.tenue) { v.tenue = false; v.pedale = self.pedale; },
            Ev::Arrete => { for v in &mut self.voix { v.active = false; } self.salle = Salle::nouvelle(self.sr); }
            Ev::Pression(_) | Ev::PressionTouche(..) | Ev::Bouton(..) => {}
        }
    }

    /// Joue. `evs` : ce qui arrive pendant ce morceau, dans l'ordre.
    pub fn rend(&mut self, g: &mut [f32], d: &mut [f32], evs: &[(u32, Ev)], hote: Option<Hote>) {
        self.c.vivant.store(self.c.debut.elapsed().as_millis() as u64, Relaxed);
        self.c.hote_joue.store(hote.is_some_and(|h| h.joue), Relaxed);
        self.suit_etang();
        while let Ok(e) = self.rx.try_recv() { self.recoit(e); }
        let (mut i, mut k) = (0, 0);
        while i < g.len() {
            while k < evs.len() && evs[k].0 as usize <= i { self.recoit(evs[k].1); k += 1; }
            let fin = evs.get(k).map_or(g.len(), |e| e.0 as usize).min(g.len()).min(i + BLOC);
            self.bloc(&mut g[i..fin], &mut d[i..fin]);
            i = fin;
        }
        for e in &evs[k..] { self.recoit(e.1); }
        self.dit_touches();
    }

    /// Où une note en est sur le chemin, de 0 à 1.
    fn chemin(tour: usize, x: f32) -> f32 { match tour { 0 => x.min(1.0), 1 => 1.0 - (x % 2.0 - 1.0).abs(), _ => x.fract() } }

    fn bloc(&mut self, g: &mut [f32], d: &mut [f32]) {
        let (n, p, dt) = (g.len(), &self.c.p, g.len() as f32 / self.sr);
        let main = [p.lit(X), p.lit(Y)];
        let suit = 1.0 - (-dt / 0.015).exp();
        for c in 0..2 { self.pos[c] += (main[c] - self.pos[c]) * suit; }
        let (chemin, duree, tour) = (cran(CHEMIN, p.lit(CHEMIN)) == 1 && self.etang.chemin.len() > 1, secondes(DUREE, p.lit(DUREE)), cran(TOUR, p.lit(TOUR)));
        self.vibre = (self.vibre + dt * 5.3).fract();
        let plie = self.plie + self.molette * 0.45 * (self.vibre * std::f32::consts::TAU).sin();
        let ici: Parts = self.etang.parts(self.pos);
        let s = &mut self.sec[..n];
        s.fill([0.0; 2]);
        let mut derniere = (u64::MAX, self.pos);
        for v in self.voix.iter_mut().filter(|v| v.active) {
            let (pos, parts) = if chemin { let q = self.etang.sur_le_chemin(Self::chemin(tour, v.chemin / duree)); (q, self.etang.parts(q)) } else { (self.pos, ici) };
            if v.age < derniere.0 { derniere = (v.age, pos); }
            v.rend(&self.plan, self.sr, &Jeu { sons: &self.sons, parts, plie, tient: cran(TENIR, p.lit(TENIR)) == 1, attaque: secondes(ATTAQUE, p.lit(ATTAQUE)), relache: secondes(RELACHE, p.lit(RELACHE)) }, s);
            v.chemin += dt;
        }
        for (c, x) in self.c.goutte.iter().zip(derniere.1) { c.store(x.to_bits(), Relaxed); }
        self.c.joue.store(derniere.0 != u64::MAX, Relaxed);
        if !self.nu {
            let eau = p.lit(REFLET);
            let m = &mut self.mouille[..n];
            self.salle.traite(s, m, 1.15, 1.2 + 4.5 * eau, 6500.0, 18.0, 0.0);
            let but = force(p.lit(VOLUME)) * self.expression.powf(1.4);
            for (x, m) in s.iter_mut().zip(m) {
                self.vol += (but - self.vol) * (1.0 / (0.01 * self.sr)).min(1.0);
                for c in 0..2 { x[c] = (x[c] + m[c] * eau * eau * 1.6) * self.vol; }
            }
            self.sortie.traite(s);
        }
        let mut haut = 0.0f32;
        for (k, x) in s.iter().enumerate() { (g[k], d[k]) = (x[0], x[1]); haut = haut.max(x[0].abs()).max(x[1].abs()); }
        let v = self.c.volume();
        self.c.niveau.store((if haut > v { haut } else { v + (haut - v) * (dt / 0.12).min(1.0) }).to_bits(), Relaxed);
    }
}

/// Joue une note toute seule, aussi vite que possible : pour l'exporter, ou pour en faire un nouveau son (`nu`).
pub fn rendu(c: &Commun, touche: u8, sr: f32, nu: bool) -> Vec<[f32; 2]> {
    let e = (*c.etang()).clone();
    let (chemin, duree) = (cran(CHEMIN, c.p.lit(CHEMIN)) == 1 && e.chemin.len() > 1, secondes(DUREE, c.p.lit(DUREE)));
    // sans chemin, le son dure ce qu'il dure
    let tient = if chemin { duree * if cran(TOUR, c.p.lit(TOUR)) == 1 { 2.0 } else { 1.0 } } else {
        e.parts([c.p.lit(X), c.p.lit(Y)]).iter().filter_map(|(k, w)| { let s = &e.feuilles.get(*k)?.as_ref()?.son; Some(w * s.duree() / 2f32.powf((touche as f32 - s.note) / 12.0)) }).sum()
    };
    let (n, mut m) = Moteur::avec(sr, e);
    for i in (0..N).filter(|i| garde(*i)) { n.p.ecrit(i, c.p.lit(i)); }
    if !chemin { n.p.ecrit(TENIR, 0.0); }
    m.nu = nu;
    m.repart();
    m.vol = force(c.p.lit(VOLUME));
    let (bloc, mut o) = (512, Vec::new());
    let (mut g, mut d) = (vec![0.0; bloc], vec![0.0; bloc]);
    let (tenu, max) = ((tient * sr) as usize / bloc + 1, (echantillon::DUREE_MAX.max(tient + 8.0) * sr) as usize / bloc);
    for k in 0..max {
        let evs = if k == 0 { vec![(0, Ev::Note { touche, vel: 1.0, canal: 0, id: -1 })] } else if k == tenu { vec![(0, Ev::Fin { touche, canal: 0, id: -1 })] } else { vec![] };
        m.rend(&mut g, &mut d, &evs, None);
        o.extend(g.iter().zip(&d).map(|(a, b)| [*a, *b]));
        if k > tenu && !n.joue.load(Relaxed) && n.volume() < 2e-4 { break; }
    }
    // rien ne doit claquer à la fin
    let l = o.len();
    let f = ((sr * 0.01) as usize).min(l);
    for (k, x) in o[l - f..].iter_mut().enumerate() { let v = 1.0 - k as f32 / f as f32; *x = x.map(|x| x * v); }
    o
}
