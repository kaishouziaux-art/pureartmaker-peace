//! Le moteur : il reçoit des notes, joue l'instrument du lieu, réveille la forêt et rend du son stéréo.
//! Rien n'est alloué et rien n'attend pendant le rendu.
pub mod effets;
pub mod lieux;
pub mod nature;
pub mod tables;
pub mod voix;

use crate::params::{self, *};
use effets::Effets;
use lieux::LIEUX;
use nature::Nature;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tables::Tables;
use voix::{BLOC, Etape, Reglages, Voix, coef, svf};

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
    /// Un réglage de la liste change : pour rejouer un enregistrement à l'identique.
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

/// Ce qui se passe vraiment (après accords et arpège) : pour l'image, l'enregistrement et l'export MIDI.
#[derive(Clone, Copy, Debug)]
pub enum Quoi { Note(u8, f32), Fin(u8), Goutte(f32, f32), Oiseau(f32, f32), Entree(Ev) }
#[derive(Clone, Copy, Debug)]
pub struct Vu { pub quand: u64, pub quoi: Quoi }

/// Morceau à jouer tout seul : le bouton Écouter, une prise ou un fichier MIDI. Tout y est compté en temps, pour suivre le tempo.
pub struct Morceau { pub notes: Vec<(f64, Ev)>, pub duree: f64, pub boucle: bool, /** Ses notes passent par les accords, comme celles d'un clavier. */ pub brut: bool }

/// Position dans le projet de l'hôte, en noires.
#[derive(Clone, Copy)]
pub struct Hote { pub tempo: f64, pub joue: bool, pub temps: f64 }

/// Les boutons 21 à 29 tournent les neuf brins d'herbe : ce sont ceux que les claviers envoient sans rien régler.
/// Les autres sont ceux que la norme MIDI réserve à l'attaque, au filtre, au vibrato…
pub const BOUTONS: [u8; 128] = {
    let (mut b, mut k) = ([255; 128], 0);
    while k < 9 { b[21 + k] = (LUMIERE + k) as u8; k += 1; }
    (b[5], b[71], b[72], b[73], b[74], b[75], b[77]) = (GLISSE as u8, RESONANCE as u8, RELACHE as u8, ATTAQUE as u8, LUMIERE as u8, DECLIN as u8, VIBRATO as u8);
    b
};

/// Ce que le son, l'image et l'hôte partagent.
pub struct Commun {
    pub p: Valeurs,
    pub touches: [AtomicU8; 128],
    /// Volume, graves, rafale de vent, forêt éveillée.
    pub niveaux: [AtomicU32; 4],
    /// Position en temps, pour que l'image suive le tempo.
    pub temps: AtomicU32,
    pub tempo: AtomicU32,
    hote_joue: AtomicBool,
    /// Quand le moteur a tourné pour la dernière fois, en millièmes de seconde depuis `debut`.
    vivant: AtomicU64,
    debut: Instant,
    /// À quel réglage chaque bouton du clavier est lié (255 : aucun), et le réglage qui attend le sien.
    pub boutons: [AtomicU8; 128],
    pub apprend: AtomicU8,
    /// Une main vient de régler une ambiance : la forêt se réveille un instant, même si rien ne joue.
    pub eveille: AtomicBool,
    ev: SyncSender<Ev>,
    pub vus: Mutex<Receiver<Vu>>,
    morceau: Mutex<Option<Arc<Morceau>>>,
    tour: AtomicU32,
    /// Échantillons par seconde.
    pub sr: AtomicU32,
    /// Le morceau en cours est fini (hors boucle).
    pub fini: AtomicU32,
    /// Un bit par réglage repris à la main depuis que le morceau est ouvert : le morceau n'y touche plus.
    pub mains: AtomicU64,
    /// Les mêmes, depuis le dernier tour du moteur : un hôte qui dormait va encore les répéter.
    frais: AtomicU64,
    /// Le clavier dit que son glissé est allumé (CC 65). Beaucoup n'en disent rien.
    porte: AtomicBool,
}

impl Commun {
    /// Rend aussi le bout qui reçoit les notes et celui qui raconte à l'image ce qui se joue.
    pub fn nouveau(sr: f32) -> (Arc<Commun>, Receiver<Ev>, SyncSender<Vu>) {
        let (ev, rx) = sync_channel(2048);
        let (tv, vus) = sync_channel(4096);
        let commun = Arc::new(Commun {
            p: Valeurs::default(), touches: std::array::from_fn(|_| AtomicU8::new(0)), niveaux: Default::default(), temps: AtomicU32::new(0), tempo: AtomicU32::new(120f32.to_bits()),
            hote_joue: AtomicBool::new(false), vivant: AtomicU64::new(0), debut: Instant::now(), boutons: BOUTONS.map(AtomicU8::new), apprend: AtomicU8::new(255), eveille: AtomicBool::new(false), ev, vus: Mutex::new(vus), morceau: Mutex::new(None), tour: AtomicU32::new(0), fini: AtomicU32::new(0), mains: AtomicU64::new(0), frais: AtomicU64::new(0), porte: AtomicBool::new(true), sr: AtomicU32::new(sr.to_bits()),
        });
        (commun, rx, tv)
    }
    pub fn envoie(&self, e: Ev) {
        let e = if let Ev::Bouton(cc, v) = e {
            if cc == 65 { self.porte.store(v >= 0.5, Relaxed); }
            let (b, p) = (&self.boutons[cc as usize & 127], self.apprend.swap(255, Relaxed));
            if p != 255 { for b in &self.boutons { let _ = b.compare_exchange(p, 255, Relaxed, Relaxed); } b.store(p, Relaxed); }
            match b.load(Relaxed) {
                255 => return,
                // des claviers envoient sans cesse la durée du glissé, même quand ils l'ont éteint
                p if cc == 5 && p as usize == GLISSE && !self.porte.load(Relaxed) => return,
                p => { self.mains.fetch_or(1 << p, Relaxed); Ev::Reglage(p, v) }
            }
        } else { e };
        let _ = self.ev.try_send(e);
    }
    /// Un réglage change : l'écran le voit tout de suite, le son au prochain bloc.
    pub fn regle(&self, p: usize, v: f32) { self.p.ecrit(p, v); self.envoie(Ev::Reglage(p as u8, v)); }
    pub fn joue(&self, m: Option<Arc<Morceau>>) { *self.morceau.lock().unwrap() = m; self.fini.store(0, Relaxed); self.tour.fetch_add(1, Relaxed); }
    pub fn niveau(&self, i: usize) -> f32 { f32::from_bits(self.niveaux[i].load(Relaxed)) }
    /// Le logiciel de musique n'appelle plus le moteur : il est à l'arrêt, ou il économise le processeur.
    pub fn dort(&self) -> bool { self.debut.elapsed().as_millis() as u64 > self.vivant.load(Relaxed) + 250 }
    /// La musique du projet défile. Un hôte qui dort n'a pas pu dire qu'elle s'arrêtait.
    pub fn hote_joue(&self) -> bool { self.hote_joue.load(Relaxed) && !self.dort() }
    /// La main tourne un réglage : elle le reprend au morceau et à l'automatisation.
    pub fn tourne(&self, p: usize, v: f32) { self.p.ecrit(p, v); for m in [&self.mains, &self.frais] { m.fetch_or(1 << p, Relaxed); } self.p.pilote.fetch_and(!(1 << p), Relaxed); }
}

/// La forme d'une note dans un lieu, Éclosion comprise : attaque, déclin, maintien, relâche, puis de combien tout s'allonge. Les durées sont des constantes de temps.
pub fn enveloppe(lieu: usize, v: impl Fn(usize) -> f32) -> [f32; 5] {
    let (d, b, maintien) = (LIEUX[lieu].depart[1], v(ECLOSION), v(MAINTIEN));
    let plus = ((b - d) / (1.0 - d).max(0.01)).clamp(0.0, 1.0);
    let longue = 1.0 + 2.6 * plus;
    [
        (vrai(ATTAQUE, v(ATTAQUE)) + 3.0 * (b * b * b - d * d * d)).max(0.0015),
        vrai(DECLIN, v(DECLIN)) * longue,
        maintien + (1.0 - maintien) * plus.powf(0.7),
        vrai(RELACHE, v(RELACHE)) * longue * if b < d { 0.4 + 0.6 * b / d } else { 1.0 },
        longue,
    ]
}

/// Ce que l'écho a de plus que celui du lieu, de 0 à 1, puis la part du son qui revient à chaque fois.
fn rebond(lieu: usize, echo: f32) -> (f32, f32) {
    let (d, part) = (origine(lieu, ECHO), LIEUX[lieu].echo.2);
    let plus = ((echo - d) / (1.0 - d)).max(0.0);
    (plus, part + (0.78 - part) * plus)
}


pub fn gamme(ton: u8, mineur: bool) -> u16 {
    (if mineur { [0, 2, 3, 5, 7, 8, 10] } else { [0, 2, 4, 5, 7, 9, 11] }).iter().fold(0, |g, d| g | 1 << ((d + ton) % 12))
}

/// Un doigt, un accord juste. Mode 1 : accord simple. Mode 2 : accord ouvert avec septième.
fn accord(touche: u8, mode: usize, gamme: u16) -> ([u8; 5], usize) {
    let dedans = |n: i32| gamme >> n.rem_euclid(12) & 1 == 1;
    let base = (0..3).flat_map(|d| [touche as i32 - d, touche as i32 + d]).find(|&n| dedans(n)).unwrap_or(touche as i32);
    let degre = |k: usize| (base..).filter(|&n| dedans(n)).nth(k).unwrap();
    let l: &[i32] = &if mode == 1 { [base, degre(2), degre(4), -1, -1] } else { [base - 12, base, degre(4), degre(6), degre(9)] };
    let (mut r, mut n) = ([0; 5], 0);
    for &x in l { if (0..128).contains(&x) { r[n] = x as u8; n += 1; } }
    (r, n)
}

/// Le petit morceau d'un lieu, dans la tonalité choisie.
pub fn morceau(lieu: usize, ton: u8, mineur: bool) -> Morceau {
    let t = if mineur { ton } else { (ton + 9) % 12 } as i32 - 2;
    let t = if t > 5 { t - 12 } else { t };
    let (l, duree) = LIEUX[lieu].morceau;
    let mut notes = Vec::new();
    for &(quand, touches, long, vel) in l {
        for (k, &n) in touches.iter().enumerate() {
            // un accord joué à la main n'est jamais parfaitement ensemble
            let (touche, q) = ((n as i32 + t) as u8, quand as f64 + k as f64 * 0.012);
            notes.push((q, Ev::Note { touche, vel: vel * (1.0 - 0.04 * (k % 3) as f32), canal: 0, id: -1 }));
            notes.push(((quand + long) as f64 - 0.02, Ev::Fin { touche, canal: 0, id: -1 }));
        }
    }
    notes.sort_by(|a, b| a.0.total_cmp(&b.0));
    Morceau { notes, duree: duree as f64, boucle: true, brut: false }
}

const VOIX: usize = 32;
const PLEIN: usize = 24;

#[derive(Clone, Copy)]
struct Tenue { touche: u8, canal: u8, id: i32, vel: f32, jouees: [u8; 5], n: usize, pedale: bool, /** Elle vient du morceau, pas des doigts. */ morceau: bool, ordre: u64 }

pub struct Moteur {
    pub sr: f32,
    commun: Arc<Commun>,
    rx: Receiver<Ev>,
    vus: SyncSender<Vu>,
    tables: &'static Tables,
    voix: [Voix; VOIX],
    fx: Effets,
    nature: Nature,
    p: [f32; N],
    /// Le lieu où l'on est, et la branche de chaque lieu : une note qui finit de sonner garde celle du sien.
    ici: usize,
    branches: [[f32; N - ATTAQUE]; 8],
    /// Effets du lieu, adoucis pour passer d'un lieu à l'autre sans clic.
    e: [f32; 10],
    tenues: Vec<Tenue>,
    pedale: bool,
    inflexion: f32,
    molette: f32,
    pression: f32,
    /// Ce que la pédale d'expression demande, et là où on en est : sans cela, elle grésille.
    expression: f32,
    expression_vue: f32,
    /// Un fichier ou une prise a pu laisser les molettes de travers : elles se remettent droites au prochain geste.
    remet: bool,
    /// La fin d'une frappe trop courte, qui attend le tour suivant.
    attend: Option<Ev>,
    age: u64,
    horloge: u64,
    // tempo et arpège
    tempo: f64,
    temps: f64,
    hote: bool,
    /// Le tempo vient de l'hôte.
    suit: bool,
    arpege: usize,
    pas: i64,
    rang: usize,
    en_arpege: Option<u8>,
    // lecture d'un morceau
    lecture: Option<Arc<Morceau>>,
    tour: u32,
    pos: f64,
    suivante: usize,
    // repos et mesures
    calme: f32,
    lp_loin: [f32; 2],
    eclat: [[f32; 2]; 2],
    mesure: [f32; 3],
}

/// Fait taire les nombres minuscules qui ralentissent le processeur à la fin des échos.
struct Rapide(u64);
impl Rapide {
    fn nouveau() -> Rapide {
        #[cfg(target_arch = "x86_64")]
        unsafe {
            let mut a = 0u32;
            std::arch::asm!("stmxcsr [{}]", in(reg) &mut a, options(nostack));
            let b = a | 0x8040;
            std::arch::asm!("ldmxcsr [{}]", in(reg) &b, options(nostack));
            Rapide(a as u64)
        }
        #[cfg(target_arch = "aarch64")]
        unsafe {
            let a: u64;
            std::arch::asm!("mrs {}, fpcr", out(reg) a);
            std::arch::asm!("msr fpcr, {}", in(reg) a | 1 << 24);
            Rapide(a)
        }
    }
}
impl Drop for Rapide {
    fn drop(&mut self) {
        #[cfg(target_arch = "x86_64")]
        unsafe { let a = self.0 as u32; std::arch::asm!("ldmxcsr [{}]", in(reg) &a, options(nostack)); }
        #[cfg(target_arch = "aarch64")]
        unsafe { std::arch::asm!("msr fpcr, {}", in(reg) self.0); }
    }
}

impl Moteur {
    pub fn nouveau(sr: f32) -> (Arc<Commun>, Moteur) {
        let (commun, rx, tv) = Commun::nouveau(sr);
        let mut m = Moteur {
            sr, commun: commun.clone(), rx, vus: tv, tables: Tables::commune(), voix: std::array::from_fn(|_| Voix::default()), fx: Effets::nouveaux(sr), nature: Nature::nouvelle(sr),
            p: [0.0; N], ici: 0, branches: std::array::from_fn(|l| std::array::from_fn(|k| origine(l, ATTAQUE + k))), e: [0.0; 10], tenues: Vec::with_capacity(128), pedale: false, inflexion: 0.0, molette: 0.0, pression: 0.0, expression: 1.0, expression_vue: 1.0, remet: false, attend: None,
            age: 1, horloge: 0, tempo: 120.0, temps: 0.0, hote: false, suit: false, arpege: 0, pas: i64::MIN, rang: 0, en_arpege: None, lecture: None, tour: 0, pos: 0.0, suivante: 0,
            calme: 1e9, lp_loin: [0.0; 2], eclat: [[0.0; 2]; 2], mesure: [0.0; 3],
        };
        m.cale();
        (commun, m)
    }

    /// Change la fréquence d'échantillonnage. À appeler hors du rendu.
    pub fn frequence(&mut self, sr: f32) {
        if sr == self.sr { return; }
        self.sr = sr;
        self.commun.sr.store(sr.to_bits(), Relaxed);
        self.repart();
    }

    /// Repart du silence : plus rien ne sonne, pas même la fin d'un écho. À appeler hors du rendu.
    pub fn repart(&mut self) {
        self.hote = false;
        self.commun.hote_joue.store(false, Relaxed);
        self.silence();
        (self.fx, self.nature) = (Effets::nouveaux(self.sr), Nature::nouvelle(self.sr));
        for v in &mut self.voix { *v = Voix::default(); }
        (self.lp_loin, self.eclat, self.calme) = ([0.0; 2], [[0.0; 2]; 2], 1e9);
        self.cale();
    }

    /// Prend les réglages tout de suite, sans transition.
    pub fn cale(&mut self) {
        for i in 0..N { self.p[i] = self.commun.p.lit(i); }
        self.ici = cran(LIEU, self.p[LIEU]);
        self.branches[self.ici].copy_from_slice(&self.p[ATTAQUE..]);
        self.e = self.effets_du_lieu();
        self.expression_vue = self.expression;
    }

    /// On vient d'arriver dans un lieu : sa branche est prise d'un coup, celle qu'on quitte reste à ses notes.
    fn arrive(&mut self) {
        let l = cran(LIEU, self.p[LIEU]);
        if l == self.ici { return; }
        self.ici = l;
        for i in ATTAQUE..N { self.p[i] = self.commun.p.lit(i); }
        self.branches[l].copy_from_slice(&self.p[ATTAQUE..]);
    }

    fn effets_du_lieu(&self) -> [f32; 10] {
        let l = &LIEUX[self.ici];
        let retour = rebond(self.ici, self.p[ECHO]).1;
        [l.ensemble, ECHOS[cran(TEMPS_ECHO, self.p[TEMPS_ECHO])], 0.9 * self.p[ECHO] * self.p[ECHO], retour, l.salle.0, l.salle.1, l.salle.2, l.salle.3, l.salle.4, l.salle.5]
    }

    fn montre(&self, quoi: Quoi) { let _ = self.vus.try_send(Vu { quand: self.horloge, quoi }); }

    // ------------------------------------------------------------ notes

    fn mono(&self) -> bool { vrai(GLISSE, self.p[GLISSE]) > 0.0 && self.p[ACCORDS] < 0.25 }

    fn declenche(&mut self, touche: u8, vel: f32) {
        self.arrive();
        let lieu = self.ici;
        let (ton, mineur) = params::tonalite(self.p[TONALITE]);
        let seule = !self.voix.iter().any(|v| v.tenue());
        self.nature.note(touche, seule, gamme(ton, mineur));
        // un son qui glisse reprend parfois une touche déjà dite : sa première frappe finit ici
        if self.commun.touches[touche as usize].swap((vel * 127.0) as u8 | 1, Relaxed) > 0 { self.montre(Quoi::Fin(touche)); }
        self.montre(Quoi::Note(touche, vel));
        self.calme = 0.0;
        self.age += 1;
        if self.mono() && let Some(v) = self.voix.iter_mut().find(|v| v.tenue() && v.lieu as usize == lieu) {
            let avant = v.touche;
            v.glisse_vers(touche);
            if avant != touche { self.commun.touches[avant as usize].store(0, Relaxed); self.montre(Quoi::Fin(avant)); }
            return;
        }
        // trop de voix : la plus faible des notes lâchées s'efface vite, sinon la plus ancienne des tenues. Une libre prend la suite
        if self.voix.iter().filter(|v| !v.libre() && v.etape != Etape::Meurt).count() >= PLEIN {
            let k = (0..VOIX).filter(|&k| !self.voix[k].libre() && self.voix[k].etape != Etape::Meurt)
                .min_by(|&a, &b| { let c = |k: usize| { let v = &self.voix[k]; if v.tenue() { 10.0 + v.age as f32 * 1e-6 } else { v.env } }; c(a).total_cmp(&c(b)) });
            if let Some(k) = k { self.voix[k].coupe(); }
        }
        // pas de libre ? une qui s'en va déjà : une note née au même instant n'a encore aucune force, et perdrait sa place
        let k = (0..VOIX).min_by(|&a, &b| { let c = |k: usize| { let v = &self.voix[k]; if v.libre() { -3.0 } else if v.etape == Etape::Meurt { v.env - 2.0 } else { v.env } }; c(a).total_cmp(&c(b)) }).unwrap();
        let r = self.reglages(lieu);
        self.voix[k].attaque(&LIEUX[lieu].timbre, &r, lieu as u8, touche, vel, self.age);
    }

    fn lache(&mut self, touche: u8) {
        // un accord joué avant d'arriver dans un lieu qui glisse a plusieurs voix : chacune finit avec sa touche
        if self.mono() && self.arpege == 0 && self.voix.iter().filter(|v| v.tenue()).count() == 1 {
            // revient à la dernière touche encore tenue
            if let Some(t) = self.tenues.iter().filter(|t| t.touche != touche).max_by_key(|t| t.ordre).map(|t| t.touche)
                && let Some(v) = self.voix.iter_mut().find(|v| v.tenue() && v.touche == touche) {
                v.glisse_vers(t);
                self.commun.touches[touche as usize].store(0, Relaxed);
                self.montre(Quoi::Fin(touche));
                if self.commun.touches[t as usize].swap(90, Relaxed) > 0 { self.montre(Quoi::Fin(t)); }
                self.montre(Quoi::Note(t, 0.5));
                return;
            }
        }
        self.eteint(touche);
    }

    fn enleve(&mut self, i: usize) {
        let t = self.tenues.remove(i);
        if self.arpege > 0 { if self.tenues.is_empty() { self.stoppe_arpege(); } return; }
        for &n in &t.jouees[..t.n] { if !self.tenues.iter().any(|a| a.jouees[..a.n].contains(&n)) { self.lache(n); } }
    }
    /// Une touche se lève : sa note s'en va, ou reste si la pédale la tient.
    fn leve(&mut self, i: usize) { if self.pedale { self.tenues[i].pedale = true; } else { self.enleve(i); } }
    /// Relâche une touche, et le dit. Un son frappé s'éteint parfois avant elle : sa fin compte quand même.
    fn eteint(&mut self, touche: u8) {
        for v in &mut self.voix { if v.touche == touche { v.relache(); } }
        if self.commun.touches[touche as usize].swap(0, Relaxed) > 0 { self.montre(Quoi::Fin(touche)); }
    }
    /// Un morceau s'arrête : ses notes s'en vont, celles des doigts restent.
    fn quitte(&mut self, m: &Morceau) {
        if m.brut { self.marche(false); self.remet = true; }
        while let Some(i) = self.tenues.iter().position(|t| t.morceau) { self.enleve(i); }
    }

    /// Change de mode d'arpège sans laisser de note coincée. À faire avant de recevoir des notes : elles seraient jouées dans l'ancien mode.
    fn regle_arpege(&mut self) {
        let c = cran(ARPEGE, self.p[ARPEGE]);
        if c == self.arpege { return; }
        for t in 0..128 { self.eteint(t); }
        self.en_arpege = None;
        self.pas = i64::MIN;
        // il s'allume : il part de sa première note, sur ce geste. Une prise le rejoue donc à l'identique
        if self.arpege == 0 { self.rang = 0; if !self.hote { self.temps = 0.0; } }
        self.arpege = c;
    }

    fn stoppe_arpege(&mut self) { if let Some(n) = self.en_arpege.take() { self.lache(n); } self.pas = i64::MIN; self.rang = 0; }

    fn silence(&mut self) {
        self.tenues.clear();
        self.stoppe_arpege();
        self.pedale = false;
        for t in 0..128 { self.eteint(t); }
    }

    fn marche(&mut self, p: bool) {
        self.pedale = p;
        if !p { while let Some(i) = self.tenues.iter().position(|t| t.pedale) { self.enleve(i); } }
    }

    /// `morceau` : celui d'où vient le message, sinon il vient des doigts ou de l'hôte.
    fn recoit(&mut self, e: Ev, morceau: Option<&Morceau>) {
        // seulement maintenant, pour ne pas faire revenir la fin d'un morceau qui s'éteint doucement
        if self.remet && !matches!(e, Ev::Fin { .. } | Ev::Reglage(..)) { self.remet = false; self.recoit(Ev::Repos, None); }
        let du = morceau.is_some();
        // un morceau ne vient pas des mains : seuls ses réglages se disent, pour le tempo des exports
        if !du || matches!(e, Ev::Reglage(..)) { self.montre(Quoi::Entree(e)); }
        match e {
            Ev::Note { touche, canal, id, vel } if vel <= 0.0 => self.recoit(Ev::Fin { touche, canal, id }, morceau),
            Ev::Note { touche, vel, canal, id } => {
                let touche = touche.min(127);
                // la même touche deux fois à la fois, sur deux claviers ou deux pistes : son canal ou son numéro les distingue
                let autre = |t: &Tenue| t.morceau != du || t.canal != canal || (t.id >= 0 && id >= 0 && t.id != id);
                while let Some(i) = self.tenues.iter().position(|t| t.touche == touche && (t.pedale || !autre(t))) { self.enleve(i); }
                let mode = cran(ACCORDS, self.p[ACCORDS]);
                let (ton, mineur) = params::tonalite(self.p[TONALITE]);
                let (jouees, n) = if mode > 0 && morceau.is_none_or(|m| m.brut) { accord(touche, mode, gamme(ton, mineur)) } else { ([touche; 5], 1) };
                self.age += 1;
                if self.tenues.len() == self.tenues.capacity() { self.enleve(0); }
                if self.arpege > 0 && self.tenues.is_empty() && !self.hote { self.temps = 0.0; }
                self.tenues.push(Tenue { touche, canal, id, vel: vel.min(1.0), jouees, n, pedale: false, morceau: du, ordre: self.age });
                if self.arpege == 0 {
                    for (k, &t) in jouees[..n].iter().enumerate() {
                        if !self.mono() { self.eteint(t); }
                        self.declenche(t, vel.min(1.0) * if k == 0 { 1.0 } else { 0.86 });
                    }
                }
            }
            Ev::Fin { touche, canal, id } => {
                // la sienne d'abord, mais une fin n'est jamais perdue : des logiciels se trompent de numéro, et une note resterait coincée. Dans un fichier, une fin de trop ne coupe pas une autre piste
                let i = (0..self.tenues.len()).filter(|&i| { let t = &self.tenues[i]; t.touche == touche && !t.pedale && t.morceau == du && (!du || t.canal == canal) }).min_by_key(|&i| { let t = &self.tenues[i]; (id < 0 || t.id != id, t.canal != canal, t.ordre) });
                if let Some(i) = i { self.leve(i); }
            }
            Ev::Pedale(p) => self.marche(p),
            Ev::Repos => {
                (self.inflexion, self.molette, self.pression, self.expression) = (0.0, 0.0, 0.0, 1.0);
                for v in &mut self.voix { v.pression = 0.0; }
                self.marche(false);
            }
            Ev::Inflexion(v) => self.inflexion = v.clamp(-1.0, 1.0) * 2.0,
            Ev::Molette(v) => self.molette = v.clamp(0.0, 1.0),
            Ev::Pression(v) => self.pression = v.clamp(0.0, 1.0),
            Ev::PressionTouche(t, x) => {
                // un accord joué d'un seul doigt appuie d'un bloc
                let (l, n) = self.tenues.iter().find(|a| a.touche == t).map_or(([t; 5], 1), |a| (a.jouees, a.n));
                for v in &mut self.voix { if l[..n].contains(&v.touche) { v.pression = x.clamp(0.0, 1.0); } }
            }
            Ev::Expression(v) => self.expression = v.clamp(0.0, 1.0),
            Ev::Reglage(i, v) => { let i = (i as usize).min(N - 1); self.commun.p.ecrit(i, v); if LISTE[i].pas > 0 { self.p[i] = v; } if i == TEMPO && !self.suit { self.tempo = bpm(v) as f64; } if i == LIEU && du { self.commun.p.apporte(); } if i == ARPEGE { self.regle_arpege(); } }
            Ev::Bouton(..) => {}
            Ev::Leve => while let Some(i) = self.tenues.iter().position(|t| !t.pedale && t.morceau == du) { self.leve(i); },
            Ev::Silence => self.silence(),
            Ev::Arrete => { self.silence(); for v in &mut self.voix { v.coupe(); } self.fx.vide(); }
        }
    }

    // ------------------------------------------------------------ temps

    /// Temps parcourus en un échantillon.
    fn par_ech(&self) -> f64 { self.tempo / 60.0 / self.sr as f64 }

    /// Joue ce qui tombe maintenant (morceau, arpège) et raccourcit le bloc pour que la suite tombe juste.
    fn musique(&mut self, n: usize) -> usize {
        let mut n = n;
        if let Some(m) = self.lecture.take() {
            loop {
                while let Some(&(quand, e)) = m.notes.get(self.suivante) && quand <= self.pos + self.par_ech() * 0.5 {
                    self.suivante += 1;
                    if !matches!(e, Ev::Reglage(p, _) if self.commun.mains.load(Relaxed) >> p & 1 == 1) { self.recoit(e, Some(&*m)); }
                }
                if self.pos + self.par_ech() * 0.5 < m.duree { break; }
                if !m.boucle { self.commun.fini.store(1, Relaxed); self.quitte(&m); self.pos = f64::MIN; break; }
                self.pos -= m.duree;
                self.suivante = 0;
            }
            if self.pos != f64::MIN {
                let but = m.notes.get(self.suivante).map_or(m.duree, |x| x.0.min(m.duree));
                n = n.min((((but - self.pos) / self.par_ech()).round() as usize).max(1));
                self.lecture = Some(m);
            }
        }
        let par_ech = self.par_ech();
        if self.arpege > 0 && !self.tenues.is_empty() {
            let pas = [1.0, 1.0, 0.5, 1.0 / 3.0, 0.25][self.arpege];
            let x = self.temps / pas + 1e-6;
            let k = x.floor() as i64;
            if k != self.pas {
                self.pas = k;
                if let Some(t) = self.en_arpege.take() { self.lache(t); }
                let (mut l, mut nb, mut vel) = ([0u8; 24], 0, 0.0f32);
                for t in &self.tenues { vel = vel.max(t.vel); for &x in &t.jouees[..t.n] { if nb < 12 && !l[..nb].contains(&x) { l[nb] = x; nb += 1; } } }
                l[..nb].sort_unstable();
                for i in 0..nb { l[nb + i] = l[i].saturating_add(12).min(127); }
                // monte puis redescend, sans répéter les bouts
                let tour = (4 * nb - 2).max(1);
                let r = self.rang % tour;
                let t = l[if r < 2 * nb { r } else { tour - r }];
                self.rang += 1;
                let fort = if (self.temps + 1e-3).fract() < 0.01 { 1.0 } else if k % 2 == 0 { 0.82 } else { 0.68 };
                self.declenche(t, vel * fort);
                self.en_arpege = Some(t);
            }
            let reste = ((x.floor() + 1.0) * pas - self.temps) / par_ech;
            n = n.min((reste.ceil() as usize).max(1));
        }
        // seulement ici : l'arpège vient peut-être de raccourcir le bloc
        if self.lecture.is_some() { self.pos += n as f64 * par_ech; }
        self.temps += n as f64 * par_ech;
        n
    }

    // ------------------------------------------------------------ rendu

    fn reglages(&self, l: usize) -> Reglages {
        let t = &LIEUX[l].timbre;
        let (p, branche) = (&self.p, &self.branches[l]);
        let s = |i: usize| branche[i - ATTAQUE];
        let [attaque, extinction, maintien, relache, longue] = enveloppe(l, |i| if i < ATTAQUE { p[i] } else { s(i) });
        // une lame frappée s'éteint toute seule : pour que la note tienne, il faut qu'elle dure
        let dure = (vrai(DECLIN, s(DECLIN)) / t.enveloppe.0).max(1.0) * (1.0 + 6.0 * (s(MAINTIEN) - t.enveloppe.1).max(0.0));
        let (sub, cloche) = (s(SUB) * t.voyelles(), s(CLOCHE) * t.cloche_pleine());
        // plus on ajoute de matières, plus chacune s'efface : le son s'épaissit sans devenir beaucoup plus fort
        let force = |corps: f32, sub: f32, cloche: f32| 0.25 * ((corps * t.voyelles()).powi(2) + sub * sub) + cloche * cloche * t.eclat();
        let trop = force(s(CORPS), sub, cloche) / force(t.nappe.3, t.grave.1, if t.cloche > 0.0 { 1.0 } else { 0.0 });
        // une note courte a moins de temps pour se faire entendre : elle part plus fort. Le son du lieu, lui, ne bouge pas
        let energie = |d: f32, m: f32| { let e = |d: f32| d * (1.0 - (-0.6 / d).exp()); m * m * 0.6 + 2.0 * m * (1.0 - m) * e(d) + (1.0 - m).powi(2) * e(0.5 * d) };
        let courte = (energie(t.enveloppe.0, t.enveloppe.1) / energie(vrai(DECLIN, s(DECLIN)), s(MAINTIEN))).clamp(1.0, 10.0);
        let (resonance, balayage) = (vrai(RESONANCE, s(RESONANCE)), vrai(BALAYAGE, s(BALAYAGE)));
        // un filtre grand ouvert ne peut ni siffler ni balayer : ces deux feuilles le ramènent là où on l'entend
        let siffle = (resonance / t.filtre.1).max(1.0).log2() * 0.25;
        let ouvert = (p[LUMIERE] - 0.5) * 5.0;
        let ouvert = ouvert - siffle * ((t.filtre.0 / 3000.0).log2() + ouvert).max(0.0) - (balayage.abs() - t.filtre.2.abs()).max(0.0) + (s(ONDE) * 2.0 - 1.0).max(0.0);
        Reglages {
            sr: self.sr,
            attaque,
            extinction,
            maintien,
            relache,
            coupure: t.filtre.0 * ouvert.exp2(),
            resonance,
            balayage,
            duree_balayage: vrai(DUREE, s(DUREE)) * longue.min(2.0),
            lumiere: p[LUMIERE],
            desaccord: t.desaccord * (0.15 + 2.1 * p[DERIVE]),
            derive: 26.0 * p[DERIVE] * p[DERIVE],
            vibrato: vrai(VIBRATO, s(VIBRATO)) * (0.3 + 1.75 * p[DERIVE]),
            duree: longue * dure,
            corps: s(CORPS),
            sub,
            cloche,
            souffle: s(SOUFFLE) * s(SOUFFLE) * t.souffle_max(),
            choc: s(FRAPPE) * s(FRAPPE) * t.choc_max(),
            onde: s(ONDE),
            unisson: 1.0 + cran(ESSAIM, s(ESSAIM)) as f32,
            largeur: s(LARGEUR),
            glisse: vrai(GLISSE, s(GLISSE)),
            gain: t.gain * trop.max(1.0).powf(-0.3) * courte.powf(0.3) * (-0.6 * siffle).exp2(),
        }
    }

    fn bloc(&mut self, g: &mut [f32], d: &mut [f32]) {
        let n = g.len();
        let c = &self.commun.p;
        let k = 1.0 - (-(n as f32) / (0.03 * self.sr)).exp();
        for i in 0..N { let v = c.lit(i); if LISTE[i].pas > 0 { self.p[i] = v } else { self.p[i] += (v - self.p[i]) * k } }
        self.expression_vue += (self.expression - self.expression_vue) * k;
        self.arrive();
        self.branches[self.ici].copy_from_slice(&self.p[ATTAQUE..]);
        let but = self.effets_du_lieu();
        let lent = 1.0 - (-(n as f32) / (0.22 * self.sr)).exp();
        for i in 0..10 { self.e[i] += (but[i] - self.e[i]) * lent; }

        let mut bus = [[0.0f32; BLOC]; 2];
        let mut r = [None; 8];
        let mut actif = false;
        for k in 0..VOIX {
            if self.voix[k].libre() { continue; }
            actif = true;
            let l = self.voix[k].lieu as usize;
            let r = *r[l].get_or_insert_with(|| self.reglages(l));
            self.voix[k].rend(&LIEUX[l].timbre, &r, self.tables, self.inflexion, self.molette, self.pression, &mut bus, n);
        }
        if self.commun.eveille.swap(false, Relaxed) || self.voix.iter().any(|v| v.tenue() && v.env > 0.02) { self.nature.tient(); }
        // plus long que l'écho le plus lent, 2,5 s : entre deux échos, il ne s'endort pas
        if !actif && self.calme > 2.6 && self.nature.dort() {
            g.fill(0.0);
            d.fill(0.0);
            for m in &mut self.mesure { *m *= 0.98; }
            self.publie();
            return;
        }

        let p = &self.p;
        let dist = p[DISTANCE];
        let mut x: [[f32; 2]; BLOC] = std::array::from_fn(|i| [bus[0][i], bus[1][i]]);
        let x = &mut x[..n];
        self.fx.chaleur.traite(x, p[CHALEUR]);
        // au-dessus de la moitié, Light ajoute de l'éclat : dans plusieurs lieux, le filtre est déjà grand ouvert
        let vif = ((p[LUMIERE] - 0.5) * 2.0).max(0.0) * 1.2;
        if vif > 0.0 {
            // l'éclat rend le son plus fort à l'oreille : on rend un peu de volume
            let (c, rend) = (coef(2600.0, 0.6, self.sr), 1.0 / (1.0 + 0.3 * vif));
            for y in x.iter_mut() { for k in 0..2 { y[k] = (y[k] + (y[k] - svf(&mut self.eclat[k], y[k], c).0) * vif) * rend; } }
        }
        self.fx.ensemble.traite(x, self.e[0]);
        let mut envoi = [[0.0f32; 2]; BLOC];
        let mut echo = [[0.0f32; 2]; BLOC];
        // Distance éloigne aussi l'écho, sauf celui qu'on demande en plus
        let loin = (dist * 2.2).min(1.5);
        let loin = loin + (1.0 - loin).max(0.0) * rebond(self.ici, p[ECHO]).0;
        let e = &self.e;
        self.fx.echo.traite(x, &mut echo[..n], e[1] * 60.0 / self.tempo as f32, e[2] * loin, e[3], 0.3 + p[DERIVE]);
        // plus loin : moins de son direct, moins d'aigus, plus de salle
        let direct = (dist * 1.28).cos();
        let lp = 1.0 - (-std::f32::consts::TAU * (19_000.0 * (-3.4 * (dist - 0.35).max(0.0)).exp2()).min(0.45 * self.sr) / self.sr).exp();
        let mouille = e[9] * dist.powf(1.15) * 0.85;
        for i in 0..n { for k in 0..2 {
            envoi[i][k] = x[i][k] * mouille;
            self.lp_loin[k] += (x[i][k] - self.lp_loin[k]) * lp;
            x[i][k] = self.lp_loin[k] * direct;
        } }
        let mut foret = [[0.0f32; 2]; BLOC];
        let ambiance = if p[NATURE] > 0.5 { [p[VENT], p[EAU], p[OISEAUX], p[NUIT]] } else { [0.0; 4] };
        self.nature.rend(n, ambiance, LIEUX[self.ici].eau, &mut foret, &mut envoi);
        let mut salle = [[0.0f32; 2]; BLOC];
        self.fx.salle.traite(&envoi[..n], &mut salle[..n], e[4], e[5] * (0.6 + 0.8 * dist), e[6], e[7], e[8]);
        for i in 0..n { for k in 0..2 { x[i][k] += salle[i][k] + foret[i][k]; } }
        self.fx.souvenir.traite(x, p[MEMOIRE], self.nature.eveil());
        let v = (p[VOLUME] / 0.75).powi(2) * self.expression_vue.powf(1.4);
        for y in x.iter_mut() { y[0] *= v; y[1] *= v; }
        self.fx.sortie.traite(x);

        let mut crete = 0.0f32;
        let (a, b) = (1.0 - (-1.0 / (0.05 * self.sr)).exp(), 1.0 - (-std::f32::consts::TAU * 150.0 / self.sr).exp());
        for (i, y) in x.iter().enumerate() {
            (g[i], d[i]) = (y[0], y[1]);
            let m = (y[0] + y[1]) * 0.5;
            crete = crete.max(m.abs());
            self.mesure[0] += (m * m - self.mesure[0]) * a;
            self.mesure[2] += (m - self.mesure[2]) * b;
            self.mesure[1] += (self.mesure[2] * self.mesure[2] - self.mesure[1]) * a;
        }
        self.calme = if crete > 2e-5 || actif { 0.0 } else { self.calme + n as f32 / self.sr };
        if let Some((q, pan, f)) = self.nature.signal.take() { self.montre(if q == 0 { Quoi::Goutte(pan, f) } else { Quoi::Oiseau(pan, f) }); }
        self.publie();
    }

    fn publie(&self) {
        let c = &self.commun;
        let m = [self.mesure[0].max(0.0).sqrt(), self.mesure[1].max(0.0).sqrt(), self.nature.rafale, self.nature.eveil()];
        for (a, v) in c.niveaux.iter().zip(m) { a.store(v.to_bits(), Relaxed); }
        c.temps.store(((self.temps % 1024.0) as f32).to_bits(), Relaxed);
        c.tempo.store((self.tempo as f32).to_bits(), Relaxed);
        c.hote_joue.store(self.hote, Relaxed);
    }

    /// Remplit un bloc. `evs` : événements de l'hôte, triés, avec leur place dans le bloc.
    pub fn rend(&mut self, g: &mut [f32], d: &mut [f32], evs: &[(u32, Ev)], hote: Option<Hote>) {
        let _rapide = Rapide::nouveau();
        let (dormait, frais) = (self.commun.dort(), self.commun.frais.swap(0, Relaxed));
        if dormait { self.hote = false; }
        let tour = self.commun.tour.load(Relaxed);
        // shortcut: l'ancien morceau est libéré ici, à passer à l'écran s'il devient énorme
        if tour != self.tour && let Some(m) = self.commun.morceau.try_lock().ok().map(|m| m.clone()) {
            (self.tour, self.pos, self.suivante) = (tour, 0.0, 0);
            if let Some(a) = std::mem::replace(&mut self.lecture, m) { self.quitte(&a); }
            // une prise ou un fichier part molettes droites, où que les mains les aient laissées
            self.remet |= self.lecture.as_ref().is_some_and(|m| m.brut);
        }
        // après le morceau : ses réglages sont écrits juste avant lui
        for i in [LIEU, ACCORDS, ARPEGE, TONALITE, TEMPO] { self.p[i] = self.commun.p.lit(i); }
        self.regle_arpege();
        match hote {
            Some(h) if h.tempo > 1.0 => {
                if h.joue && !self.hote {
                    // la musique du projet démarre : l'automatisation retrouve ses réglages, et l'écoute se tait d'un coup, pour ne pas finir dans un export
                    self.commun.mains.store(frais, Relaxed);
                    if self.lecture.take().is_some() { self.recoit(Ev::Arrete, None); }
                }
                (self.tempo, self.hote, self.suit) = (h.tempo, h.joue, true);
                if h.joue { self.temps = h.temps; }
            }
            _ => (self.tempo, self.hote, self.suit) = (bpm(self.p[TEMPO]) as f64, false, false),
        }
        // une frappe plus courte qu'un tour s'entend quand même : sa fin attend le tour suivant. Sauf si l'hôte dormait : ce qui s'est joué sans lui sortirait d'un coup
        let mut frappees = 0u128;
        while let Some(e) = self.attend.take().or_else(|| self.rx.try_recv().ok()) {
            match e {
                Ev::Note { touche, .. } => frappees |= 1 << (touche & 127),
                Ev::Fin { touche, .. } if !dormait && frappees >> (touche & 127) & 1 == 1 => { self.attend = Some(e); break; }
                _ => {}
            }
            self.recoit(e, None);
        }
        let (total, mut i, mut j) = (g.len(), 0, 0);
        while i < total {
            while j < evs.len() && evs[j].0 as usize <= i { self.dit_l_hote(evs[j].1); j += 1; }
            let mut n = BLOC.min(total - i);
            if let Some(e) = evs.get(j) { n = n.min(e.0 as usize - i); }
            n = self.musique(n);
            self.bloc(&mut g[i..i + n], &mut d[i..i + n]);
            self.horloge += n as u64;
            i += n;
        }
        for e in &evs[j..] { self.dit_l_hote(e.1); }
        self.commun.vivant.store(self.commun.debut.elapsed().as_millis() as u64, Relaxed);
    }

    /// Un message du logiciel de musique. S'il change de lieu, celui qu'on quitte garde ses réglages, et l'autre retrouve les siens.
    fn dit_l_hote(&mut self, e: Ev) {
        self.recoit(e, None);
        let Ev::Reglage(i, _) = e else { return };
        if i as usize == LIEU { if self.commun.p.rejoint() { self.p[ARPEGE] = self.commun.p.lit(ARPEGE); self.regle_arpege(); } }
        // sauf ce que la main tourne : là, l'hôte ne fait que répéter
        else if self.hote && self.commun.mains.load(Relaxed) >> i & 1 == 0 { self.commun.p.pilote.fetch_or(1 << i, Relaxed); }
    }
}

#[cfg(test)]
mod essais {
    use super::*;

    fn note(touche: u8) -> Ev { Ev::Note { touche, vel: 0.8, canal: 0, id: -1 } }
    fn fin(touche: u8) -> Ev { Ev::Fin { touche, canal: 0, id: -1 } }
    fn tourne(m: &mut Moteur, secondes: f32, evs: &[(u32, Ev)]) -> f32 {
        let n = (m.sr * secondes) as usize;
        let (mut g, mut d) = (vec![0.0; n], vec![0.0; n]);
        m.rend(&mut g, &mut d, evs, None);
        assert!(g.iter().chain(&d).all(|v| v.is_finite() && v.abs() <= 1.0));
        g[n * 3 / 4..].iter().fold(0.0, |a, v| a.max(v.abs()))
    }

    /// Les huit lieux en même temps, chacun sur son fil.
    fn chaque_lieu(essai: impl Fn(usize) + Sync) { std::thread::scope(|s| for l in 0..8 { let essai = &essai; s.spawn(move || essai(l)); }) }

    /// Chaque lieu sonne, à toutes les fréquences, puis se tait complètement.
    #[test]
    fn sonne_puis_se_tait() {
        chaque_lieu(|l| {
            for sr in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
                if sr > 48_000.0 && l % 3 != 0 { continue; }
                let (c, mut m) = Moteur::nouveau(sr);
                for (p, v) in c.p.va(l, true, true) { if p != ARPEGE { c.p.ecrit(p, v); } }
                m.cale();
                assert_eq!(tourne(&mut m, 0.1, &[]), 0.0);
                assert!(tourne(&mut m, 0.8, &[(10, note(60)), (200, note(64))]) > 0.02, "{} muet", LIEUX[l].nom.0);
                tourne(&mut m, 40.0, &[(0, fin(60)), (900, fin(64))]);
                assert_eq!(tourne(&mut m, 0.5, &[]), 0.0, "{} ne s'arrête pas", LIEUX[l].nom.0);
                tourne(&mut m, 0.8, &[(10, note(60))]);
                m.repart();
                assert!((0..50).all(|_| tourne(&mut m, 0.01, &[]) == 0.0), "{} traîne", LIEUX[l].nom.0);
            }
        });
    }

    /// Une feuille à la fois à zéro puis à fond, puis tout au hasard : le son reste sain, et finit par se taire.
    #[test]
    fn branche_a_fond() {
        chaque_lieu(|l| {
            let mut h = 7 + l as u32;
            let (c, mut m) = Moteur::nouveau(48_000.0);
            for k in 0..60 {
                for (p, v) in c.p.va(l, true, true) { if p != ARPEGE { c.p.ecrit(p, v); } }
                if k < 40 { c.p.ecrit(ATTAQUE + k / 2, (k % 2) as f32); }
                else { for p in (LUMIERE..=NUIT).chain(ATTAQUE..N) { let v = voix::bruit(&mut h); c.p.ecrit(p, if v.abs() > 0.5 { (v > 0.0) as u8 as f32 } else { v + 0.5 }); } }
                println!("{} {k}", LIEUX[l].nom.0);
                tourne(&mut m, 0.25, &[(0, note(41)), (30, note(60)), (60, note(88)), (9000, fin(41)), (9100, fin(60)), (9200, fin(88))]);
            }
            c.p.va(l, true, true).into_iter().for_each(|(p, v)| if p != ARPEGE { c.p.ecrit(p, v) });
            c.p.ecrit(RELACHE, 0.0);
            tourne(&mut m, 40.0, &[]);
            assert_eq!(tourne(&mut m, 0.5, &[]), 0.0, "{} ne s'arrête pas", LIEUX[l].nom.0);
        });
    }

    /// L'hôte mène la lumière sur une courbe plate, qu'il ne dit qu'une fois : un lieu automatisé n'y touche pas. La main, elle, la reprend.
    #[test]
    fn courbe_plate_et_lieu() {
        let (c, mut m) = Moteur::nouveau(48_000.0);
        let mut dit = |p: usize, v: f32| m.rend(&mut [0.0; 64], &mut [0.0; 64], &[(0, Ev::Reglage(p as u8, v))], Some(Hote { tempo: 120.0, joue: true, temps: 0.0 }));
        dit(LUMIERE, 0.3);
        dit(LIEU, valeur(LIEU, 3));
        assert_eq!((c.p.lit(LUMIERE), c.p.lit(ATTAQUE)), (0.3, origine(3, ATTAQUE)));
        c.tourne(LUMIERE, 0.9);
        // l'écho de l'hôte, puis chaque lieu retrouve la sienne : la courbe n'est entrée dans aucun
        dit(LUMIERE, 0.9);
        dit(LIEU, valeur(LIEU, 0));
        assert_eq!(c.p.lit(LUMIERE), origine(0, LUMIERE));
        dit(LIEU, valeur(LIEU, 3));
        assert_eq!(c.p.lit(LUMIERE), 0.9);
        assert!(c.hote_joue() && !c.dort());
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(c.dort() && !c.hote_joue());
        // au réveil, l'hôte répète ce que la main vient de régler : ce n'est pas une courbe, et le lieu suivant amène bien le sien
        c.tourne(ATTAQUE, 0.9);
        dit(ATTAQUE, 0.9);
        dit(LIEU, valeur(LIEU, 0));
        assert_eq!(c.p.lit(ATTAQUE), origine(0, ATTAQUE));
    }

    #[test]
    fn pedale_arpege_et_accords() {
        let (c, mut m) = Moteur::nouveau(48_000.0);
        let tenues = |m: &Moteur| m.voix.iter().filter(|v| v.tenue()).count();
        tourne(&mut m, 0.1, &[(0, Ev::Pedale(true)), (1, note(60)), (900, fin(60))]);
        assert_eq!(tenues(&m), 1);
        tourne(&mut m, 0.1, &[(0, Ev::Pedale(false))]);
        assert_eq!(tenues(&m), 0);
        tourne(&mut m, 0.1, &[(0, Ev::Pedale(true)), (0, Ev::Molette(1.0)), (1, note(60)), (900, fin(60)), (901, Ev::Repos)]);
        assert_eq!((tenues(&m), m.molette, m.expression), (0, 0.0, 1.0));
        c.p.ecrit(ACCORDS, 0.5);
        tourne(&mut m, 0.1, &[(0, note(58))]);
        let mut l: Vec<u8> = m.voix.iter().filter(|v| v.tenue()).map(|v| v.touche).collect();
        l.sort();
        assert_eq!(l, [58, 62, 65], "si bémol majeur en ré mineur");
        c.p.ecrit(ARPEGE, 1.0);
        tourne(&mut m, 2.0, &[]);
        assert!(tenues(&m) <= 1);
        tourne(&mut m, 0.2, &[(0, fin(58))]);
        assert_eq!((tenues(&m), m.tenues.len()), (0, 0));
        // un déluge de notes ne laisse rien de coincé
        for k in 0..400u32 { tourne(&mut m, 0.004, &[(k % 90, note((k * 7 % 128) as u8)), (100, fin((k * 5 % 128) as u8))]); }
        tourne(&mut m, 0.2, &[(0, Ev::Silence)]);
        assert_eq!((tenues(&m), m.tenues.len()), (0, 0));
        assert!(c.touches.iter().all(|t| t.load(Relaxed) == 0));
    }

    /// Une note tenue par la pédale sonne exactement comme une note tenue par le doigt.
    #[test]
    fn pedale_comme_le_doigt() {
        chaque_lieu(|l| {
            let son = |evs: &[(u32, Ev)]| {
                let (c, mut m) = Moteur::nouveau(48_000.0);
                for (p, v) in c.p.va(l, true, true) { c.p.ecrit(p, v); }
                m.cale();
                let (mut g, mut d) = (vec![0.0; 192_000], vec![0.0; 192_000]);
                m.rend(&mut g, &mut d, evs, None);
                g
            };
            // un geste sans effet au même moment : le son est calculé par les mêmes blocs
            let doigt = son(&[(0, note(60)), (9600, Ev::Molette(0.0))]);
            assert!(doigt == son(&[(0, Ev::Pedale(true)), (0, note(60)), (9600, fin(60))]), "{}", LIEUX[l].nom.0);
            assert!(doigt != son(&[(0, note(60)), (9600, fin(60))]));
        });
    }

    /// La première note d'un fichier s'entend, même ouvert dans un lieu qui a un arpège.
    #[test]
    fn premiere_note_du_fichier() {
        let (c, mut m) = Moteur::nouveau(48_000.0);
        c.p.ecrit(ARPEGE, 1.0);
        tourne(&mut m, 0.1, &[]);
        c.p.ecrit(ARPEGE, 0.0);
        c.joue(Some(Arc::new(Morceau { notes: vec![(0.0, note(60))], duree: 2.0, boucle: false, brut: true })));
        tourne(&mut m, 0.2, &[]);
        assert_eq!(m.voix.iter().filter(|v| v.tenue()).count(), 1);
    }

    /// Toutes les voix sonnent déjà : un nouvel accord garde quand même toutes ses notes.
    #[test]
    fn accord_quand_tout_sonne() {
        for pedale in [false, true] {
            let (_c, mut m) = Moteur::nouveau(48_000.0);
            tourne(&mut m, 0.01, &[(0, Ev::Pedale(pedale))]);
            for k in 0..12 {
                let accord = [0, 4, 7, 11, 14, 17, 21, 24, 28, 31].map(|i| 36 + k + i);
                tourne(&mut m, 0.2, &accord.map(|t| (0, note(t))));
                assert!(accord.iter().all(|t| m.voix.iter().any(|v| v.tenue() && v.touche == *t)), "accord {k}, pédale {pedale}");
                tourne(&mut m, 0.1, &accord.map(|t| (0, fin(t))));
            }
        }
    }

    /// Un morceau avec un arpège : molettes droites, rien ne passe pour un geste des mains, et il ne va pas plus vite que l'arpège.
    #[test]
    fn arpege_et_morceau() {
        let (c, mut m) = Moteur::nouveau(48_000.0);
        c.p.ecrit(TEMPO, tempo(132.0));
        tourne(&mut m, 0.33, &[(0, Ev::Expression(0.0)), (0, Ev::Molette(1.0)), (0, note(60)), (0, note(64))]);
        c.p.ecrit(ARPEGE, 1.0);
        tourne(&mut m, 0.01, &[]);
        assert!(m.temps < 0.03 && m.rang == 1, "l'arpège part du geste : {} {}", m.temps, m.rang);
        tourne(&mut m, 0.1, &[(0, fin(60)), (0, fin(64))]);
        let _ = c.vus.lock().unwrap().try_iter().count();
        c.joue(Some(Arc::new(Morceau { notes: vec![(0.0, note(60))], duree: 100.0, boucle: false, brut: true })));
        tourne(&mut m, 20.0, &[]);
        assert_eq!((m.expression, m.molette), (1.0, 0.0));
        assert!((m.pos - 44.0).abs() < 1e-3, "{}", m.pos);
        assert!(c.vus.lock().unwrap().try_iter().all(|v| !matches!(v.quoi, Quoi::Entree(Ev::Note { .. }))));
    }

    /// Entre deux échos très espacés, le moteur ne s'endort pas.
    #[test]
    fn echo_lent() {
        let (c, mut m) = Moteur::nouveau(48_000.0);
        for (p, v) in [(NATURE, 0.0), (DISTANCE, 0.0), (ECHO, 1.0), (TEMPS_ECHO, 1.0), (TEMPO, tempo(48.0)), (DECLIN, 0.3), (MAINTIEN, 0.0), (RELACHE, 0.0)] { c.p.ecrit(p, v); }
        m.cale();
        tourne(&mut m, 17.0, &[(0, note(60)), (4000, fin(60))]);
        assert!(tourne(&mut m, 12.0, &[]) > 1e-3);
    }

    fn tenues(m: &Moteur) -> usize { m.voix.iter().filter(|v| v.tenue()).count() }

    /// Un accord tenu, puis un lieu où les notes glissent : rien ne reste coincé, dans quelque ordre qu'on lâche.
    #[test]
    fn accord_puis_lieu_qui_glisse() {
        for ordre in [[60, 64, 67], [60, 67, 64], [64, 60, 67], [64, 67, 60], [67, 60, 64], [67, 64, 60]] {
            let (c, mut m) = Moteur::nouveau(48_000.0);
            let va = |l| for (p, v) in c.p.va(l, true, true) { c.p.ecrit(p, v); };
            va(1);
            tourne(&mut m, 0.1, &[(0, note(60)), (1, note(64)), (2, note(67))]);
            va(5);
            tourne(&mut m, 0.1, &[(900, fin(ordre[0])), (1800, fin(ordre[1])), (2700, fin(ordre[2]))]);
            assert_eq!((tenues(&m), m.tenues.len()), (0, 0), "{ordre:?}");
            assert!(c.touches.iter().all(|t| t.load(Relaxed) == 0), "{ordre:?}");
        }
    }

    /// La même touche sur deux claviers ou deux pistes : la première fin ne coupe pas l'autre, et aucune ne se perd.
    #[test]
    fn meme_touche_deux_fois() {
        let (n, f) = (|canal, id| Ev::Note { touche: 60, vel: 0.8, canal, id }, |canal, id| Ev::Fin { touche: 60, canal, id });
        for (a, b, reste) in [((0, 1), (0, 2), 1), ((0, -1), (9, -1), 1), ((0, -1), (0, -1), 0)] {
            let (_c, mut m) = Moteur::nouveau(48_000.0);
            tourne(&mut m, 0.05, &[(0, n(a.0, a.1)), (9, n(b.0, b.1)), (99, f(a.0, a.1))]);
            assert_eq!((tenues(&m), m.tenues.len()), (reste, reste), "{a:?} {b:?}");
            // un numéro inconnu finit quand même une note
            tourne(&mut m, 0.05, &[(0, f(3, 77))]);
            assert_eq!((tenues(&m), m.tenues.len()), (0, 0));
        }
        // dans un fichier, une fin de trop sur une piste ne coupe pas l'autre
        let (c, mut m) = Moteur::nouveau(48_000.0);
        c.joue(Some(Arc::new(Morceau { notes: vec![(0.0, n(1, -1)), (0.0, n(2, -1)), (0.1, f(1, -1)), (0.2, f(1, -1))], duree: 2.0, boucle: false, brut: true })));
        tourne(&mut m, 0.5, &[]);
        assert_eq!((tenues(&m), m.tenues.len()), (1, 1));
    }

    /// Un son frappé s'éteint avant la touche : l'écran et le fichier MIDI ont quand même sa fin, une seule fois.
    #[test]
    fn fin_d_un_son_deja_eteint() {
        let (c, mut m) = Moteur::nouveau(48_000.0);
        for p in [MAINTIEN, DECLIN] { c.p.ecrit(p, 0.0); }
        let fins = || c.vus.lock().unwrap().try_iter().filter_map(|v| if let Quoi::Fin(t) = v.quoi { Some(t) } else { None }).collect::<Vec<_>>();
        tourne(&mut m, 5.0, &[(0, note(60)), (1, note(64)), (2, note(67))]);
        assert_eq!((tenues(&m), m.tenues.len(), fins()), (0, 3, vec![]));
        tourne(&mut m, 0.1, &[(0, fin(60)), (1, note(64)), (2, Ev::Silence)]);
        assert_eq!(fins(), [60, 64, 64, 67]);
        assert!(c.touches.iter().all(|t| t.load(Relaxed) == 0));
    }

    /// Dans un lieu qui glisse, une touche reprise par un autre clavier, ou retrouvée après une autre, finit d'abord sa première frappe.
    #[test]
    fn glisse_sans_frappe_perdue() {
        let (n, f) = (|touche, canal| Ev::Note { touche, vel: 0.8, canal, id: -1 }, |touche, canal| Ev::Fin { touche, canal, id: -1 });
        let (c, mut m) = Moteur::nouveau(48_000.0);
        for (p, v) in [(GLISSE, 0.5), (MAINTIEN, 0.0), (DECLIN, 0.0)] { c.p.ecrit(p, v); }
        tourne(&mut m, 0.1, &[(0, n(60, 0)), (99, n(60, 1)), (999, f(60, 0)), (1999, f(60, 1))]);
        tourne(&mut m, 5.0, &[(0, n(60, 0))]);
        assert_eq!((tenues(&m), m.tenues.len()), (0, 1));
        tourne(&mut m, 0.1, &[(0, n(64, 0)), (999, f(64, 0)), (1999, f(60, 0))]);
        let mut dites = [false; 128];
        for v in c.vus.lock().unwrap().try_iter() {
            let (t, frappe) = match v.quoi { Quoi::Note(t, _) => (t, true), Quoi::Fin(t) => (t, false), _ => continue };
            assert_ne!(std::mem::replace(&mut dites[t as usize], frappe), frappe, "{t} {frappe}");
        }
        assert!(!dites.contains(&true));
    }

    /// Un morceau se termine : ses notes et ses molettes s'en vont, la note que le doigt tient reste.
    #[test]
    fn fin_du_morceau() {
        let (c, mut m) = Moteur::nouveau(48_000.0);
        tourne(&mut m, 0.1, &[(0, note(72))]);
        c.joue(Some(Arc::new(Morceau { notes: vec![(0.0, note(60)), (0.1, Ev::Inflexion(1.0)), (0.1, Ev::Pedale(true)), (0.2, fin(60)), (0.3, Ev::Expression(0.0))], duree: 0.5, boucle: false, brut: true })));
        tourne(&mut m, 0.5, &[]);
        assert_eq!((c.fini.load(Relaxed), tenues(&m), m.tenues.len(), m.pedale, m.expression), (1, 1, 1, false, 0.0));
        // la fin du morceau reste éteinte jusqu'au prochain geste
        tourne(&mut m, 0.1, &[(0, fin(72))]);
        assert_eq!(m.expression, 0.0);
        tourne(&mut m, 0.1, &[(0, note(64))]);
        assert_eq!((m.expression, m.inflexion, tenues(&m)), (1.0, 0.0, 1));
        // de vieux claviers disent « plus aucune touche » dès qu'on lève la dernière : la pédale tient quand même
        tourne(&mut m, 0.1, &[(0, Ev::Pedale(true)), (1, Ev::Leve)]);
        assert_eq!((tenues(&m), m.tenues.len()), (1, 1));
        tourne(&mut m, 0.1, &[(0, Ev::Pedale(false))]);
        assert_eq!((tenues(&m), m.tenues.len()), (0, 0));
    }

    /// La musique du projet démarre pendant l'écoute : il ne reste que ses notes à elle.
    #[test]
    fn projet_qui_demarre() {
        let (c, mut m) = Moteur::nouveau(48_000.0);
        c.joue(Some(Arc::new(morceau(0, 2, true))));
        let mut rend = |joue, evs: &[(u32, Ev)]| { let (mut g, mut d) = ([0.0; 480], [0.0; 480]); m.rend(&mut g, &mut d, evs, Some(Hote { tempo: 120.0, joue, temps: 0.0 })); m.tenues.iter().map(|t| t.touche).collect::<Vec<_>>() };
        for _ in 0..100 { rend(false, &[]); }
        assert_eq!(rend(true, &[(0, note(30))]), [30]);
        c.joue(None);
        assert_eq!(rend(true, &[]), [30]);
    }

    /// Une frappe plus courte qu'un tour du son s'entend quand même.
    #[test]
    fn frappe_tres_courte() {
        let (c, mut m) = Moteur::nouveau(48_000.0);
        tourne(&mut m, 0.005, &[]);
        c.envoie(note(60));
        c.envoie(fin(60));
        tourne(&mut m, 0.005, &[]);
        assert_eq!(tenues(&m), 1);
        tourne(&mut m, 0.005, &[]);
        assert_eq!((tenues(&m), m.tenues.len()), (0, 0));
        assert!(m.voix.iter().any(|v| v.env > 0.0));
    }

    /// Un morceau suit ses changements de tempo, sauf si la main a repris le curseur.
    #[test]
    fn tempo_du_morceau() {
        for (mains, attendu) in [(0u64, [0, 48_000, 64_000]), (1 << TEMPO, [0, 24_000, 48_000])] {
            let (c, mut m) = Moteur::nouveau(48_000.0);
            c.mains.store(mains, Relaxed);
            let regle = |b: f32| Ev::Reglage(TEMPO as u8, tempo(b));
            c.p.ecrit(TEMPO, tempo(120.0));
            c.joue(Some(Arc::new(Morceau { notes: vec![(0.0, regle(60.0)), (0.0, note(60)), (1.0, regle(180.0)), (1.0, note(64)), (2.0, note(67))], duree: 2.5, boucle: false, brut: true })));
            tourne(&mut m, 2.0, &[]);
            let l: Vec<u64> = c.vus.lock().unwrap().try_iter().filter_map(|v| matches!(v.quoi, Quoi::Note(..)).then_some(v.quand)).collect();
            assert!(l.iter().zip(attendu).all(|(a, b)| a.abs_diff(b) < 3) && l.len() == 3, "{l:?}");
            assert_eq!((bpm(c.p.lit(TEMPO)).round(), c.fini.load(Relaxed)), (if mains == 0 { 180.0 } else { 120.0 }, 1));
        }
    }
}
