//! Ce qui est posé sur l'eau : les sons, leur place, le chemin dessiné. C'est aussi ce qu'on range dans le projet.
use super::echantillon::Echantillon;
use super::fonte::{Parts, range_parts};
use crate::params::{LISTE, N, Valeurs, garde};
use std::sync::{Arc, OnceLock};

/// Nénuphars au plus.
pub const PLACES: usize = 8;
/// L'étang est plus large que haut.
pub const LARGE: f32 = 2.2;
/// Rayon d'un nénuphar, en hauteurs d'étang.
pub const RAYON: f32 = 0.105;
/// Dans le cœur d'un nénuphar, on n'entend que lui.
const COEUR: f32 = 0.05;

pub type Point = [f32; 2];

#[derive(Clone)]
pub struct Feuille { pub son: Arc<Echantillon>, pub place: Point }
#[derive(Clone, Default)]
pub struct Etang { pub feuilles: [Option<Feuille>; PLACES], pub chemin: Vec<Point>, /** Change à chaque geste. */ pub version: u64 }

pub fn distance(a: Point, b: Point) -> f32 { ((a[0] - b[0]) * LARGE).hypot(a[1] - b[1]) }

impl Etang {
    /// La part de chaque son quand la goutte est là.
    pub fn parts(&self, p: Point) -> Parts { range_parts(self.feuilles.iter().map(|f| f.as_ref().map_or(0.0, |f| 1.0 / (distance(p, f.place) - COEUR).max(0.002).powi(3)))) }
    /// Une place libre, la plus loin des autres et du bord.
    pub fn libre(&self) -> Point {
        let mut o = ([0.5, 0.5], -1.0);
        for i in 0..23 { for j in 0..12 {
            let p = [0.10 + 0.80 * i as f32 / 22.0, 0.16 + 0.66 * j as f32 / 11.0];
            let d = self.feuilles.iter().flatten().map(|f| distance(p, f.place)).fold(0.7f32, f32::min) - 0.15 * distance(p, [0.5, 0.5]);
            if d > o.1 { o = (p, d); }
        } }
        o.0
    }
    /// Ce son est-il assez loin des autres pour se poser là ?
    pub fn tient(&self, qui: usize, p: Point) -> bool { self.feuilles.iter().enumerate().all(|(k, f)| k == qui || f.as_ref().is_none_or(|f| distance(p, f.place) > RAYON * 1.7)) }
    /// Où est la goutte sur le chemin, `t` de 0 à 1.
    pub fn sur_le_chemin(&self, t: f32) -> Point {
        let c = &self.chemin;
        let (Some(&a), Some(&z)) = (c.first(), c.last()) else { return [0.5; 2] };
        let x = t.clamp(0.0, 1.0) * (c.len() - 1) as f32;
        let k = x as usize;
        if k + 1 >= c.len() { return if t <= 0.0 { a } else { z }; }
        let (a, b, f) = (c[k], c[k + 1], x.fract());
        [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
    }
    /// Un tracé à la main devient un chemin régulier, parcouru à vitesse constante.
    pub fn trace(&mut self, brut: &[Point]) {
        let long: f32 = brut.windows(2).map(|w| distance(w[0], w[1])).sum();
        if brut.len() < 2 || long < 0.05 { self.chemin.clear(); return; }
        const M: usize = 96;
        let (mut o, mut k, mut fait) = (vec![brut[0]], 0, 0.0);
        for i in 1..M {
            let but = long * i as f32 / (M - 1) as f32;
            while k + 2 < brut.len() && fait + distance(brut[k], brut[k + 1]) < but { fait += distance(brut[k], brut[k + 1]); k += 1; }
            let (a, b) = (brut[k], brut[k + 1]);
            let f = ((but - fait) / distance(a, b).max(1e-6)).clamp(0.0, 1.0);
            o.push([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
        }
        // la main tremble un peu : on adoucit, sans bouger les bouts
        for _ in 0..3 { let p = o.clone(); for i in 1..M - 1 { for c in 0..2 { o[i][c] = (p[i - 1][c] + 2.0 * p[i][c] + p[i + 1][c]) / 4.0; } } }
        self.chemin = o;
    }

    /// Tout, en octets, sons compris.
    pub fn range(&self, v: &Valeurs, fenetre: (i32, i32)) -> Vec<u8> {
        let mut o = b"PEACEMAKER1\n".to_vec();
        for (i, p) in LISTE.iter().enumerate().filter(|x| garde(x.0)) { o.extend(format!("{}={}\n", p.cle, v.lit(i)).bytes()); }
        o.extend(format!("fenetre={} {}\n", fenetre.0, fenetre.1).bytes());
        if !self.chemin.is_empty() { o.extend(format!("trace={}\n", self.chemin.iter().map(|p| format!("{:.4} {:.4}", p[0], p[1])).collect::<Vec<_>>().join(" ")).bytes()); }
        for (k, f) in self.feuilles.iter().enumerate() { if let Some(f) = f {
            let d = f.son.code();
            o.extend(format!("son={k} {} {} {} {} {} {}\n", f.place[0], f.place[1], f.son.sr, f.son.note, d.len(), f.son.nom.replace('\n', " ")).bytes());
            o.extend(d.iter());
        } }
        o.extend(b"fin\n");
        o
    }
    /// Relit ce que `range` a écrit. Un fichier abîmé rend ce qui a pu être lu, ou rien.
    pub fn relit(mut d: &[u8], v: &Valeurs) -> Option<(Etang, Option<(i32, i32)>)> {
        d = d.strip_prefix(b"PEACEMAKER1\n")?;
        let (mut e, mut fenetre, mut lus) = (Etang::default(), None, [None; N]);
        while let Some(k) = d.iter().position(|b| *b == b'\n') {
            let (l, suite) = (std::str::from_utf8(&d[..k]).ok()?, &d[k + 1..]);
            d = suite;
            let Some((cle, x)) = l.split_once('=') else { break };
            match cle {
                "fenetre" => fenetre = x.split_once(' ').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))),
                "trace" => { let n: Vec<f32> = x.split(' ').filter_map(|x| x.parse().ok()).filter(|x: &f32| (0.0..=1.0).contains(x)).collect(); e.chemin = n.as_chunks::<2>().0.iter().take(4096).copied().collect(); }
                "son" => {
                    let c: Vec<&str> = x.splitn(7, ' ').collect();
                    let n = |k: usize| c.get(k).and_then(|x| x.parse::<f32>().ok()).filter(|x| x.is_finite());
                    let (Some(k), Some(x), Some(y), Some(sr), Some(note), Some(t)) = (c[0].parse::<usize>().ok().filter(|k| *k < PLACES), n(1), n(2), n(3), n(4), c.get(5).and_then(|x| x.parse::<usize>().ok())) else { break };
                    if t > d.len() { break; }
                    let (moi, suite) = d.split_at(t);
                    d = suite;
                    if let Some(s) = Echantillon::decode(c.get(6).unwrap_or(&""), sr, note, moi) { e.feuilles[k] = Some(Feuille { son: Arc::new(s), place: [x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)] }); }
                }
                _ => if let Some(i) = LISTE.iter().position(|p| p.cle == cle) { lus[i] = x.parse::<f32>().ok(); },
            }
        }
        for (i, p) in LISTE.iter().enumerate().filter(|x| garde(x.0)) { v.ecrit(i, lus[i].unwrap_or(p.origine)); }
        Some((e, fenetre))
    }
    /// Les sons du premier lancement. Calculés une fois, même avec dix plugins ouverts.
    pub fn premier() -> Etang {
        static E: OnceLock<Etang> = OnceLock::new();
        E.get_or_init(|| {
            let mut e = Etang::default();
            for (k, (s, place)) in super::usine::sons().into_iter().zip([[0.24, 0.36], [0.72, 0.28], [0.80, 0.70], [0.30, 0.76], [0.50, 0.52]]).enumerate() { e.feuilles[k] = Some(Feuille { son: Arc::new(s), place }); }
            e
        }).clone()
    }
}

#[test]
fn range_et_relit() {
    let (v, mut e) = (Valeurs::default(), Etang::premier());
    v.ecrit(0, 0.25);
    e.trace(&[[0.1, 0.1], [0.5, 0.6], [0.9, 0.2]]);
    let d = e.range(&v, (1000, 600));
    let w = Valeurs::default();
    let (r, f) = Etang::relit(&d, &w).unwrap();
    assert_eq!((w.lit(0), f, r.chemin.len()), (0.25, Some((1000, 600)), 96));
    for (a, b) in e.feuilles.iter().zip(&r.feuilles) { if let (Some(a), Some(b)) = (a, b) {
        assert!(a.son.nom == b.son.nom && a.son.note == b.son.note && a.son.gauche().len() == b.son.gauche().len());
        assert!(a.son.gauche().iter().zip(b.son.gauche()).all(|(x, y)| (x - y).abs() < 1e-3));
    } else { assert!(a.is_none() && b.is_none()); } }
    // coupé n'importe où, il ne fait rien tomber
    for k in (0..d.len()).step_by(d.len() / 50) { let _ = Etang::relit(&d[..k], &w); }
}
#[test]
fn parts_de_la_goutte() {
    let e = Etang::premier();
    let f = e.feuilles[1].as_ref().unwrap().place;
    assert_eq!(e.parts(f)[0], (1, 1.0));
    let p = e.parts([0.5, 0.35]);
    assert!((p.iter().map(|x| x.1).sum::<f32>() - 1.0).abs() < 1e-5 && p[1].1 > 0.0);
}
