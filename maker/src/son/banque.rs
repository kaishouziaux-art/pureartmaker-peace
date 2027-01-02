//! Les sons de la personne, et les deux qu'elle mélange : A et B. C'est aussi ce qu'on range dans le projet.
use super::echantillon::Echantillon;
use super::fonte::{Parts, range_parts};
use crate::params::{LISTE, N, Valeurs, garde};
use std::sync::{Arc, OnceLock};

/// Sons au plus dans un projet.
pub const PLACES: usize = 16;

#[derive(Clone, Default)]
pub struct Banque { pub sons: [Option<Arc<Echantillon>>; PLACES], /** Les places de A et de B. */ pub choix: [usize; 2], /** Change à chaque geste. */ pub version: u64 }

/// La part de B pour un curseur en `x`. Tout au bout, on n'entend vraiment qu'un seul son.
pub fn part_b(x: f32) -> f32 { ((x - 0.015) / 0.97).clamp(0.0, 1.0) }

impl Banque {
    pub fn son(&self, cote: usize) -> Option<&Arc<Echantillon>> { self.sons[self.choix[cote]].as_ref() }
    /// La part de chaque son. S'il n'y en a qu'un, il joue tout seul.
    pub fn parts(&self, x: f32) -> Parts {
        let b = part_b(x);
        let (a, b) = match (self.son(0).is_some(), self.son(1).is_some()) { (true, true) => (1.0 - b, b), (a, b) => (a as u8 as f32, b as u8 as f32) };
        range_parts((0..PLACES).map(|k| if k == self.choix[0] { a } else { 0.0 } + if k == self.choix[1] { b } else { 0.0 }))
    }
    /// A et B montrent toujours un son, s'il en reste.
    pub fn repare(&mut self) { for c in 0..2 { if self.son(c).is_none() && let Some(k) = (0..PLACES).filter(|k| self.sons[*k].is_some()).max_by_key(|k| (*k != self.choix[1 - c], PLACES - k)) { self.choix[c] = k; } } }

    /// Tout, en octets, sons compris.
    pub fn range(&self, v: &Valeurs, fenetre: (i32, i32)) -> Vec<u8> {
        let mut o = b"PEACEMAKER1\n".to_vec();
        for (i, p) in LISTE.iter().enumerate().filter(|x| garde(x.0)) { o.extend(format!("{}={}\n", p.cle, v.lit(i)).bytes()); }
        o.extend(format!("fenetre={} {}\nchoix={} {}\n", fenetre.0, fenetre.1, self.choix[0], self.choix[1]).bytes());
        // les deux zéros : la place des sons dans la version 1.0
        for (k, s) in self.sons.iter().enumerate() { if let Some(s) = s {
            let d = s.code();
            o.extend(format!("son={k} 0 0 {} {} {} {}\n", s.sr, s.note, d.len(), s.nom.replace('\n', " ")).bytes());
            o.extend(d.iter());
        } }
        o.extend(b"fin\n");
        o
    }
    /// Relit ce que `range` a écrit, même avec la version 1.0. Un fichier abîmé rend ce qui a pu être lu, ou rien.
    pub fn relit(mut d: &[u8], v: &Valeurs) -> Option<(Banque, Option<(i32, i32)>)> {
        d = d.strip_prefix(b"PEACEMAKER1\n")?;
        let (mut e, mut fenetre, mut lus) = (Banque { choix: [0, 1], ..Default::default() }, None, [None; N]);
        while let Some(k) = d.iter().position(|b| *b == b'\n') {
            let (l, suite) = (std::str::from_utf8(&d[..k]).ok()?, &d[k + 1..]);
            d = suite;
            let Some((cle, x)) = l.split_once('=') else { break };
            match cle {
                "fenetre" => fenetre = x.split_once(' ').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))),
                "choix" => for (c, x) in e.choix.iter_mut().zip(x.split(' ')) { if let Some(k) = x.parse().ok().filter(|k| *k < PLACES) { *c = k; } },
                "son" => {
                    let c: Vec<&str> = x.splitn(7, ' ').collect();
                    let n = |k: usize| c.get(k).and_then(|x| x.parse::<f32>().ok()).filter(|x| x.is_finite());
                    let (Some(k), Some(sr), Some(note), Some(t)) = (c[0].parse::<usize>().ok().filter(|k| *k < PLACES), n(3), n(4), c.get(5).and_then(|x| x.parse::<usize>().ok())) else { break };
                    if t > d.len() { break; }
                    let (moi, suite) = d.split_at(t);
                    d = suite;
                    if let Some(s) = Echantillon::decode(c.get(6).unwrap_or(&""), sr, note, moi) { e.sons[k] = Some(Arc::new(s)); }
                }
                _ => if let Some(i) = LISTE.iter().position(|p| p.cle == cle) { lus[i] = x.parse::<f32>().ok(); },
            }
        }
        for (i, p) in LISTE.iter().enumerate().filter(|x| garde(x.0)) { v.ecrit(i, lus[i].unwrap_or(p.origine)); }
        e.repare();
        Some((e, fenetre))
    }
    /// Les sons du premier lancement. Calculés une fois, même avec dix plugins ouverts.
    pub fn premier() -> Banque {
        static E: OnceLock<Banque> = OnceLock::new();
        E.get_or_init(|| {
            let mut e = Banque { choix: [0, 3], ..Default::default() };
            for (k, s) in super::usine::sons().into_iter().enumerate() { e.sons[k] = Some(Arc::new(s)); }
            e
        }).clone()
    }
}

#[test]
fn range_et_relit() {
    let (v, mut e) = (Valeurs::default(), Banque::premier());
    v.ecrit(0, 0.25);
    e.choix = [2, 4];
    let d = e.range(&v, (1000, 600));
    let w = Valeurs::default();
    let (r, f) = Banque::relit(&d, &w).unwrap();
    assert_eq!((w.lit(0), f, r.choix), (0.25, Some((1000, 600)), [2, 4]));
    for (a, b) in e.sons.iter().zip(&r.sons) { if let (Some(a), Some(b)) = (a, b) {
        assert!(a.nom == b.nom && a.note == b.note && a.gauche().len() == b.gauche().len());
        assert!(a.gauche().iter().zip(b.gauche()).all(|(x, y)| (x - y).abs() < 1e-3));
    } else { assert!(a.is_none() && b.is_none()); } }
    // coupé n'importe où, il ne fait rien tomber
    for k in (0..d.len()).step_by(d.len() / 50) { let _ = Banque::relit(&d[..k], &w); }
    // un projet de la version 1.0 : une place sur l'étang, un chemin, pas de choix
    let c = e.sons[1].as_ref().unwrap();
    let mut vieux = format!("PEACEMAKER1\nx=0.3\ny=0.6\nchemin=1\nfenetre=900 500\ntrace=0.1 0.1 0.5 0.5\nson=1 0.7 0.2 {} {} {} {}\n", c.sr, c.note, c.code().len(), c.nom).into_bytes();
    vieux.extend(c.code());
    vieux.extend(b"fin\n");
    let (r, _) = Banque::relit(&vieux, &w).unwrap();
    assert!(r.choix == [1, 1] && r.son(0).unwrap().nom == c.nom);
}
#[test]
fn parts_du_curseur() {
    let mut e = Banque::premier();
    assert_eq!((e.parts(0.0)[0], e.parts(1.0)[0]), ((0, 1.0), (3, 1.0)));
    let p = e.parts(0.5);
    assert!((p[0].1 - 0.5).abs() < 1e-5 && (p[1].1 - 0.5).abs() < 1e-5);
    // le même des deux côtés, ou un seul son : il joue entier
    e.choix = [2, 2];
    assert_eq!(e.parts(0.3)[0], (2, 1.0));
    (e.choix, e.sons[0]) = ([0, 3], None);
    assert_eq!(e.parts(0.1)[0], (3, 1.0));
    e.repare();
    assert!(e.son(0).is_some() && e.choix[0] != e.choix[1]);
}
