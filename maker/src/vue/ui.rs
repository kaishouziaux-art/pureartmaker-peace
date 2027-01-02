//! L'interface : des nénuphars, une goutte, un chemin, des galets sur la rive.
use super::RIVE;
use super::gpu::{Forme, Gpu};
use super::texte::{Cale, Lettres, Police, largeur};
use crate::params::*;
use crate::son::Commun;
use crate::son::etang::{Etang, PLACES, Point, RAYON, distance};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

#[derive(Clone, Copy, PartialEq)]
pub enum Souris { Bouge, Appuie { double: bool }, Droit, Lache, Molette(f32), Sort }

/// Ce que l'interface demande à l'app ou au plugin.
#[derive(Clone, PartialEq, Debug)]
pub enum Fait { Debut(usize), Valeur(usize, f32), Fin(usize), Appuie(u8, f32), Lache(u8), Ecoute, Ouvre, Garde, Exporte, Sortie, Langue(bool), Licences, /** L'étang a changé : le projet est à enregistrer. */ Change, Montre, /** L'installeur. */ Installe, Lance, Quitte }

/// L'installeur : où il en est.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Etape { #[default] Attend, Demande, Travaille, Fini, Rate, Absent }
#[derive(Clone, Copy, Default)]
pub struct Pose { pub etape: Etape, pub retire: bool, pub deja: Option<bool>, pub rate: [&'static str; 2], /** La taille du rond qui grandit, de 0 à 1. */ pub v: f32 }

/// Ce que l'app ou le plugin dit à l'interface.
#[derive(Default)]
pub struct Etat { pub fr: bool, pub joue: bool, pub message: Option<String>, /** Un fichier vient d'être écrit : on peut le montrer. */ pub montre: bool, pub travaille: bool, pub midi: Option<String>, pub sortie: Option<String>, pub pose: Option<Pose>, pub lettres: Vec<char> }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Quoi { Eau, Goutte, Feuille(usize), Galet(usize), Cran(usize), Ecoute, Dessine, Ouvre, Garde, Exporte, Langue, Licences, Sortie, Plus(i8), Seul, Retire, Annule, Montre, Carte, Installe, Lance, Quitte }

enum Prise { Goutte(Point), Feuille(usize, Point, bool), Trace(Vec<Point>), Galet(usize, f32, f32), Note(u8), Rien }

pub struct Ui {
    pub goutte: Point,
    souris: Option<Point>,
    zones: Vec<([f32; 4], Quoi)>,
    prise: Option<Prise>,
    dessine: bool,
    choisi: Option<usize>,
    passe: Vec<Arc<Etang>>,
    futur: Vec<Arc<Etang>>,
    /// Combien de temps « Annuler » reste proposé.
    annulable: f32,
    dim: (f32, f32),
    parts: [f32; PLACES],
    parais: [f32; PLACES],
    frappe: f32,
    notes: u32,
    pub octave: u8,
    aide: f32,
}

const CLAIR: [f32; 4] = [0.95, 0.97, 0.88, 1.0];
const MOUSSE: [f32; 4] = [0.78, 0.93, 0.42, 1.0];
fn avec(c: [f32; 4], a: f32) -> [f32; 4] { [c[0], c[1], c[2], c[3] * a] }
fn dans(z: &[f32; 4], p: Point) -> bool { p[0] >= z[0] && p[1] >= z[1] && p[0] <= z[2] && p[1] <= z[3] }
fn forme(x: f32, y: f32, l: f32, h: f32, genre: f32, b: [f32; 4], c: [f32; 4]) -> Forme { Forme { r: [x, y, l, h], a: [0.0, genre, 0.0, 0.0], b, c, d: [0.0; 4] } }
fn rect(z: [f32; 4], rayon: f32, bord: f32, b: [f32; 4]) -> Forme { forme((z[0] + z[2]) * 0.5, (z[1] + z[3]) * 0.5, (z[2] - z[0]) * 0.5 + 1.0, (z[3] - z[1]) * 0.5 + 1.0, 1.0, b, [rayon, bord, 0.0, 0.0]) }

pub fn nom_note(n: f32, fr: bool) -> String {
    let k = n.round() as i32;
    let c = n - k as f32;
    let nom = if fr { ["Do", "Do#", "Ré", "Ré#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"] } else { ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"] }[k.rem_euclid(12) as usize];
    format!("{nom}{}{}", k.div_euclid(12) - 1, if c.abs() > 0.06 { format!(" {:+.0}", c * 100.0) } else { String::new() })
}

struct Plume<'a> { g: &'a mut dyn Gpu, l: &'a mut Lettres, o: Vec<Forme>, zones: Vec<([f32; 4], Quoi)>, souris: Option<Point>, s: f32 }
impl Plume<'_> {
    fn ecrit(&mut self, p: Police, t: f32, x: f32, y: f32, c: Cale, b: [f32; 4], s: &str) -> f32 { self.l.ecrit(self.g, &mut self.o, p, t * self.s, x, y, c, b, s) }
    /// Une pastille avec un mot. `x` : son bord gauche, ou droit si `droite`. Rend sa largeur.
    fn pastille(&mut self, x: f32, y: f32, mot: &str, quoi: Quoi, allume: bool, droite: bool) -> f32 {
        let s = self.s;
        let l = largeur(Police::Texte, 19.0 * s, mot) + 30.0 * s;
        let x = if droite { x - l } else { x };
        let z = [x, y - 19.0 * s, x + l, y + 19.0 * s];
        let sur = self.souris.is_some_and(|p| dans(&z, p));
        self.o.push(rect(z, 19.0 * s, 0.0, if allume { avec(MOUSSE, 0.94) } else { [0.02, 0.06, 0.045, if sur { 0.78 } else { 0.58 }] }));
        if !allume { self.o.push(rect(z, 19.0 * s, 1.3 * s, avec(CLAIR, if sur { 0.55 } else { 0.22 }))); }
        self.ecrit(Police::Texte, 19.0, x + 15.0 * s, y + 6.0 * s, Cale::Gauche, if allume { [0.05, 0.11, 0.04, 1.0] } else { CLAIR }, mot);
        self.zones.push((z, quoi));
        l
    }
}
/// Les sons livrés ont un nom dans chaque langue. Ceux de la personne gardent le leur.
fn nom(n: &str, fr: bool) -> &str {
    if fr { return n; }
    match n { "Harpe" => "Harp", "Verre" => "Glass", "Roseau" => "Reed", "Voix" => "Voice", "Vague" => "Wave", n => n }
}
/// Coupe un nom trop long.
fn court(s: &str, t: f32, max: f32) -> String {
    if largeur(Police::Texte, t, s) <= max { return s.into(); }
    let mut c: Vec<char> = s.chars().collect();
    while !c.is_empty() && largeur(Police::Texte, t, &(c.iter().collect::<String>() + "…")) > max { c.pop(); }
    c.iter().collect::<String>() + "…"
}

impl Ui {
    pub fn nouvelle() -> Ui { Ui { goutte: [0.5; 2], souris: None, zones: vec![], prise: None, dessine: false, choisi: None, passe: vec![], futur: vec![], annulable: 0.0, dim: (1600.0, 900.0), parts: [0.0; PLACES], parais: [0.0; PLACES], frappe: 0.0, notes: 0, octave: 60, aide: 0.0 } }

    fn sur_eau(&self, p: Point) -> Point { [p[0] / self.dim.0, p[1] / (self.dim.1 * RIVE)] }
    fn a_l_ecran(&self, p: Point) -> Point { [p[0] * self.dim.0, p[1] * self.dim.1 * RIVE] }
    fn vise(&self, p: Point) -> Option<Quoi> { self.zones.iter().rev().find(|z| dans(&z.0, p)).map(|z| z.1) }
    /// La souris est sur quelque chose qui se prend.
    pub fn touchable(&self) -> bool { self.prise.is_some() || self.dessine || self.souris.and_then(|p| self.vise(p)).is_some_and(|q| !matches!(q, Quoi::Eau | Quoi::Carte)) }

    /// Change l'étang, en gardant de quoi revenir.
    pub fn change(&mut self, c: &Commun, f: impl FnOnce(&mut Etang)) { self.passe.push(c.etang()); if self.passe.len() > 40 { self.passe.remove(0); } self.futur.clear(); c.change(f); }
    pub fn annule(&mut self, refait: bool, c: &Commun) -> Vec<Fait> {
        let (de, vers) = if refait { (&mut self.futur, &mut self.passe) } else { (&mut self.passe, &mut self.futur) };
        let Some(e) = de.pop() else { return vec![] };
        vers.push(c.etang());
        c.change(|x| *x = (*e).clone());
        (self.choisi, self.annulable) = (None, 0.0);
        vec![Fait::Change]
    }
    /// Pose un son neuf sur l'eau. Faux : il n'y a plus de place.
    pub fn pose(&mut self, c: &Commun, son: Arc<crate::son::echantillon::Echantillon>) -> bool {
        let e = c.etang();
        let Some(k) = e.feuilles.iter().position(Option::is_none) else { return false };
        let place = e.libre();
        // note introuvable : la fiche s'ouvre pour la régler. Sinon elle cacherait la goutte pour rien
        self.choisi = (son.accorde < 0.5 && !son.souffle).then_some(k);
        self.change(c, |e| e.feuilles[k] = Some(crate::son::etang::Feuille { son, place }));
        self.parais[k] = 0.0;
        true
    }
    pub fn lache_tout(&mut self, c: &Commun) -> Vec<Fait> { let p = self.souris.unwrap_or([-1.0; 2]); let r = self.souris(p[0], p[1], Souris::Lache, c); self.souris = None; r }

    fn bouge_goutte(&mut self, p: Point) -> Vec<Fait> { let p = p.map(|v| v.clamp(0.0, 1.0)); self.goutte = p; vec![Fait::Valeur(X, p[0]), Fait::Valeur(Y, p[1])] }
    /// Un réglage d'un coup.
    fn regle(p: usize, v: f32) -> Vec<Fait> { vec![Fait::Debut(p), Fait::Valeur(p, v), Fait::Fin(p)] }

    pub fn souris(&mut self, x: f32, y: f32, s: Souris, c: &Commun) -> Vec<Fait> {
        let p = [x, y];
        if !matches!(s, Souris::Sort | Souris::Lache) || x >= 0.0 { self.souris = Some(p); }
        let e = self.sur_eau(p);
        match s {
            Souris::Sort => { if self.prise.is_none() { self.souris = None; } vec![] }
            Souris::Bouge => match &mut self.prise {
                Some(Prise::Goutte(d)) => { let d = *d; self.bouge_goutte([e[0] - d[0], e[1] - d[1]]) }
                Some(Prise::Trace(t)) => { let e = e.map(|v| v.clamp(0.0, 1.0)); if t.last().is_none_or(|a| distance(*a, e) > 0.006) { t.push(e); } vec![] }
                Some(Prise::Galet(i, v, y0)) => { let (i, d) = (*i, (*y0 - y) / (190.0 * self.dim.1 / 900.0)); *y0 = y; *v = (*v + d).clamp(0.0, 1.0); vec![Fait::Valeur(i, *v)] }
                Some(Prise::Feuille(k, d, parti)) => {
                    let (k, q) = (*k, [e[0] - d[0], e[1] - d[1]]);
                    let ici = c.etang().feuilles[k].as_ref().map_or(q, |f| f.place);
                    if !*parti && distance(q, ici) < 0.012 { return vec![]; }
                    let neuf = !std::mem::replace(parti, true);
                    let q = [q[0].clamp(0.05, 0.95), q[1].clamp(0.13, 0.90)];
                    if neuf { self.passe.push(c.etang()); self.futur.clear(); }
                    if c.etang().tient(k, q) { c.change(|e| if let Some(f) = &mut e.feuilles[k] { f.place = q; }); }
                    vec![]
                }
                _ => vec![],
            },
            Souris::Lache => match self.prise.take() {
                Some(Prise::Goutte(_)) => vec![Fait::Fin(X), Fait::Fin(Y)],
                Some(Prise::Galet(i, ..)) => vec![Fait::Fin(i)],
                Some(Prise::Note(t)) => vec![Fait::Lache(t)],
                Some(Prise::Feuille(k, _, parti)) => { if parti { vec![Fait::Change] } else { self.choisi = if self.choisi == Some(k) { None } else { Some(k) }; vec![] } }
                Some(Prise::Trace(t)) => {
                    self.dessine = false;
                    self.change(c, |e| e.trace(&t));
                    let oui = !c.etang().chemin.is_empty();
                    let mut r = Self::regle(CHEMIN, oui as u8 as f32);
                    r.push(Fait::Change);
                    r
                }
                _ => vec![],
            },
            Souris::Molette(d) => match self.vise(p) { Some(Quoi::Galet(i)) => Self::regle(i, (c.p.lit(i) + d * 0.03).clamp(0.0, 1.0)), _ => vec![] },
            Souris::Droit => match self.vise(p) { Some(Quoi::Galet(i)) => Self::regle(i, LISTE[i].origine), Some(Quoi::Feuille(k)) => { self.choisi = Some(k); vec![] } _ => vec![] },
            Souris::Appuie { double } => {
                let q = self.vise(p);
                if self.dessine && matches!(q, Some(Quoi::Eau | Quoi::Goutte | Quoi::Feuille(_))) { self.prise = Some(Prise::Trace(vec![e])); return vec![]; }
                match q {
                    Some(Quoi::Goutte) => { self.prise = Some(Prise::Goutte([e[0] - self.goutte[0], e[1] - self.goutte[1]])); vec![Fait::Debut(X), Fait::Debut(Y)] }
                    Some(Quoi::Eau) => {
                        if self.choisi.take().is_some() { return vec![]; }
                        self.prise = Some(Prise::Goutte([0.0; 2]));
                        let mut r = vec![Fait::Debut(X), Fait::Debut(Y)];
                        r.extend(self.bouge_goutte(e));
                        r
                    }
                    Some(Quoi::Feuille(k)) => { let d = c.etang().feuilles[k].as_ref().map_or([0.0; 2], |f| [e[0] - f.place[0], e[1] - f.place[1]]); self.prise = Some(Prise::Feuille(k, d, false)); vec![] }
                    Some(Quoi::Galet(i)) if double => Self::regle(i, LISTE[i].origine),
                    Some(Quoi::Galet(i)) => { self.prise = Some(Prise::Galet(i, c.p.lit(i), y)); vec![Fait::Debut(i)] }
                    Some(Quoi::Cran(i)) => { let n = LISTE[i].pas as usize + 1; Self::regle(i, ((cran(i, c.p.lit(i)) + 1) % n) as f32 / (n - 1) as f32) }
                    Some(Quoi::Dessine) => {
                        if self.dessine { self.dessine = false; return vec![]; }
                        if c.p.lit(CHEMIN) >= 0.5 { return Self::regle(CHEMIN, 0.0); }
                        (self.dessine, self.choisi) = (true, None);
                        vec![]
                    }
                    Some(Quoi::Plus(d)) => { if let Some(k) = self.choisi { self.change(c, |e| if let Some(f) = &mut e.feuilles[k] { f.son = Arc::new(f.son.a_la_note(f.son.note + d as f32)); }); return vec![Fait::Change]; } vec![] }
                    Some(Quoi::Retire) => { if let Some(k) = self.choisi.take() { self.change(c, |e| e.feuilles[k] = None); self.annulable = 7.0; return vec![Fait::Change]; } vec![] }
                    // la goutte va sur lui, et il joue à sa note
                    Some(Quoi::Seul) => {
                        let Some(f) = self.choisi.and_then(|k| c.etang().feuilles[k].clone()) else { return vec![] };
                        let t = f.son.note.round().clamp(0.0, 127.0) as u8;
                        self.prise = Some(Prise::Note(t));
                        let mut r = vec![Fait::Debut(X), Fait::Debut(Y)];
                        r.extend(self.bouge_goutte(f.place));
                        r.extend([Fait::Fin(X), Fait::Fin(Y)]);
                        if c.p.lit(CHEMIN) >= 0.5 { r.extend(Self::regle(CHEMIN, 0.0)); }
                        r.push(Fait::Appuie(t, 0.8));
                        r
                    }
                    Some(Quoi::Annule) => self.annule(false, c),
                    Some(Quoi::Langue) => vec![Fait::Langue(true)],
                    Some(Quoi::Carte) => { self.prise = Some(Prise::Rien); vec![] }
                    Some(q) => vec![match q { Quoi::Ecoute => Fait::Ecoute, Quoi::Ouvre => Fait::Ouvre, Quoi::Garde => Fait::Garde, Quoi::Exporte => Fait::Exporte, Quoi::Licences => Fait::Licences, Quoi::Sortie => Fait::Sortie, Quoi::Montre => Fait::Montre, Quoi::Installe => Fait::Installe, Quoi::Lance => Fait::Lance, _ => Fait::Quitte }],
                    None => vec![],
                }
            }
        }
    }
    pub fn echap(&mut self) { (self.dessine, self.choisi) = (false, None); }

    /// Rend les nénuphars, puis tout ce qui va par-dessus. `ou` : où est la goutte qu'on entend.
    #[allow(clippy::too_many_arguments)]
    pub fn dessine(&mut self, g: &mut dyn Gpu, lettres: &mut Lettres, c: &Commun, etat: &Etat, l: f32, h: f32, dt: f32, ou: Point) -> (Vec<Forme>, Vec<Forme>) {
        self.dim = (l, h);
        let s = (h / 900.0).min(l / 1500.0);
        let fr = etat.fr;
        let t = |en: &'static str, f: &'static str| if fr { f } else { en };
        let mut p = Plume { g, l: lettres, o: vec![], zones: vec![([0.0, 0.0, l, h * RIVE], Quoi::Eau)], souris: self.souris, s };
        if let Some(q) = &etat.pose { p.zones.clear(); self.installeur(&mut p, q, fr, l, h); self.zones = p.zones; return (vec![], p.o); }
        if !matches!(self.prise, Some(Prise::Goutte(_))) { self.goutte = [c.p.lit(X), c.p.lit(Y)]; }
        let vif = |x: &mut f32, but: f32, v: f32| *x += (but - *x) * (1.0 - (-dt * v).exp());
        let n = c.notes.load(Relaxed);
        if n != self.notes { (self.notes, self.frappe) = (n, 1.0); }
        vif(&mut self.frappe, 0.0, 5.0);
        self.aide += dt;
        self.annulable = (self.annulable - dt).max(0.0);

        // les nénuphars
        let (e, rayon) = (c.etang(), RAYON * h * RIVE);
        let parts = e.parts(ou);
        let sur = self.souris.and_then(|q| self.vise(q));
        let mut feuilles = vec![];
        for k in 0..PLACES {
            let w = parts.iter().find(|x| x.0 == k).map_or(0.0, |x| x.1);
            vif(&mut self.parts[k], w, 9.0);
            let Some(f) = &e.feuilles[k] else { self.parais[k] = 0.0; continue };
            vif(&mut self.parais[k], 1.0, 7.0);
            let q = self.a_l_ecran(f.place);
            let (v, r) = (c.volume().min(1.0), rayon * (0.6 + 0.4 * self.parais[k]) * (1.0 + 0.05 * self.parts[k] * self.frappe));
            let mut x = forme(q[0], q[1], r * 1.3, r * 1.3, 2.0, [1.0, 1.0, 1.0, self.parais[k]], [self.parts[k], (sur == Some(Quoi::Feuille(k))) as u8 as f32, (self.choisi == Some(k)) as u8 as f32, k as f32 * 0.137 + 0.05]);
            // chacun est tourné à sa façon
            let angle = k as f32 * 1.9 + 0.6;
            x.a[0] = angle;
            x.d = [self.frappe * 0.6 + v * 0.8, 0.0, 0.0, 0.0];
            feuilles.push(x);
            // la forme du son, comme des étamines autour du coeur
            for (i, a) in f.son.forme.iter().enumerate().step_by(2) {
                let an = angle + 0.28 + i as f32 / 64.0 * (std::f32::consts::TAU - 0.56);
                let (lo, r0) = (r * (0.02 + 0.20 * a), r * 0.50);
                let (co, si) = (an.cos(), an.sin());
                let mut b = forme(q[0] + co * (r0 + lo * 0.5), q[1] + si * (r0 + lo * 0.5), 1.5 * s + 1.0, lo * 0.5 + 1.0, 6.0, [0.97, 1.0, 0.78, (0.34 + 0.55 * self.parts[k]) * self.parais[k]], [0.0; 4]);
                b.a[0] = an - std::f32::consts::FRAC_PI_2;
                p.o.push(b);
            }
            p.ecrit(Police::Texte, 19.0, q[0], q[1] + 6.0 * s, Cale::Centre, [0.0, 0.05, 0.02, 0.55 * self.parais[k]], &court(nom(&f.son.nom, fr), 19.0 * s, r * 0.95));
            p.ecrit(Police::Texte, 19.0, q[0], q[1] + 5.0 * s, Cale::Centre, avec(CLAIR, self.parais[k]), &court(nom(&f.son.nom, fr), 19.0 * s, r * 0.95));
            p.zones.push(([q[0] - r * 0.95, q[1] - r * 0.95, q[0] + r * 0.95, q[1] + r * 0.95], Quoi::Feuille(k)));
        }
        // le chemin, en perles
        let chemin = c.p.lit(CHEMIN) >= 0.5;
        let trace = if let Some(Prise::Trace(t)) = &self.prise { t } else if chemin { &e.chemin } else { &vec![] };
        for (k, q) in trace.iter().enumerate() {
            let q = self.a_l_ecran(*q);
            let (bout, r) = (k == 0, if k == 0 { 11.0 } else { 7.0 } * s);
            p.o.push(forme(q[0], q[1], r, r, 4.0, if bout { MOUSSE } else { [0.90, 0.97, 0.84, 0.85] }, [0.0; 4]));
        }
        // la goutte
        let q = self.a_l_ecran(ou);
        let r = (27.0 + 3.0 * self.frappe) * s;
        p.o.push(forme(q[0], q[1], r * 1.5, r * 1.5, 3.0, [1.0; 4], [(sur == Some(Quoi::Goutte)) as u8 as f32, c.volume().min(1.0) * 0.7, 0.0, 0.0]));
        if !chemin || !c.joue.load(Relaxed) { let q = self.a_l_ecran(self.goutte); let r = 32.0 * s; p.zones.push(([q[0] - r, q[1] - r, q[0] + r, q[1] + r], Quoi::Goutte)); }

        // en haut
        p.o.push(forme(l * 0.5, h * 0.07, l * 0.5, h * 0.07, 7.0, [0.0, 0.0, 0.0, 0.55], [0.0; 4]));
        let x = 30.0 * s + p.ecrit(Police::Marque, 42.0, 30.0 * s, 50.0 * s, Cale::Gauche, CLAIR, "PEACE Sample Maker") + 20.0 * s;
        if let Some(m) = &etat.midi { p.ecrit(Police::Texte, 18.0, x, 48.0 * s, Cale::Gauche, avec(CLAIR, 0.72), &court(m, 18.0 * s, l * 0.25)); }
        let mut x = l - 26.0 * s;
        x -= p.pastille(x, 40.0 * s, if fr { "English" } else { "Français" }, Quoi::Langue, false, true) + 10.0 * s;
        x -= p.pastille(x, 40.0 * s, t("Licenses", "Licences"), Quoi::Licences, false, true) + 10.0 * s;
        if let Some(o) = &etat.sortie { p.pastille(x, 40.0 * s, &court(o, 19.0 * s, 260.0 * s), Quoi::Sortie, false, true); }

        // la rive
        let y = h * (RIVE + 1.0) * 0.5 + 6.0 * s;
        let mut x = 26.0 * s;
        x += p.pastille(x, y - 24.0 * s, if etat.joue { t("Stop", "Arrêter") } else { t("Listen", "Écouter") }, Quoi::Ecoute, etat.joue, false);
        let dessin = if self.dessine { t("Draw on the water", "Dessine sur l'eau") } else if chemin { t("Free the drop", "Libérer la goutte") } else { t("Draw a path", "Dessiner un chemin") };
        x = x.max(26.0 * s + p.pastille(26.0 * s, y + 24.0 * s, dessin, Quoi::Dessine, self.dessine || chemin, false));
        let d = l - 26.0 * s;
        let a = p.pastille(d, y - 24.0 * s, t("+ Add a sound", "+ Ajouter un son"), Quoi::Ouvre, false, true);
        let b = p.pastille(d, y + 24.0 * s, t("Export WAV", "Exporter en WAV"), Quoi::Exporte, false, true);
        let b = b + 10.0 * s + p.pastille(d - b - 10.0 * s, y + 24.0 * s, if etat.travaille { "…" } else { t("Keep this sound", "Garder ce son") }, Quoi::Garde, etat.travaille, true);
        let (x0, x1) = (x + 20.0 * s, d - a.max(b) - 20.0 * s);
        let galets = [(ATTAQUE, false), (RELACHE, false), (TENIR, true), (DUREE, false), (TOUR, true), (REFLET, false), (VOLUME, false)];
        let pas = (x1 - x0) / galets.len() as f32;
        for (k, (i, cran)) in galets.into_iter().enumerate() {
            let (x, v) = (x0 + pas * (k as f32 + 0.5), c.p.lit(i));
            let r = 27.0 * s;
            let z = [x - pas * 0.45, y - 56.0 * s, x + pas * 0.45, y + 62.0 * s];
            let q = if cran { Quoi::Cran(i) } else { Quoi::Galet(i) };
            let tenu = matches!(self.prise, Some(Prise::Galet(j, ..)) if j == i);
            let vu = tenu || (self.prise.is_none() && self.souris.is_some_and(|p| dans(&z, p)));
            // le chemin est éteint : ses galets aussi
            let a = if matches!(i, DUREE | TOUR) && !chemin { 0.45 } else { 1.0 };
            p.o.push(forme(x, y - 14.0 * s, r * 1.5, r * 1.5, 5.0, [1.0, 1.0, 1.0, a], [v, vu as u8 as f32, k as f32 * 0.173 + 0.1, r]));
            let nom = match i { DUREE => t("Path time", "Durée"), TOUR => t("Path end", "Fin"), _ => if fr { LISTE[i].fr } else { LISTE[i].en } };
            p.ecrit(Police::Texte, 18.0, x, y + 42.0 * s, Cale::Centre, avec(CLAIR, 0.95 * a), nom);
            p.ecrit(Police::Titre, 16.5, x, y + 61.0 * s, Cale::Centre, avec(if vu { MOUSSE } else { CLAIR }, (if vu { 1.0 } else { 0.70 }) * a), &texte(i, v, fr));
            p.zones.push((z, q));
        }

        // la fiche du son choisi
        if let Some((k, f)) = self.choisi.and_then(|k| Some((k, e.feuilles[k].as_ref()?))) && !matches!(self.prise, Some(Prise::Feuille(_, _, true))) {
            let q = self.a_l_ecran(f.place);
            let (fl, fh) = (272.0 * s, 142.0 * s);
            let x = if q[0] + rayon + 20.0 * s + fl < l { q[0] + rayon + 14.0 * s } else { q[0] - rayon - 14.0 * s - fl };
            let y = (q[1] - fh * 0.5).clamp(80.0 * s, h * RIVE - fh - 12.0 * s);
            let z = [x, y, x + fl, y + fh];
            p.o.push(rect(z, 16.0 * s, 0.0, [0.02, 0.06, 0.045, 0.86]));
            p.o.push(rect(z, 16.0 * s, 1.3 * s, avec(CLAIR, 0.25)));
            p.zones.push((z, Quoi::Carte));
            p.ecrit(Police::Texte, 23.0, x + 18.0 * s, y + 32.0 * s, Cale::Gauche, CLAIR, &court(nom(&f.son.nom, fr), 23.0 * s, fl - 36.0 * s));
            let genre = if f.son.souffle { t("Breath, no note", "Souffle, sans note").to_string() } else { format!("{} {}", t("Note", "Note"), nom_note(f.son.note, fr)) };
            p.ecrit(Police::Titre, 20.0, x + 18.0 * s, y + 72.0 * s, Cale::Gauche, avec(CLAIR, 0.85), &genre);
            let w = p.pastille(x + fl - 14.0 * s, y + 66.0 * s, "+", Quoi::Plus(1), false, true);
            p.pastille(x + fl - 20.0 * s - w, y + 66.0 * s, "–", Quoi::Plus(-1), false, true);
            p.pastille(x + 14.0 * s, y + 113.0 * s, t("Play it", "L'écouter"), Quoi::Seul, matches!(self.prise, Some(Prise::Note(_))), false);
            p.pastille(x + fl - 14.0 * s, y + 113.0 * s, t("Remove", "Retirer"), Quoi::Retire, false, true);
            let _ = k;
        }
        // un mot en bas de l'eau
        let vide = e.feuilles.iter().all(Option::is_none);
        let mot = if self.dessine { Some(t("Draw the way the drop will go on each note", "Dessine la route que la goutte suivra à chaque note").to_string()) } else if let Some(m) = &etat.message { Some(m.clone()) } else if self.annulable > 0.0 { Some(t("Sound removed", "Son retiré").into()) }
            else if vide { Some(t("Drop your sounds on the water", "Glisse tes sons sur l'eau").into()) } else if self.aide < 9.0 { Some(t("Drag the drop between the sounds, and play your keyboard", "Glisse la goutte entre les sons, et joue sur ton clavier").into()) } else { None };
        if let Some(m) = mot {
            let y = h * RIVE - 46.0 * s;
            let lo = largeur(Police::Texte, 21.0 * s, &m) + 44.0 * s;
            p.o.push(rect([(l - lo) * 0.5, y - 21.0 * s, (l + lo) * 0.5, y + 21.0 * s], 21.0 * s, 0.0, [0.02, 0.06, 0.045, 0.72]));
            p.ecrit(Police::Texte, 21.0, l * 0.5, y + 7.0 * s, Cale::Centre, CLAIR, &m);
            let x = (l + lo) * 0.5 + 10.0 * s;
            if etat.message.is_some() && etat.montre { p.pastille(x, y, t("Show", "Montrer"), Quoi::Montre, true, false); } else if etat.message.is_none() && self.annulable > 0.0 && !self.dessine { p.pastille(x, y, t("Undo", "Annuler"), Quoi::Annule, true, false); }
        }
        self.zones = p.zones;
        (feuilles, p.o)
    }

    fn installeur(&mut self, p: &mut Plume, q: &Pose, fr: bool, l: f32, h: f32) {
        let s = p.s * 1.25;
        p.s = s;
        let t = |en: &'static str, f: &'static str| if fr { f } else { en };
        let (x, y) = (l * 0.5, h * 0.40);
        // l'eau s'assombrit, pour que les mots se lisent partout
        p.o.push(rect([0.0, 0.0, l, h], 0.0, 0.0, [0.01, 0.035, 0.03, 0.50]));
        // une feuille pour l'app, une pour le plugin : la goutte les rejoint
        for (k, mot) in [(0, t("The app", "L'app")), (1, t("The plugin", "Le plugin"))] {
            let d = (k as f32 * 2.0 - 1.0) * (170.0 - 92.0 * q.v) * s;
            let r = 92.0 * s;
            let mut f = forme(x + d, y, r * 1.3, r * 1.3, 2.0, [1.0; 4], [q.v, 0.0, 0.0, k as f32 * 0.37 + 0.05]);
            f.a[0] = k as f32 * 2.6 + 0.4;
            p.o.push(f);
            p.ecrit(Police::Texte, 19.0, x + d * 1.25, y + 6.0 * s, Cale::Centre, avec(CLAIR, 1.0 - q.v), mot);
        }
        let r = (26.0 + 10.0 * q.v) * s;
        p.o.push(forme(x, y, r * 1.5, r * 1.5, 3.0, [1.0; 4], [0.0, q.v * 0.5, 0.0, 0.0]));
        p.ecrit(Police::Marque, 52.0, x, h * 0.15, Cale::Centre, CLAIR, "PEACE Sample Maker");
        let b = h * 0.86;
        let (titre, sous, bouton) = match (q.etape, q.retire) {
            (Etape::Attend, false) => (match q.deja { None => t("Blend your sounds on a pond", "Mélange tes sons sur un étang"), Some(true) => t("This version is already installed", "Cette version est déjà installée"), _ => t("A new version is ready", "Une nouvelle version est prête") }, t("The app and the VST3 plugin, in one go", "L'app et le plugin VST3, en une fois"), Some((if q.deja.is_some() { t("Install again", "Réinstaller") } else { t("Install", "Installer") }, Quoi::Installe))),
            (Etape::Attend, true) => (t("Remove PEACE Sample Maker?", "Retirer PEACE Sample Maker ?"), t("Your projects and your sounds stay where they are", "Tes projets et tes sons restent où ils sont"), Some((t("Remove", "Retirer"), Quoi::Installe))),
            (Etape::Demande, _) => (t("Your computer asks for your permission", "Ton ordinateur demande ton accord"), "", None),
            (Etape::Travaille, r) => (if r { t("Removing…", "Je retire…") } else { t("Installing…", "J'installe…") }, "", None),
            (Etape::Fini, false) => (t("It is ready", "C'est prêt"), t("In your music software, rescan the plugins, then look for PEACE Sample Maker", "Dans ton logiciel de musique, relance la recherche de plugins, puis cherche PEACE Sample Maker"), Some((t("Open the app", "Ouvrir l'app"), Quoi::Lance))),
            (Etape::Fini, true) => (t("PEACE Sample Maker is removed", "PEACE Sample Maker est retiré"), "", Some((t("Close", "Fermer"), Quoi::Quitte))),
            (Etape::Rate, _) => (t("It did not work", "Ça n'a pas marché"), q.rate[fr as usize], Some((t("Try again", "Réessayer"), Quoi::Installe))),
            (Etape::Absent, _) => (t("PEACE Sample Maker is not installed", "PEACE Sample Maker n'est pas installé"), "", Some((t("Close", "Fermer"), Quoi::Quitte))),
        };
        p.ecrit(Police::Texte, 30.0, x, h * 0.69, Cale::Centre, CLAIR, titre);
        p.ecrit(Police::Texte, 19.0, x, h * 0.745, Cale::Centre, avec(CLAIR, 0.8), sous);
        if let Some((mot, quoi)) = bouton { let lo = largeur(Police::Texte, 19.0 * s, mot) + 30.0 * s; p.pastille(x - lo * 0.5, b, mot, quoi, true, false); }
        let d = l - 20.0 * s;
        let w = p.pastille(d, 32.0 * s, if fr { "English" } else { "Français" }, Quoi::Langue, false, true);
        p.pastille(d - w - 8.0 * s, 32.0 * s, t("Licenses", "Licences"), Quoi::Licences, false, true);
        if self.souris.is_some() && self.choisi.is_some() { self.choisi = None; }
    }
}
