//! Le MIDI : messages d'un clavier, fichiers .mid lus et écrits.
use crate::son::{Ev, Morceau};

/// Un message court, tel qu'un clavier l'envoie.
pub fn message(m: &[u8]) -> Option<Ev> {
    let (&s, a, b) = (m.first()?, *m.get(1).unwrap_or(&0) & 127, *m.get(2).unwrap_or(&0) & 127);
    let (canal, v) = (s & 15, b as f32 / 127.0);
    Some(match s & 0xF0 {
        0x90 if b > 0 => Ev::Note { touche: a, vel: v, canal, id: -1 },
        0x80 | 0x90 => Ev::Fin { touche: a, canal, id: -1 },
        0xA0 => Ev::PressionTouche(a, v),
        0xB0 => match a { 1 => Ev::Molette(v), 11 => Ev::Expression(v), 64 => Ev::Pedale(b >= 64), 120 => Ev::Arrete, 121 => Ev::Inflexion(0.0), 123..=127 => Ev::Silence, 0 | 6 | 32 | 38 | 96..=101 => return None, _ => Ev::Bouton(a, v) },
        0xD0 => Ev::Pression(a as f32 / 127.0),
        0xE0 => Ev::Inflexion(((b as i32 * 128 + a as i32 - 8192) as f32 / 8191.0).max(-1.0)),
        _ => return None,
    })
}

/// Sépare les messages d'un paquet du Mac, qui en met parfois plusieurs bout à bout.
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

/// Lit un fichier MIDI. Rend le morceau, en secondes, et son premier tempo.
pub fn lit(d: &[u8]) -> Option<(Morceau, f32)> {
    let mut f = Lecteur(d);
    if f.prend(4)? != b"MThd" { return None; }
    let n = f.nombre(4)? as usize;
    let mut e = Lecteur(f.prend(n)?);
    let (_, _, division) = (e.nombre(2)?, e.nombre(2)?, e.nombre(2)?);
    let mut tempos: Vec<(u64, f64)> = Vec::new();
    let mut notes: Vec<(u64, usize, Ev)> = Vec::new();
    let mut fin = 0u64;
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
                        if statut & 15 != 9 && let Some(e) = message(&m) { fin = fin.max(t); notes.push((t, notes.len(), e)); }
                    }
                    _ => return None,
                }
            }
        };
        piste();
    }
    if !notes.iter().any(|n| matches!(n.2, Ev::Note { .. })) { return None; }
    tempos.sort_by_key(|t| t.0);
    let premier = tempos.first().map_or(120.0, |t| 60e6 / t.1.max(1.0)) as f32;
    // une fin de note passe avant une nouvelle note au même moment
    notes.sort_by_key(|(t, n, e)| (*t, !matches!(e, Ev::Fin { .. }), *n));
    let smpte = division & 0x8000 != 0;
    let par_seconde = if smpte { ((256 - (division >> 8 & 255)) * (division & 255)).max(1) as f64 } else { 0.0 };
    let ppq = (division & 0x7FFF).max(1) as f64;
    let (mut i, mut t0, mut s0, mut us) = (0, 0u64, 0.0f64, 500_000.0f64);
    let mut secondes = |t: u64| {
        if smpte { return t as f64 / par_seconde; }
        while i < tempos.len() && tempos[i].0 <= t { s0 += (tempos[i].0 - t0) as f64 / ppq * us * 1e-6; t0 = tempos[i].0; us = tempos[i].1.max(1.0); i += 1; }
        s0 + (t - t0) as f64 / ppq * us * 1e-6
    };
    let l: Vec<(f64, Ev)> = notes.iter().map(|&(t, _, e)| (secondes(t), e)).collect();
    // le silence du début est coupé
    let debut = l.iter().find(|n| matches!(n.1, Ev::Note { .. })).map_or(0.0, |n| (n.0 - 0.15).max(0.0));
    let duree = secondes(fin).max(l.last().map_or(0.0, |n| n.0)) - debut + 0.05;
    Some((Morceau { notes: l.into_iter().map(|(t, e)| ((t - debut).max(0.0), e)).collect(), duree, boucle: false, secondes: true, brut: false }, premier))
}

/// Écrit un fichier MIDI. `notes` : secondes, touche, force (0 : fin de note).
pub fn ecrit(notes: &[(f64, u8, f32)], bpm: f32, nom: &str) -> Vec<u8> {
    fn variable(o: &mut Vec<u8>, x: u32) { for d in [21, 14, 7] { if x >> d > 0 { o.push((x >> d & 127) as u8 | 128); } } o.push(x as u8 & 127); }
    let mut p = vec![0, 0xFF, 0x03];
    variable(&mut p, nom.len() as u32);
    p.extend(nom.as_bytes());
    p.extend([0, 0xFF, 0x51, 3]);
    p.extend(&((60e6 / bpm as f64).round() as u32).to_be_bytes()[1..]);
    let mut l: Vec<(u32, u8, u8)> = notes.iter().map(|&(s, t, v)| ((s.max(0.0) * bpm as f64 / 60.0 * 480.0).round() as u32, t & 127, if v > 0.0 { ((v * 127.0).round() as u8).clamp(1, 127) } else { 0 })).collect();
    l.sort_by_key(|n| (n.0, n.2 > 0));
    let mut avant = 0;
    for (t, touche, v) in l { variable(&mut p, t - avant); avant = t; p.extend([0x90, touche, v]); }
    p.extend([0, 0xFF, 0x2F, 0]);
    let mut o = b"MThd\0\0\0\x06\0\0\0\x01\x01\xE0MTrk".to_vec();
    o.extend((p.len() as u32).to_be_bytes());
    o.extend(p);
    o
}

#[test]
fn ecrit_puis_relit() {
    let l = [(0.5, 60, 0.8), (0.5, 64, 0.5), (1.0, 60, 0.0), (1.0, 60, 0.9), (400.0, 64, 0.0), (400.5, 60, 0.0)];
    let (m, bpm) = lit(&ecrit(&l, 125.0, "Été")).unwrap();
    assert_eq!((bpm.round(), m.notes.len()), (125.0, 6));
    assert!((m.notes[0].0 - 0.15).abs() < 0.002 && (m.duree - 400.2).abs() < 0.01, "{} {}", m.notes[0].0, m.duree);
    assert!(matches!(m.notes[2].1, Ev::Fin { touche: 60, .. }) && matches!(m.notes[3].1, Ev::Note { touche: 60, .. }));
    // un fichier abîmé ne fait jamais planter
    let bon = ecrit(&l, 90.0, "x");
    for k in 0..bon.len() { lit(&bon[..k]); let mut b = bon.clone(); b[k] ^= 0xFF; lit(&b); }
}
