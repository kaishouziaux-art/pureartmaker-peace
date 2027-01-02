//! L'interface. De haut en bas : le sample, ses morceaux, le style, la boucle. Un clic fait toujours entendre quelque chose, et Stop coupe tout.
//! Le dessin se fait en points : la fenêtre en a toujours au moins 1500 de large et 900 de haut.
use super::gpu::{Forme, Gpu};
use super::texte::{Cale, Lettres, Police, largeur};
use crate::params::*;
use crate::son::projet::{MESURES, PREMIERE, Projet};
use crate::son::sample::{NOTES, Sample, nom_ton};
use crate::son::style::{RIEN, STYLES};
use crate::son::{ARRET, BOUCLE, Commun, ORIGINAL};
use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

type Point = [f32; 2];
type Zone = [f32; 4];

#[derive(Clone, Copy, PartialEq)]
pub enum Souris { Bouge, Appuie { double: bool }, Droit, Lache, Molette(f32), Sort }

/// Ce que l'interface demande à l'app ou au plugin.
#[derive(Clone, PartialEq, Debug)]
pub enum Fait { Debut(usize), Valeur(usize, f32), Fin(usize), Appuie(u8, f32), Lache(u8), /** Joue un morceau. */ Coupe(u8), /** Lance la boucle ou l'original, ou arrête tout. */ Joue(u8), Ouvre, /** Écrit la boucle, ou tous les morceaux. */ Exporte, Morceaux, Sortie, Langue(bool), Licences, /** Le projet a changé : il est à enregistrer. */ Change, Montre, /** L'installeur. */ Installe, Lance, Quitte }

/// L'installeur : où il en est.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Etape { #[default] Attend, Demande, Travaille, Fini, Rate, Absent }
#[derive(Clone, Copy, Default)]
pub struct Pose { pub etape: Etape, pub retire: bool, pub deja: Option<bool>, pub rate: [&'static str; 2], /** Où est la goutte sur son brin, de 0 à 1. */ pub v: f32 }

/// Ce que l'app ou le plugin dit à l'interface.
#[derive(Default)]
pub struct Etat { pub fr: bool, pub message: Option<String>, /** Un fichier vient d'être écrit : on peut le montrer. */ pub montre: bool, pub travaille: bool, pub midi: Option<String>, pub sortie: Option<String>, pub pose: Option<Pose>, pub lettres: Vec<char> }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Quoi { Reglage(usize), Chanson, Onde, Coupe(usize), Case(usize), Style(usize), Idee, Bpm, BpmPlus(i8), Ton, TonPlus(i8), Mesures(usize), Pas(usize), /** Ce qu'on a trouvé dans le sample, et de quoi le corriger. */ Trouve, BpmSon(u8), TonSon(u8), Tape, Avance(i8), Suit, Envers, Roule, Octave, Silence, /** Un choix dans la liste ouverte. */ Prend(u16), Ferme, Joue, Original, Ouvre, Exporte, Morceaux, Langue, Licences, Sortie, Montre, Installe, Lance, Quitte }

/// `de` : l'écart entre la souris et la goutte. `long` : la longueur du brin.
enum Prise { Glisse { p: usize, x0: f32, long: f32, de: f32 }, Coupe { k: usize, bouge: bool }, Chanson { de: f64, avant: Arc<Projet> }, Bpm { x: f32, v: f32, bouge: bool } }

#[derive(Clone, Copy, PartialEq)]
enum Menu { Bpm, Ton, Vrai }

pub struct Ui {
    souris: Option<Point>,
    zones: Vec<(Zone, Quoi)>,
    prise: Option<Prise>,
    passe: Vec<Arc<Projet>>,
    futur: Vec<Arc<Projet>>,
    /// Pixels par point.
    e: f32,
    temps: f32,
    menu: Option<Menu>,
    dernier_menu: Menu,
    menu_vu: f32,
    /// Les derniers coups tapés en rythme.
    tapes: Vec<f32>,
    /// La case de la boucle qu'on est en train de changer.
    case: Option<usize>,
    vus: [f32; N],
    tremble: [f32; N],
    chauds: Vec<(Quoi, f32)>,
    lueurs: [f32; 64],
    /// L'onde de la chanson et celle de la partie : ce qu'on voit glisse vers ce qui est vrai.
    chanson: (usize, Vec<f32>, Vec<f32>),
    partie: ([u64; 4], Vec<f32>, Vec<f32>),
    /// La partie choisie, dans la chanson, de 0 à 1.
    fenetre: [f32; 2],
    /// La note MIDI de la première lettre du clavier.
    pub octave: u8,
}

const CLAIR: [f32; 4] = [0.95, 0.97, 0.88, 1.0];
const MOUSSE: [f32; 4] = [0.76, 0.93, 0.38, 1.0];
/// Une teinte par morceau : la même sur l'onde et dans la boucle.
const TEINTES: [[f32; 4]; 6] = [MOUSSE, [0.45, 0.90, 0.72, 1.0], [0.50, 0.80, 0.98, 1.0], [0.72, 0.70, 0.98, 1.0], [0.96, 0.66, 0.78, 1.0], [0.97, 0.80, 0.46, 1.0]];
fn teinte(k: usize) -> [f32; 4] { TEINTES[k % TEINTES.len()] }
const REGLAGES: [usize; 5] = [SWING, FILTRE, COULEUR, REFLET, VOLUME];
const MARGE: f32 = 44.0;
/// Les hauteurs, de haut en bas.
const CHANSON: [f32; 2] = [131.0, 177.0];
const ONDE: [f32; 2] = [252.0, 426.0];
const CASES: [f32; 2] = [635.0, 715.0];
const TEMPOS: [u16; 20] = [70, 75, 80, 85, 88, 90, 92, 95, 100, 105, 110, 120, 124, 128, 130, 135, 140, 145, 160, 174];
const B_ONDE: usize = 360;
const B_CHANSON: usize = 300;

fn avec(c: [f32; 4], a: f32) -> [f32; 4] { [c[0], c[1], c[2], c[3] * a] }
fn entre(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] { std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t) }
fn dans(z: &Zone, p: Point) -> bool { p[0] >= z[0] && p[1] >= z[1] && p[0] <= z[2] && p[1] <= z[3] }
fn vers(x: &mut f32, but: f32, dt: f32, v: f32) { *x += (but - *x) * (1.0 - (-dt * v).exp()); }

fn dit_bpm(b: f32, fr: bool) -> String { let s = if (b - b.round()).abs() < 0.005 { format!("{b:.0}") } else { format!("{:.2}", b).trim_end_matches('0').to_string() }; if fr { s.replace('.', ",") } else { s } }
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
    /// Des lettres sombres et nettes, sur un fond clair.
    fn net(&mut self, t: f32, x: f32, y: f32, s: &str) { let (e, a) = (self.e, self.a); self.l.ecrit(self.g, &mut self.o, Police::Texte, t * e, x * e, y * e, Cale::Gauche, [0.04, 0.10, 0.03, a], s); }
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
        self.net(t, x + 22.0 + i, y, s);
        self.zone(q, [x, y - 32.0, x + l, y + 16.0]);
        l
    }
}

/// Les mots qui expliquent ce qu'on vise.
fn aide(q: Option<Quoi>, u: &Ui, app: bool) -> (&'static str, &'static str) {
    if u.menu.is_some() { return match u.menu { Some(Menu::Ton) => ("The sample moves to this key by the shortest way, its speed stays the same", "Le sample passe dans cette key par le plus court chemin, sa vitesse ne change pas"), Some(Menu::Vrai) => ("If a number is wrong, fix it here: the chops fall back on the beat", "Si un chiffre est faux, corrige-le ici : les chops retombent sur le temps"), _ => ("The sample follows this BPM, its pitch stays the same", "Le sample suit ce BPM, sa hauteur ne change pas") }; }
    match q {
        Some(Quoi::Chanson) => ("Drag the window to the part you want to chop", "Glisse la fenêtre sur le passage que tu veux chopper"),
        Some(Quoi::Coupe(_)) => ("Drag this cut. Right-click removes it", "Glisse cette coupe. Un clic droit l'enlève"),
        Some(Quoi::Onde) if u.case.is_some() => ("Click the chop to put in the chosen slot", "Clique sur le chop à mettre dans la case choisie"),
        Some(Quoi::Onde) => ("Click a chop to play it. Double-click adds a cut", "Clique sur un chop pour le jouer. Un double-clic ajoute une coupe"),
        Some(Quoi::Case(_)) => ("Click to change this slot. Right-click makes it silent", "Clique pour changer cette case. Un clic droit la rend muette"),
        Some(Quoi::Style(k)) => (STYLES[k].dit[0], STYLES[k].dit[1]),
        Some(Quoi::Idee) => ("Same style, another order", "Le même style, dans un autre ordre"),
        Some(Quoi::Bpm | Quoi::BpmPlus(_)) => ("The BPM you want. Drag it, or click for a list", "Le BPM que tu veux. Glisse-le, ou clique pour la liste"),
        Some(Quoi::Ton | Quoi::TonPlus(_)) => ("The key you want. Click for the list", "La key que tu veux. Clique pour la liste"),
        Some(Quoi::Trouve) => ("What was found in the sample. Click if it is wrong", "Ce qu'on a trouvé dans le sample. Clique si c'est faux"),
        Some(Quoi::Suit) => ("Takes the BPM of your project", "Prend le BPM de ton projet"),
        Some(Quoi::Mesures(_)) => ("How long your loop is", "La longueur de ta boucle"),
        Some(Quoi::Pas(0)) => ("Cuts on every hit it hears", "Coupe sur chaque frappe entendue"),
        Some(Quoi::Pas(_)) => ("Cuts at regular steps", "Coupe à intervalles réguliers"),
        Some(Quoi::Envers) => ("Plays this slot backwards", "Joue cette case à l'envers"),
        Some(Quoi::Roule) => ("Repeats the chop inside its slot", "Répète le chop dans sa case"),
        Some(Quoi::Octave) => ("One octave up, one down, or normal", "Une octave plus haut, plus bas, ou normal"),
        Some(Quoi::Silence) => ("Leaves a hole in the loop", "Laisse un trou dans la boucle"),
        Some(Quoi::Original) => ("Plays this part of the sample, untouched", "Joue ce passage du sample, sans rien changer"),
        Some(Quoi::Joue) => ("Space bar: play, and stop everything", "Barre d'espace : lancer, et tout arrêter"),
        Some(Quoi::Exporte) => ("One WAV that loops, ready to drop in your project", "Un WAV qui tourne en boucle, prêt à poser dans ton projet"),
        Some(Quoi::Morceaux) => ("Every chop as a WAV, with the loop as a MIDI file", "Chaque chop en WAV, et la boucle en fichier MIDI"),
        Some(Quoi::Ouvre) => ("MP3, WAV, AIFF, FLAC, M4A or OGG. You can also drop a file on the window", "MP3, WAV, AIFF, FLAC, M4A ou OGG. Tu peux aussi glisser un fichier sur la fenêtre"),
        Some(Quoi::Reglage(SWING)) => ("Makes the off-beats late, for the groove", "Retarde les contretemps, pour le groove"),
        Some(Quoi::Reglage(FILTRE)) => ("Left keeps the lows, right keeps the highs", "À gauche on garde les graves, à droite les aigus"),
        Some(Quoi::Reglage(COULEUR)) => ("How much of the style's sound you hear: tape, grit, warmth", "La dose du son du style : cassette, grain, chaleur"),
        Some(Quoi::Reglage(REFLET)) => ("The space around the sound", "L'espace autour du son"),
        Some(Quoi::Reglage(_)) => ("How loud it is", "La force du son"),
        _ if u.case.is_some() => ("Now click a chop above to put it in this slot", "Maintenant, clique sur un chop au-dessus pour le mettre dans cette case"),
        _ if app => ("Drop a sample on the window, pick a BPM and a key, then click a style", "Pose un sample sur la fenêtre, choisis un BPM et une key, puis clique sur un style"),
        _ => ("Play the chops from MIDI note 36 up. Note 35 plays the whole loop", "Joue les chops à partir de la note MIDI 36. La note 35 joue toute la boucle"),
    }
}

impl Default for Ui { fn default() -> Ui { Ui::nouvelle() } }
impl Ui {
    pub fn nouvelle() -> Ui {
        Ui {
            souris: None, zones: vec![], prise: None, passe: vec![], futur: vec![], e: 1.0, temps: 0.0, menu: None, dernier_menu: Menu::Bpm, menu_vu: 0.0, tapes: vec![], case: None, vus: std::array::from_fn(|i| LISTE[i].origine), tremble: [0.0; N],
            chauds: vec![], lueurs: [0.0; 64], chanson: (0, vec![0.0; B_CHANSON], vec![0.0; B_CHANSON]), partie: ([0; 4], vec![0.0; B_ONDE], vec![0.0; B_ONDE]), fenetre: [0.0, 1.0], octave: PREMIERE,
        }
    }
    fn vise(&self, p: Point) -> Option<Quoi> { self.zones.iter().rev().find(|z| dans(&z.0, p)).map(|z| z.1) }
    fn dessus(&self) -> Option<Quoi> { match &self.prise { Some(Prise::Glisse { p, .. }) => Some(Quoi::Reglage(*p)), Some(Prise::Coupe { k, .. }) => Some(Quoi::Coupe(*k)), Some(Prise::Chanson { .. }) => Some(Quoi::Chanson), Some(Prise::Bpm { .. }) => Some(Quoi::Bpm), None => self.souris.and_then(|p| self.vise(p)) } }
    /// La souris est sur quelque chose qui se prend.
    pub fn touchable(&self) -> bool { self.dessus().is_some() }
    fn zone(&self, q: Quoi) -> Zone { self.zones.iter().rev().find(|z| z.1 == q).map_or([0.0, 0.0, 1.0, 1.0], |z| z.0) }

    fn note(&mut self, c: &Commun) { self.retiens(c.projet()); }
    fn retiens(&mut self, p: Arc<Projet>) { self.passe.push(p); if self.passe.len() > 60 { self.passe.remove(0); } self.futur.clear(); }
    /// Change le projet, en gardant de quoi revenir.
    pub fn change(&mut self, c: &Commun, f: impl FnOnce(&mut Projet)) -> Vec<Fait> { self.note(c); c.change(f); vec![Fait::Change] }
    pub fn annule(&mut self, refait: bool, c: &Commun) -> Vec<Fait> {
        let (de, vers) = if refait { (&mut self.futur, &mut self.passe) } else { (&mut self.passe, &mut self.futur) };
        let Some(e) = de.pop() else { return vec![] };
        vers.push(c.projet());
        c.change(|x| *x = (*e).clone());
        self.case = None;
        vec![Fait::Change]
    }
    /// Un sample tout neuf arrive : il prend la place de l'autre.
    pub fn pose(&mut self, c: &Commun, son: Arc<Sample>) -> Vec<Fait> {
        (self.menu, self.case, self.octave) = (None, None, PREMIERE);
        let mut f = vec![Fait::Joue(ARRET)];
        f.extend(self.change(c, |e| *e = e.avec(son)));
        f
    }
    pub fn lache_tout(&mut self, c: &Commun) -> Vec<Fait> { let r = self.geste([-1.0; 2], Souris::Lache, c); self.souris = None; r }
    pub fn echap(&mut self) -> Vec<Fait> { if self.menu.take().is_some() || self.case.take().is_some() { vec![] } else { vec![Fait::Joue(ARRET)] } }
    /// Le grand bouton : il lance, et il arrête tout ce qui sonne.
    pub fn espace(&self, c: &Commun) -> Vec<Fait> { vec![Fait::Joue(if c.sonne() { ARRET } else { BOUCLE })] }
    /// Une touche a joué ce morceau : il va aussi dans la case choisie.
    pub fn joue(&mut self, c: &Commun, touche: u8) -> Vec<Fait> { if touche < PREMIERE { return vec![]; } self.remplit(c, (touche - PREMIERE) as usize) }
    fn remplit(&mut self, c: &Commun, k: usize) -> Vec<Fait> {
        let p = c.projet();
        match self.case { Some(q) if k < p.coupes.len() && p.cases.get(q).is_some_and(|x| x.coupe as usize != k) => self.change(c, |p| p.cases[q].coupe = k as u8), _ => vec![] }
    }

    /// Un réglage d'un coup.
    fn regle(p: usize, v: f32) -> Vec<Fait> { vec![Fait::Debut(p), Fait::Valeur(p, v), Fait::Fin(p)] }
    fn bpm(&mut self, c: &Commun, b: f32) -> Vec<Fait> { let b = (b.clamp(40.0, 240.0) * 100.0).round() / 100.0; if c.projet().bpm == b { return vec![]; } self.change(c, |p| (p.bpm, p.suit) = (b, false)) }
    /// Le tempo du sample était mal trouvé.
    fn vrai_bpm(&mut self, c: &Commun, b: f32) -> Vec<Fait> {
        let b = (b * 100.0).round() / 100.0;
        if !(35.0..=280.0).contains(&b) { return vec![]; }
        self.change(c, |p| {
            // s'il jouait à sa vitesse, il y reste
            if (p.bpm - p.bpm_son).abs() < 0.6 { p.bpm = b.round(); }
            p.bpm_son = b;
            p.recoupe();
        })
    }
    fn style(&mut self, c: &Commun, k: usize, idee: u32) -> Vec<Fait> {
        self.case = None;
        let avant = c.projet().style;
        let mut f = self.change(c, |p| { (p.style, p.idee) = (k, idee); p.reecrit(); });
        if k != avant { f.extend(Self::regle(SWING, STYLES[k].swing)); }
        // un style s'entend tout de suite
        if c.mode.load(Relaxed) != BOUCLE { f.push(Fait::Joue(BOUCLE)); }
        f
    }
    /// L'endroit visé sur l'onde, en temps.
    fn temps_vise(&self, c: &Commun, x: f32) -> f32 { let z = self.zone(Quoi::Onde); ((x - z[0]) / (z[2] - z[0])).clamp(0.0, 0.9999) * c.projet().longueur() }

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
            Souris::Bouge => {
                let b = self.temps_vise(c, p[0]);
                let zc = self.zone(Quoi::Chanson);
                match &mut self.prise {
                    Some(Prise::Glisse { p: i, x0, long, de }) => vec![Fait::Valeur(*i, ((p[0] - *de - *x0) / *long).clamp(0.0, 1.0))],
                    Some(Prise::Coupe { k, bouge }) => { let k = *k; if !std::mem::replace(bouge, true) { self.note(c); } c.change(|p| p.deplace(k, b)); vec![] }
                    Some(Prise::Chanson { de, .. }) => { let d = *de; c.change(|q| if let Some(s) = &q.son { let n = s.g.len() as f64; q.debut = ((p[0] - zc[0]) as f64 / (zc[2] - zc[0]) as f64 * n - d).clamp(0.0, (n - q.temps() * q.longueur() as f64).max(0.0)); }); vec![] }
                    Some(Prise::Bpm { x, v, bouge }) => {
                        let (d, v) = (p[0] - *x, *v);
                        if !*bouge && d.abs() <= 4.0 { return vec![]; }
                        if !std::mem::replace(bouge, true) { self.retiens(c.projet()); }
                        let b = (v + d * 0.2).round().clamp(40.0, 240.0);
                        if c.projet().bpm != b { c.change(|p| (p.bpm, p.suit) = (b, false)); }
                        vec![]
                    }
                    None => vec![],
                }
            }
            Souris::Lache => match self.prise.take() {
                Some(Prise::Glisse { p, .. }) => { self.tremble[p] = 1.0; vec![Fait::Fin(p)] }
                Some(Prise::Coupe { k, bouge }) => if bouge { c.change(|p| {
                    // collée à la frappe la plus proche, si elle est vraiment là
                    if let Some(s) = p.son.clone() { let (t, d) = (p.temps(), p.debut); let b = ((s.colle(d + p.coupes[k] as f64 * t, 0.07) - d) / t) as f32; p.deplace(k, b); }
                    if p.style == 0 { p.reecrit(); }
                }); vec![Fait::Change, Fait::Coupe(k as u8)] } else { vec![Fait::Coupe(k as u8)] },
                Some(Prise::Chanson { avant, .. }) => {
                    let d = c.projet().debut;
                    if (d - avant.debut).abs() < 1.0 { return vec![]; }
                    self.retiens(avant);
                    self.case = None;
                    c.change(|p| { p.place(d); p.recoupe(); });
                    vec![Fait::Change]
                }
                Some(Prise::Bpm { bouge, .. }) => if bouge { vec![Fait::Change] } else { (self.menu, self.dernier_menu) = (Some(Menu::Bpm), Menu::Bpm); vec![] },
                None => vec![],
            },
            Souris::Molette(d) => match vise {
                Some(Quoi::Reglage(i)) => Self::regle(i, (c.p.lit(i) + d * 0.03).clamp(0.0, 1.0)),
                Some(Quoi::Bpm | Quoi::BpmPlus(_)) => self.bpm(c, c.projet().bpm.round() + d.signum()),
                Some(Quoi::Ton | Quoi::TonPlus(_)) => self.change(c, |p| p.demi = (p.demi + d.signum() as i32).clamp(-12, 12)),
                _ => vec![],
            },
            Souris::Droit | Souris::Appuie { double: true } if matches!(vise, Some(Quoi::Reglage(_))) => { let Some(Quoi::Reglage(i)) = vise else { return vec![] }; self.tremble[i] = 1.0; Self::regle(i, if i == SWING { STYLES[c.projet().style].swing } else { LISTE[i].origine }) }
            Souris::Droit => match vise {
                Some(Quoi::Coupe(k)) => self.change(c, |p| p.retire(k)),
                Some(Quoi::Case(k)) => self.change(c, |p| { let (n, x) = (p.coupes.len(), &mut p.cases[k]); x.coupe = if x.coupe == RIEN { (k % n.max(1)) as u8 } else { RIEN }; }),
                _ => vec![],
            },
            Souris::Appuie { double } => {
                let Some(q) = vise else { self.menu = None; self.case = None; return vec![] };
                if !matches!(q, Quoi::Onde | Quoi::Coupe(_) | Quoi::Case(_) | Quoi::Envers | Quoi::Roule | Quoi::Octave | Quoi::Silence | Quoi::Joue | Quoi::Reglage(_)) { self.case = None; }
                let pr = c.projet();
                match q {
                    Quoi::Reglage(i) => {
                        let z = self.zone(q);
                        let (x0, long) = (z[0] + 22.0, z[2] - z[0] - 44.0);
                        let ecart = p[0] - (x0 + c.p.lit(i) * long);
                        // sur la goutte, elle ne saute pas ; ailleurs, elle vient sous la souris
                        let de = if ecart.abs() < 22.0 { ecart } else { 0.0 };
                        self.prise = Some(Prise::Glisse { p: i, x0, long, de });
                        vec![Fait::Debut(i), Fait::Valeur(i, ((p[0] - de - x0) / long).clamp(0.0, 1.0))]
                    }
                    Quoi::Chanson => {
                        let Some(s) = &pr.son else { return vec![Fait::Ouvre] };
                        let (z, n) = (self.zone(q), s.g.len() as f64);
                        let (ici, long) = ((p[0] - z[0]) as f64 / (z[2] - z[0]) as f64 * n, pr.temps() * pr.longueur() as f64);
                        // dans la fenêtre, on la prend où on la touche ; ailleurs, elle vient
                        let de = if ici >= pr.debut && ici <= pr.debut + long { ici - pr.debut } else { long * 0.5 };
                        self.prise = Some(Prise::Chanson { de, avant: pr });
                        self.geste(p, Souris::Bouge, c)
                    }
                    Quoi::Onde => {
                        if pr.son.is_none() { return vec![Fait::Ouvre]; }
                        let b = self.temps_vise(c, p[0]);
                        let k = pr.coupes.iter().rposition(|x| *x <= b).unwrap_or(0);
                        if double && self.case.is_none() {
                            let b = pr.son.as_ref().map_or(b, |s| ((s.colle(pr.debut + b as f64 * pr.temps(), 0.07) - pr.debut) / pr.temps()) as f32);
                            return self.change(c, |p| { p.ajoute(b); });
                        }
                        let mut f = self.remplit(c, k);
                        // le même une deuxième fois : il se tait
                        f.push(if f.is_empty() && c.main.load(Relaxed) as usize == k { Fait::Joue(ARRET) } else { Fait::Coupe(k as u8) });
                        f
                    }
                    Quoi::Coupe(k) => { self.prise = Some(Prise::Coupe { k, bouge: false }); vec![] }
                    Quoi::Case(k) => { self.case = (self.case != Some(k)).then_some(k); match pr.cases.get(k) { Some(x) if x.coupe != RIEN && c.mode.load(Relaxed) == ARRET && self.case.is_some() => vec![Fait::Coupe(x.coupe)], _ => vec![] } }
                    Quoi::Envers | Quoi::Roule | Quoi::Octave | Quoi::Silence => {
                        let Some(k) = self.case.filter(|k| *k < pr.cases.len()) else { return vec![] };
                        self.change(c, |p| { let (n, x) = (p.coupes.len(), &mut p.cases[k]); match q { Quoi::Envers => x.envers = !x.envers, Quoi::Roule => x.roule = match x.roule { 1 => 2, 2 => 3, 3 => 4, 4 => 8, _ => 1 }, Quoi::Octave => x.haut = match x.haut { 0 => 12, 12 => -12, _ => 0 }, _ => x.coupe = if x.coupe == RIEN { (k % n.max(1)) as u8 } else { RIEN } } })
                    }
                    Quoi::Style(k) => self.style(c, k, pr.idee),
                    Quoi::Idee => { let i = pr.idee.wrapping_add(1); self.style(c, if pr.style == 0 { 1 + i as usize % (STYLES.len() - 1) } else { pr.style }, i) }
                    Quoi::Bpm => { self.prise = Some(Prise::Bpm { x: p[0], v: c.tempo(&pr), bouge: false }); vec![] }
                    Quoi::BpmPlus(d) => self.bpm(c, if d > 0 { (c.tempo(&pr) + 0.001).floor() + 1.0 } else { (c.tempo(&pr) - 0.001).ceil() - 1.0 }),
                    Quoi::Ton => { (self.menu, self.dernier_menu) = (Some(Menu::Ton), Menu::Ton); vec![] }
                    Quoi::TonPlus(d) => self.change(c, |p| p.demi = (p.demi + d as i32).clamp(-12, 12)),
                    Quoi::Prend(v) => {
                        let m = self.menu.take();
                        match m { Some(Menu::Ton) if v == 99 => self.change(c, |p| p.demi = 0), Some(Menu::Ton) => self.change(c, |p| p.vers((v % 12) as u8, v >= 12)), Some(Menu::Vrai) => vec![], Some(Menu::Bpm) => { let b = if v == 0 { pr.bpm_son } else { v as f32 }; self.bpm(c, b) } None => vec![] }
                    }
                    Quoi::Ferme => { self.menu = None; vec![] }
                    Quoi::Suit => self.change(c, |p| p.suit = !p.suit),
                    Quoi::Trouve => { self.tapes.clear(); (self.menu, self.dernier_menu) = (Some(Menu::Vrai), Menu::Vrai); vec![] }
                    Quoi::BpmSon(d) => { let b = pr.bpm_son; self.vrai_bpm(c, match d { 0 => b * 0.5, 1 => b.round() - 1.0, 2 => b - 0.1, 3 => b + 0.1, 4 => b.round() + 1.0, _ => b * 2.0 }) }
                    Quoi::Tape => {
                        let t = self.temps;
                        if self.tapes.last().is_some_and(|x| t - x > 2.2) { self.tapes.clear(); }
                        self.tapes.push(t);
                        let n = self.tapes.len();
                        if n < 4 { return vec![]; }
                        let b = (60.0 * (n - 1) as f32 / (t - self.tapes[0]).max(0.1)).round();
                        self.vrai_bpm(c, b)
                    }
                    // la tonalité était mal trouvée : la hauteur ne bouge pas, seul son nom change
                    Quoi::TonSon(v) => self.change(c, |p| (p.ton, p.mineur) = (v % 12, v >= 12)),
                    Quoi::Avance(d) => self.change(c, |p| if let Some(s) = p.son.clone() { p.debut = (p.debut + p.temps() * 0.25 * d as f64).clamp(0.0, s.g.len() as f64 * 0.98); p.recoupe(); }),
                    Quoi::Mesures(k) => self.change(c, |p| { p.mesures = MESURES[k]; if p.son.as_ref().is_some_and(|s| p.debut + p.temps() * p.longueur() as f64 > s.g.len() as f64) { let d = p.debut; p.place(d); } p.recoupe(); }),
                    Quoi::Pas(k) => self.change(c, |p| { p.pas = k; p.recoupe(); }),
                    Quoi::Joue => self.espace(c),
                    Quoi::Original => vec![Fait::Joue(if c.mode.load(Relaxed) == ORIGINAL { ARRET } else { ORIGINAL })],
                    Quoi::Ouvre => vec![Fait::Ouvre], Quoi::Exporte => vec![Fait::Exporte], Quoi::Morceaux => vec![Fait::Morceaux], Quoi::Langue => vec![Fait::Langue(true)], Quoi::Licences => vec![Fait::Licences], Quoi::Sortie => vec![Fait::Sortie], Quoi::Montre => vec![Fait::Montre],
                    Quoi::Installe => vec![Fait::Installe], Quoi::Lance => vec![Fait::Lance], Quoi::Quitte => vec![Fait::Quitte],
                }
            }
        }
    }

    /// Fait avancer tout ce qui glisse, avant de dessiner.
    fn avance(&mut self, c: &Commun, p: &Projet, dt: f32) {
        self.temps += dt;
        let dessus = self.dessus();
        if let Some(q) = dessus && !self.chauds.iter().any(|x| x.0 == q) { self.chauds.push((q, 0.0)); }
        for (q, v) in &mut self.chauds { vers(v, (Some(*q) == dessus) as u8 as f32, dt, 14.0); }
        self.chauds.retain(|x| x.1 > 0.004 || Some(x.0) == dessus);
        // sous la main, la goutte colle à la souris ; sinon elle glisse
        for i in 0..N { let tenu = matches!(self.prise, Some(Prise::Glisse { p, .. }) if p == i); vers(&mut self.vus[i], c.p.lit(i), dt, if tenu { 45.0 } else { 16.0 }); vers(&mut self.tremble[i], 0.0, dt, 4.0); }
        vers(&mut self.menu_vu, self.menu.is_some() as u8 as f32, dt, 16.0);
        if self.case.is_some_and(|k| k >= p.cases.len()) { self.case = None; }
        let (qui, sonne) = (c.coupe.load(Relaxed) as usize, c.sonne());
        for (k, l) in self.lueurs.iter_mut().enumerate() { let la = sonne && k == qui; vers(l, la as u8 as f32, dt, if la { 45.0 } else { 9.0 }); }
        let id = p.son.as_ref().map_or(0, |s| Arc::as_ptr(s) as usize);
        if self.chanson.0 != id { self.chanson.0 = id; let n = p.son.as_ref().map_or(0.0, |s| s.g.len() as f64 / B_CHANSON as f64); for (k, v) in self.chanson.1.iter_mut().enumerate() { *v = p.son.as_ref().map_or(0.0, |s| s.crete(n * k as f64, n * (k + 1) as f64)); } }
        let cle = [id as u64, p.debut.to_bits(), p.bpm_son.to_bits() as u64, p.mesures as u64];
        if self.partie.0 != cle { self.partie.0 = cle; let n = p.temps() * p.longueur() as f64 / B_ONDE as f64; for (k, v) in self.partie.1.iter_mut().enumerate() { *v = p.son.as_ref().map_or(0.0, |s| s.crete(p.debut + n * k as f64, p.debut + n * (k + 1) as f64)).powf(0.8); } }
        for (but, vu) in [(&self.chanson.1, &mut self.chanson.2), (&self.partie.1, &mut self.partie.2)] { for (v, b) in vu.iter_mut().zip(but) { vers(v, *b, dt, 18.0); } }
        let n = p.son.as_ref().map_or(1.0, |s| s.g.len() as f64);
        let but = [(p.debut / n) as f32, ((p.debut + p.temps() * p.longueur() as f64) / n).min(1.0) as f32];
        let tenu = matches!(self.prise, Some(Prise::Chanson { .. }));
        for (v, b) in self.fenetre.iter_mut().zip(but) { vers(v, b, dt, if tenu { 50.0 } else { 18.0 }); }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn dessine(&mut self, g: &mut dyn Gpu, lettres: &mut Lettres, c: &Commun, etat: &Etat, l: f32, h: f32, dt: f32) -> Vec<Forme> {
        self.e = (h / 900.0).min(l / 1500.0);
        let projet = c.projet();
        self.avance(c, &projet, dt);
        let (vl, vh, fr) = (l / self.e, h / self.e, etat.fr);
        let chauds = std::mem::take(&mut self.chauds);
        let mut p = Plume { g, l: lettres, o: vec![], zones: vec![], e: self.e, chauds: &chauds, a: 1.0 };
        self.lucioles(&mut p, vl, vh, c.volume().min(1.0));
        if let Some(q) = &etat.pose { self.installeur(&mut p, q, fr, vl, vh); }
        else {
            self.haut(&mut p, etat, vl);
            // s'il y a de la place en plus, tout respire
            self.ecran(&mut p, c, &projet, etat, vl, (vh - 900.0) * 0.5);
            if self.menu_vu > 0.01 { p.a = self.menu_vu; self.liste(&mut p, &projet, c, fr, vl, (vh - 900.0) * 0.5); p.a = 1.0; }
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


    /// Une étape : son numéro, puis son nom. Rend où elle finit.
    fn etape(p: &mut Plume, y: f32, n: &str, s: &str) -> f32 {
        let a = p.ecrit(Police::Texte, 30.0, MARGE, y, Cale::Gauche, MOUSSE, n) + 11.0;
        MARGE + a + p.ecrit(Police::Texte, 30.0, MARGE + a, y, Cale::Gauche, CLAIR, s)
    }
    /// Un petit choix parmi d'autres. Rend sa largeur.
    fn choix(p: &mut Plume, x: f32, y: f32, s: &str, q: Quoi, oui: bool) -> f32 {
        let (t, h) = (20.0, p.chaud(q));
        let l = largeur(Police::Texte, t * p.e, s) / p.e + 24.0;
        let c = if oui { MOUSSE } else { avec(CLAIR, 0.10 + 0.14 * h) };
        p.forme(1.0, [x + l * 0.5, y - 7.0, l * 0.5 + 1.0, 17.0], 0.0, c, [16.0 * p.e, 0.0, 0.0, 0.0], [0.0; 4]);
        if oui { p.net(t, x + 12.0, y, s); } else { p.ecrit(Police::Texte, t, x + 12.0, y, Cale::Gauche, avec(CLAIR, 0.85 + 0.15 * h), s); }
        p.zone(q, [x - 2.0, y - 27.0, x + l + 2.0, y + 13.0]);
        l
    }
    /// Une valeur entre un moins et un plus.
    #[allow(clippy::too_many_arguments)]
    fn valeur(p: &mut Plume, x: f32, y: f32, l: f32, nom: &str, s: &str, sous: &str, q: Quoi, moins: Quoi, plus: Quoi) {
        let m = x + l * 0.5;
        p.forme(1.0, [m, y - 9.0, l * 0.5 + 1.0, 25.0], 0.0, avec(CLAIR, 0.09 + 0.08 * p.chaud(q)), [24.0 * p.e, 0.0, 0.0, 0.0], [0.0; 4]);
        for (q, s, x) in [(moins, "–", x + 23.0), (plus, "+", x + l - 23.0)] { let h = p.chaud(q); p.ecrit(Police::Texte, 31.0, x, y + 1.0, Cale::Centre, entre(avec(CLAIR, 0.8), MOUSSE, h), s); }
        p.zone(q, [x + 44.0, y - 34.0, x + l - 44.0, y + 16.0]);
        p.zone(moins, [x, y - 34.0, x + 44.0, y + 16.0]);
        p.zone(plus, [x + l - 44.0, y - 34.0, x + l, y + 16.0]);
        let (a, b) = (largeur(Police::Texte, 34.0 * p.e, s) / p.e, largeur(Police::Texte, 19.0 * p.e, sous) / p.e);
        let d = m - (a + 8.0 + b) * 0.5;
        p.ecrit(Police::Texte, 34.0, d, y + 2.0, Cale::Gauche, CLAIR, s);
        p.ecrit(Police::Texte, 19.0, d + a + 8.0, y + 1.0, Cale::Gauche, avec(CLAIR, 0.66), sous);
        p.ecrit(Police::Texte, 20.0, x - 10.0, y - 1.0, Cale::Droite, avec(CLAIR, 0.8), nom);
    }

    fn ecran(&self, p: &mut Plume, c: &Commun, pr: &Projet, etat: &Etat, vl: f32, dy: f32) {
        let fr = etat.fr;
        let t = |en: &'static str, f: &'static str| if fr { f } else { en };
        let (g, d) = (MARGE, vl - MARGE);
        let (mode, qui, sonne) = (c.mode.load(Relaxed), c.coupe.load(Relaxed), c.sonne());
        let long = pr.longueur();

        // 1 : le sample
        let y = 110.0 + dy;
        p.halo(vl * 0.5, 300.0 + dy, vl * 0.62, 280.0, 0.42);
        let mut x = Self::etape(p, y, "1", "Sample") + 24.0;
        let mut xd = d - p.bouton(d, y, t("Open a sample", "Ouvrir un sample"), Quoi::Ouvre, 0, true) - 26.0;
        if let Some(s) = &pr.son {
            xd -= p.mot(22.0, xd, y, if mode == ORIGINAL { t("Stop", "Arrêter") } else { t("Hear the original", "Écouter l'original") }, Quoi::Original, if mode == ORIGINAL { 2 } else { 1 }, true, CLAIR) + 34.0;
            // ce qu'on a trouvé, et de quoi le corriger
            let trouve = format!("{} BPM   {}", dit_bpm(pr.bpm_son, fr), nom_ton(pr.ton, pr.mineur));
            let lt = largeur(Police::Texte, 20.0 * p.e, &trouve) / p.e + 48.0;
            let n = court(Police::Texte, &s.nom, 26.0, xd - x - lt - 20.0);
            x += p.ecrit(Police::Texte, 26.0, x, y, Cale::Gauche, CLAIR, &n) + 20.0;
            Self::choix(p, x, y - 1.0, &trouve, Quoi::Trouve, false);
        }
        let [a, b] = CHANSON.map(|v| v + dy);
        let m = (a + b) * 0.5;
        p.forme(1.0, [vl * 0.5, m, (d - g) * 0.5 + 9.0, (b - a) * 0.5 + 1.0], 0.0, avec(CLAIR, 0.05 + 0.04 * p.chaud(Quoi::Chanson)), [10.0 * p.e, 0.0, 0.0, 0.0], [0.0; 4]);
        p.zone(Quoi::Chanson, [g, a, d, b]);
        if pr.son.is_some() {
            let [f0, f1] = self.fenetre.map(|v| g + (d - g) * v);
            let f1 = f1.max(f0 + 8.0);
            p.forme(1.0, [(f0 + f1) * 0.5, m, (f1 - f0) * 0.5 + 3.0, (b - a) * 0.5 + 1.0], 0.0, avec(MOUSSE, 0.17 + 0.08 * p.chaud(Quoi::Chanson)), [9.0 * p.e, 0.0, 0.0, 0.0], [0.0; 4]);
            p.forme(1.0, [(f0 + f1) * 0.5, m, (f1 - f0) * 0.5 + 3.0, (b - a) * 0.5 + 1.0], 0.0, avec(MOUSSE, 0.85), [9.0 * p.e, 2.0 * p.e, 0.0, 0.0], [0.0; 4]);
            let w = (d - g) / B_CHANSON as f32;
            for (k, v) in self.chanson.2.iter().enumerate() { let x = g + w * (k as f32 + 0.5); let la = x >= f0 && x <= f1; p.forme(6.0, [x, m, w * 0.30 + 1.0, v.min(1.0) * 19.0 + 1.6], 0.0, if la { avec(MOUSSE, 0.95) } else { avec(CLAIR, 0.34) }, [0.0; 4], [0.0; 4]); }
        }

        // 2 : les morceaux, et ce qu'on en fait
        let y = 222.0 + dy;
        let x = Self::etape(p, y, "2", t("Chops", "Chops")) + 86.0;
        let bpm = c.tempo(pr);
        Self::valeur(p, x, y, 214.0, "", &dit_bpm(bpm, fr), "BPM", Quoi::Bpm, Quoi::BpmPlus(-1), Quoi::BpmPlus(1));
        p.ecrit(Police::Texte, 20.0, x - 12.0, y - 1.0, Cale::Droite, avec(CLAIR, 0.8), "Tempo");
        let demi = if pr.demi == 0 { t("as is", "d'origine").to_string() } else { format!("{:+}", pr.demi).replace('-', "–") };
        let xk = x + 214.0 + 66.0;
        Self::valeur(p, xk, y, 224.0, "Key", &pr.nom_ton(), &demi, Quoi::Ton, Quoi::TonPlus(-1), Quoi::TonPlus(1));
        // à droite : la longueur, et où couper
        let mut x = d;
        let larg = |p: &Plume, s: &str| largeur(Police::Texte, 20.0 * p.e, s) / p.e + 24.0;
        for (k, s) in [t("Hits", "Frappes"), "½", "1", "2", "4"].into_iter().enumerate().rev() { let l = larg(p, s); x -= l; Self::choix(p, x, y, s, Quoi::Pas(k), pr.pas == k); x -= 6.0; }
        x -= 6.0 + p.ecrit(Police::Texte, 20.0, x - 6.0, y, Cale::Droite, avec(CLAIR, 0.8), t("Cut every (beats)", "Couper tous les (temps)")) + 30.0;
        if c.hote_tempo().is_some() { let s = t("Project BPM", "BPM du projet"); let l = larg(p, s); if x - l > xk + 400.0 { x -= l; Self::choix(p, x, y, s, Quoi::Suit, pr.suit); x -= 30.0; } }
        for (k, n) in MESURES.iter().enumerate().rev() { let s = n.to_string(); let l = larg(p, &s); x -= l; Self::choix(p, x, y, &s, Quoi::Mesures(k), pr.mesures == *n); x -= 6.0; }
        p.ecrit(Police::Texte, 20.0, x - 6.0, y, Cale::Droite, avec(CLAIR, 0.8), t("Bars", "Mesures"));

        let [a, b] = ONDE.map(|v| v + dy);
        let m = (a + b) * 0.5;
        p.zone(Quoi::Onde, [g, a, d, b + 36.0]);
        let px = |b: f32| g + (d - g) * b / long;
        let vise = self.souris.filter(|q| self.vise(*q) == Some(Quoi::Onde)).map(|q| (q[0] - g) / (d - g) * long);
        let n = pr.coupes.len();
        if pr.son.is_none() {
            p.forme(1.0, [vl * 0.5, m, (d - g) * 0.5, (b - a) * 0.5], 0.0, avec(MOUSSE, 0.5), [18.0 * p.e, 2.0 * p.e, 0.0, 0.0], [0.0; 4]);
            p.ecrit(Police::Texte, 38.0, vl * 0.5, m + 2.0, Cale::Centre, CLAIR, t("Drop a sample here", "Pose un sample ici"));
            p.ecrit(Police::Texte, 21.0, vl * 0.5, m + 36.0, Cale::Centre, avec(CLAIR, 0.7), t("MP3, WAV, AIFF, FLAC, M4A or OGG", "MP3, WAV, AIFF, FLAC, M4A ou OGG"));
        }
        for (k, de) in pr.coupes.iter().enumerate() {
            let (x0, x1) = (px(*de), px(pr.fin(k)));
            let (tc, l) = (teinte(k), self.lueurs[k.min(63)]);
            let sous = vise.is_some_and(|v| v >= *de && v < pr.fin(k));
            p.forme(1.0, [(x0 + x1) * 0.5, m, (x1 - x0) * 0.5 - 0.5, (b - a) * 0.5], 0.0, avec(tc, 0.10 + 0.08 * sous as u8 as f32 + 0.24 * l), [8.0 * p.e, 0.0, 0.0, 0.0], [0.0; 4]);
        }
        if n > 0 {
            let (w, mut k) = ((d - g) / B_ONDE as f32, 0);
            for (i, v) in self.partie.2.iter().enumerate() {
                let x = g + w * (i as f32 + 0.5);
                while k + 1 < n && px(pr.coupes[k + 1]) <= x { k += 1; }
                let l = self.lueurs[k.min(63)];
                p.forme(6.0, [x, m, w * 0.30 + 1.0, v.min(1.0) * (b - a) * 0.44 + 1.6], 0.0, avec(entre(teinte(k), [1.0; 4], l * 0.35), 0.85 + 0.15 * l), [0.0; 4], [0.0; 4]);
            }
        }
        for (k, de) in pr.coupes.iter().enumerate() {
            let (x0, x1, tc) = (px(*de), px(pr.fin(k)), teinte(k));
            if k > 0 {
                let q = Quoi::Coupe(k);
                let h = p.chaud(q);
                p.forme(1.0, [x0, m, 1.9 + 1.2 * h, (b - a) * 0.5 + 4.0], 0.0, avec(CLAIR, 0.55 + 0.45 * h), [0.0; 4], [0.0; 4]);
                p.goutte(x0, a - 2.0, 6.5 + 2.5 * h, h, 0.0, tc);
                p.zone(q, [x0 - 7.0, a - 14.0, x0 + 7.0, b]);
            }
            // son numéro, et la touche qui le joue
            let note = PREMIERE as usize + k;
            let touche = note.checked_sub(self.octave as usize).and_then(|i| etat.lettres.get(i)).filter(|c| **c != ' ');
            let (xm, place) = ((x0 + x1) * 0.5, x1 - x0);
            let num = (k + 1).to_string();
            if place > 46.0 && let Some(c) = touche {
                p.ecrit(Police::Texte, 20.0, xm - 9.0, b + 24.0, Cale::Droite, tc, &num);
                p.forme(1.0, [xm + 8.0, b + 17.0, 12.0, 12.0], 0.0, avec(CLAIR, 0.16), [5.0 * p.e, 0.0, 0.0, 0.0], [0.0; 4]);
                p.ecrit(Police::Texte, 17.0, xm + 8.0, b + 23.0, Cale::Centre, CLAIR, &c.to_string());
            } else if place > 20.0 { p.ecrit(Police::Texte, if place > 30.0 { 20.0 } else { 15.0 }, xm, b + 24.0, Cale::Centre, tc, &num); }
        }
        // où on en est
        if sonne && (qui != 255 || mode == ORIGINAL) { let x = px(c.lecture().clamp(0.0, long)); p.forme(1.0, [x, m, 2.2, (b - a) * 0.5 + 3.0], 0.0, [1.0; 4], [0.0; 4], [0.0; 4]); }

        // 3 : le style
        let y = 512.0 + dy;
        p.halo(vl * 0.5, 620.0 + dy, vl * 0.62, 260.0, 0.34);
        Self::etape(p, y, "3", "Style");
        p.mot(23.0, d, y, t("Another idea", "Une autre idée"), Quoi::Idee, 0, true, MOUSSE);
        let pas = (d - g + 8.0) / STYLES.len() as f32;
        for (k, s) in STYLES.iter().enumerate() {
            let (x, q, oui) = (g + pas * k as f32, Quoi::Style(k), pr.style == k);
            let (h, l) = (p.chaud(q), pas - 8.0);
            let y = y + 46.0;
            p.forme(1.0, [x + l * 0.5, y - 7.5, l * 0.5 + 1.0, 21.0], 0.0, if oui { MOUSSE } else { avec(CLAIR, 0.10 + 0.14 * h) }, [13.0 * p.e, 0.0, 0.0, 0.0], [0.0; 4]);
            let nom = if fr { s.fr } else { s.en };
            let lo = largeur(Police::Texte, 22.0 * p.e, nom) / p.e;
            if oui { p.net(22.0, x + (l - lo) * 0.5, y, nom); } else { p.ecrit(Police::Texte, 22.0, x + l * 0.5, y, Cale::Centre, avec(CLAIR, 0.9), nom); }
            p.zone(q, [x - 4.0, y - 30.0, x + l + 4.0, y + 15.0]);
        }

        // 4 : la boucle
        let y = 612.0 + dy;
        let x = Self::etape(p, y, "4", t("Your loop", "Ta boucle")) + 36.0;
        let xd = d - p.bouton(d, y, t("Save the loop", "Enregistrer la boucle"), Quoi::Exporte, 0, true) - 28.0;
        p.mot(22.0, xd, y, t("Save the chops", "Enregistrer les chops"), Quoi::Morceaux, 0, true, CLAIR);
        if let Some(k) = self.case && let Some(q) = pr.cases.get(k) {
            let mut x = x + p.ecrit(Police::Texte, 21.0, x, y, Cale::Gauche, avec(CLAIR, 0.8), &format!("{} {}", t("Slot", "Case"), k + 1)) + 16.0;
            let roule = format!("{}{}", t("Roll", "Rouler"), if q.roule > 1 { format!(" ×{}", q.roule) } else { String::new() });
            let octave = format!("{}{}", "Octave", match q.haut { 0 => "", 1.. => " +1", _ => " –1" });
            for (q, s, oui) in [(Quoi::Envers, t("Reverse", "À l'envers"), q.envers), (Quoi::Roule, roule.as_str(), q.roule > 1), (Quoi::Octave, octave.as_str(), q.haut != 0), (Quoi::Silence, t("Silence", "Silence"), q.coupe == RIEN)] { x += Self::choix(p, x, y, s, q, oui) + 7.0; }
        }
        let [a, b] = CASES.map(|v| v + dy);
        let (m, pas) = ((a + b) * 0.5, pr.mesures as f32 * 16.0);
        let ici = c.ici() * 4.0;
        for (k, q) in pr.cases.iter().enumerate() {
            let (x0, x1) = (g + (d - g) * q.de as f32 / pas, g + (d - g) * (q.de + q.long) as f32 / pas);
            let (z, h, choisie) = (Quoi::Case(k), p.chaud(Quoi::Case(k)), self.case == Some(k));
            let (muet, la) = (q.coupe == RIEN, mode == BOUCLE && ici >= q.de as f32 && ici < (q.de + q.long) as f32);
            let tc = if muet { avec(CLAIR, 0.35) } else { teinte(q.coupe as usize) };
            let (xm, l) = ((x0 + x1) * 0.5, (x1 - x0) * 0.5 - 1.5);
            p.forme(1.0, [xm, m, l + 1.0, (b - a) * 0.5], 0.0, avec(tc, if muet { 0.10 } else if la { 0.52 } else { 0.22 + 0.12 * h }), [8.0 * p.e, 0.0, 0.0, 0.0], [0.0; 4]);
            if choisie { p.forme(1.0, [xm, m, l + 2.0, (b - a) * 0.5 + 1.0], 0.0, CLAIR, [8.0 * p.e, 2.2 * p.e, 0.0, 0.0], [0.0; 4]); }
            p.zone(z, [x0, a, x1, b]);
            if muet { continue; }
            // la forme du morceau, dans le sens où on l'entend
            if let Some(de) = pr.coupes.get(q.coupe as usize) {
                let nb = ((l * 2.0 - 10.0) / 6.0).floor().max(0.0) as usize;
                let part = q.long as f32 / 4.0 / q.roule.max(1) as f32;
                for i in 0..nb {
                    let f = (i as f32 + 0.5) / nb as f32 * q.roule.max(1) as f32;
                    let f = if q.envers { 1.0 - f.fract() } else { f.fract() };
                    let v = self.partie.2[(((de + f * part) / long * B_ONDE as f32) as usize).min(B_ONDE - 1)].min(1.0);
                    p.forme(6.0, [xm - l + 5.0 + 6.0 * (i as f32 + 0.5), m + 9.0, 2.2, v * 21.0 + 1.4], 0.0, avec(entre(tc, [1.0; 4], la as u8 as f32 * 0.4), 0.9), [0.0; 4], [0.0; 4]);
                }
            }
            let mut s = (q.coupe as usize + 1).to_string();
            if q.haut != 0 && l > 22.0 { s += if q.haut > 0 { " ↑" } else { " ↓" }; }
            if q.roule > 1 && l > 22.0 { s += &format!(" ×{}", q.roule); }
            let s = s.replace(" ↑", "+").replace(" ↓", "–");
            let x = x0 + 9.0;
            // trop étroite pour son numéro : sa couleur suffit
            let lo = largeur(Police::Texte, 18.0 * p.e, &s) / p.e;
            let (x, lo) = if lo + 12.0 > l * 2.0 { (xm - lo * 0.5, if lo > l * 2.0 { 0.0 } else { lo }) } else { (x, lo) };
            if lo > 0.0 { p.ecrit(Police::Texte, 18.0, x, a + 21.0, Cale::Gauche, CLAIR, &s); }
            if q.envers && lo + 28.0 < l * 2.0 { p.forme(7.0, [x + lo + 11.0, a + 15.0, 6.5, 6.5], std::f32::consts::PI, CLAIR, [0.0; 4], [0.0; 4]); }
        }
        for k in 1..if pr.cases.is_empty() { 0 } else { pr.mesures } { let x = g + (d - g) * k as f32 / pr.mesures as f32; p.forme(1.0, [x, m, 1.6, (b - a) * 0.5 + 6.0], 0.0, avec(CLAIR, 0.5), [0.0; 4], [0.0; 4]); }
        if mode == BOUCLE { let x = g + (d - g) * ici / pas; p.forme(1.0, [x, m, 2.2, (b - a) * 0.5 + 6.0], 0.0, [1.0; 4], [0.0; 4], [0.0; 4]); }

        // lancer, arrêter, et la couleur du son
        let y = 784.0 + dy;
        p.halo(vl * 0.5, 800.0 + dy, vl * 0.62, 120.0, 0.36);
        let (r, q) = (34.0, p.chaud(Quoi::Joue));
        let co = entre(if sonne { [0.98, 0.86, 0.62, 1.0] } else { MOUSSE }, [1.0; 4], q * 0.35);
        let noir = [0.04, 0.10, 0.03, 1.0];
        let mot = if sonne { "Stop" } else { t("Play", "Lecture") };
        let lo = largeur(Police::Texte, 31.0 * p.e, mot) / p.e + 92.0;
        p.forme(1.0, [g + lo * 0.5, y, lo * 0.5 + 1.0, r + 1.0], 0.0, co, [r * p.e, 0.0, 0.0, 0.0], [0.0; 4]);
        if sonne { p.forme(1.0, [g + 37.0, y, 11.0, 11.0], 0.0, noir, [3.0 * p.e, 0.0, 0.0, 0.0], [0.0; 4]); } else { p.forme(7.0, [g + 38.0, y, 14.0, 14.0], 0.0, noir, [0.0; 4], [0.0; 4]); }
        p.net(31.0, g + 62.0, y + 10.0, mot);
        p.zone(Quoi::Joue, [g, y - r, g + lo, y + r]);
        let x0 = g + 250.0;
        let pas = (d - x0) / REGLAGES.len() as f32;
        for (k, i) in REGLAGES.into_iter().enumerate() {
            let (x, q, v) = (x0 + pas * k as f32, Quoi::Reglage(i), self.vus[i]);
            let n = if i == COULEUR { t("Color", "Couleur") } else if fr { LISTE[i].fr } else { LISTE[i].en };
            let (x, long, ch) = (x + 6.0, pas - 44.0, p.chaud(q));
            p.ecrit(Police::Texte, 22.0, x, y - 18.0, Cale::Gauche, avec(CLAIR, 0.92), n);
            p.ecrit(Police::Texte, 20.0, x + long, y - 18.0, Cale::Droite, avec(entre(CLAIR, MOUSSE, ch), 0.72 + 0.28 * ch), &texte(i, c.p.lit(i), fr));
            let s = sur_brin(v);
            p.brin(x, y + 18.0, long, 9.0, 6.0, s, ch, MOUSSE, 0.0);
            p.goutte(x + s * long, y + 18.0 - 9.0 * s * s, 15.0 + 2.0 * ch, ch, self.tremble[i], MOUSSE);
            // la zone dépasse le brin de ce qu'il faut pour que la goutte suive la souris
            p.zone(q, [x + long * sur_brin(0.0) - 22.0, y - 10.0, x + long * sur_brin(1.0) + 22.0, y + 42.0]);
        }

        // la ligne qui explique, ou qui répond
        let y = 868.0 + dy;
        let (a, b) = aide(self.dessus(), self, !etat.lettres.is_empty());
        let (m, suite) = if let Some(m) = &etat.message { (m.as_str(), etat.montre.then_some((t("Show it", "Montrer"), Quoi::Montre))) } else if etat.travaille { (t("One moment…", "Un instant…"), None) } else { (t(a, b), None) };
        let lo = largeur(Police::Texte, 21.0 * p.e, m) / p.e;
        let x = vl * 0.5 - if let Some(s) = suite { (largeur(Police::Texte, 21.0 * p.e, s.0) / p.e + 24.0) * 0.5 } else { 0.0 };
        p.ecrit(Police::Texte, 21.0, x, y, Cale::Centre, if etat.message.is_some() { CLAIR } else { avec(CLAIR, 0.76) }, m);
        if let Some((s, q)) = suite { p.mot(21.0, x + lo * 0.5 + 24.0, y, s, q, 0, false, MOUSSE); }
    }

    /// La liste des tempos ou des tonalités, par-dessus l'onde.
    fn liste(&self, p: &mut Plume, pr: &Projet, c: &Commun, fr: bool, vl: f32, dy: f32) {
        let t = |en: &'static str, f: &'static str| if fr { f } else { en };
        let (l, x0, y0, h) = (880.0, 330.0f32.min(vl - 930.0), 250.0 + dy, 212.0);
        if self.menu.is_some() { p.zones.push(([0.0, 0.0, vl, 2000.0], Quoi::Ferme)); }
        p.forme(1.0, [x0 + l * 0.5, y0 + h * 0.5 + 6.0, l * 0.5 + 26.0, h * 0.5 + 26.0], 0.0, [0.0, 0.0, 0.0, 0.55], [30.0 * p.e, 0.0, 22.0 * p.e, 0.0], [0.0; 4]);
        p.forme(1.0, [x0 + l * 0.5, y0 + h * 0.5, l * 0.5, h * 0.5], 0.0, [0.055, 0.105, 0.065, 1.0], [20.0 * p.e, 0.0, 0.0, 0.0], [0.0; 4]);
        p.forme(1.0, [x0 + l * 0.5, y0 + h * 0.5, l * 0.5, h * 0.5], 0.0, avec(MOUSSE, 0.45), [20.0 * p.e, 1.6 * p.e, 0.0, 0.0], [0.0; 4]);
        let case = |p: &mut Plume, x: f32, y: f32, l: f32, s: &str, q: Quoi, oui: bool| {
            let h = p.chaud(q);
            p.forme(1.0, [x + l * 0.5, y, l * 0.5 - 3.0, 23.0], 0.0, if oui { MOUSSE } else { avec(CLAIR, 0.10 + 0.18 * h) }, [12.0 * p.e, 0.0, 0.0, 0.0], [0.0; 4]);
            let lo = largeur(Police::Texte, 24.0 * p.e, s) / p.e;
            if oui { p.net(24.0, x + (l - lo) * 0.5, y + 8.0, s); } else { p.ecrit(Police::Texte, 24.0, x + l * 0.5, y + 8.0, Cale::Centre, CLAIR, s); }
            p.zone(q, [x, y - 26.0, x + l, y + 26.0]);
        };
        let (x, y) = (x0 + 24.0, y0 + 40.0);
        match self.dernier_menu {
            Menu::Bpm => {
                let b = c.tempo(pr);
                p.ecrit(Police::Texte, 24.0, x, y, Cale::Gauche, CLAIR, t("The BPM you want", "Le BPM que tu veux"));
                let s = format!("{} ({})", t("As the sample", "Comme le sample"), dit_bpm(pr.bpm_son, fr));
                case(p, x0 + l - 24.0 - 270.0, y - 7.0, 270.0, &s, Quoi::Prend(0), (b - pr.bpm_son).abs() < 0.01);
                let w = (l - 48.0) / 10.0;
                for (k, v) in TEMPOS.iter().enumerate() { case(p, x + w * (k % 10) as f32, y + 54.0 + 58.0 * (k / 10) as f32, w, &v.to_string(), Quoi::Prend(*v), b == *v as f32 && b != pr.bpm_son); }
            }
            Menu::Vrai => {
                p.ecrit(Police::Texte, 24.0, x, y, Cale::Gauche, CLAIR, t("What the sample really is", "Ce que le sample est vraiment"));
                let (b, w) = (format!("{} BPM", dit_bpm(pr.bpm_son, fr)), (l - 48.0) / 12.0);
                let n = self.tapes.len();
                let tape = if n > 0 && n < 4 { format!("{} {}", t("Keep going…", "Continue…"), 4 - n) } else { t("Tap the beat", "Tape en rythme").to_string() };
                case(p, x0 + l - 24.0 - 230.0, y - 7.0, 230.0, &tape, Quoi::Tape, false);
                let y = y + 54.0;
                for (k, s) in ["÷2", "–1", if fr { "–0,1" } else { "–0.1" }].into_iter().enumerate() { case(p, x + w * k as f32, y, w, s, Quoi::BpmSon(k as u8), false); }
                p.ecrit(Police::Texte, 27.0, x + w * 4.25, y + 9.0, Cale::Centre, MOUSSE, &b);
                for (k, s) in [if fr { "+0,1" } else { "+0.1" }, "+1", "×2"].into_iter().enumerate() { case(p, x + w * (k as f32 + 5.5), y, w, s, Quoi::BpmSon(3 + k as u8), false); }
                p.ecrit(Police::Texte, 21.0, x + w * 10.0 - 6.0, y + 7.0, Cale::Droite, avec(CLAIR, 0.8), t("Start", "Début"));
                for (k, s) in ["–", "+"].into_iter().enumerate() { case(p, x + w * (k as f32 + 10.0), y, w, s, Quoi::Avance(k as i8 * 2 - 1), false); }
                let w = (l - 48.0) / 13.6;
                for k in 0..12u8 { case(p, x + w * k as f32, y + 58.0, w, NOTES[k as usize], Quoi::TonSon(k + 12 * pr.mineur as u8), pr.ton == k); }
                case(p, x + w * 12.0, y + 58.0, w * 1.6, if pr.mineur { t("minor", "mineur") } else { t("major", "majeur") }, Quoi::TonSon(pr.ton + 12 * !pr.mineur as u8), false);
            }
            Menu::Ton => {
                p.ecrit(Police::Texte, 24.0, x, y, Cale::Gauche, CLAIR, t("The key you want", "La key que tu veux"));
                let s = format!("{} ({})", t("As the sample", "Comme le sample"), nom_ton(pr.ton, pr.mineur));
                case(p, x0 + l - 24.0 - 270.0, y - 7.0, 270.0, &s, Quoi::Prend(99), pr.demi == 0);
                let w = (l - 48.0) / 12.0;
                for m in [false, true] { for k in 0..12u16 { let s = format!("{}{}", NOTES[k as usize], if m { "m" } else { "" }); case(p, x + w * k as f32, y + 54.0 + 58.0 * m as u8 as f32, w, &s, Quoi::Prend(k + 12 * m as u16), m == pr.mineur && pr.demi != 0 && pr.ton_final() as u16 == k); } }
            }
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
            (Etape::Attend, false) => (match q.deja { None => t("Chop any sample in seconds", "Découpe n'importe quel sample en quelques secondes"), Some(true) => t("This version is already installed", "Cette version est déjà installée"), _ => t("A new version is ready", "Une nouvelle version est prête") }, t("The app and the VST3 plugin, in one go", "L'app et le plugin VST3, en une fois"), Some((if q.deja.is_some() { t("Install again", "Réinstaller") } else { t("Install", "Installer") }, Quoi::Installe))),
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
