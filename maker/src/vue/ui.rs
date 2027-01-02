//! L'interface : deux sons et leurs ondes, un curseur entre eux, le résultat et ses hertz, un piano. Tout se lit de haut en bas.
//! Le dessin se fait en points : la fenêtre en a toujours au moins 1500 de large et 900 de haut.
use super::gpu::{Forme, Gpu};
use super::onde::{self, Analyse, Atelier, BANDES, BARRES, TOUCHE, hertz, place};
use super::texte::{Cale, Lettres, Police, largeur};
use crate::params::*;
use crate::son::Commun;
use crate::son::banque::{Banque, PLACES, part_b};
use crate::son::echantillon::Echantillon;
use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

type Point = [f32; 2];
type Zone = [f32; 4];

#[derive(Clone, Copy, PartialEq)]
pub enum Souris { Bouge, Appuie { double: bool }, Droit, Lache, Molette(f32), Sort }

/// Ce que l'interface demande à l'app ou au plugin.
#[derive(Clone, PartialEq, Debug)]
pub enum Fait { Debut(usize), Valeur(usize, f32), Fin(usize), Appuie(u8, f32), Lache(u8), /** Joue A ou B tout seul. */ Seul(u8, u8), Ecoute, Ouvre, Garde, Exporte, Sortie, Langue(bool), Licences, /** Les sons ou le choix ont changé : le projet est à enregistrer. */ Change, Montre, /** L'installeur. */ Installe, Lance, Quitte }

/// L'installeur : où il en est.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Etape { #[default] Attend, Demande, Travaille, Fini, Rate, Absent }
#[derive(Clone, Copy, Default)]
pub struct Pose { pub etape: Etape, pub retire: bool, pub deja: Option<bool>, pub rate: [&'static str; 2], /** Où est la goutte sur son brin, de 0 à 1. */ pub v: f32 }

/// Ce que l'app ou le plugin dit à l'interface.
#[derive(Default)]
pub struct Etat { pub fr: bool, pub joue: bool, pub message: Option<String>, /** Un fichier vient d'être écrit : on peut le montrer. */ pub montre: bool, pub travaille: bool, pub midi: Option<String>, pub sortie: Option<String>, pub pose: Option<Pose>, pub lettres: Vec<char> }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Quoi { Melange, Reglage(usize), Touche(u8), Seul(usize), Liste(usize), Voisin(usize, i8), Note(usize, i8), Case(usize), Jette(usize), Ferme, Ecoute, Ouvre, Garde, Exporte, Langue, Licences, Sortie, Annule, Montre, Installe, Lance, Quitte }

/// `de` : l'écart entre la souris et la goutte. `long` : la longueur du brin.
enum Prise { Glisse { p: usize, x0: f32, long: f32, de: f32 }, Note(u8) }

/// Les ondes des deux sons et du mélange, et les fréquences : ce qu'on voit glisse vers ce qui est vrai.
#[derive(Default)]
struct Ondes { sons: [Option<(usize, Vec<f32>)>; 2], vues: [Vec<f32>; 3], bandes: Vec<f32>, atelier: Atelier, analyse: Analyse, petites: Vec<Option<(usize, Vec<f32>)>> }

pub struct Ui {
    souris: Option<Point>,
    zones: Vec<(Zone, Quoi)>,
    prise: Option<Prise>,
    passe: Vec<Arc<Banque>>,
    futur: Vec<Arc<Banque>>,
    /// Combien de temps « Annuler » reste proposé.
    annulable: f32,
    /// Pixels par point.
    e: f32,
    temps: f32,
    /// La liste des sons est ouverte pour A (0) ou B (1), et à quel point on la voit.
    liste: Option<usize>,
    cote: usize,
    liste_vue: f32,
    /// Où ira le prochain son ajouté.
    prochain: usize,
    /// Le prochain son est le mélange qu'on garde : il va dans A.
    pub remelange: bool,
    vus: [f32; N],
    tremble: [f32; N],
    chauds: Vec<(Quoi, f32)>,
    lueurs: [f32; 128],
    derniere: u8,
    ondes: Ondes,
    pub octave: u8,
}

const CLAIR: [f32; 4] = [0.95, 0.97, 0.88, 1.0];
const MOUSSE: [f32; 4] = [0.76, 0.93, 0.38, 1.0];
const CIEL: [f32; 4] = [0.52, 0.83, 0.98, 1.0];
const COULEURS: [[f32; 4]; 2] = [MOUSSE, CIEL];
/// Hauteur du piano, et de tout ce qui est au-dessus.
const CLAVIER: f32 = 146.0;
const REGLAGES: [usize; 4] = [ATTAQUE, RELACHE, REFLET, VOLUME];
/// Le piano : de do 2 à do 7.
const GRAVE: u8 = 36;
const AIGU: u8 = 96;
fn noire(t: u8) -> bool { matches!(t % 12, 1 | 3 | 6 | 8 | 10) }
/// Combien de touches blanches avant celle-ci.
fn rang(t: u8) -> f32 { (t / 12 - GRAVE / 12) as f32 * 7.0 + [0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 4.0, 4.0, 5.0, 5.0, 6.0, 6.0][t as usize % 12] }

fn avec(c: [f32; 4], a: f32) -> [f32; 4] { [c[0], c[1], c[2], c[3] * a] }
fn entre(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] { std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t) }
fn dans(z: &Zone, p: Point) -> bool { p[0] >= z[0] && p[1] >= z[1] && p[0] <= z[2] && p[1] <= z[3] }
fn vers(x: &mut f32, but: f32, dt: f32, v: f32) { *x += (but - *x) * (1.0 - (-dt * v).exp()); }

pub fn nom_note(n: f32, fr: bool) -> String {
    let k = n.round() as i32;
    let nom = if fr { ["Do", "Do#", "Ré", "Ré#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"] } else { ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"] }[k.rem_euclid(12) as usize];
    format!("{nom}{}", k.div_euclid(12) - 1)
}
fn en_hertz(f: f32, fr: bool) -> String { let n = f.round() as u32; if n >= 1000 { format!("{}{}{:03} Hz", n / 1000, if fr { ' ' } else { ',' }, n % 1000) } else { format!("{n} Hz") } }
/// Les sons livrés ont un nom dans chaque langue. Ceux de la personne gardent le leur.
fn nom(n: &str, fr: bool) -> &str {
    if fr { return n; }
    match n { "Harpe" => "Harp", "Verre" => "Glass", "Roseau" => "Reed", "Voix" => "Voice", "Vague" => "Wave", n => n }
}
/// Coupe un texte trop long. Tailles en points.
fn court(p: Police, s: &str, t: f32, max: f32) -> String {
    if largeur(p, t, s) <= max { return s.into(); }
    let mut c: Vec<char> = s.chars().collect();
    while !c.is_empty() && largeur(p, t, &(c.iter().collect::<String>() + "…")) > max { c.pop(); }
    c.iter().collect::<String>().trim_end().to_string() + "…"
}
/// Où est la goutte sur un brin, pour une valeur.
fn sur_brin(v: f32) -> f32 { 0.05 + 0.87 * v }

/// Écrit et dessine en points.
struct Plume<'a> { g: &'a mut dyn Gpu, l: &'a mut Lettres, o: Vec<Forme>, zones: Vec<(Zone, Quoi)>, e: f32, chauds: &'a [(Quoi, f32)], /** Tout ce qu'on dessine est plus ou moins là. */ a: f32 }
impl Plume<'_> {
    fn chaud(&self, q: Quoi) -> f32 { self.chauds.iter().find(|c| c.0 == q).map_or(0.0, |c| c.1) }
    fn ecrit(&mut self, p: Police, t: f32, x: f32, y: f32, cale: Cale, c: [f32; 4], s: &str) -> f32 {
        let (e, c) = (self.e, avec(c, self.a));
        if c[3] < 0.01 { return largeur(p, t * e, s) / e; }
        self.l.ecrit(self.g, &mut self.o, p, t * e, x * e, y * e + (t * e * 0.05).max(1.0), cale, [0.0, 0.03, 0.0, c[3] * 0.6], s);
        self.l.ecrit(self.g, &mut self.o, p, t * e, x * e, y * e, cale, c, s) / e
    }
    fn forme(&mut self, genre: f32, r: [f32; 4], angle: f32, b: [f32; 4], c: [f32; 4], d: [f32; 4]) { self.o.push(Forme { r: r.map(|v| v * self.e), a: [angle, genre, 0.0, 0.0], b: avec(b, self.a), c, d }); }
    fn halo(&mut self, x: f32, y: f32, l: f32, h: f32, noir: f32) { self.forme(8.0, [x, y, l, h], 0.0, [0.0, 0.03, 0.015, noir], [1.0, 0.0, 0.0, 0.0], [0.0; 4]); }
    /// Un brin couché, de `x` vers la droite si `long` est positif. Il remonte de `courbe` points vers sa pointe.
    #[allow(clippy::too_many_arguments)]
    fn brin(&mut self, x: f32, y: f32, long: f32, courbe: f32, large: f32, v: f32, chaud: f32, c: [f32; 4], fondu: f32) {
        let (e, s) = (self.e, long.signum());
        self.forme(2.0, [x + long * 0.5, y, courbe.abs() + large + 4.0, long.abs() * 0.5], FRAC_PI_2 * s, c, [-courbe * s * e, large * e, v, chaud], [x * 0.017, fondu, 0.0, 0.0]);
    }
    fn goutte(&mut self, x: f32, y: f32, r: f32, chaud: f32, tremble: f32, c: [f32; 4]) { self.forme(3.0, [x, y, r * 1.6, r * 1.6], 0.0, c, [r * self.e, chaud, tremble, 0.0], [0.0; 4]); }
    fn zone(&mut self, q: Quoi, z: Zone) { if self.a > 0.5 { self.zones.push((z, q)); } }
    /// Un mot qu'on touche. `signe` : 0 rien, 1 lecture, 2 arrêt. Rend sa largeur.
    #[allow(clippy::too_many_arguments)]
    fn mot(&mut self, t: f32, x: f32, y: f32, s: &str, q: Quoi, signe: u8, droite: bool, c: [f32; 4]) -> f32 {
        let (i, h) = (if signe > 0 { t * 0.95 } else { 0.0 }, self.chaud(q));
        let l = largeur(Police::Texte, t * self.e, s) / self.e + i;
        let x = if droite { x - l } else { x };
        let c = entre(avec(c, 0.88), [1.0; 4], h * 0.6);
        let (sx, sy) = (x + t * 0.34, y - t * 0.31);
        match signe { 1 => self.forme(7.0, [sx, sy, t * 0.36, t * 0.36], 0.0, c, [0.0; 4], [0.0; 4]), 2 => self.forme(1.0, [sx, sy, t * 0.27, t * 0.27], 0.0, c, [2.0 * self.e, 0.0, 0.0, 0.0], [0.0; 4]), _ => {} }
        self.ecrit(Police::Texte, t, x + i, y, Cale::Gauche, c, s);
        // un brin pousse sous le mot qu'on vise
        if h > 0.02 { self.brin(x - 3.0, y + t * 0.36, (l + 8.0) * (0.3 + 0.7 * h), 3.0, 1.9, 1.0, 0.0, avec(MOUSSE, h), 0.0); }
        self.zone(q, [x - 12.0, y - t * 0.95, x + l + 12.0, y + t * 0.5]);
        l
    }
    /// Un vrai bouton, pour ce qui compte le plus.
    fn bouton(&mut self, x: f32, y: f32, s: &str, q: Quoi, signe: u8, droite: bool) -> f32 {
        let (t, h) = (25.0, self.chaud(q));
        let i = if signe > 0 { 26.0 } else { 0.0 };
        let l = largeur(Police::Texte, t * self.e, s) / self.e + i + 44.0;
        let x = if droite { x - l } else { x };
        let c = entre(MOUSSE, [0.92, 1.0, 0.66, 1.0], h);
        self.forme(1.0, [x + l * 0.5, y - 8.0, l * 0.5 + 1.0, 23.0 + 1.0], 0.0, c, [23.0 * self.e, 0.0, 0.0, 0.0], [0.0; 4]);
        let noir = [0.04, 0.10, 0.03, 1.0];
        match signe { 1 => self.forme(7.0, [x + 31.0, y - 8.0, 9.5, 9.5], 0.0, noir, [0.0; 4], [0.0; 4]), 2 => self.forme(1.0, [x + 31.0, y - 8.0, 7.5, 7.5], 0.0, noir, [2.0 * self.e, 0.0, 0.0, 0.0], [0.0; 4]), _ => {} }
        let (e, a) = (self.e, self.a);
        self.l.ecrit(self.g, &mut self.o, Police::Texte, t * e, (x + 22.0 + i) * e, y * e, Cale::Gauche, avec(noir, a), s);
        self.zone(q, [x, y - 32.0, x + l, y + 16.0]);
        l
    }
    /// Une onde en barres, entre `x0` et `x1`. `lu` : jusqu'où le son est joué, de 0 à 1.
    #[allow(clippy::too_many_arguments)]
    fn onde(&mut self, v: &[f32], x0: f32, x1: f32, y: f32, h: f32, lu: Option<f32>, pas: usize, c: impl Fn(f32) -> [f32; 4]) {
        let n = v.len() / pas;
        let d = (x1 - x0) / n as f32;
        for k in 0..n {
            let (t, f) = ((k as f32 + 0.5) / n as f32, v[k * pas..(k + 1) * pas].iter().cloned().fold(0.0, f32::max));
            let (x, loin) = (x0 + d * (k as f32 + 0.5), lu.map_or(9.0, |l| t - l));
            // ce qui est joué s'allume, et la barre qu'on entend brille
            let vif = if lu.is_none() { 0.92 } else if loin <= 0.0 { 1.0 } else { 0.42 };
            let la = (-(loin * 60.0) * (loin * 60.0)).exp();
            self.forme(6.0, [x, y, d * 0.31 + 1.0, h * f * (1.0 + 0.12 * la) + 1.8], 0.0, avec(entre(c(t), [1.0; 4], la * 0.8), vif), [0.0; 4], [0.0; 4]);
        }
    }
}

/// Les mots qui expliquent ce qu'on vise.
fn aide(q: Option<Quoi>, liste: bool, app: bool) -> (&'static str, &'static str) {
    match q {
        Some(Quoi::Melange) => ("Slide the drop: left is sound A, right is sound B, in between is your new sound", "Glisse la goutte : à gauche le son A, à droite le son B, entre les deux ton nouveau son"),
        Some(Quoi::Reglage(ATTAQUE)) => ("How slowly the sound comes in", "Le temps que le son met à arriver"),
        Some(Quoi::Reglage(RELACHE)) => ("How long the sound stays after you let go", "Le temps que le son reste quand tu lâches"),
        Some(Quoi::Reglage(REFLET)) => ("The size of the space around the sound", "L'espace autour du son"),
        Some(Quoi::Reglage(_)) => ("How loud it is", "La force du son"),
        Some(Quoi::Seul(_)) => ("Plays this sound alone", "Joue ce son tout seul"),
        Some(Quoi::Liste(_)) => ("Pick another sound, or open your own", "Choisis un autre son, ou ouvre le tien"),
        Some(Quoi::Voisin(..)) => ("Next or previous sound", "Son suivant ou précédent"),
        Some(Quoi::Note(..)) => ("If it plays out of tune, move its note up or down", "S'il joue faux, monte ou descends sa note"),
        Some(Quoi::Ecoute) => ("Plays a short tune with your new sound", "Joue un petit air avec ton nouveau son"),
        Some(Quoi::Exporte) => ("Saves your new sound as a WAV file, on C", "Enregistre ton nouveau son en fichier WAV, sur un do"),
        Some(Quoi::Garde) => ("Puts your new sound in A, to blend it with another one", "Met ton nouveau son dans A, pour le mélanger avec un autre"),
        Some(Quoi::Ouvre) => ("WAV or AIFF, up to 20 seconds", "WAV ou AIFF, jusqu'à 20 secondes"),
        Some(Quoi::Jette(_)) => ("Removes this sound from the project, not from your computer", "Retire ce son du projet, pas de ton ordinateur"),
        _ if liste => ("Click a sound to hear it and use it", "Clique sur un son pour l'entendre et l'utiliser"),
        _ if app => ("Play the piano with the mouse, the letters of your keyboard or a MIDI keyboard", "Joue sur le piano avec la souris, les lettres du clavier ou un clavier MIDI"),
        _ => ("Play the piano, or send notes from your track", "Joue sur le piano, ou envoie des notes depuis ta piste"),
    }
}

impl Default for Ui { fn default() -> Ui { Ui::nouvelle() } }
impl Ui {
    pub fn nouvelle() -> Ui {
        Ui {
            souris: None, zones: vec![], prise: None, passe: vec![], futur: vec![], annulable: 0.0, e: 1.0, temps: 0.0, liste: None, cote: 0, liste_vue: 0.0, prochain: 0, remelange: false, vus: std::array::from_fn(|i| LISTE[i].origine), tremble: [0.0; N],
            chauds: vec![], lueurs: [0.0; 128], derniere: TOUCHE, octave: 60, ondes: Ondes { vues: std::array::from_fn(|_| vec![0.0; BARRES]), bandes: vec![0.0; BANDES], petites: vec![None; PLACES], ..Default::default() },
        }
    }
    fn vise(&self, p: Point) -> Option<Quoi> { self.zones.iter().rev().find(|z| dans(&z.0, p)).map(|z| z.1) }
    fn dessus(&self) -> Option<Quoi> { match self.prise { Some(Prise::Glisse { p: X, .. }) => Some(Quoi::Melange), Some(Prise::Glisse { p, .. }) => Some(Quoi::Reglage(p)), Some(Prise::Note(t)) => Some(Quoi::Touche(t)), None => self.souris.and_then(|p| self.vise(p)) } }
    /// La souris est sur quelque chose qui se prend.
    pub fn touchable(&self) -> bool { self.dessus().is_some_and(|q| !matches!(q, Quoi::Touche(_))) }
    /// L'onde montrée est bien celle des réglages du moment.
    pub fn a_jour(&self) -> bool { self.ondes.atelier.a_jour() }

    /// Change les sons ou le choix, en gardant de quoi revenir.
    pub fn change(&mut self, c: &Commun, f: impl FnOnce(&mut Banque)) { self.passe.push(c.banque()); if self.passe.len() > 40 { self.passe.remove(0); } self.futur.clear(); c.change(|b| { f(b); b.repare(); }); }
    pub fn annule(&mut self, refait: bool, c: &Commun) -> Vec<Fait> {
        let (de, vers) = if refait { (&mut self.futur, &mut self.passe) } else { (&mut self.passe, &mut self.futur) };
        let Some(e) = de.pop() else { return vec![] };
        vers.push(c.banque());
        c.change(|x| *x = Banque { version: x.version, ..(*e).clone() });
        self.annulable = 0.0;
        vec![Fait::Change]
    }
    /// Range un son neuf, et le met dans A ou B. Rien : il n'y a plus de place.
    pub fn pose(&mut self, c: &Commun, son: Arc<Echantillon>) -> Option<Vec<Fait>> {
        let melange = std::mem::take(&mut self.remelange);
        let k = c.banque().sons.iter().position(Option::is_none)?;
        let cote = if melange { 0 } else { self.liste.unwrap_or(self.prochain) };
        if !melange { self.prochain = 1 - cote; }
        self.change(c, |e| { e.sons[k] = Some(son); e.choix[cote] = k; });
        let mut r = vec![Fait::Change];
        // le mélange est maintenant le son A : le curseur y va, et on entend toujours la même chose
        if melange { r.extend(Self::regle(X, 0.0)); }
        Some(r)
    }
    pub fn lache_tout(&mut self, c: &Commun) -> Vec<Fait> { let r = self.geste([-1.0; 2], Souris::Lache, c); self.souris = None; r }
    pub fn echap(&mut self) { self.liste = None; }

    /// Un réglage d'un coup.
    fn regle(p: usize, v: f32) -> Vec<Fait> { vec![Fait::Debut(p), Fait::Valeur(p, v), Fait::Fin(p)] }
    /// Joue un des deux sons, à sa note à lui.
    fn seul(c: &Commun, cote: usize) -> Vec<Fait> { c.banque().son(cote).map(|s| Fait::Seul(cote as u8, s.note.round().clamp(0.0, 127.0) as u8)).into_iter().collect() }
    fn choisit(&mut self, c: &Commun, cote: usize, k: usize) -> Vec<Fait> {
        if c.banque().choix[cote] != k { self.change(c, |b| b.choix[cote] = k); }
        let mut r = vec![Fait::Change];
        r.extend(Self::seul(c, cote));
        r
    }
    fn force(&self, t: u8, y: f32) -> f32 { self.zones.iter().rev().find(|z| z.1 == Quoi::Touche(t)).map_or(0.8, |(z, _)| 0.45 + 0.5 * ((y - z[1]) / (z[3] - z[1])).clamp(0.0, 1.0)) }

    pub fn souris(&mut self, x: f32, y: f32, s: Souris, c: &Commun) -> Vec<Fait> {
        let p = [x / self.e, y / self.e];
        if matches!(s, Souris::Sort) { if self.prise.is_none() { self.souris = None; } return vec![]; }
        self.souris = Some(p);
        self.geste(p, s, c)
    }
    fn geste(&mut self, p: Point, s: Souris, c: &Commun) -> Vec<Fait> {
        let vise = self.vise(p);
        match s {
            Souris::Sort => vec![],
            Souris::Bouge => match self.prise {
                Some(Prise::Glisse { p: i, x0, long, de }) => vec![Fait::Valeur(i, ((p[0] - de - x0) / long).clamp(0.0, 1.0))],
                // le doigt glisse d'une touche à l'autre
                Some(Prise::Note(t)) => match vise { Some(Quoi::Touche(n)) if n != t => { self.prise = Some(Prise::Note(n)); vec![Fait::Lache(t), Fait::Appuie(n, self.force(n, p[1]))] } _ => vec![] },
                None => vec![],
            },
            Souris::Lache => match self.prise.take() { Some(Prise::Glisse { p, .. }) => { self.tremble[p] = 1.0; vec![Fait::Fin(p)] } Some(Prise::Note(t)) => vec![Fait::Lache(t)], None => vec![] },
            Souris::Molette(d) => match vise { Some(Quoi::Melange) => Self::regle(X, (c.p.lit(X) + d * 0.02).clamp(0.0, 1.0)), Some(Quoi::Reglage(i)) => Self::regle(i, (c.p.lit(i) + d * 0.03).clamp(0.0, 1.0)), _ => vec![] },
            Souris::Droit | Souris::Appuie { double: true } if matches!(vise, Some(Quoi::Melange | Quoi::Reglage(_))) => { let i = if let Some(Quoi::Reglage(i)) = vise { i } else { X }; self.tremble[i] = 1.0; Self::regle(i, LISTE[i].origine) }
            Souris::Droit => vec![],
            Souris::Appuie { .. } => {
                let Some(q) = vise else { return vec![] };
                match q {
                    Quoi::Melange | Quoi::Reglage(_) => {
                        let i = if let Quoi::Reglage(i) = q { i } else { X };
                        let Some((z, _)) = self.zones.iter().rev().find(|z| z.1 == q) else { return vec![] };
                        let (x0, x1, prend) = if i == X { (z[0] + 60.0, z[2] - 60.0, 34.0) } else { (z[0] + 22.0, z[2] - 22.0, 22.0) };
                        let long = x1 - x0;
                        let ecart = p[0] - (x0 + c.p.lit(i) * long);
                        // sur la goutte, elle ne saute pas ; ailleurs, elle vient sous la souris
                        let de = if ecart.abs() < prend { ecart } else { 0.0 };
                        self.prise = Some(Prise::Glisse { p: i, x0, long, de });
                        vec![Fait::Debut(i), Fait::Valeur(i, ((p[0] - de - x0) / long).clamp(0.0, 1.0))]
                    }
                    Quoi::Touche(t) => { self.prise = Some(Prise::Note(t)); vec![Fait::Appuie(t, self.force(t, p[1]))] }
                    Quoi::Seul(k) => Self::seul(c, k),
                    Quoi::Liste(k) => { (self.liste, self.cote) = (Some(k), k); vec![] }
                    Quoi::Ferme => { self.liste = None; vec![] }
                    Quoi::Case(k) => self.choisit(c, self.cote, k),
                    Quoi::Voisin(cote, d) => {
                        let b = c.banque();
                        let la: Vec<usize> = (0..PLACES).filter(|k| b.sons[*k].is_some()).collect();
                        let Some(i) = la.iter().position(|k| *k == b.choix[cote]) else { return vec![] };
                        self.choisit(c, cote, la[(i as i32 + d as i32).rem_euclid(la.len() as i32) as usize])
                    }
                    Quoi::Note(cote, d) => {
                        let k = c.banque().choix[cote];
                        self.change(c, |b| if let Some(s) = &mut b.sons[k] { *s = Arc::new(s.a_la_note(s.note + d as f32)); });
                        // joué au do du milieu, on entend s'il est juste
                        vec![Fait::Change, Fait::Seul(cote as u8, TOUCHE)]
                    }
                    Quoi::Jette(k) => { self.change(c, |b| b.sons[k] = None); self.annulable = 7.0; vec![Fait::Change] }
                    Quoi::Annule => self.annule(false, c),
                    Quoi::Ouvre => { if let Some(k) = self.liste { self.prochain = k; } vec![Fait::Ouvre] }
                    Quoi::Ecoute => vec![Fait::Ecoute], Quoi::Garde => vec![Fait::Garde], Quoi::Exporte => vec![Fait::Exporte], Quoi::Langue => vec![Fait::Langue(true)], Quoi::Licences => vec![Fait::Licences], Quoi::Sortie => vec![Fait::Sortie], Quoi::Montre => vec![Fait::Montre],
                    Quoi::Installe => vec![Fait::Installe], Quoi::Lance => vec![Fait::Lance], Quoi::Quitte => vec![Fait::Quitte],
                }
            }
        }
    }

    /// Fait avancer tout ce qui glisse, avant de dessiner.
    fn avance(&mut self, c: &Commun, dt: f32) {
        self.temps += dt;
        self.annulable = (self.annulable - dt).max(0.0);
        let dessus = self.dessus();
        if let Some(q) = dessus && !self.chauds.iter().any(|x| x.0 == q) { self.chauds.push((q, 0.0)); }
        for (q, v) in &mut self.chauds { vers(v, (Some(*q) == dessus) as u8 as f32, dt, 14.0); }
        self.chauds.retain(|x| x.1 > 0.004 || Some(x.0) == dessus);
        // sous la main, la goutte colle à la souris ; sinon elle glisse
        for i in 0..N { let tenu = matches!(self.prise, Some(Prise::Glisse { p, .. }) if p == i); vers(&mut self.vus[i], c.p.lit(i), dt, if tenu { 45.0 } else { 16.0 }); vers(&mut self.tremble[i], 0.0, dt, 4.0); }
        vers(&mut self.liste_vue, self.liste.is_some() as u8 as f32, dt, 13.0);
        for (t, l) in self.lueurs.iter_mut().enumerate() {
            let tenue = c.touches[t].load(Relaxed) > 0;
            if tenue && *l < 0.5 { self.derniere = t as u8; }
            vers(l, tenue as u8 as f32, dt, if tenue { 40.0 } else { 7.0 });
        }
        let (o, b) = (&mut self.ondes, c.banque());
        o.atelier.suit(c);
        for (cote, s) in o.sons.iter_mut().enumerate() {
            match b.son(cote) { Some(e) => { let id = Arc::as_ptr(e) as usize; if s.as_ref().is_none_or(|s| s.0 != id) { *s = Some((id, onde::d_un_son(e))); } } None => *s = None }
        }
        let vide = vec![0.0; BARRES];
        let m = o.atelier.la.clone();
        for k in 0..3 {
            let but = match k { 2 => m.as_ref().map_or(&vide, |m| &m.barres), k => o.sons[k].as_ref().map_or(&vide, |s| &s.1) };
            for (i, (v, b)) in o.vues[k].iter_mut().zip(but).enumerate() { vers(v, *b, dt, 15.0 - 6.0 * i as f32 / BARRES as f32); }
        }
        let joue = c.joue.load(Relaxed) && c.volume() > 0.003;
        let but = if joue { o.analyse.direct(c) } else { m.map_or(vec![0.0; BANDES], |m| m.bandes.clone()) };
        for (v, b) in o.bandes.iter_mut().zip(&but) { vers(v, *b, dt, if *b > *v { 26.0 } else { 9.0 }); }
        if self.liste_vue > 0.01 { for (p, s) in o.petites.iter_mut().zip(&b.sons) { match s { Some(e) => { let id = Arc::as_ptr(e) as usize; if p.as_ref().is_none_or(|p| p.0 != id) { *p = Some((id, onde::d_un_son(e))); } } None => *p = None } } }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn dessine(&mut self, g: &mut dyn Gpu, lettres: &mut Lettres, c: &Commun, etat: &Etat, l: f32, h: f32, dt: f32) -> Vec<Forme> {
        self.e = (h / 900.0).min(l / 1500.0);
        self.avance(c, dt);
        let (vl, vh, fr) = (l / self.e, h / self.e, etat.fr);
        let t = |en: &'static str, f: &'static str| if fr { f } else { en };
        let chauds = std::mem::take(&mut self.chauds);
        let mut p = Plume { g, l: lettres, o: vec![], zones: vec![], e: self.e, chauds: &chauds, a: 1.0 };
        self.lucioles(&mut p, vl, vh, c.volume().min(1.0));
        if let Some(q) = &etat.pose { self.installeur(&mut p, q, fr, vl, vh); }
        else {
            let bas = vh - CLAVIER;
            // s'il y a de la place en plus, tout respire
            let dy = (bas - 754.0) * 0.5;
            p.a = 1.0 - self.liste_vue;
            self.ecran(&mut p, c, etat, vl, dy, (bas - 754.0) * 0.12);
            p.a = self.liste_vue;
            if p.a > 0.01 { self.choix(&mut p, c, fr, vl, dy); }
            p.a = 1.0;
            self.haut(&mut p, etat, vl);
            // la ligne qui explique, ou qui répond
            let y = bas - 24.0;
            let (a, b) = aide(self.dessus(), self.liste.is_some(), !etat.lettres.is_empty());
            let (m, suite) = if let Some(m) = &etat.message { (m.as_str(), etat.montre.then_some((t("Show it", "Montrer"), Quoi::Montre))) } else if self.annulable > 0.0 { (t("Sound removed", "Son retiré"), Some((t("Undo", "Annuler"), Quoi::Annule))) } else if etat.travaille { (t("One moment…", "Un instant…"), None) } else { (t(a, b), None) };
            let dit = etat.message.is_some() || suite.is_some();
            let lo = largeur(Police::Texte, 21.0 * self.e, m) / self.e;
            let x = vl * 0.5 - if let Some(s) = suite { (largeur(Police::Texte, 21.0 * self.e, s.0) / self.e + 24.0) * 0.5 } else { 0.0 };
            p.ecrit(Police::Texte, 21.0, x, y, Cale::Centre, if dit { CLAIR } else { avec(CLAIR, 0.74) }, m);
            if let Some((s, q)) = suite { p.mot(21.0, x + lo * 0.5 + 24.0, y, s, q, 0, false, MOUSSE); }
            self.clavier(&mut p, etat, vl, vh);
        }
        self.zones = p.zones;
        let o = p.o;
        self.chauds = chauds;
        o
    }

    /// Les lucioles de Peace Melody : elles s'animent avec le son.
    fn lucioles(&self, p: &mut Plume, vl: f32, vh: f32, volume: f32) {
        for k in 0..16 {
            let (f, t) = (k as f32, self.temps);
            let (a, b) = ((f * 12.9898).sin() * 43758.547, (f * 78.233).sin() * 24634.635);
            let (a, b) = (a - a.floor(), b - b.floor());
            let (x, y) = ((a + 0.03 * (t * 0.11 + f * 2.1).sin()) * vl, (b * 0.85 + 0.03 * (t * 0.17 + f * 1.3).cos()) * vh);
            let v = (0.5 + 0.5 * (t * (0.5 + 0.4 * b) + f * 1.7).sin()).powi(2) * (0.34 + 0.6 * volume);
            p.forme(8.0, [x, y, 13.0, 13.0], 0.0, [0.72, 0.95, 0.42, v * 0.45], [0.0; 4], [0.0; 4]);
            p.forme(8.0, [x, y, 3.4, 3.4], 0.0, [1.0, 1.0, 0.80, v], [0.0; 4], [0.0; 4]);
        }
    }

    fn haut(&self, p: &mut Plume, etat: &Etat, vl: f32) {
        let fr = etat.fr;
        let x = 44.0 + p.ecrit(Police::Marque, 42.0, 44.0, 52.0, Cale::Gauche, CLAIR, "PEACE Sample Maker") + 26.0;
        let mut d = vl - 44.0;
        d -= p.mot(21.0, d, 48.0, if fr { "English" } else { "Français" }, Quoi::Langue, 0, true, CLAIR) + 34.0;
        d -= p.mot(21.0, d, 48.0, if fr { "Licences" } else { "Licenses" }, Quoi::Licences, 0, true, CLAIR) + 34.0;
        if let Some(o) = &etat.sortie { d -= p.mot(21.0, d, 48.0, &court(Police::Texte, o, 21.0, 300.0), Quoi::Sortie, 0, true, CLAIR) + 34.0; }
        if let Some(m) = &etat.midi { p.ecrit(Police::Texte, 19.0, x, 49.0, Cale::Gauche, avec(CLAIR, 0.66), &court(Police::Texte, m, 19.0, d - x)); }
    }

    /// Une étape : son numéro, puis ce qu'il faut faire.
    fn etape(p: &mut Plume, x: f32, y: f32, n: &str, s: &str) {
        let (t, e) = (23.0, p.e);
        let (a, b) = (largeur(Police::Texte, 27.0 * e, n) / e + 10.0, largeur(Police::Texte, t * e, s) / e);
        p.ecrit(Police::Texte, 27.0, x - (a + b) * 0.5, y + 1.0, Cale::Gauche, MOUSSE, n);
        p.ecrit(Police::Texte, t, x - (a + b) * 0.5 + a, y, Cale::Gauche, avec(CLAIR, 0.92), s);
    }

    fn ecran(&self, p: &mut Plume, c: &Commun, etat: &Etat, vl: f32, dy: f32, air: f32) {
        let fr = etat.fr;
        let t = |en: &'static str, f: &'static str| if fr { f } else { en };
        let (g, d, m) = (44.0, vl - 44.0, vl * 0.5);
        let (b, joue, lu, qui) = (c.banque(), c.joue.load(Relaxed), c.lecture(), c.qui.load(Relaxed));
        let (part, x) = (part_b(c.p.lit(X)), self.vus[X]);
        let couleur = entre(MOUSSE, CIEL, x);
        let vide = b.sons.iter().all(Option::is_none);

        // 1 : les deux sons
        let y = 104.0 + dy - air * 2.0;
        Self::etape(p, m, y, "1", t("Pick two sounds", "Choisis deux sons"));
        for cote in 0..2 {
            let (x0, x1) = if cote == 0 { (g, m - 50.0) } else { (m + 50.0, d) };
            let (k, yt) = (COULEURS[cote], y + 40.0);
            p.halo((x0 + x1) * 0.5, y + 90.0, (x1 - x0) * 0.62, 130.0, 0.34);
            let bout = x1 - p.mot(23.0, x1, yt, t("Listen", "Écouter"), Quoi::Seul(cote), 1, true, CLAIR) - 32.0;
            let bout = bout - p.mot(23.0, bout, yt, t("Change", "Changer"), Quoi::Liste(cote), 0, true, CLAIR) - 32.0;
            let la = x0 + p.ecrit(Police::Texte, 40.0, x0, yt, Cale::Gauche, k, if cote == 0 { "A" } else { "B" }) + 16.0;
            for (i, s) in [(0, -1i8), (1, 1)] {
                let (q, x) = (Quoi::Voisin(cote, s), la + 9.0 + 28.0 * i as f32);
                p.forme(7.0, [x, yt - 12.0, 9.5, 9.5], if s < 0 { std::f32::consts::PI } else { 0.0 }, avec(k, 0.62 + 0.38 * p.chaud(q)), [0.0; 4], [0.0; 4]);
                p.zone(q, [x - 14.0, yt - 32.0, x + 14.0, yt + 10.0]);
            }
            let la = la + 62.0;
            let Some(s) = b.son(cote) else { p.ecrit(Police::Texte, 30.0, la, yt, Cale::Gauche, avec(CLAIR, 0.7), t("No sound", "Aucun son")); continue };
            // la note du son, et de quoi la corriger
            let note = if s.souffle { t("no note", "sans note").to_string() } else { format!("{}   {}", nom_note(s.note, fr), en_hertz(hertz(s.note), fr)) };
            let ln = largeur(Police::Texte, 19.0 * p.e, &note) / p.e + if s.souffle { 0.0 } else { 66.0 };
            let n = court(Police::Texte, nom(&s.nom, fr), 34.0, bout - la - ln - 24.0);
            let l = p.ecrit(Police::Texte, 34.0, la, yt, Cale::Gauche, CLAIR, &n);
            let xn = la + l + 20.0;
            let ln = p.ecrit(Police::Texte, 19.0, xn, yt - 1.0, Cale::Gauche, avec(CLAIR, 0.70), &note);
            if !s.souffle { for (i, (q, s)) in [(Quoi::Note(cote, -1), "–"), (Quoi::Note(cote, 1), "+")].into_iter().enumerate() {
                let x = xn + ln + 22.0 + 27.0 * i as f32;
                p.ecrit(Police::Texte, 24.0, x, yt, Cale::Centre, avec(entre(CLAIR, k, p.chaud(q)), 0.62 + 0.38 * p.chaud(q)), s);
                p.zone(q, [x - 13.0, yt - 24.0, x + 13.0, yt + 10.0]);
            } }
            // moins on l'entend, plus son onde s'efface
            let w = if cote == 0 { 1.0 - part } else { part };
            let tete = (joue && (qui == cote as u8 + 1 || (qui == 0 && w > 0.01))).then(|| { let a = ((s.attaque - s.debut) / (s.fin - s.debut)) as f32; if lu < 1.0 { lu * a } else { a + (lu - 1.0) * (1.0 - a) } });
            p.onde(&self.ondes.vues[cote], x0, x1, y + 108.0, 50.0 + air, tete, 1, |_| avec(k, 0.50 + 0.50 * w.sqrt()));
            p.zone(Quoi::Seul(cote), [x0, y + 62.0, x1, y + 160.0]);
        }

        // 2 : le curseur, deux brins qui se rejoignent
        let y = 304.0 + dy - air;
        Self::etape(p, m, y, "2", t("Slide the drop to blend them", "Glisse la goutte pour les mélanger"));
        let yb = y + 64.0;
        let (x0, long) = (m - 430.0, 860.0);
        let q = p.chaud(Quoi::Melange);
        p.halo(m, yb - 6.0, 660.0, 60.0, 0.30);
        let bout = 0.56;
        p.brin(x0 - 46.0, yb, long * bout + 46.0, 15.0, 8.0, 1.0, q, MOUSSE, 0.0);
        p.brin(x0 + long + 46.0, yb, -(long * bout + 46.0), 15.0, 8.0, 1.0, q, CIEL, 0.0);
        let pc = (part * 100.0).round();
        let ecrit = |p: &mut Plume, cote: usize, n: f32| {
            let (k, s) = (COULEURS[cote], if cote == 0 { -1.0 } else { 1.0 });
            let (x, cale) = (m + s * 500.0, if cote == 0 { Cale::Droite } else { Cale::Gauche });
            let nom = b.son(cote).map_or(String::new(), |e| court(Police::Texte, nom(&e.nom, fr), 21.0, m - 500.0 - 130.0));
            let l = p.ecrit(Police::Texte, 32.0, x, yb + 9.0, cale, avec(k, 0.6 + 0.4 * n / 100.0), &format!("{n:.0} %"));
            p.ecrit(Police::Texte, 21.0, x + s * (l + 14.0), yb + 7.0, cale, avec(CLAIR, 0.85), &nom);
        };
        ecrit(p, 0, 100.0 - pc);
        ecrit(p, 1, pc);
        let h = (x.min(1.0 - x) * long + 46.0) / (long * bout + 46.0);
        p.goutte(x0 + x * long, yb - 15.0 * h * h, 27.0 + 3.0 * q, q, self.tremble[X], couleur);
        p.zone(Quoi::Melange, [x0 - 60.0, yb - 44.0, x0 + long + 60.0, yb + 36.0]);

        // 3 : le résultat
        let y = 446.0 + dy + air;
        let r = &self.ondes;
        p.halo(m, y + 80.0, m * 1.05, 190.0, 0.40);
        let l = p.ecrit(Police::Texte, 27.0, g, y + 1.0, Cale::Gauche, MOUSSE, "3") + 12.0;
        p.ecrit(Police::Texte, 34.0, g + l, y, Cale::Gauche, CLAIR, t("Your new sound", "Ton nouveau son"));
        let mut xb = d;
        xb -= p.bouton(xb, y, t("Save as WAV", "Enregistrer en WAV"), Quoi::Exporte, 0, true) + 14.0;
        xb -= p.bouton(xb, y, if etat.joue { t("Stop", "Arrêter") } else { t("Listen", "Écouter") }, Quoi::Ecoute, if etat.joue { 2 } else { 1 }, true) + 30.0;
        p.mot(23.0, xb, y, t("Blend it again", "Le mélanger encore"), Quoi::Garde, 0, true, CLAIR);
        let (xs, yo, ho) = (vl * 0.64, y + 88.0, 56.0 + air);
        let (ox1, y2) = (xs - 56.0, yo + ho + 26.0);
        if let Some(a) = r.atelier.la.as_ref() {
            let tete = (joue && qui == 0).then(|| { let [a0, s0] = a.durees; (if lu < 1.0 { lu * a0 } else { a0 + (lu - 1.0) * s0 }) / a.duree });
            p.onde(&r.vues[2], g, ox1, yo, ho, tete, 1, |k| entre(couleur, CLAIR, 0.25 + 0.15 * k));
            // les secondes
            let pas = [0.25, 0.5, 1.0, 2.0, 5.0].into_iter().find(|p| a.duree / p < 7.0).unwrap_or(10.0);
            for k in 0..=(a.duree / pas) as usize {
                let (s, x) = (k as f32 * pas, g + (ox1 - g) * k as f32 * pas / a.duree);
                let s = format!("{} s", if fr { s.to_string().replace('.', ",") } else { s.to_string() });
                if x < ox1 - 20.0 { p.ecrit(Police::Texte, 18.0, x, y2, if k == 0 { Cale::Gauche } else { Cale::Centre }, avec(CLAIR, 0.70), &s); }
            }
        } else if vide { p.ecrit(Police::Texte, 24.0, (g + ox1) * 0.5, yo + 8.0, Cale::Centre, avec(CLAIR, 0.8), t("Press Change above to add a sound", "Appuie sur Changer, au-dessus, pour ajouter un son")); }
        // les fréquences, du grave à l'aigu, et la note qu'on joue
        let (base, hs, ls) = (yo + ho, 2.0 * ho - 20.0, d - xs);
        let w = ls / BANDES as f32;
        p.forme(1.0, [xs + ls * 0.5, base + 2.0, ls * 0.5 + 1.0, 1.7], 0.0, avec(CLAIR, 0.30), [0.0; 4], [0.0; 4]);
        for (k, v) in r.bandes.iter().enumerate() {
            let h = hs * v * v.sqrt();
            if h > 0.6 { p.forme(6.0, [xs + w * (k as f32 + 0.5), base - h * 0.5, w * 0.34 + 1.0, h * 0.5 + 1.0], 0.0, entre(couleur, CLAIR, 0.25), [0.0; 4], [0.0; 4]); }
        }
        let note = self.derniere as f32;
        let f = hertz(note);
        let xf = (xs + ls * place(f)).clamp(xs, d);
        if !vide && place(f) >= 0.0 {
            p.forme(1.0, [xf, base - hs * 0.5 - 6.0, 1.9, hs * 0.5 + 8.0], 0.0, avec(CLAIR, 0.5), [0.0; 4], [0.0; 4]);
            let s = format!("{}  {}", nom_note(note, fr), en_hertz(f, fr));
            let lo = largeur(Police::Texte, 24.0 * p.e, &s) / p.e;
            // à droite du trait, là où il y a le plus de place
            p.ecrit(Police::Texte, 24.0, (xf + 10.0).min(d - lo), base - hs - 1.0, Cale::Gauche, CLAIR, &s);
        }
        for f in [100.0, 300.0, 1000.0, 3000.0, 10_000.0] { p.ecrit(Police::Texte, 18.0, xs + ls * place(f), y2, Cale::Centre, avec(CLAIR, 0.70), &en_hertz(f, fr)); }
        p.ecrit(Police::Texte, 18.0, xs - 12.0, base + 3.0, Cale::Droite, avec(CLAIR, 0.70), t("Low", "Grave"));

        // les quatre réglages, des brins couchés
        let y = 668.0 + dy + air * 2.0;
        let pas = (d - g) / 4.0;
        for (k, i) in REGLAGES.into_iter().enumerate() {
            let (x, q, v) = (g + pas * k as f32, Quoi::Reglage(i), self.vus[i]);
            let n = if fr { LISTE[i].fr } else { LISTE[i].en };
            let (x0, long) = (x + 104.0, pas - 226.0);
            let ch = p.chaud(q);
            p.ecrit(Police::Texte, 22.0, x0 - 16.0, y + 7.0, Cale::Droite, avec(CLAIR, 0.92), n);
            let s = sur_brin(v);
            p.brin(x0, y, long, 9.0, 5.4, s, ch, MOUSSE, 0.0);
            p.goutte(x0 + s * long, y - 9.0 * s * s, 14.0 + 2.0 * ch, ch, self.tremble[i], MOUSSE);
            p.ecrit(Police::Texte, 20.0, x0 + long + 12.0, y + 7.0, Cale::Gauche, avec(entre(CLAIR, MOUSSE, ch), 0.72 + 0.28 * ch), &texte(i, c.p.lit(i), fr));
            // la zone dépasse le brin de ce qu'il faut pour que la goutte suive la souris
            p.zone(q, [x0 + long * sur_brin(0.0) - 22.0, y - 32.0, x0 + long * sur_brin(1.0) + 22.0, y + 22.0]);
        }
    }

    /// La liste des sons, pour A ou pour B.
    fn choix(&self, p: &mut Plume, c: &Commun, fr: bool, vl: f32, dy: f32) {
        let t = |en: &'static str, f: &'static str| if fr { f } else { en };
        let (b, k) = (c.banque(), COULEURS[self.cote]);
        let (g, d, y) = (44.0, vl - 44.0, 142.0 + dy);
        p.forme(1.0, [vl * 0.5, 410.0 + dy, vl, 350.0 + dy], 0.0, [0.0, 0.03, 0.015, 0.42], [0.0, 0.0, 30.0, 0.0], [0.0; 4]);
        let l = p.ecrit(Police::Texte, 44.0, g, y, Cale::Gauche, CLAIR, t("Pick sound", "Choisis le son"));
        p.ecrit(Police::Texte, 44.0, g + l + 14.0, y, Cale::Gauche, k, if self.cote == 0 { "A" } else { "B" });
        let w = p.bouton(d, y, t("Done", "C'est bon"), Quoi::Ferme, 0, true);
        p.mot(25.0, d - w - 34.0, y, t("+ Open one of your sounds", "+ Ouvrir un de tes sons"), Quoi::Ouvre, 0, true, MOUSSE);
        let pas = (d - g) / 4.0;
        for (i, (k, s)) in b.sons.iter().enumerate().filter_map(|(k, s)| Some((k, s.as_ref()?))).enumerate() {
            let (x, y, q) = (g + pas * (i % 4) as f32, y + 42.0 + 126.0 * (i / 4) as f32, Quoi::Case(k));
            let (x1, oui) = (x + pas - 34.0, b.choix[self.cote] == k);
            let ch = p.chaud(q).max(p.chaud(Quoi::Jette(k)));
            let co = if oui { COULEURS[self.cote] } else { entre(avec(CLAIR, 0.62), CLAIR, ch) };
            if oui || ch > 0.02 { p.forme(1.0, [(x + x1) * 0.5, y + 54.0, (x1 - x) * 0.5 + 15.0, 57.0], 0.0, avec(if oui { COULEURS[self.cote] } else { CLAIR }, if oui { 0.15 } else { 0.07 * ch }), [16.0 * p.e, 0.0, 0.0, 0.0], [0.0; 4]); }
            p.ecrit(Police::Texte, 27.0, x, y + 30.0, Cale::Gauche, if oui { co } else { CLAIR }, &court(Police::Texte, nom(&s.nom, fr), 27.0, x1 - x - 130.0));
            if let Some((_, v)) = &self.ondes.petites[k] { p.onde(v, x, x1, y + 72.0, 27.0, None, 3, |_| co); }
            p.zone(q, [x - 14.0, y - 2.0, x1 + 14.0, y + 110.0]);
            if oui { p.ecrit(Police::Texte, 19.0, x1, y + 28.0, Cale::Droite, co, t("chosen", "choisi")); }
            else if ch > 0.05 { let q = Quoi::Jette(k); p.ecrit(Police::Texte, 19.0, x1, y + 28.0, Cale::Droite, avec(entre(CLAIR, [1.0, 0.62, 0.52, 1.0], p.chaud(q)), ch * 0.85), t("remove", "retirer")); p.zone(q, [x1 - 76.0, y + 2.0, x1 + 12.0, y + 38.0]); }
        }
    }

    fn clavier(&self, p: &mut Plume, etat: &Etat, vl: f32, vh: f32) {
        let (e, l, haut) = (p.e, vl / 36.0, vh - CLAVIER);
        p.forme(1.0, [vl * 0.5, haut + 8.0, vl * 0.5 + 60.0, 30.0], 0.0, [0.0, 0.015, 0.0, 0.70], [0.0, 0.0, 22.0 * e, 0.0], [0.0; 4]);
        p.forme(1.0, [vl * 0.5, haut + CLAVIER * 0.5, vl * 0.5 + 9.0, CLAVIER * 0.5 + 6.0], 0.0, [0.035, 0.040, 0.030, 1.0], [0.0; 4], [0.0; 4]);
        let k = entre(MOUSSE, CIEL, self.vus[X]);
        for noires in [false, true] { for t in GRAVE..=AIGU {
            if noire(t) != noires { continue; }
            let en = self.lueurs[t as usize];
            let (x, y, dl, dh) = if noires { (rang(t) * l, haut + 46.0, l * 0.29, 46.0) } else { ((rang(t) + 0.5) * l, haut + CLAVIER * 0.5, l * 0.5, CLAVIER * 0.5) };
            p.forme(if noires { 5.0 } else { 4.0 }, [x, y, dl, dh], 0.0, [0.0, 0.0, 0.0, 1.0], [en, (en * 0.9 + p.chaud(Quoi::Touche(t)) * 0.10).min(1.0), t as f32 * 0.137, 0.0], [k[0], k[1], k[2], 0.0]);
            p.zone(Quoi::Touche(t), [x - dl, y - dh, x + dl, y + dh]);
        } }
        // les do ont leur nom, pour s'y retrouver
        for t in (GRAVE..=AIGU).step_by(12) { let s = nom_note(t as f32, etat.fr); p.l.ecrit(p.g, &mut p.o, Police::Texte, 16.0 * e, (rang(t) + 0.5) * l * e, (vh - 14.0) * e, Cale::Centre, [0.05, 0.08, 0.04, 0.80], &s); }
        // les lettres du clavier de l'ordinateur
        for (k, s) in etat.lettres.iter().enumerate() {
            let t = self.octave.saturating_add(k as u8);
            if !(GRAVE..=AIGU).contains(&t) || *s == ' ' { continue; }
            let (x, y, c) = if noire(t) { (rang(t) * l, haut + 74.0, avec(CLAIR, 0.85)) } else { ((rang(t) + 0.5) * l, vh - 36.0, [0.05, 0.07, 0.04, 0.95]) };
            p.l.ecrit(p.g, &mut p.o, Police::Texte, 18.0 * e, x * e, y * e, Cale::Centre, c, &s.to_string());
        }
    }

    fn installeur(&self, p: &mut Plume, q: &Pose, fr: bool, l: f32, h: f32) {
        let t = |en: &'static str, f: &'static str| if fr { f } else { en };
        let x = l * 0.5;
        p.halo(x, h * 0.56, l * 0.62, h * 0.60, 0.62);
        p.ecrit(Police::Marque, 76.0, x, h * 0.25, Cale::Centre, CLAIR, "PEACE Sample Maker");
        // la goutte avance sur son brin : elle est au bout quand c'est prêt
        let (x0, long, y) = (x - 330.0, 660.0, h * 0.42);
        let s = sur_brin(q.v.clamp(0.0, 1.0));
        p.brin(x0, y, long, 22.0, 10.0, s, 0.0, MOUSSE, 0.0);
        p.goutte(x0 + s * long, y - 22.0 * s * s, 32.0, 0.0, 0.0, MOUSSE);
        let (titre, sous, bouton) = match (q.etape, q.retire) {
            (Etape::Attend, false) => (match q.deja { None => t("Blend two sounds into a new one", "Mélange deux sons pour en faire un nouveau"), Some(true) => t("This version is already installed", "Cette version est déjà installée"), _ => t("A new version is ready", "Une nouvelle version est prête") }, t("The app and the VST3 plugin, in one go", "L'app et le plugin VST3, en une fois"), Some((if q.deja.is_some() { t("Install again", "Réinstaller") } else { t("Install", "Installer") }, Quoi::Installe))),
            (Etape::Attend, true) => (t("Remove PEACE Sample Maker?", "Retirer PEACE Sample Maker ?"), t("Your projects and your sounds stay where they are", "Tes projets et tes sons restent où ils sont"), Some((t("Remove", "Retirer"), Quoi::Installe))),
            (Etape::Demande, _) => (t("Your computer asks for your permission", "Ton ordinateur demande ton accord"), "", None),
            (Etape::Travaille, r) => (if r { t("Removing…", "Je retire…") } else { t("Installing…", "J'installe…") }, "", None),
            (Etape::Fini, false) => (t("It is ready", "C'est prêt"), t("In your music software, rescan the plugins, then look for PEACE Sample Maker", "Dans ton logiciel de musique, relance la recherche de plugins, puis cherche PEACE Sample Maker"), Some((t("Open the app", "Ouvrir l'app"), Quoi::Lance))),
            (Etape::Fini, true) => (t("PEACE Sample Maker is removed", "PEACE Sample Maker est retiré"), "", Some((t("Close", "Fermer"), Quoi::Quitte))),
            (Etape::Rate, _) => (t("It did not work", "Ça n'a pas marché"), q.rate[fr as usize], Some((t("Try again", "Réessayer"), Quoi::Installe))),
            (Etape::Absent, _) => (t("PEACE Sample Maker is not installed", "PEACE Sample Maker n'est pas installé"), "", Some((t("Close", "Fermer"), Quoi::Quitte))),
        };
        p.ecrit(Police::Texte, 44.0, x, h * 0.585, Cale::Centre, CLAIR, titre);
        p.ecrit(Police::Texte, 27.0, x, h * 0.65, Cale::Centre, avec(CLAIR, 0.85), sous);
        if let Some((mot, quoi)) = bouton { let lo = largeur(Police::Texte, 25.0 * p.e, mot) / p.e + 44.0; p.bouton(x - lo * 0.5, h * 0.80, mot, quoi, 0, false); }
        let d = l - 44.0;
        let w = p.mot(25.0, d, 54.0, if fr { "English" } else { "Français" }, Quoi::Langue, 0, true, CLAIR);
        p.mot(25.0, d - w - 36.0, 54.0, t("Licenses", "Licences"), Quoi::Licences, 0, true, CLAIR);
    }
}
