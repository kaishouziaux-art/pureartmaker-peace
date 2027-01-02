//! Tout ce que la personne a fait : son sample, la partie choisie, le tempo, la tonalité, les coupes, la boucle. C'est aussi ce qu'on range.
use super::sample::{Sample, nom_ton};
use super::style::{Case, RIEN, STYLES, ecrit};
use crate::params::{LISTE, N, Valeurs, garde};
use std::sync::{Arc, OnceLock};

/// Morceaux au plus.
pub const MAX: usize = 64;
/// La note MIDI du premier morceau. Celle juste en dessous joue la boucle.
pub const PREMIERE: u8 = 36;
/// Façons de couper : sur les frappes, puis tous les tant de temps.
pub const PAS: [f32; 5] = [0.0, 0.5, 1.0, 2.0, 4.0];
pub const MESURES: [usize; 4] = [1, 2, 4, 8];

#[derive(Clone)]
pub struct Projet {
    pub son: Option<Arc<Sample>>,
    /// Ce que la personne a corrigé : le tempo et la tonalité du sample.
    pub bpm_son: f32,
    pub ton: u8,
    pub mineur: bool,
    /// Où commence la partie choisie, en points du sample, et combien de mesures elle dure.
    pub debut: f64,
    pub mesures: usize,
    pub bpm: f32,
    /// Dans un logiciel de musique, prendre son tempo.
    pub suit: bool,
    /// Transposition, en demi-tons.
    pub demi: i32,
    pub pas: usize,
    /// Où commence chaque morceau, en temps depuis le début de la partie.
    pub coupes: Vec<f32>,
    pub style: usize,
    pub idee: u32,
    pub cases: Vec<Case>,
    /// Change à chaque geste.
    pub version: u64,
}
impl Default for Projet { fn default() -> Self { Projet { son: None, bpm_son: 90.0, ton: 9, mineur: true, debut: 0.0, mesures: 4, bpm: 90.0, suit: true, demi: 0, pas: 2, coupes: vec![], style: 0, idee: 0, cases: vec![], version: 0 } } }

impl Projet {
    /// Un sample tout neuf : on part de ce qu'il est.
    pub fn avec(&self, son: Arc<Sample>) -> Projet {
        let temps = son.g.len() as f64 / son.temps(son.bpm);
        // la plus grande partie qui tient dedans, quatre mesures au plus
        let mesures = [4, 2, 1].into_iter().find(|m| temps - son.debut / son.temps(son.bpm) >= *m as f64 * 4.0 - 0.3).unwrap_or(1);
        let mut p = Projet { bpm_son: son.bpm, ton: son.ton, mineur: son.mineur, debut: son.debut, mesures, bpm: son.bpm.round(), demi: 0, style: self.style, idee: self.idee, pas: self.pas, suit: self.suit, version: self.version, son: Some(son), ..Default::default() };
        p.recoupe();
        p
    }
    pub fn temps(&self) -> f64 { self.son.as_ref().map_or(1.0, |s| s.temps(self.bpm_son)) }
    pub fn longueur(&self) -> f32 { self.mesures as f32 * 4.0 }
    /// Ce qu'il reste de sample depuis le début de la partie, en temps.
    fn reste(&self) -> f32 { self.son.as_ref().map_or(f32::MAX, |s| ((s.g.len() as f64 - self.debut) / self.temps()) as f32) }
    pub fn fin(&self, k: usize) -> f32 { self.coupes.get(k + 1).copied().unwrap_or_else(|| self.longueur().min(self.reste()).max(self.coupes.get(k).map_or(0.0, |c| c + 0.06))) }
    /// La tonalité qu'on entend, une fois transposé.
    pub fn ton_final(&self) -> u8 { (self.ton as i32 + self.demi).rem_euclid(12) as u8 }
    /// Transpose vers une tonalité, par le plus court chemin. Une majeure et sa relative mineure ont les mêmes notes.
    pub fn vers(&mut self, ton: u8, mineur: bool) {
        let but = if mineur == self.mineur { ton as i32 } else if mineur { ton as i32 + 3 } else { ton as i32 - 3 };
        self.demi = (but - self.ton as i32 + 6).rem_euclid(12) - 6;
    }
    pub fn nom_ton(&self) -> String { nom_ton(self.ton_final(), self.mineur) }

    /// Pose la partie au temps le plus proche, collée à la frappe qui s'y trouve.
    pub fn place(&mut self, p: f64) {
        let Some(s) = self.son.clone() else { return };
        let t = self.temps();
        let max = ((s.g.len() as f64 - s.debut) / t - self.longueur() as f64).max(0.0).ceil();
        let b = ((p - s.debut) / t).round().clamp(-(s.debut / t).floor(), max);
        self.debut = s.colle(s.debut + b * t, 0.12);
    }
    /// Coupe selon `pas`, puis réécrit la boucle.
    pub fn recoupe(&mut self) {
        let (Some(s), t, l) = (self.son.clone(), self.temps(), self.longueur()) else { return };
        let fin = (((s.g.len() as f64 - self.debut) / t) as f32).min(l);
        self.coupes = if self.pas == 0 {
            let a = s.frappes.partition_point(|f| f.0 < self.debut);
            let mut f: Vec<(f32, f32)> = s.frappes[a..].iter().map(|f| (((f.0 - self.debut) / t) as f32, f.1)).take_while(|f| f.0 < fin - 0.12).collect();
            f.sort_by(|a, b| b.1.total_cmp(&a.1));
            let mut o = vec![0.0f32];
            for (b, v) in f { if o.len() < 32 && v > 0.22 && o.iter().all(|x| (x - b).abs() > 0.22) { o.push(b); } }
            o
        } else {
            let pas = PAS[self.pas].max(l / MAX as f32);
            (0..(l / pas) as usize).map(|k| k as f32 * pas).filter(|b| *b < fin - 0.1).map(|b| if b == 0.0 { 0.0 } else { ((s.colle(self.debut + b as f64 * t, 0.11) - self.debut) / t) as f32 }).collect()
        };
        self.coupes.sort_by(f32::total_cmp);
        self.coupes.dedup_by(|b, a| *b - *a < 0.06);
        self.reecrit();
    }
    /// Écrit la boucle dans le style choisi. Un sample plus court qu'elle se répète, avec une autre idée à chaque tour.
    pub fn reecrit(&mut self) {
        let base = MESURES.into_iter().rev().find(|m| *m <= self.mesures && *m as f32 * 4.0 <= self.reste() + 0.5).unwrap_or(1);
        self.cases = (0..self.mesures / base).flat_map(|r| ecrit(self.style, self.idee.wrapping_add(101 * r as u32), base, &self.coupes).into_iter().map(move |mut c| { c.de += (r * base * 16) as u16; c })).collect();
    }
    /// Une coupe de plus. Les numéros des morceaux d'après avancent.
    pub fn ajoute(&mut self, b: f32) -> bool {
        if self.coupes.len() >= MAX || b <= 0.0 || b >= self.longueur() || self.coupes.iter().any(|c| (c - b).abs() < 0.06) { return false; }
        let k = self.coupes.partition_point(|c| *c < b);
        self.coupes.insert(k, b);
        for c in &mut self.cases { if c.coupe != RIEN && c.coupe as usize >= k { c.coupe += 1; } }
        if self.style == 0 { self.reecrit(); }
        true
    }
    pub fn retire(&mut self, k: usize) {
        if k == 0 || k >= self.coupes.len() { return; }
        self.coupes.remove(k);
        for c in &mut self.cases { if c.coupe != RIEN && c.coupe as usize >= k { c.coupe -= 1; } }
        if self.style == 0 { self.reecrit(); }
    }
    /// Déplace une coupe entre ses voisines.
    pub fn deplace(&mut self, k: usize, b: f32) { if k > 0 && k < self.coupes.len() { self.coupes[k] = b.clamp(self.coupes[k - 1] + 0.06, self.fin(k) - 0.06); } }

    /// Tout, en octets, sample compris.
    pub fn range(&self, v: &Valeurs, fenetre: (i32, i32)) -> Vec<u8> {
        let mut o = b"PEACECHOP1\n".to_vec();
        let liste = |l: &mut dyn Iterator<Item = String>| l.collect::<Vec<_>>().join(" ");
        for (i, p) in LISTE.iter().enumerate().filter(|x| garde(x.0)) { o.extend(format!("{}={}\n", p.cle, v.lit(i)).bytes()); }
        o.extend(format!("fenetre={} {}\nreglages={} {} {} {} {} {} {} {} {} {} {}\ncoupes={}\ncases={}\n", fenetre.0, fenetre.1, self.bpm_son, self.ton, self.mineur as u8, self.debut, self.mesures, self.bpm, self.suit as u8, self.demi, self.pas, self.style, self.idee,
            liste(&mut self.coupes.iter().map(f32::to_string)), liste(&mut self.cases.iter().map(|c| format!("{},{},{},{},{},{}", c.de, c.long, c.coupe, c.envers as u8, c.roule, c.haut)))).bytes());
        if let Some(s) = &self.son {
            o.extend(format!("sample={} {} {} {}\nfrappes={}\n", s.bpm, s.debut, s.ton, s.mineur as u8, liste(&mut s.frappes.iter().map(|f| format!("{:.0},{:.2}", f.0, f.1)))).bytes());
            let (genre, d) = match &s.fichier { Some(f) => ("fichier", f.clone()), None => ("points", code(s)) };
            o.extend(format!("{genre}={} {} {}\n", s.sr, d.len(), s.nom.replace('\n', " ")).bytes());
            o.extend(d);
        }
        o.extend(b"fin\n");
        o
    }
    /// Relit ce que `range` a écrit. Un fichier abîmé rend ce qui a pu être lu, ou rien. Des versions 1.0 et 1.1, il reste le premier son.
    pub fn relit(mut d: &[u8], v: &Valeurs) -> Option<(Projet, Option<(i32, i32)>)> {
        let vieux = d.starts_with(b"PEACEMAKER1\n");
        d = d.strip_prefix(b"PEACECHOP1\n").or_else(|| d.strip_prefix(b"PEACEMAKER1\n"))?;
        let (mut e, mut fenetre, mut lus) = (Projet::default(), None, [None; N]);
        let (mut su, mut frappes) = (None, vec![]);
        fn n<T: std::str::FromStr>(c: &[&str], k: usize) -> Option<T> { c.get(k)?.parse().ok() }
        let bon = |x: f32| (20.0..=400.0).contains(&x);
        while let Some(k) = d.iter().position(|b| *b == b'\n') {
            let (l, suite) = (std::str::from_utf8(&d[..k]).ok()?, &d[k + 1..]);
            d = suite;
            let Some((cle, x)) = l.split_once('=') else { break };
            let c: Vec<&str> = x.split(' ').collect();
            match cle {
                "fenetre" => fenetre = n(&c, 0).zip(n(&c, 1)),
                "reglages" => {
                    let u = |k: usize, max: usize, d: usize| n(&c, k).filter(|x: &usize| *x < max).unwrap_or(d);
                    e.bpm_son = n(&c, 0).filter(|x| bon(*x)).unwrap_or(90.0);
                    (e.ton, e.mineur, e.debut) = (u(1, 12, 9) as u8, u(2, 2, 1) == 1, n(&c, 3).filter(|x: &f64| x.is_finite()).unwrap_or(0.0));
                    e.mesures = n(&c, 4).filter(|m| MESURES.contains(m)).unwrap_or(4);
                    e.bpm = n(&c, 5).filter(|x| bon(*x)).unwrap_or(90.0);
                    (e.suit, e.demi) = (u(6, 2, 1) == 1, n(&c, 7).unwrap_or(0i32).clamp(-12, 12));
                    (e.pas, e.style, e.idee) = (u(8, PAS.len(), 2), u(9, STYLES.len(), 0), n(&c, 10).unwrap_or(0));
                }
                "coupes" => { e.coupes = c.iter().filter_map(|x| x.parse().ok()).filter(|x: &f32| x.is_finite() && *x >= 0.0).take(MAX).collect(); e.coupes.sort_by(f32::total_cmp); }
                "cases" => e.cases = c.iter().filter_map(|x| { let c: Vec<&str> = x.split(',').collect(); Some(Case { de: n(&c, 0)?, long: n(&c, 1)?, coupe: n(&c, 2)?, envers: n::<u8>(&c, 3)? == 1, roule: n::<u8>(&c, 4)?.clamp(1, 8), haut: n::<i8>(&c, 5)?.clamp(-24, 24) }) }).filter(|c| c.de < 128 && c.long <= 128).take(512).collect(),
                "sample" => su = Some((n(&c, 0).filter(|x| bon(*x)).unwrap_or(90.0), n(&c, 1).unwrap_or(0.0), n::<u8>(&c, 2).unwrap_or(9) % 12, n(&c, 3) == Some(1u8))),
                "frappes" => frappes = c.iter().filter_map(|x| { let (a, b) = x.split_once(',')?; Some((a.parse().ok()?, b.parse().ok()?)) }).collect(),
                "points" | "fichier" | "son" => {
                    // l'ancienne ligne : place, x, y, sr, note, taille, nom
                    let (a, b, q) = if cle == "son" { (3, 5, 6) } else { (0, 1, 2) };
                    let (Some(sr), Some(t)) = (n::<f32>(&c, a), n::<usize>(&c, b)) else { break };
                    if t > d.len() { break; }
                    let (moi, suite) = d.split_at(t);
                    d = suite;
                    if e.son.is_some() { continue; }
                    let nom = x.splitn(q + 1, ' ').nth(q).unwrap_or("");
                    let (sr, g, r, f) = if cle == "fichier" { let Some((sr, g, r)) = crate::fichier::decode(moi.to_vec()) else { continue }; (sr, g, r, Some(moi.to_vec())) } else { let Some((g, r)) = decode(moi) else { continue }; (sr, g, r, None) };
                    e.son = if vieux { Sample::nouveau(nom, sr, g, r, None) } else { Sample::brut(nom, sr, g, r, f) }.map(Arc::new);
                }
                _ => if let Some(i) = LISTE.iter().position(|p| p.cle == cle) { lus[i] = x.parse::<f32>().ok(); },
            }
        }
        if let (Some(s), Some((bpm, debut, ton, mineur))) = (&mut e.son, su) { let s = Arc::make_mut(s); (s.bpm, s.debut, s.ton, s.mineur, s.frappes) = (bpm, debut, ton, mineur, frappes); }
        for (i, p) in LISTE.iter().enumerate().filter(|x| garde(x.0)) { v.ecrit(i, lus[i].unwrap_or(p.origine)); }
        if let (true, Some(s)) = (vieux, e.son.clone()) { e = e.avec(s); }
        let (n, l) = (e.coupes.len(), e.longueur());
        if e.coupes.first() != Some(&0.0) || e.coupes.iter().any(|c| *c >= l) { e.recoupe(); }
        else { e.cases.retain(|c| c.coupe == RIEN || (c.coupe as usize) < n); }
        Some((e, fenetre))
    }
    /// La boucle du premier lancement. Calculée une fois, même avec dix plugins ouverts.
    pub fn premier() -> Projet {
        static E: OnceLock<Projet> = OnceLock::new();
        E.get_or_init(|| Projet::default().avec(Arc::new(super::usine::boucle()))).clone()
    }
}

/// Le son en octets : son volume, mono ou non, puis ses points sur 16 bits.
fn code(s: &Sample) -> Vec<u8> {
    let crete = s.g.iter().chain(&s.d).fold(1e-9f32, |a, v| a.max(v.abs()));
    let mono = s.g == s.d;
    let mut o = crete.to_le_bytes().to_vec();
    o.reserve(s.g.len() * 4 + 1);
    o.push(mono as u8);
    let q = |v: f32| ((v / crete * 32767.0).round() as i16).to_le_bytes();
    for (a, b) in s.g.iter().zip(&s.d) { o.extend(q(*a)); if !mono { o.extend(q(*b)); } }
    o
}
fn decode(d: &[u8]) -> Option<(Vec<f32>, Vec<f32>)> {
    let (crete, mono) = (f32::from_le_bytes(d.get(..4)?.try_into().ok()?), *d.get(4)? == 1);
    let p: Vec<f32> = d[5..].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b) as f32 / 32767.0 * crete).collect();
    Some(if mono { (p, vec![]) } else { (p.iter().step_by(2).copied().collect(), p.iter().skip(1).step_by(2).copied().collect()) })
}

#[test]
fn range_et_relit() {
    let (v, mut e) = (Valeurs::default(), Projet::premier());
    v.ecrit(crate::params::REFLET, 0.25);
    (e.style, e.idee, e.bpm, e.demi) = (5, 77, 142.0, -3);
    e.ajoute(1.37);
    e.reecrit();
    let d = e.range(&v, (1000, 600));
    let w = Valeurs::default();
    let (r, f) = Projet::relit(&d, &w).unwrap();
    assert_eq!((w.lit(crate::params::REFLET), f, r.style, r.bpm, r.demi, r.mesures), (0.25, Some((1000, 600)), 5, 142.0, -3, e.mesures));
    assert!(r.coupes == e.coupes && r.cases == e.cases && r.ton == e.ton);
    let (a, b) = (e.son.unwrap(), r.son.unwrap());
    assert!(a.nom == b.nom && a.bpm == b.bpm && a.frappes.len() == b.frappes.len() && a.g.iter().zip(&b.g).all(|(x, y)| (x - y).abs() < 1e-3));
    // un fichier coupé n'importe où ne casse rien
    for k in (0..400).chain([d.len() / 2, d.len() - 2]) { let _ = Projet::relit(&d[..k], &w); }
    for k in (0..900).step_by(7) { let mut x = d.clone(); x[k] ^= 0x15; let _ = Projet::relit(&x[..1200], &w); }
}
#[test]
fn vers_une_tonalite() {
    let mut p = Projet { ton: 9, mineur: true, ..Default::default() };
    for (t, m, d) in [(9, true, 0), (0, true, 3), (7, true, -2), (0, false, 0), (3, false, 3), (8, true, -1)] { p.vers(t, m); assert_eq!(p.demi, d, "{t} {m}"); }
}

#[test]
fn sample_plus_court_que_la_boucle() {
    let mut p = Projet::premier();
    p.mesures = 8;
    for style in 0..STYLES.len() {
        p.style = style;
        p.recoupe();
        // la deuxième moitié rejoue le sample depuis le début, et rien ne déborde
        assert!(p.cases.iter().any(|c| c.de >= 64 && c.coupe < 6) && p.cases.iter().all(|c| c.de + c.long <= 128), "{style}");
        assert!(p.fin(p.coupes.len() - 1) < 16.1);
    }
}
