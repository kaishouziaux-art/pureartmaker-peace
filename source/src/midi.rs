//! Le MIDI : messages d'un clavier, fichiers .mid lus et écrits.
use crate::params::{TEMPO, tempo};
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
}

impl Oreille {
    pub fn nouvelle(commun: Arc<Commun>) -> Oreille { Oreille { commun, debut: Instant::now(), entrees: Default::default(), derniere: AtomicUsize::new(0), frappes: std::array::from_fn(|_| AtomicU64::new(0)) } }

    /// Un message de l'entrée `k`.
    pub fn recoit(&self, k: usize, e: Ev) { if !self.double(k, e, self.debut.elapsed().as_millis() as u64) { self.commun.envoie(e); } }

    /// Un clavier à deux entrées, ou relié à la fois par un fil et sans fil, envoie chaque note deux fois : la première seule compte, avec sa fin à elle.
    fn double(&self, k: usize, e: Ev, ms: u64) -> bool {
        let (Ev::Note { touche, .. } | Ev::Fin { touche, .. }) = e else { return false };
        let frappe = &self.frappes[touche as usize & 127];
        let avant = frappe.load(Relaxed);
        let autre = avant as u32 >> 8 != k as u32;
        let Ev::Note { vel, .. } = e else { return autre };
        self.derniere.store(k, Relaxed);
        let force = (vel * 127.0) as u64;
        if autre && avant & 255 == force && ms - (avant >> 32).min(ms) < 30 { return true; }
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

/// Les entrées à écouter. Beaucoup de claviers en ont une pour les boutons d'un studio (DAW, Mackie…) : ses messages ressemblent à des notes et n'en sont pas. On la laisse, sauf s'il n'y a qu'elle.
pub fn a_ecouter<T>(mut l: Vec<T>, nom: impl Fn(&T) -> &str) -> Vec<T> {
    let studio = |x: &T| nom(x).split(|c: char| !c.is_alphanumeric()).any(|m| ["daw", "mcu", "hui", "mackie"].contains(&m.to_lowercase().as_str()));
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
    assert_eq!(garde(&["KeyLab 61 DAW", "KeyLab 61 MIDI", "MIDIIN2 (KeyLab 61)", "Dawson Piano"]), ["KeyLab 61 MIDI", "MIDIIN2 (KeyLab 61)", "Dawson Piano"]);
    assert_eq!(garde(&["Komplete Kontrol DAW - 1"]), ["Komplete Kontrol DAW - 1"]);
}

#[test]
fn notes_en_double() {
    let (commun, rx, _vus) = Commun::nouveau(48_000.0);
    let o = Oreille::nouvelle(commun);
    // (entrée, force ou 0 pour la fin, moment), et si le message est un double
    for (k, force, ms, double) in [
        (1, 90, 5, false), (2, 90, 6, true), (1, 0, 100, false), (2, 0, 101, true), // deux entrées qui disent la même chose
        (1, 90, 200, false), (1, 90, 210, false), (2, 70, 211, false), (1, 0, 212, true), (2, 0, 213, false), // une note répétée, puis reprise sur un autre clavier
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

/// Un message court, tel qu'un clavier l'envoie.
pub fn message(m: &[u8]) -> Option<Ev> {
    let (&s, a, b) = (m.first()?, *m.get(1).unwrap_or(&0) & 127, *m.get(2).unwrap_or(&0) & 127);
    let (canal, v) = (s & 15, b as f32 / 127.0);
    Some(match s & 0xF0 {
        0x90 if b > 0 => Ev::Note { touche: a, vel: v, canal, id: -1 },
        0x80 | 0x90 => Ev::Fin { touche: a, canal, id: -1 },
        0xA0 => Ev::PressionTouche(a, v),
        0xB0 => match a { 1 => Ev::Molette(v), 11 => Ev::Expression(v), 64 => Ev::Pedale(b >= 64), 120 => Ev::Arrete, 121 => Ev::Repos, 123..=127 => Ev::Silence, 0 | 6 | 32 | 38 | 96..=101 => return None, _ => Ev::Bouton(a, v) },
        0xD0 => Ev::Pression(a as f32 / 127.0),
        0xE0 => Ev::Inflexion(((b as i32 * 128 + a as i32 - 8192) as f32 / 8191.0).max(-1.0)),
        _ => return None,
    })
}

/// Sépare les messages d'un paquet : le Mac en met parfois plusieurs bout à bout.
pub fn messages(mut m: &[u8], mut f: impl FnMut(Ev)) {
    while let Some(&s) = m.first() {
        let n = match s { 0x80..=0xBF | 0xE0..=0xEF | 0xF2 => 3, 0xC0..=0xDF | 0xF1 | 0xF3 => 2, 0xF0 => m.iter().position(|o| *o == 0xF7).map_or(m.len(), |k| k + 1), _ => 1 };
        if n <= m.len() && let Some(e) = message(&m[..n]) { f(e); }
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
struct Contenu { division: u32, tempos: Vec<(u64, f64)>, gestes: Vec<(u64, Ev)>, fin: u64, batterie: bool }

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
                if o >= 0x80 { statut = o; p.octet(); }
                match statut {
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
                        if statut & 15 == 9 { batterie = true; } else if let Some(e) = message(&m) { gestes.push((t, e)); }
                    }
                    _ => return None,
                }
            }
        };
        piste();
    }
    Some(Contenu { division, tempos, gestes, fin, batterie })
}

/// Lit un fichier MIDI. Le morceau est en temps, avec ses changements de tempo.
pub fn lit(d: &[u8]) -> Result<Morceau, Refus> {
    let Contenu { division, mut tempos, gestes, fin, batterie } = contenu(d).ok_or(Refus::PasMidi)?;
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
    l.extend(notes.iter().map(|&(t, touche, v)| (tic(t), if v > 0.0 { 2 } else { 1 }, vec![0x90, touche & 127, if v > 0.0 { ((v * 127.0).round() as u8).clamp(1, 127) } else { 0 }])));
    l.sort_by_key(|n| (n.0, n.1));
    let mut avant = 0;
    for (t, _, o) in l { variable(&mut p, t - avant); avant = t; p.extend(o); }
    p.extend([0, 0xFF, 0x2F, 0]);
    let mut o = b"MThd\0\0\0\x06\0\0\0\x01\x01\xE0MTrk".to_vec();
    o.extend((p.len() as u32).to_be_bytes());
    o.extend(p);
    o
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
    // un fichier abîmé ne fait jamais planter
    let bon = ecrit(&l, &[(0.0, 90.0)], "x");
    for k in 0..bon.len() { let _ = lit(&bon[..k]); let mut b = bon.clone(); b[k] ^= 0xFF; let _ = lit(&b); }
}
