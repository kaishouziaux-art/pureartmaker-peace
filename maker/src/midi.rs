//! Le MIDI : les messages de tous les claviers branchés.
use crate::params::N;
use crate::son::{Commun, Ev};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Tous les claviers branchés passent par ici : leurs messages vont au son, et l'écran voit leurs noms.
pub struct Oreille {
    commun: Arc<Commun>,
    debut: Instant,
    /// Le numéro et le nom de chaque entrée ouverte, à fil puis Bluetooth, et un clavier branché qu'un autre logiciel garde pour lui.
    entrees: Mutex<([Vec<(usize, String)>; 2], Option<String>)>,
    /// Celle qui vient de jouer.
    derniere: AtomicUsize,
    /// La dernière frappe de chaque touche : son moment, son entrée et sa force.
    frappes: [AtomicU64; 128],
    /// L'entrée dont la dernière frappe de cette touche était un double, ou zéro : sa fin ne compte pas non plus.
    doubles: [AtomicUsize; 128],
    /// Les canaux d'où viennent les notes de chaque entrée, et où était le réglage du bouton 74 avant qu'un doigt ne le tourne.
    canaux: Mutex<Vec<(usize, u16, Option<(usize, f32)>)>>,
}

impl Oreille {
    pub fn nouvelle(commun: Arc<Commun>) -> Oreille { Oreille { commun, debut: Instant::now(), entrees: Default::default(), derniere: AtomicUsize::new(0), frappes: std::array::from_fn(|_| AtomicU64::new(0)), doubles: std::array::from_fn(|_| AtomicUsize::new(0)), canaux: Default::default() } }

    /// Un message de l'entrée `k`, tel que le clavier l'envoie. Les numéros d'entrée partent de un.
    pub fn recoit(&self, k: usize, m: &[u8]) {
        let Some(mut e) = message(m) else { return };
        if self.doigt(k, m[0] & 15, e) || self.double(k, e, self.debut.elapsed().as_millis() as u64) { return; }
        // deux claviers peuvent tenir la même touche : chacun finit la sienne
        if let Ev::Note { id, .. } | Ev::Fin { id, .. } = &mut e { *id = k as i32; }
        self.commun.envoie(e);
    }

    /// Un clavier MPE (Seaboard, LinnStrument…) donne un canal à chaque doigt, jamais le premier. Le geste d'un seul doigt plierait toutes les notes : on le laisse.
    fn doigt(&self, k: usize, canal: u8, e: Ev) -> bool {
        let Ok(mut l) = self.canaux.lock() else { return false };
        let i = l.iter().position(|x| x.0 == k).unwrap_or_else(|| { l.push((k, 0, None)); l.len() - 1 });
        let mpe = |c: u16| c & 1 == 0 && c.count_ones() > 2;
        let avant = mpe(l[i].1);
        if let Ev::Note { .. } = e { l[i].1 |= 1 << canal; }
        // on ne le sait qu'au troisième doigt : ce que les premiers ont plié, appuyé ou tourné revient, leur retour à zéro ne passera plus
        if mpe(l[i].1) && !avant {
            for e in [Ev::Inflexion(0.0), Ev::Pression(0.0)] { self.commun.envoie(e); }
            if let Some((p, v)) = l[i].2 { self.commun.regle(p, v); }
        }
        if canal > 0 && matches!(e, Ev::Bouton(74, _)) && l[i].2.is_none() {
            let p = self.commun.boutons[74].load(Relaxed) as usize;
            l[i].2 = (p < N).then(|| (p, self.commun.p.lit(p)));
        }
        canal > 0 && mpe(l[i].1) && matches!(e, Ev::Bouton(74, _) | Ev::Inflexion(_) | Ev::Pression(_))
    }

    /// Un clavier à deux entrées, ou relié à la fois par un fil et sans fil, envoie chaque note deux fois : la première seule compte, avec sa fin à elle.
    fn double(&self, k: usize, e: Ev, ms: u64) -> bool {
        let (Ev::Note { touche, .. } | Ev::Fin { touche, .. }) = e else { return false };
        let (frappe, double) = (&self.frappes[touche as usize & 127], &self.doubles[touche as usize & 127]);
        let etait = double.compare_exchange(k, 0, Relaxed, Relaxed).is_ok();
        let Ev::Note { vel, .. } = e else { return etait };
        self.derniere.store(k, Relaxed);
        let (avant, force) = (frappe.load(Relaxed), (vel * 127.0) as u64);
        if avant as u32 >> 8 != k as u32 && avant & 255 == force && ms - (avant >> 32).min(ms) < 30 { double.store(k, Relaxed); return true; }
        frappe.store(ms << 32 | (k as u64) << 8 | force, Relaxed);
        false
    }

    /// `sorte` : 0, les entrées à fil ; 1, celles en Bluetooth. Chacune a son fil, et ne parle que des siennes.
    pub fn montre(&self, sorte: usize, l: Vec<(usize, String)>, pris: Option<String>) {
        let Ok(mut e) = self.entrees.lock() else { return };
        // un clavier débranché ne relâchera jamais ses touches, ni sa molette
        if e.0[sorte].iter().any(|x| l.iter().all(|y| y.0 != x.0)) { self.commun.envoie(Ev::Silence); self.commun.envoie(Ev::Repos); }
        e.0[sorte] = l;
        if sorte == 0 { e.1 = pris; }
    }
    pub fn noms(&self) -> Vec<String> { self.entrees.lock().map(|e| e.0.iter().flatten().map(|x| x.1.clone()).collect()).unwrap_or_default() }
    /// Celui qui vient de jouer.
    pub fn clavier(&self) -> Option<String> { let k = self.derniere.load(Relaxed); self.entrees.lock().ok()?.0.iter().flatten().find(|x| x.0 == k).map(|x| x.1.clone()) }
    pub fn pris(&self) -> Option<String> { self.entrees.lock().ok()?.1.clone() }
}

/// Sur Windows, l'entrée « studio » de ces claviers n'a qu'un numéro. L'Oxygen Pro d'abord : sa deuxième est une vraie prise MIDI.
const STUDIO: [(&str, &str); 4] = [("oxygen pro", "3"), ("oxygen", "2"), ("keylab", "2"), ("launchkey", "2")];

/// Les entrées à écouter. Beaucoup de claviers en ont une pour les boutons d'un studio (DAW, Mackie…) : ses messages ressemblent à des notes et n'en sont pas. On la laisse, sauf s'il n'y a qu'elle.
pub fn a_ecouter<T>(mut l: Vec<T>, nom: impl Fn(&T) -> &str) -> Vec<T> {
    let studio = |x: &T| {
        let n = nom(x).to_lowercase();
        n.split(|c: char| !c.is_alphanumeric()).any(|m| ["daw", "mcu", "hui", "mackie"].contains(&m))
            || n.strip_prefix("midiin").and_then(|r| r.split_once(" (")).is_some_and(|(k, a)| STUDIO.iter().find(|s| a.contains(s.0)).is_some_and(|s| s.1 == k))
    };
    if !l.iter().all(studio) { l.retain(|x| !studio(x)); }
    l
}

/// Un pilote peut bloquer pour toujours le fil des claviers : on l'attend une seconde, pas plus, et l'app se ferme.
pub fn laisse_finir(fil: std::thread::JoinHandle<()>) {
    for _ in 0..100 { if fil.is_finished() { let _ = fil.join(); return; } std::thread::sleep(std::time::Duration::from_millis(10)); }
}

/// Un message court, tel qu'un clavier l'envoie.
pub fn message(m: &[u8]) -> Option<Ev> {
    let (&s, a, b) = (m.first()?, *m.get(1).unwrap_or(&0) & 127, *m.get(2).unwrap_or(&0) & 127);
    let (canal, v) = (s & 15, b as f32 / 127.0);
    Some(match s & 0xF0 {
        0x90 if b > 0 => Ev::Note { touche: a, vel: v, canal, id: -1 },
        0x80 | 0x90 => Ev::Fin { touche: a, canal, id: -1 },
        0xA0 => Ev::PressionTouche(a, v),
        // 88 : des pianos y mettent le détail de la force, à chaque note
        0xB0 => match a { 1 => Ev::Molette(v), 11 => Ev::Expression(v), 64 => Ev::Pedale(b >= 64), 120 => Ev::Arrete, 121 => Ev::Repos, 123..=127 => Ev::Leve, 88 | 96..=101 => return None, _ => Ev::Bouton(a, v) },
        0xD0 => Ev::Pression(a as f32 / 127.0),
        0xE0 => Ev::Inflexion(((b as i32 * 128 + a as i32 - 8192) as f32 / 8191.0).max(-1.0)),
        _ => return None,
    })
}

/// Sépare les messages d'un paquet : le Mac en met parfois plusieurs bout à bout.
pub fn messages(mut m: &[u8], mut f: impl FnMut(&[u8])) {
    while let Some(&s) = m.first() {
        let n = match s { 0x80..=0xBF | 0xE0..=0xEF | 0xF2 => 3, 0xC0..=0xDF | 0xF1 | 0xF3 => 2, 0xF0 => m.iter().position(|o| *o == 0xF7).map_or(m.len(), |k| k + 1), _ => 1 };
        if n <= m.len() { f(&m[..n]); }
        m = &m[n.min(m.len())..];
    }
}

#[test]
fn doubles_et_debranche() {
    let (c, rx) = Commun::nouveau(Default::default(), 48_000.0);
    let o = Oreille::nouvelle(c);
    for k in [1, 2] { o.recoit(k, &[0x90, 60, 90]); }
    for k in [1, 2] { o.recoit(k, &[0x80, 60, 0]); }
    assert_eq!(rx.try_iter().count(), 2);
    o.montre(0, vec![(1, "A".into())], None);
    o.montre(0, vec![], None);
    assert_eq!(rx.try_iter().collect::<Vec<_>>(), [Ev::Silence, Ev::Repos]);
}
