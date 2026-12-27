//! Le MIDI : messages d'un clavier, fichiers .mid lus et écrits.
use crate::params::{N, TEMPO, tempo};
use crate::son::{Commun, Ev, Morceau};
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

#[test]
fn entrees_a_ecouter() {
    let garde = |l: &[&'static str]| a_ecouter(l.to_vec(), |x| x);
    assert_eq!(garde(&["KeyLab 61 DAW", "KeyLab 61 MIDI", "Dawson Piano"]), ["KeyLab 61 MIDI", "Dawson Piano"]);
    assert_eq!(garde(&["KeyLab mkII 61", "MIDIIN2 (KeyLab mkII 61)", "Launchkey MK4 37 MIDI", "MIDIIN2 (Launchkey MK4 37 MIDI)"]), ["KeyLab mkII 61", "Launchkey MK4 37 MIDI"]);
    assert_eq!(garde(&["Oxygen Pro 49", "MIDIIN2 (Oxygen Pro 49)", "MIDIIN3 (Oxygen Pro 49)", "MIDIIN2 (Autre)"]), ["Oxygen Pro 49", "MIDIIN2 (Oxygen Pro 49)", "MIDIIN2 (Autre)"]);
    assert_eq!(garde(&["Komplete Kontrol DAW - 1"]), ["Komplete Kontrol DAW - 1"]);
}

#[test]
fn notes_en_double() {
    let (commun, rx, _vus) = Commun::nouveau(48_000.0);
    let o = Oreille::nouvelle(commun);
    // (entrée, force ou 0 pour la fin, moment), et si le message est un double
    for (k, force, ms, double) in [
        (1, 90, 5, false), (2, 90, 6, true), (1, 0, 100, false), (2, 0, 101, true), // deux entrées qui disent la même chose
        (1, 90, 200, false), (1, 90, 210, false), (2, 70, 211, false), (1, 0, 212, false), (2, 0, 213, false), // une note répétée, puis reprise sur un autre clavier : chacun finit la sienne
        (3, 70, 229, true), (3, 70, 260, false),
    ] {
        let e = message(&[0x90, 60, force]).unwrap();
        assert_eq!(o.double(k, e, ms), double, "{k} {force} {ms}");
    }
    assert!(!o.double(2, message(&[0x90, 61, 70]).unwrap(), 261));
    // un clavier débranché lâche tout, un clavier de plus ne dérange pas
    let l = |k: &[usize]| k.iter().map(|k| (*k, String::new())).collect();
    o.montre(0, l(&[1]), None);
    o.montre(0, l(&[1, 2]), None);
    o.montre(1, l(&[9]), None);
    o.montre(0, l(&[1, 2]), None);
    assert!(rx.try_recv().is_err() && o.noms().len() == 3);
    for (sorte, reste) in [(0, l(&[2])), (1, l(&[]))] {
        o.montre(sorte, reste, None);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [Ev::Silence, Ev::Repos]);
    }
}

#[test]
fn clavier_mpe() {
    let (commun, rx, _vus) = Commun::nouveau(48_000.0);
    let o = Oreille::nouvelle(commun);
    let recu = |k, l: &[[u8; 3]]| { for m in l { o.recoit(k, m); } rx.try_iter().collect::<Vec<_>>() };
    // un clavier ordinaire garde sa molette, quel que soit son canal
    assert_eq!(recu(1, &[[0x94, 60, 90], [0x94, 64, 90], [0x94, 67, 90], [0xE4, 127, 127]]).last(), Some(&Ev::Inflexion(1.0)));
    // un canal par doigt : seul le premier canal plie toutes les notes
    let l = recu(2, &[[0x91, 60, 80], [0x92, 64, 80], [0xD2, 90, 0], [0x93, 67, 80], [0xD2, 0, 0], [0xE2, 0, 0], [0xD3, 90, 0], [0xB1, 74, 10], [0x94, 69, 80], [0xE0, 127, 127]]);
    assert!(matches!(l[..], [Ev::Note { id: 2, canal: 1, .. }, Ev::Note { .. }, Ev::Pression(_), Ev::Inflexion(0.0), Ev::Pression(0.0), Ev::Note { .. }, Ev::Note { .. }, Ev::Inflexion(1.0)]), "{l:?}");
    // chacune de ses notes commence par un CC 74 : Lumière revient où elle était
    let (p, v) = (crate::params::LUMIERE, o.commun.p.lit(crate::params::LUMIERE));
    let l = recu(3, &[[0xB1, 74, 9], [0x91, 60, 70], [0xB2, 74, 9], [0x92, 64, 70], [0xB3, 74, 9], [0x93, 67, 70], [0xB3, 74, 99]]);
    assert!(matches!(l[..], [.., Ev::Pression(0.0), Ev::Reglage(q, x), Ev::Note { .. }] if (q as usize, x) == (p, v)), "{l:?}");
    // les premiers curseurs d'un nanoKONTROL2 se lient comme les autres
    assert!([0, 6, 32, 38].iter().all(|&cc| message(&[0xB0, cc, 127]) == Some(Ev::Bouton(cc, 1.0))));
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

struct Lecteur<'a>(&'a [u8]);
impl<'a> Lecteur<'a> {
    fn prend(&mut self, n: usize) -> Option<&'a [u8]> { let (a, b) = self.0.split_at_checked(n)?; self.0 = b; Some(a) }
    fn octet(&mut self) -> Option<u8> { self.prend(1).map(|a| a[0]) }
    fn nombre(&mut self, n: usize) -> Option<u32> { self.prend(n).map(|a| a.iter().fold(0, |x, &o| x << 8 | o as u32)) }
    fn variable(&mut self) -> Option<u32> { let mut x = 0u32; for _ in 0..4 { let o = self.octet()?; x = x << 7 | (o & 127) as u32; if o < 128 { return Some(x); } } None }
}

/// Pourquoi un fichier ne se joue pas.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Refus { PasMidi, Batterie }

/// Ce qu'il y a dans un fichier, compté en tics : division, tempos (microsecondes par temps), notes et gestes, fin, et s'il y a de la batterie.
struct Contenu { division: u32, tempos: Vec<(u64, f64)>, /** Quand, sur quel canal, et quoi. */ gestes: Vec<(u64, u8, Ev)>, fin: u64, batterie: bool }

fn contenu(d: &[u8]) -> Option<Contenu> {
    let mut f = Lecteur(d);
    if f.prend(4)? != b"MThd" { return None; }
    let n = f.nombre(4)? as usize;
    let mut e = Lecteur(f.prend(n)?);
    let (_, _, division) = (e.nombre(2)?, e.nombre(2)?, e.nombre(2)?);
    let (mut tempos, mut gestes, mut fin, mut batterie) = (Vec::new(), Vec::new(), 0u64, false);
    while let (Some(nom), Some(n)) = (f.prend(4), f.nombre(4)) {
        // un fichier coupé reste lisible jusqu'où il va
        let corps = f.prend((n as usize).min(f.0.len()))?;
        if nom != b"MTrk" { continue; }
        let (mut p, mut t, mut statut) = (Lecteur(corps), 0u64, 0u8);
        let mut piste = || -> Option<()> {
            loop {
                t += p.variable()? as u64;
                let o = *p.0.first()?;
                let s = if o >= 0x80 { p.octet(); o } else { statut };
                // des logiciels ne redisent pas leur statut après un texte : seul celui d'une note ou d'un geste se retient
                if s < 0xF0 { statut = s; }
                match s {
                    0xFF => {
                        let genre = p.octet()?;
                        let n = p.variable()? as usize;
                        let c = p.prend(n)?;
                        if genre == 0x51 && c.len() == 3 { tempos.push((t, (c[0] as u32) as f64 * 65536.0 + c[1] as f64 * 256.0 + c[2] as f64)); }
                        if genre == 0x2F { fin = fin.max(t); return Some(()); }
                    }
                    0xF0 | 0xF7 => { let n = p.variable()? as usize; p.prend(n)?; }
                    0x80..=0xEF => {
                        let m = if matches!(statut & 0xF0, 0xC0 | 0xD0) { [statut, p.octet()?, 0] } else { [statut, p.octet()?, p.octet()?] };
                        // le canal 10 est celui de la batterie : ce n'est pas une mélodie
                        if statut & 15 == 9 { batterie = true; } else if let Some(e) = message(&m) { gestes.push((t, statut & 15, e)); }
                    }
                    _ => return None,
                }
            }
        };
        piste();
    }
    Some(Contenu { division, tempos, gestes, fin, batterie })
}

/// Remet les gestes dans l'ordre. Dans un fichier à plusieurs instruments, la pédale d'un canal ne tient que ses notes à lui, et ses molettes ne tordent pas celles des autres.
fn en_ordre(mut l: Vec<(u64, u8, Ev)>) -> Vec<(u64, Ev)> {
    l.sort_by_key(|g| g.0);
    // une note finie au moment où elle commence dure un tic, sinon sa fin passerait avant elle. Refrappée aussitôt, elle n'attend pas : elle couperait la suivante
    let mut debuts = std::collections::HashMap::<(u8, u8), std::collections::VecDeque<u64>>::new();
    for i in 0..l.len() {
        let (t, c, e) = l[i];
        match e {
            Ev::Note { touche, .. } => debuts.entry((c, touche)).or_default().push_back(t),
            Ev::Fin { touche, .. } => if debuts.get_mut(&(c, touche)).and_then(|d| d.pop_front()) == Some(t)
                && !l[i + 1..].iter().take_while(|g| g.0 == t).any(|g| g.1 == c && matches!(g.2, Ev::Note { touche: k, .. } if k == touche)) { l[i].0 += 1; },
            _ => {}
        }
    }
    l.sort_by_key(|g| (g.0, !matches!(g.2, Ev::Fin { .. })));
    let canaux = l.iter().filter(|g| matches!(g.2, Ev::Note { .. })).fold(0u16, |c, g| c | 1 << g.1);
    if canaux.count_ones() < 2 { return l.into_iter().filter(|g| canaux >> g.1 & 1 == 1).map(|g| (g.0, g.2)).collect(); }
    let (mut o, mut pedales, mut tenues, dernier) = (Vec::with_capacity(l.len()), 0u16, Vec::<(u8, u8)>::new(), l.last().map_or(0, |g| g.0));
    let fin = |t: u64, (canal, touche): (u8, u8)| (t, Ev::Fin { touche, canal, id: -1 });
    for (t, c, e) in l {
        match e {
            Ev::Pedale(true) => pedales |= 1 << c,
            Ev::Pedale(false) | Ev::Repos => { pedales &= !(1 << c); o.extend(tenues.extract_if(.., |x| x.0 == c).map(|x| fin(t, x))); }
            Ev::Fin { touche, .. } if pedales >> c & 1 == 1 => if !tenues.contains(&(c, touche)) { tenues.push((c, touche)); },
            Ev::Note { touche, .. } => { o.extend(tenues.extract_if(.., |x| *x == (c, touche)).map(|x| fin(t, x))); o.push((t, e)); }
            Ev::Fin { .. } => o.push((t, e)),
            _ => {}
        }
    }
    o.extend(tenues.into_iter().map(|x| fin(dernier, x)));
    o
}

/// Lit un fichier MIDI. Le morceau est en temps, avec ses changements de tempo.
pub fn lit(d: &[u8]) -> Result<Morceau, Refus> {
    let Contenu { division, mut tempos, gestes, fin, batterie } = contenu(d).ok_or(Refus::PasMidi)?;
    let gestes = en_ordre(gestes);
    // certains fichiers comptent en images de film : on les lit à 120 temps par minute
    let ppq = if division & 0x8000 != 0 { tempos.clear(); ((256 - (division >> 8 & 255)) * (division & 255)).max(1) as f64 * 0.5 } else { (division & 0x7FFF).max(1) as f64 };
    if !tempos.iter().any(|t| t.0 == 0) { tempos.insert(0, (0, 500_000.0)); }
    // au-delà de ce que le curseur sait montrer, on compte en temps deux fois plus longs ou plus courts : la vitesse reste la même
    let allure = |us: f64| { let (mut b, mut k) = (60e6 / us.max(1.0), 1.0); while b > 300.0 { b *= 0.5; k *= 0.5; } while b < 20.0 { b *= 2.0; k *= 2.0; } (Ev::Reglage(TEMPO as u8, tempo(b as f32)), k) };
    // au même moment : le tempo, les fins de notes, puis le reste, dans l'ordre du fichier
    let mut l: Vec<(u64, u8, Ev, f64)> = tempos.iter().map(|&(t, us)| { let (e, k) = allure(us); (t, 0, e, k) }).collect();
    l.extend(gestes.iter().map(|&(t, e)| (t, if matches!(e, Ev::Fin { .. }) { 1 } else { 2 }, e, 0.0)));
    l.sort_by_key(|e| (e.0, e.1));
    let Some((note, ouverte)) = l.iter().rev().find_map(|e| match e.2 { Ev::Note { .. } => Some((e.0, true)), Ev::Fin { .. } => Some((e.0, false)), _ => None }).filter(|_| gestes.iter().any(|g| matches!(g.1, Ev::Note { .. }))) else { return Err(if batterie { Refus::Batterie } else { Refus::PasMidi }) };
    // un marqueur de fin perdu très loin ne compte pas : le morceau s'arrête avec sa dernière note, ou la pédale qui la tient
    let mesure = |n: f64| (ppq * n) as u64;
    let fin = if ouverte { fin.clamp(note + mesure(1.0), note + mesure(4.0)) } else { gestes.iter().map(|g| g.0).max().unwrap_or(0).clamp(note, note + mesure(8.0)) };
    let (mut t, mut avant, mut k, mut notes, mut debut, mut duree) = (0.0, 0, 1.0, Vec::with_capacity(l.len()), None, 0.0);
    for (q, _, e, kk) in l.into_iter().take_while(|e| e.0 <= fin) {
        t += (q - avant) as f64 / ppq * k;
        avant = q;
        if kk > 0.0 { k = kk; }
        // le silence du début est coupé
        if debut.is_none() && matches!(e, Ev::Note { .. }) { debut = Some((t - 0.3f64).max(0.0)); }
        notes.push((t, e));
        duree = t + (fin - q) as f64 / ppq * k;
    }
    let debut = debut.unwrap_or(0.0);
    for n in &mut notes { n.0 = (n.0 - debut).max(0.0); }
    Ok(Morceau { notes, duree: duree - debut + 0.1, boucle: false, brut: true })
}

/// Écrit un fichier MIDI. Tout est en temps. `notes` : quand, touche, force (0 : fin de note). `tempos` : quand, battements par minute.
pub fn ecrit(notes: &[(f64, u8, f32)], tempos: &[(f64, f32)], nom: &str) -> Vec<u8> {
    fn variable(o: &mut Vec<u8>, x: u32) { for d in [21, 14, 7] { if x >> d > 0 { o.push((x >> d & 127) as u8 | 128); } } o.push(x as u8 & 127); }
    let tic = |t: f64| (t.max(0.0) * 480.0).round() as u32;
    let mut p = vec![0, 0xFF, 0x03];
    variable(&mut p, nom.len() as u32);
    p.extend(nom.as_bytes());
    let mut l: Vec<(u32, u8, Vec<u8>)> = tempos.iter().map(|&(t, b)| (tic(t), 0, [&[0xFF, 0x51, 3], &((60e6 / b as f64).round() as u32).to_be_bytes()[1..]].concat())).collect();
    let mut frappes = [usize::MAX; 128];
    for &(t, touche, v) in notes {
        let (t, k) = (tic(t), touche & 127);
        // finie ou refrappée au tic de sa frappe : sa fin passerait avant elle, et elle ne finirait jamais
        if let Some(n) = l.get_mut(frappes[k as usize]) && n.0 == t { n.2[2] = 0; }
        if v > 0.0 { frappes[k as usize] = l.len(); }
        l.push((t, if v > 0.0 { 2 } else { 1 }, vec![0x90, k, if v > 0.0 { ((v * 127.0).round() as u8).clamp(1, 127) } else { 0 }]));
    }
    l.sort_by_key(|n| (n.0, n.1));
    let mut avant = 0;
    for (t, _, o) in l { variable(&mut p, t - avant); avant = t; p.extend(o); }
    p.extend([0, 0xFF, 0x2F, 0]);
    let mut o = b"MThd\0\0\0\x06\0\0\0\x01\x01\xE0MTrk".to_vec();
    o.extend((p.len() as u32).to_be_bytes());
    o.extend(p);
    o
}

/// Deux instruments : la pédale et le volume de l'un ne touchent pas l'autre. Une note sans durée s'arrête quand même.
#[test]
fn fichier_a_deux_instruments() {
    let piste = |l: &[u8]| [b"MTrk".to_vec(), (l.len() as u32 + 4).to_be_bytes().to_vec(), l.to_vec(), vec![0, 0xFF, 0x2F, 0]].concat();
    let a = piste(&[0, 0xB0, 64, 127, 0, 0x90, 60, 90, 96, 0x80, 60, 0, 96, 0xB0, 64, 0, 0, 0xB0, 11, 0]);
    let b = piste(&[0, 0x91, 48, 90, 0x83, 0x60, 0x81, 48, 0, 0, 0x91, 50, 90, 0, 0x81, 50, 0]);
    let m = lit(&[b"MThd\0\0\0\x06\0\x01\0\x02\0\x60".to_vec(), a, b].concat()).unwrap();
    let l: Vec<(f64, Ev)> = m.notes.into_iter().filter(|n| !matches!(n.1, Ev::Reglage(..))).collect();
    assert!(l.iter().all(|n| matches!(n.1, Ev::Note { .. } | Ev::Fin { .. })) && matches!(l[5].1, Ev::Fin { touche: 50, .. }), "{l:?}");
    assert_eq!(l.iter().map(|n| (n.0 * 100.0).round() / 100.0).collect::<Vec<_>>(), [0.0, 0.0, 2.0, 5.0, 5.0, 5.01]);
    // une piste vidée de ses notes ne règle pas l'autre, et un texte au milieu n'arrête pas la lecture
    let a = piste(&[0, 0x90, 60, 90, 0, 0xFF, 1, 2, 65, 66, 96, 60, 0, 0, 64, 90, 96, 64, 0]);
    let m = lit(&[b"MThd\0\0\0\x06\0\x01\0\x02\0\x60".to_vec(), a, piste(&[0, 0xB1, 11, 0])].concat()).unwrap();
    assert!(matches!(m.notes[1..], [(_, Ev::Note { touche: 60, .. }), (_, Ev::Fin { touche: 60, .. }), (_, Ev::Note { touche: 64, .. }), (_, Ev::Fin { touche: 64, .. })]), "{:?}", m.notes);
    // une note sans durée, refrappée au même moment, ne coupe pas la suivante
    let m = lit(&[b"MThd\0\0\0\x06\0\x01\0\x01\0\x60".to_vec(), piste(&[0, 0x90, 60, 90, 0, 60, 0, 0, 60, 90, 96, 60, 0])].concat()).unwrap();
    assert!(matches!(m.notes[1..], [(_, Ev::Fin { .. }), (_, Ev::Note { .. }), (_, Ev::Note { .. }), (1.0, Ev::Fin { .. })]), "{:?}", m.notes);
}

#[test]
fn ecrit_puis_relit() {
    let l = [(1.0, 60, 0.8), (1.0, 64, 0.5), (2.0, 60, 0.0), (2.0, 60, 0.9), (800.0, 64, 0.0), (801.0, 60, 0.0)];
    // le deuxième tempo est trop lent pour le curseur : 15 devient 30, en temps deux fois plus courts
    let m = lit(&ecrit(&l, &[(0.0, 125.0), (800.0, 15.0)], "Été")).unwrap();
    let regle = |b: f32| Ev::Reglage(TEMPO as u8, tempo(b));
    assert!(m.notes.len() == 8 && m.notes[0].1 == regle(125.0) && matches!(m.notes[6].1, Ev::Reglage(..) | Ev::Fin { .. }), "{:?}", m.notes);
    let Some(Ev::Reglage(_, v)) = m.notes.iter().map(|n| n.1).filter(|e| matches!(e, Ev::Reglage(..))).next_back() else { panic!() };
    assert!((crate::params::bpm(v) - 30.0).abs() < 0.01);
    assert!((m.notes[1].0 - 0.3).abs() < 0.002 && (m.duree - 801.4).abs() < 0.01, "{} {}", m.notes[1].0, m.duree);
    assert!(matches!(m.notes[3].1, Ev::Fin { touche: 60, .. }) && matches!(m.notes[4].1, Ev::Note { touche: 60, .. }));
    // finie ou refrappée au même instant : une frappe garde toujours sa fin
    let m = lit(&ecrit(&[(1.0, 64, 0.8), (1.0, 64, 0.0), (1.0, 64, 0.8), (2.0, 64, 0.0), (3.0, 64, 0.8), (3.0, 64, 0.0)], &[(0.0, 120.0)], "")).unwrap();
    let frappes: Vec<usize> = (0..m.notes.len()).filter(|&k| matches!(m.notes[k].1, Ev::Note { .. })).collect();
    assert!(frappes.len() == 1 && matches!(m.notes[frappes[0] + 1].1, Ev::Fin { touche: 64, .. }), "{:?}", m.notes);
    // un fichier abîmé ne fait jamais planter
    let bon = ecrit(&l, &[(0.0, 90.0)], "x");
    for k in 0..bon.len() { let _ = lit(&bon[..k]); let mut b = bon.clone(); b[k] ^= 0xFF; let _ = lit(&b); }
}
