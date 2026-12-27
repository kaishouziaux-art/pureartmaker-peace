//! L'interface : elle pousse dans le paysage. Neuf brins d'herbe, neuf gouttes de rosée, un clavier, des mots.
//! Tout est mesuré en points : 1600 × 900 points pour une fenêtre normale, agrandis ou réduits d'un bloc.
use super::gpu::*;
use super::scene::{AIGU, GRAVE, Scene, noire, rang};
use super::texte::{Cale, Lettres, Police, largeur, sait_ecrire};
use crate::params::*;
use crate::son::{Commun, lieux::LIEUX};
use crate::sons::{self, Son};
mod branche;
mod gestes;
mod liste;
mod pose;
use branche::{Branche, FEUILLES, NOEUDS, manque, regles, tombe};
use gestes::Gestes;
pub use pose::{Etape, Pose};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format { Paysage, Portrait, Carre, Son, Notes }

/// Ce que l'interface demande à l'app ou au plugin.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fait {
    Debut(usize), Valeur(usize, f32), Fin(usize),
    /// Aller dans un lieu. Vrai : tel qu'il était au premier jour.
    Lieu(usize, bool),
    Appuie(u8, f32), Lache(u8),
    Ecoute, Enregistre, Ouvre, Oublie,
    Exporte(Format), Annule, Dossier, Licences,
    /// Choisir où vont les exports.
    Ailleurs,
    Sortie(usize), Langue(bool),
    /// Lier ce réglage au prochain bouton tourné sur le clavier MIDI, ou y renoncer.
    Apprend(usize), Renonce,
    /// Dans l'installeur : y aller, passer à la page « Retirer » ou en revenir, choisir son logiciel, ouvrir l'app, fermer.
    Installe, Retire(bool), Logiciel(usize), Lance, Quitte,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Panneau { Aucun, Export, Reglages, Tonalite, Branche, Sons }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Zone {
    Rien, Lieu(usize), Brin(usize), Choix(usize, usize), Tempo, Volume, Touche(u8), Panneau(Panneau), Fait(Fait), Ferme,
    /// Toutes les ambiances d'un coup.
    Nature,
    /// Sur la branche : une feuille, un nœud du bois, le coup de vent. Puis annuler et rétablir.
    Feuille(usize), Noeud(usize), Vent, Revient, Refait,
    /// Les sons : celui d'avant ou d'après, un de la liste, garder celui qu'on joue, en retirer un, n'en montrer qu'une famille.
    Pas(i32), Son(usize), Garde, Jette(usize), Famille(Option<usize>),
}

pub enum Souris { Bouge, Appuie { double: bool }, Droit, Lache, Molette(f32), Sort }

#[derive(Clone, PartialEq, Default)]
pub enum Travail { #[default] Aucun, EnCours(f32), Fini(String), Rate(String) }

/// Ce que l'app dit à l'interface.
#[derive(Clone, Default)]
pub struct Etat {
    /// Faux dans le plugin : l'hôte s'occupe de l'enregistrement, du tempo et du son.
    pub app: bool,
    pub fr: bool,
    pub joue: bool,
    /// Durée de l'enregistrement en cours.
    pub prise: Option<f32>,
    /// Nom du morceau à écouter ou à exporter, s'il ne vient pas du lieu.
    pub source: Option<String>,
    /// Son tempo de départ, pour y revenir d'un double clic.
    pub tempo: Option<f32>,
    /// Où vont les exports, en court.
    pub dossier: String,
    pub midi: Vec<String>,
    /// Celui qui vient de jouer.
    pub clavier: Option<String>,
    /// Un clavier branché, mais qu'un autre logiciel garde pour lui.
    pub pris: Option<String>,
    pub sorties: Vec<String>,
    pub sortie: usize,
    pub travail: Travail,
    /// Lettres du clavier de l'ordinateur, de do à mi une octave plus haut.
    pub lettres: Vec<char>,
    pub message: Option<String>,
    /// Un réglage attend un bouton du clavier MIDI.
    pub apprend: bool,
    /// Dans l'installeur, rien que lui.
    pub pose: Option<Pose>,
}

pub const BRINS: [usize; 9] = [LUMIERE, ECLOSION, DERIVE, DISTANCE, MEMOIRE, VENT, EAU, OISEAUX, NUIT];
const COURBES: [f32; 9] = [-30.0, 22.0, -14.0, 28.0, 12.0, -24.0, 18.0, -18.0, 32.0];
const HAUTEURS: [f32; 9] = [246.0, 224.0, 256.0, 232.0, 250.0, 222.0, 244.0, 228.0, 252.0];
const PAS: f32 = 102.0;
const CLAVIER: f32 = 146.0;
const MARGE: f32 = 46.0;

const CLAIR: [f32; 4] = [0.985, 0.975, 0.90, 1.0];
const VERT: [f32; 4] = [0.84, 1.0, 0.50, 1.0];
fn voile(c: [f32; 4], a: f32) -> [f32; 4] { [c[0], c[1], c[2], c[3] * a] }

fn aide(z: Zone, panneau: Panneau, commun: &Commun, etat: &Etat) -> Option<&'static str> {
    let lieu = commun.p.cran(LIEU);
    let (en, f) = match z {
        Zone::Brin(5..) if commun.p.cran(NATURE) == 0 => ("Nature is muted, bring it back on the right", "La nature est coupée, remets-la à droite"),
        Zone::Brin(0) => ("Opens the sound and raises the sun", "Ouvre le son et lève le soleil"),
        Zone::Brin(1) => ("Notes open slowly and last longer", "Les notes s'ouvrent lentement et durent"),
        Zone::Brin(2) => ("Notes float, a little out of tune", "Les notes flottent, un peu désaccordées"),
        Zone::Brin(3) => ("Plays from far away, between the trees", "Joue de loin, entre les arbres"),
        Zone::Brin(4) => ("Like an old recording you found again", "Comme un vieil enregistrement retrouvé"),
        Zone::Brin(5) => ("Real wind in the leaves, it moves the image", "Du vrai vent dans les feuilles, il bouge l'image"),
        Zone::Brin(6) => ("Real stream, rain or lake, with drops in your key", "Ruisseau, pluie ou lac, avec des gouttes dans ta tonalité"),
        Zone::Brin(7) => ("Real birds that sing in your key", "De vrais oiseaux qui chantent dans ta tonalité"),
        Zone::Brin(_) => ("The sun sets, the night animals wake up", "Le soleil se couche, les animaux de la nuit s'éveillent"),
        Zone::Lieu(i) if i == lieu => ("Double-click to bring back its first settings", "Double-clic pour retrouver ses réglages du début"),
        Zone::Lieu(_) => ("Each place is an instrument", "Chaque lieu est un instrument"),
        Zone::Choix(ACCORDS, _) => ("One finger plays a full chord, always in key", "Un doigt joue tout un accord, toujours juste"),
        Zone::Choix(..) => ("Hold a chord, the notes follow each other in time", "Tiens un accord, les notes se suivent en rythme"),
        Zone::Panneau(Panneau::Tonalite) => ("The key for chords, birds and drops", "La tonalité des accords, des oiseaux et des gouttes"),
        Zone::Panneau(Panneau::Export) => ("Video, sound or MIDI", "Vidéo, son ou MIDI"),
        Zone::Nature => ("Wind, water, birds and night, all at once", "Vent, eau, oiseaux et nuit, d'un seul coup"),
        Zone::Panneau(Panneau::Branche) => ("Bend a real branch to build your own sound", "Plie une vraie branche pour fabriquer ton son"),
        Zone::Feuille(i) => match (manque(FEUILLES[i], |p| commun.p.lit(p)), FEUILLES[i]) {
            (Some(CORPS), _) => ("Grow Body first", "Fais d'abord pousser Corps"),
            (Some(BALAYAGE), _) => ("Move Sweep first", "Bouge d'abord Balayage"),
            (Some(_), _) => ("Grow Echo first", "Fais d'abord pousser Écho"),
            (_, CORPS) => ("The heart of the sound", "Le cœur du son"),
            (_, SUB) => ("A deep note, one octave below", "Une note grave, une octave plus bas"),
            (_, CLOCHE) => ("The bell of this place, struck with each note", "La cloche de ce lieu, frappée à chaque note"),
            (_, SOUFFLE) => ("Air in the sound, like a flute", "De l'air dans le son, comme une flûte"),
            (_, FRAPPE) => ("A small knock when the note starts", "Un petit choc quand la note commence"),
            (_, ONDE) => ("From round and soft to bright and biting", "De rond et doux à brillant et mordant"),
            (_, ESSAIM) => ("How many voices sing together", "Combien de voix chantent ensemble"),
            (_, LARGEUR) => ("From the centre out to both sides", "Du centre jusqu'aux deux côtés"),
            (_, RESONANCE) => ("Makes the filter sing", "Fait chanter le filtre"),
            (_, BALAYAGE) => ("Each note opens or closes like an eye", "Chaque note s'ouvre ou se ferme comme un œil"),
            (_, DUREE) => ("How long the sweep takes", "Combien de temps dure le balayage"),
            (_, VIBRATO) => ("The note trembles, like a voice", "La note tremble, comme une voix"),
            (_, GLISSE) => ("One note at a time, sliding to the next", "Une seule note à la fois, qui glisse vers la suivante"),
            (_, CHALEUR) => ("A warm grain, up to a growl", "Un grain chaud, jusqu'au grondement"),
            (_, ECHO) => ("The valley answers", "La vallée répond"),
            _ => ("The echo follows your tempo", "L'écho suit ton tempo"),
        },
        Zone::Noeud(0) => ("Pull sideways: the note is born fast or slowly", "Tire de côté : la note naît vite ou lentement"),
        Zone::Noeud(1) => ("Pull anywhere: how it settles, and how loud it stays", "Tire où tu veux : comment elle se pose, et ce qu'il en reste"),
        Zone::Noeud(2) => ("Pull up or down: how loud it stays while you hold", "Tire vers le haut ou le bas : ce qui reste tant que tu tiens"),
        Zone::Noeud(_) => ("Pull sideways: how long it rings after you let go", "Tire de côté : combien de temps elle résonne ensuite"),
        Zone::Vent => ("The wind tries another sound", "Le vent essaie un autre son"),
        Zone::Revient => ("Takes back your last move", "Annule ton dernier geste"),
        Zone::Refait => ("Does it again", "Refait ce que tu viens d'annuler"),
        Zone::Panneau(Panneau::Sons) => ("56 sounds, ready to play", "56 sons prêts à jouer"),
        Zone::Pas(d) if d < 0 => ("The sound before, in this place", "Le son d'avant, dans ce lieu"),
        Zone::Pas(_) => ("The next sound, in this place", "Le son suivant, dans ce lieu"),
        Zone::Famille(None) => ("Shows every sound", "Montre tous les sons"),
        Zone::Famille(_) => ("Shows only these", "Ne montre que ceux-là"),
        Zone::Garde => ("Keeps this sound in your list", "Garde ce son dans ta liste"),
        Zone::Jette(_) => ("Takes this sound off your list", "Retire ce son de ta liste"),
        Zone::Son(k) if k >= 8 * sons::PAR_LIEU => ("Double-click to name it", "Double-clic pour lui donner un nom"),
        Zone::Rien | Zone::Son(_) if panneau == Panneau::Sons => ("Pick a sound, play it, then sculpt it", "Choisis un son, joue-le, puis sculpte-le"),
        Zone::Rien if panneau == Panneau::Branche => ("Pull a leaf and it grows. Bend the wood and the note changes shape.", "Tire une feuille, elle pousse. Plie le bois, la note change de forme."),
        Zone::Tempo => ("Drag up or down", "Glisse vers le haut ou le bas"),
        Zone::Fait(Fait::Ecoute) => ("A short piece made for this place", "Un petit morceau écrit pour ce lieu"),
        Zone::Fait(Fait::Enregistre) => ("Records everything you play", "Enregistre tout ce que tu joues"),
        Zone::Fait(Fait::Ouvre) => ("Play any MIDI file with this place", "Joue n'importe quel fichier MIDI avec ce lieu"),
        Zone::Rien if etat.joue => ("Slide the dew drops to shape the sound", "Fais glisser les gouttes de rosée pour changer le son"),
        Zone::Rien if etat.app => ("Play the keys, or press Listen", "Joue sur les touches, ou appuie sur Écouter"),
        Zone::Rien => ("Play the keys or send MIDI from your track", "Joue sur les touches, ou envoie du MIDI depuis ta piste"),
        _ => return None,
    };
    Some(if etat.fr { f } else { en })
}

enum Tient { Rien, Glisse { p: usize, axe: usize, de: f32, v: f32, long: f32 }, Touche(u8), Feuille { i: usize, axe: [f32; 2], de: [f32; 2], v: f32, long: f32 }, Noeud { j: usize, de: [f32; 2] } }

pub struct Ui {
    pub panneau: Panneau,
    /// Première note du clavier de l'ordinateur.
    pub octave: u8,
    souris: [f32; 2],
    dessus: Zone,
    tient: Tient,
    fond: f32,
    dernier: Panneau,
    /// Valeurs affichées, qui rejoignent les vraies en douceur, et tremblement des gouttes.
    vus: [f32; N],
    tremble: [f32; N],
    chauds: Vec<(Zone, f32)>,
    lignes: [f32; 8],
    choisi: [f32; 8],
    temps: f32,
    dit: String,
    dit_vu: f32,
    pub e: f32,
    zones: Vec<(Zone, [f32; 4])>,
    neuve: bool,
    fr: bool,
    app: bool,
    /// Lieu au moment du dernier clic simple, et tempo où revient le double clic.
    avant: usize,
    tempo: Option<f32>,
    page: pose::Page,
    page_vu: f32,
    fini: bool,
    tremble_pose: f32,
    v_pose: f32,
    branche: Branche,
    gestes: Gestes,
    /// Le morceau ouvert, et si un réglage attend un bouton du clavier.
    morceau: Option<String>,
    pub apprend: bool,
    sons: Vec<Son>,
    /// La famille de sons qu'on regarde, et combien on voit chacune.
    famille: Option<usize>,
    familles: [f32; 7],
    /// La liste des sons à l'écran, de 0 à 1.
    liste_vu: f32,
    /// La petite feuille à côté du nom : le son n'est plus celui de la liste.
    retouche: f32,
    /// Un son gardé qu'on retirera au prochain clic.
    efface: Option<usize>,
    /// Le son gardé dont on écrit le nom, et ce qu'on a déjà écrit.
    plume: Option<(String, String)>,
    /// Un mot de l'interface elle-même, à la place de la ligne d'aide.
    avis: Option<(&'static str, f32)>,
    /// Le dernier réglage tourné à la molette, sa valeur et le moment : la suite part de là, même si l'hôte nous renvoie encore l'ancienne.
    roule: Option<(usize, f32, f32)>,
}

/// Écrit et dessine en points.
struct Pinceau<'a> { gpu: &'a mut dyn Gpu, lettres: &'a mut Lettres, f: Vec<Forme>, e: f32 }

impl Pinceau<'_> {
    #[allow(clippy::too_many_arguments)]
    fn texte(&mut self, p: Police, t: f32, x: f32, y: f32, cale: Cale, c: [f32; 4], s: &str) -> f32 {
        if c[3] < 0.01 { return largeur(p, t * self.e, s) / self.e; }
        let e = self.e;
        // une ombre courte garde les lettres lisibles sur les feuilles claires
        self.lettres.ecrit(&mut *self.gpu, &mut self.f, p, t * e, x * e, y * e + (t * e * 0.045).max(1.0), cale, [0.0, 0.03, 0.0, c[3] * 0.55], s);
        self.lettres.ecrit(&mut *self.gpu, &mut self.f, p, t * e, x * e, y * e, cale, c, s) / e
    }
    fn forme(&mut self, genre: f32, r: [f32; 4], angle: f32, b: [f32; 4], c: [f32; 4], d: [f32; 4]) {
        self.f.push(Forme { r: r.map(|v| v * self.e), a: [angle, genre, 0.0, 0.0], b, c, d });
    }
    fn halo(&mut self, x: f32, y: f32, l: f32, h: f32, noir: f32) { self.forme(8.0, [x, y, l, h], 0.0, [0.0, 0.02, 0.0, noir], [1.0, 0.0, 0.0, 0.0], [0.0; 4]); }
    /// Un brin d'herbe planté en (x, y), long de `h`. `angle` : 0 vers le haut, un quart de tour vers la droite.
    #[allow(clippy::too_many_arguments)]
    fn brin(&mut self, x: f32, y: f32, h: f32, angle: f32, courbe: f32, large: f32, v: f32, chaud: f32, a: f32) {
        let e = self.e;
        let (dx, dy) = (angle.sin() * h * 0.5, -angle.cos() * h * 0.5);
        self.forme(2.0, [x + dx, y + dy, courbe.abs() + large + 4.0, h * 0.5], angle, [0.0, 0.0, 0.0, a], [courbe * e, large * e, v, chaud], [x * 1.7, 0.0, 0.0, 0.0]);
    }
    fn goutte(&mut self, x: f32, y: f32, r: f32, chaud: f32, tremble: f32, a: f32) {
        self.forme(3.0, [x, y, r * 1.6, r * 1.6], 0.0, [0.0, 0.0, 0.0, a], [r * self.e, chaud, tremble, 0.0], [0.0; 4]);
    }
    /// Une feuille de la branche (`genre` 12), ou son ombre (13). `pied` : là où elle tient. `angle` comme un brin. Voir le nuanceur pour `c` et `d`.
    #[allow(clippy::too_many_arguments)]
    fn feuille(&mut self, genre: f32, pied: [f32; 2], long: f32, angle: f32, large: f32, a: f32, c: [f32; 4], d: [f32; 4]) {
        // dans sa case de 320 × 512, la feuille s'arrête à 11 pixels du bord ; en largeur, de la place pour se plier
        let (m, h) = (long * 0.5, long * 0.5 * 512.0 / 490.0);
        self.forme(genre, [pied[0] + angle.sin() * m, pied[1] - angle.cos() * m, h * 320.0 / 512.0 * 1.5 * large, h], angle, [0.0, 0.0, 0.0, a], c, d);
    }
    /// L'herbe folle, qui ne sert qu'à être belle : `n` brins, de `x` à `x + large`. `jour` : jusqu'où la lumière y monte, partout pareil.
    #[allow(clippy::too_many_arguments)]
    fn herbe(&mut self, x: f32, large: f32, base: f32, n: usize, haut: f32, bouge: &impl Fn(f32) -> f32, opaque: f32, jour: Option<f32>) {
        for k in 0..n {
            let f = k as f32;
            let (a, b) = ((f * 12.9898).sin() * 43758.547, (f * 78.233).sin() * 24634.635);
            let (a, b) = (a - a.floor(), b - b.floor());
            // du côté de la lumière, un brin fin est à moitié transparent
            self.brin(x + large * (f + a) / n as f32, base + 4.0 + 6.0 * a, haut * (0.24 + 0.76 * b * b), 0.0, (a - 0.5) * 62.0 + bouge(f) * 0.45, 1.5 + 1.6 * a, jour.unwrap_or(0.35 + 0.55 * b * a), 0.0, opaque);
            // la lumière s'y perd doucement, au lieu de s'arrêter net comme sur un réglage
            if let Some(f) = self.f.last_mut() { f.d[1] = 0.30; }
        }
    }
}

/// Le vent dans l'herbe : de combien de points un brin se penche.
fn vent(scene: &Scene, t: f32) -> impl Fn(f32) -> f32 + use<> {
    let v = scene.u[4][1] * (0.25 + 0.9 * scene.u[3][1]);
    move |k| ((t * 1.25 + k * 1.9).sin() * 0.6 + (t * 2.3 + k * 3.1).sin() * 0.4) * (5.0 + 22.0 * v) + 16.0 * v
}

/// Où est la goutte sur un brin, pour une valeur.
fn haut_goutte(v: f32) -> f32 { 0.07 + 0.84 * v }

impl Default for Ui { fn default() -> Ui { Ui::nouvelle() } }

impl Ui {
    pub fn nouvelle() -> Ui {
        Ui {
            panneau: Panneau::Aucun, octave: 60, souris: [-1.0; 2], dessus: Zone::Rien, tient: Tient::Rien, fond: 0.0, dernier: Panneau::Export, vus: [0.0; N], tremble: [0.0; N], chauds: Vec::new(), lignes: [0.0; 8], choisi: [0.0; 8],
            temps: 0.0, dit: String::new(), dit_vu: 0.0, e: 1.0, zones: Vec::new(), neuve: true, fr: false, app: false, avant: 8, tempo: None, page: Default::default(), page_vu: 0.0, fini: false, tremble_pose: 0.0, v_pose: 0.0, branche: Branche::default(),
            gestes: Gestes::default(), morceau: None, apprend: false, sons: sons::tous(), famille: None, familles: [1.0; 7], liste_vu: 0.0, retouche: 0.0, efface: None, plume: None, avis: None, roule: None,
        }
    }

    /// Sous la souris, il y a quelque chose à toucher.
    pub fn touchable(&self) -> bool { !matches!(self.dessus, Zone::Rien | Zone::Touche(_)) }
    pub fn occupe(&self) -> bool { !matches!(self.tient, Tient::Rien) }

    /// Nom et centre de chaque bouton, pour le scénario.
    pub fn carte(&self) -> Vec<(String, i32, i32)> {
        self.zones.iter().filter(|z| !matches!(z.0, Zone::Touche(_) | Zone::Rien)).map(|(z, r)| {
            let n = match z { Zone::Brin(i) => format!("Brin({})", LISTE[BRINS[*i]].en), Zone::Feuille(i) => format!("Feuille({})", LISTE[FEUILLES[*i]].en), Zone::Noeud(i) => format!("Noeud({})", LISTE[NOEUDS[*i]].en), Zone::Lieu(i) => format!("Lieu({})", LIEUX[*i].nom.0), Zone::Son(i) => format!("Son({})", self.sons[*i].en), Zone::Choix(p, c) => format!("{}({})", LISTE[*p].en, texte(*p, valeur(*p, *c), false)), z => format!("{z:?}") };
            (n, (r[0] + r[2]) as i32 / 2, (r[1] + r[3]) as i32 / 2)
        }).collect()
    }

    fn sous(&self, x: f32, y: f32) -> (Zone, [f32; 4]) { self.zones.iter().rev().find(|(_, r)| x >= r[0] && x < r[2] && y >= r[1] && y < r[3]).copied().unwrap_or((Zone::Rien, [0.0; 4])) }


    pub fn souris(&mut self, x: f32, y: f32, s: Souris, commun: &Commun) -> Vec<Fait> {
        let mut o = Vec::new();
        let regle = |p: usize, v: f32, o: &mut Vec<Fait>| o.extend([Fait::Debut(p), Fait::Valeur(p, v), Fait::Fin(p)]);
        self.souris = [x, y];
        let (z, r) = self.sous(x, y);
        let force = |r: [f32; 4]| 0.42 + 0.53 * ((y - r[1]) / (r[3] - r[1])).clamp(0.0, 1.0);
        match s {
            Souris::Bouge => match self.tient {
                Tient::Rien => self.dessus = z,
                Tient::Glisse { p, axe, de, v, long } => {
                    let d = if axe == 0 { x - de } else { de - y };
                    let n = (v + d / long).clamp(0.0, 1.0);
                    let n = if p == TEMPO { rond(n) } else { n };
                    if n != commun.p.lit(p) { o.push(Fait::Valeur(p, n)); }
                }
                Tient::Touche(t) => if let Zone::Touche(n) = z && n != t { o.extend([Fait::Lache(t), Fait::Appuie(n, force(r))]); self.tient = Tient::Touche(n); },
                Tient::Feuille { i, axe, de, v, long } => {
                    let p = FEUILLES[i];
                    let n = tombe(p, v + ((x - de[0]) * axe[0] + (y - de[1]) * axe[1]) / long);
                    if n != commun.p.lit(p) { o.push(Fait::Valeur(p, n)); }
                }
                Tient::Noeud { j, de } => o.extend(self.branche.tire(j, (x + de[0]) / self.e, (y + de[1]) / self.e, commun).into_iter().filter(|&(p, v)| v != commun.p.lit(p)).map(|(p, v)| Fait::Valeur(p, v))),
            },
            Souris::Appuie { double } => {
                self.dessus = z;
                self.finit(commun);
                let (ici, efface) = (commun.p.cran(LIEU), self.efface.take());
                if !double { self.avant = ici; }
                if self.apprend { o.push(Fait::Renonce); }
                if matches!(z, Zone::Brin(_) | Zone::Lieu(_) | Zone::Choix(..) | Zone::Tempo | Zone::Nature | Zone::Feuille(_) | Zone::Noeud(_) | Zone::Vent | Zone::Pas(_) | Zone::Son(_)) { self.retiens(commun); }
                let lieu = &LIEUX[ici];
                match z {
                    Zone::Brin(i) => {
                        let p = BRINS[i];
                        if double { regle(p, self.debut(commun, p), &mut o); return o; }
                        let (h, base, v) = (HAUTEURS[i] * self.e, r[3], commun.p.lit(p));
                        let long = h * 0.84;
                        // cliquer loin de la goutte l'amène sous le doigt
                        let ici = ((base - y) / h - 0.07) / 0.84;
                        let v = if (ici - v).abs() * long > 24.0 * self.e { ici.clamp(0.0, 1.0) } else { v };
                        o.extend([Fait::Debut(p), Fait::Valeur(p, v)]);
                        self.tient = Tient::Glisse { p, axe: 1, de: y, v, long };
                    }
                    Zone::Volume => {
                        if double { regle(VOLUME, 0.75, &mut o); return o; }
                        let ici = ((x - r[0]) / (r[2] - r[0]) - 0.07) / 0.84;
                        let v = commun.p.lit(VOLUME);
                        let v = if (ici - v).abs() * (r[2] - r[0]) > 18.0 * self.e { ici.clamp(0.0, 1.0) } else { v };
                        o.extend([Fait::Debut(VOLUME), Fait::Valeur(VOLUME, v)]);
                        self.tient = Tient::Glisse { p: VOLUME, axe: 0, de: x, v, long: (r[2] - r[0]) * 0.84 };
                    }
                    Zone::Tempo => {
                        if double { regle(TEMPO, self.tempo.unwrap_or(tempo(lieu.bpm)), &mut o); return o; }
                        o.push(Fait::Debut(TEMPO));
                        self.tient = Tient::Glisse { p: TEMPO, axe: 1, de: y, v: commun.p.lit(TEMPO), long: 840.0 * self.e };
                    }
                    // un double clic remet le lieu à neuf, mais seulement si on y était déjà
                    Zone::Lieu(i) => o.push(Fait::Lieu(i, double && self.avant == i)),
                    Zone::Choix(p, c) => { regle(p, valeur(p, c), &mut o); if p == TONALITE { self.panneau = Panneau::Aucun; } }
                    Zone::Nature => regle(NATURE, 1.0 - commun.p.lit(NATURE).round(), &mut o),
                    Zone::Feuille(i) => {
                        let p = FEUILLES[i];
                        if double { regle(p, self.debut(commun, p), &mut o); return o; }
                        // on l'attrape n'importe où : elle ne bouge que si on la tire
                        o.push(Fait::Debut(p));
                        self.tient = Tient::Feuille { i, axe: self.branche.axe(i), de: [x, y], v: commun.p.lit(p), long: branche::course(i) * self.e };
                    }
                    Zone::Noeud(j) => {
                        if double { for &p in regles(j) { regle(p, self.debut(commun, p), &mut o); } return o; }
                        o.extend(regles(j).iter().map(|p| Fait::Debut(*p)));
                        let n = self.branche.noeud(j, commun);
                        self.tient = Tient::Noeud { j, de: [n[0] * self.e - x, n[1] * self.e - y] };
                    }
                    Zone::Vent => for (p, v) in self.branche.souffle(commun, self.temps) { regle(p, v, &mut o); },
                    Zone::Revient => o.extend(self.annule(false, commun)),
                    Zone::Refait => o.extend(self.annule(true, commun)),
                    Zone::Famille(f) => self.famille = f,
                    Zone::Pas(d) => self.voisin(d, commun, &mut o),
                    Zone::Son(k) if double && self.sons.get(k).is_some_and(|s| s.a_moi) => self.plume = Some((self.sons[k].en.clone(), String::new())),
                    Zone::Son(k) => self.prend(k, commun, &mut o),
                    Zone::Garde => self.garde(commun),
                    Zone::Jette(k) => self.jette(k, efface == Some(k), commun),
                    Zone::Touche(t) => { o.push(Fait::Appuie(t, force(r))); self.tient = Tient::Touche(t); }
                    // un autre plugin ouvert a pu garder un son entre-temps
                    Zone::Panneau(p) => { if p == Panneau::Sons { self.sons = sons::tous(); } self.panneau = p; }
                    Zone::Ferme => self.panneau = Panneau::Aucun,
                    Zone::Fait(f) => o.push(f),
                    Zone::Rien => {}
                }
            }
            Souris::Droit => if self.app { match z { Zone::Brin(i) => o.push(Fait::Apprend(BRINS[i])), Zone::Volume => o.push(Fait::Apprend(VOLUME)), Zone::Feuille(i) => o.push(Fait::Apprend(FEUILLES[i])), Zone::Noeud(j) => o.push(Fait::Apprend(NOEUDS[j])), _ => {} } },
            Souris::Lache => {
                match std::mem::replace(&mut self.tient, Tient::Rien) { Tient::Glisse { p, .. } => o.push(Fait::Fin(p)), Tient::Touche(t) => o.push(Fait::Lache(t)), Tient::Feuille { i, .. } => o.push(Fait::Fin(FEUILLES[i])), Tient::Noeud { j, .. } => o.extend(regles(j).iter().map(|p| Fait::Fin(*p))), Tient::Rien => {} }
                self.dessus = z;
            }
            Souris::Molette(d) => {
                let (p, pas) = match z { Zone::Brin(i) => (BRINS[i], 0.03), Zone::Volume => (VOLUME, 0.03), Zone::Tempo => (TEMPO, 1.0 / 280.0), Zone::Panneau(Panneau::Tonalite) => (TONALITE, 1.0 / 23.0), Zone::Feuille(i) => (FEUILLES[i], if LISTE[FEUILLES[i]].pas > 0 { valeur(FEUILLES[i], 1) } else { 0.03 }), Zone::Noeud(j) => (NOEUDS[j], 0.03), _ => return o };
                if self.occupe() { return o; }
                let ici = self.roule.filter(|r| r.0 == p && self.temps - r.2 < 0.3).map_or(commun.p.lit(p), |r| r.1);
                let v = (ici + d * pas).clamp(0.0, 1.0);
                self.roule = Some((p, v, self.temps));
                if p != VOLUME { self.retiens_molette(commun); }
                regle(p, if p == TEMPO { rond(v) } else { v }, &mut o);
            }
            Souris::Sort => if !self.occupe() { self.dessus = Zone::Rien; self.souris = [-1.0; 2] },
        }
        o
    }

    fn chaud(&self, z: Zone) -> f32 { self.chauds.iter().find(|c| c.0 == z).map_or(0.0, |c| c.1) }

    fn avance(&mut self, dt: f32, commun: &Commun, etat: &Etat) {
        self.temps += dt;
        if !self.occupe() { self.conclut(commun); }
        if self.morceau != etat.source { self.morceau = etat.source.clone(); }
        self.apprend = etat.apprend;
        let vers = |a: &mut f32, b: f32, t: f32| *a += (b - *a) * (1.0 - (-dt / t).exp());
        for i in 0..N {
            let (v, avant) = (commun.p.lit(i), self.vus[i]);
            vers(&mut self.vus[i], v, 0.055);
            let bouge = ((self.vus[i] - avant).abs() / dt.max(1e-3)).min(3.0) / 3.0;
            self.tremble[i] = (self.tremble[i] * (-dt / 0.30).exp()).max(bouge);
        }
        let d = self.dessus;
        if !self.chauds.iter().any(|c| c.0 == d) { self.chauds.push((d, 0.0)); }
        for c in &mut self.chauds { vers(&mut c.1, (c.0 == d) as u8 as f32, 0.07); }
        self.chauds.retain(|c| c.1 > 0.01 || c.0 == d);
        let lieu = commun.p.cran(LIEU);
        let mut y = 0.0;
        for i in 0..8 {
            vers(&mut self.choisi[i], (i == lieu) as u8 as f32, 0.12);
            if i == lieu { y += 26.0; }
            vers(&mut self.lignes[i], y, 0.12);
            y += if i == lieu { 88.0 } else { 37.0 };
        }
        vers(&mut self.fond, (self.panneau != Panneau::Aucun) as u8 as f32, 0.09);
        if self.panneau != Panneau::Aucun { self.dernier = self.panneau; }
        self.liste_vu = if self.panneau == Panneau::Sons { (self.liste_vu + dt / 0.55).min(1.0) } else { (self.liste_vu - dt / 0.22).max(0.0) };
        let retouche = self.son_ici(commun).1;
        vers(&mut self.retouche, retouche as u8 as f32, 0.12);
        for (k, v) in self.familles.iter_mut().enumerate() { vers(v, if self.famille.is_none_or(|f| f == k) { 1.0 } else { 0.0 }, 0.10); }
        if let Some(a) = &mut self.avis { a.1 -= dt; if a.1 <= 0.0 { self.avis = None; } }
        let dit = if self.ecrit() { if etat.fr { "Écris son nom, puis appuie sur Entrée" } else { "Type its name, then press Enter" } }
            else { etat.message.as_deref().or(self.avis.map(|a| a.0)).or_else(|| aide(self.dessus, self.panneau, commun, etat)).unwrap_or("") };
        if dit != self.dit { self.dit_vu -= dt / 0.08; if self.dit_vu <= 0.0 { self.dit = dit.into(); } } else { vers(&mut self.dit_vu, 1.0, 0.10); }
        self.dit_vu = self.dit_vu.max(0.0);
        if std::mem::take(&mut self.neuve) { self.vus = std::array::from_fn(|i| commun.p.lit(i)); self.tremble = [0.0; N]; self.avance(5.0, commun, etat); }
    }

    /// Dessine tout. `l` × `h` : taille en pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn dessine(&mut self, gpu: &mut dyn Gpu, lettres: &mut Lettres, scene: &mut Scene, commun: &Commun, etat: &Etat, l: f32, h: f32, dt: f32) -> Vec<Forme> {
        self.avance(dt, commun, etat);
        let e = (l / 1600.0).min(h / 900.0).max(0.45);
        self.e = e;
        (self.fr, self.app, self.tempo) = (etat.fr, etat.app, etat.tempo);
        self.zones.clear();
        let (vl, vh, fr) = (l / e, h / e, etat.fr);
        let dit = |en: &'static str, f: &'static str| if fr { f } else { en };
        (scene.ombre, scene.bas) = ([0.34, 376.0 / vl, 0.40, 0.86], if etat.app { 424.0 } else { 328.0 } / vh);
        let mut p = Pinceau { gpu, lettres, f: Vec::with_capacity(1200), e };
        let fond = self.fond;
        let vif = 1.0 - fond * 0.85;
        // devant la branche et la liste des sons, le clavier reste là : on joue en cherchant
        let sculpte = matches!(self.dernier, Panneau::Branche | Panneau::Sons) && (fond > 0.01 || self.branche.la());

        // le paysage, puis les gouttes tombées sur l'objectif, qui s'effacent devant les mots
        p.forme(10.0, [vl * 0.5, vh * 0.5, vl * 0.5, vh * 0.5], 0.0, [0.0; 4], [0.0; 4], [0.0; 4]);
        p.f.extend(scene.sur_objectif(l, h).into_iter().map(|mut f| {
            let (x, y) = (f.r[0] / e, f.r[1] / e);
            let loin = (240.0f32 - x).min(560.0 - y).max((x - vl + 400.0).min(460.0 - y)).max((x - vl + 510.0).min(110.0 - y));
            f.b[3] *= (1.0 - loin / 30.0).clamp(0.0, 1.0);
            f
        }));
        if let Some(i) = &etat.pose { self.installeur(&mut p, scene, i, fr, vl, vh, dt); return p.f; }

        self.brins(&mut p, scene, vl, vh, vif);
        if !sculpte { self.clavier(&mut p, scene, commun, etat, vl, vh); }

        // à gauche : le nom, puis les lieux
        p.texte(Police::Marque, 37.0, MARGE, 70.0, Cale::Gauche, voile(CLAIR, vif), "Peace Melody");
        for i in 0..8 {
            let (y, s, c) = (158.0 + self.lignes[i], self.choisi[i], self.chaud(Zone::Lieu(i)));
            let nom = texte(LIEU, valeur(LIEU, i), fr);
            p.texte(Police::Titre, 28.0, MARGE + 7.0 * c, y, Cale::Gauche, voile(CLAIR, (0.80 + 0.20 * c) * (1.0 - s * 1.6).max(0.0) * vif), &nom);
            let lg = p.texte(Police::Titre, 66.0, MARGE - 3.0 - 12.0 * (1.0 - s), y + 14.0, Cale::Gauche, voile(CLAIR, (s * 1.6 - 0.6).max(0.0) * vif), &nom);
            let z = if s > 0.5 { [MARGE - 12.0, y - 40.0, MARGE + lg + 10.0, y + 20.0] } else { [MARGE - 12.0, y - 26.0, MARGE + 190.0, y + 11.0] };
            self.zone(Zone::Lieu(i), z);
            if s > 0.5 { self.nom_du_son(&mut p, commun, i, y + 44.0, (s * 2.0 - 1.0) * vif, commun.p.cran(LIEU) == i); }
        }

        scene.barre = self.droite(&mut p, commun, etat, vl, vif) / vl;

        if sculpte {
            // derrière une liste, il fait plus sombre que derrière la branche
            let k = 1.0 - 0.32 * self.liste_vu;
            p.forme(9.0, [vl * 0.5, vh * 0.5, vl * 0.5, vh * 0.5], 0.0, [0.60 * k, 0.62 * k, 0.56 * k, fond], [1.0, 0.0, 0.0, 0.0], [0.0; 4]);
            if self.panneau != Panneau::Aucun { self.zones.clear(); }
            if self.dernier == Panneau::Branche || self.branche.la() { self.rameau(&mut p, scene, commun, etat, vl, vh, fond, dt); }
            if self.liste_vu > 0.0 { self.liste(&mut p, commun, etat, vl, vh, fond.min(self.liste_vu * 2.5)); }
            self.clavier(&mut p, scene, commun, etat, vl, vh);
        }

        // une seule ligne d'aide, toujours au même endroit
        let dit_ici = std::mem::take(&mut self.dit);
        p.texte(Police::Texte, 21.0, vl * 0.5, vh - CLAVIER - 15.0, Cale::Centre, voile(CLAIR, 0.92 * self.dit_vu * if sculpte { 1.0 } else { vif }), &dit_ici);
        self.dit = dit_ici;

        if fond > 0.01 && !sculpte {
            // le reste s'en va dans le flou, comme quand l'appareil fait le point plus près
            p.forme(9.0, [vl * 0.5, vh * 0.5, vl * 0.5, vh * 0.5], 0.0, [0.42, 0.45, 0.40, fond], [0.0; 4], [0.0; 4]);
            if self.panneau != Panneau::Aucun { self.zones.clear(); self.zone(Zone::Ferme, [0.0, 0.0, vl, vh]); }
            self.panneau(&mut p, commun, etat, vl, vh, fond);
            let a = fond * (0.75 + 0.25 * self.chaud(Zone::Ferme));
            if self.panneau != Panneau::Aucun { p.texte(Police::Titre, 28.0, vl * 0.5, vh - 60.0, Cale::Centre, voile(CLAIR, a), dit("Back to the forest", "Retour à la forêt")); }
        }
        p.f
    }

    fn zone(&mut self, z: Zone, r: [f32; 4]) { self.zones.push((z, r.map(|v| v * self.e))); }

    fn brins(&mut self, p: &mut Pinceau, scene: &Scene, vl: f32, vh: f32, vif: f32) {
        let base = vh - CLAVIER - 72.0;
        let bouge = vent(scene, self.temps);
        let gauche = vl * 0.5 - PAS * 4.0;
        p.halo(vl * 0.5, base - 20.0, PAS * 6.0, 210.0, 0.42);
        // au pied de l'herbe il fait plus sombre : les noms se lisent
        p.forme(1.0, [vl * 0.5, base + 38.0, PAS * 5.4, 62.0], 0.0, [0.0, 0.02, 0.0, 0.40 * vif], [30.0 * p.e, 0.0, 34.0 * p.e, 0.0], [0.0; 4]);
        p.herbe(gauche - 90.0, PAS * 8.0 + 180.0, base, 84, 126.0, &bouge, 0.80 * vif, None);
        for i in 0..9 {
            let (x, v, c) = (gauche + PAS * i as f32, self.vus[BRINS[i]], self.chaud(Zone::Brin(i)));
            let tenu = matches!(self.tient, Tient::Glisse { p, .. } if p == BRINS[i]);
            let c = if tenu { 1.0 } else { c };
            // la nature coupée, ses quatre brins se couchent
            let dort = if i < 5 { 0.0 } else { 1.0 - self.vus[NATURE] };
            let vif = vif * (1.0 - 0.52 * dort);
            let (hb, courbe) = (HAUTEURS[i] * (1.0 - 0.16 * dort), COURBES[i] * (1.0 + 1.5 * dort) + bouge(i as f32 + 0.3) * (1.0 - 0.6 * c) * (1.0 - 0.7 * dort));
            let large = 9.0;
            p.brin(x, base, hb, 0.0, courbe, large, haut_goutte(v), c, vif);
            let q = haut_goutte(v);
            let gx = x + courbe * q * q + (q * 5.0 + x * 1.7).sin() * large * 0.25;
            let gy = base - q * hb;
            p.goutte(gx, gy, 17.5 + 2.5 * c, c, self.tremble[BRINS[i]], vif);
            let nom = if self.fr { LISTE[BRINS[i]].fr } else { LISTE[BRINS[i]].en };
            p.texte(Police::Texte, 22.0, x, base + 28.0, Cale::Centre, voile(CLAIR, (0.94 + 0.06 * c) * vif), nom);
            if c > 0.02 {
                // à côté de la goutte : là où on regarde
                p.halo(gx + 48.0, gy, 58.0, 30.0, 0.62 * c * vif);
                p.texte(Police::Texte, 23.0, gx + 27.0, gy + 8.0, Cale::Gauche, voile(CLAIR, c * vif), &texte(BRINS[i], self.vus[BRINS[i]], false).replace(' ', ""));
            }
            self.zone(Zone::Brin(i), [x - PAS * 0.5, base - hb - 26.0, x + PAS * 0.5, base]);
        }
        let (x, c, oui) = (gauche + PAS * 8.0 + 74.0, self.chaud(Zone::Nature), self.vus[NATURE] > 0.5);
        let nom = match (oui, self.fr) { (true, false) => "Mute nature", (true, true) => "Couper la nature", (false, false) => "Bring nature back", (false, true) => "Remettre la nature" };
        let lg = p.texte(Police::Titre, 25.0, x + 4.0 * c, base + 28.0, Cale::Gauche, voile(if oui { CLAIR } else { VERT }, (0.88 + 0.12 * c) * vif), nom);
        self.zone(Zone::Nature, [x - 12.0, base, x + lg + 14.0, base + 42.0]);
    }

    /// Rend là où commencent les boutons du haut.
    fn droite(&mut self, p: &mut Pinceau, commun: &Commun, etat: &Etat, vl: f32, vif: f32) -> f32 {
        let fr = etat.fr;
        let dit = |en: &'static str, f: &'static str| if fr { f } else { en };
        // en haut : ce qu'on fait
        let temps = etat.prise.map(|s| format!("{}:{:02}", s as u32 / 60, s as u32 % 60));
        let mut boutons: Vec<(Zone, &str, u8)> = vec![(Zone::Panneau(Panneau::Reglages), dit("Settings", "Réglages"), 0)];
        if etat.app {
            boutons.push((Zone::Panneau(Panneau::Export), dit("Export", "Exporter"), 3));
            boutons.push((Zone::Fait(Fait::Enregistre), temps.as_deref().unwrap_or(dit("Record", "Enregistrer")), 2));
        }
        boutons.push((Zone::Fait(Fait::Ecoute), if etat.joue { "Stop" } else { dit("Listen", "Écouter") }, 1));
        boutons.push((Zone::Panneau(Panneau::Branche), dit("Sculpt", "Sculpter"), 4));
        boutons.push((Zone::Panneau(Panneau::Sons), dit("Sounds", "Sons"), 5));
        let bord = self.barre(p, etat, boutons, vl, vif);
        // dessous : d'où vient le morceau
        if etat.app {
            let c = self.chaud(Zone::Fait(Fait::Ouvre));
            let nom = dit("Open a MIDI file", "Ouvrir un fichier MIDI");
            let lg = p.texte(Police::Texte, 20.0, vl - MARGE, 108.0, Cale::Droite, voile(CLAIR, (0.86 + 0.14 * c) * vif), nom);
            self.zone(Zone::Fait(Fait::Ouvre), [vl - MARGE - lg - 8.0, 90.0, vl - MARGE + 12.0, 116.0]);
            if let Some(s) = &etat.source {
                let c = self.chaud(Zone::Fait(Fait::Oublie));
                let droite = vl - MARGE - lg - 26.0;
                let lg = p.texte(Police::Texte, 20.0, droite, 108.0, Cale::Droite, voile(VERT, (0.86 + 0.14 * c) * vif), &format!("{s}  ×"));
                self.zone(Zone::Fait(Fait::Oublie), [droite - lg - 8.0, 90.0, droite + 8.0, 116.0]);
            }
        }

        // comme un générique : les noms à gauche de l'axe, les choix à droite
        let axe = vl - MARGE - 232.0;
        let mut y = 172.0;
        let nom = |p: &mut Pinceau, y: f32, s: &str| p.texte(Police::Texte, 20.0, axe - 20.0, y, Cale::Droite, voile(CLAIR, 0.88 * vif), s);
        for q in [ACCORDS, ARPEGE] {
            nom(p, y, if fr { LISTE[q].fr } else { LISTE[q].en });
            let mut x = axe;
            for k in 0..=LISTE[q].pas as usize {
                let (z, s) = (Zone::Choix(q, k), texte(q, valeur(q, k), fr));
                let (c, oui) = (self.chaud(z), commun.p.cran(q) == k);
                let lg = p.texte(Police::Titre, 25.0, x, y, Cale::Gauche, voile(if oui { VERT } else { CLAIR }, if oui { 1.0 } else { 0.80 + 0.20 * c } * vif), &s);
                if oui { p.brin(x - 3.0, y + 10.0, lg + 8.0, std::f32::consts::FRAC_PI_2, -3.0, 1.9, 1.0, 0.0, vif); }
                self.zone(z, [x - 7.0, y - 24.0, x + lg + 7.0, y + 14.0]);
                x += lg + if q == ACCORDS { 20.0 } else { 15.0 };
            }
            y += 48.0;
        }
        nom(p, y, if fr { LISTE[TONALITE].fr } else { LISTE[TONALITE].en });
        let z = Zone::Panneau(Panneau::Tonalite);
        let c = self.chaud(z);
        let lg = p.texte(Police::Titre, 25.0, axe, y, Cale::Gauche, voile(CLAIR, (0.88 + 0.12 * c) * vif), &texte(TONALITE, commun.p.lit(TONALITE), fr));
        self.zone(z, [axe - 7.0, y - 26.0, axe + lg.max(90.0) + 10.0, y + 14.0]);
        y += 48.0;
        if etat.app {
            nom(p, y, "Tempo");
            let c = if matches!(self.tient, Tient::Glisse { p: TEMPO, .. }) { 1.0 } else { self.chaud(Zone::Tempo) };
            let lg = p.texte(Police::Titre, 25.0, axe, y, Cale::Gauche, voile(CLAIR, (0.88 + 0.12 * c) * vif), &texte(TEMPO, commun.p.lit(TEMPO), fr));
            // un point qui bat la mesure
            let b = scene_bat(commun);
            p.forme(8.0, [axe + lg + 20.0, y - 7.0, 13.0, 13.0], 0.0, [VERT[0], VERT[1], VERT[2], (0.25 + 0.75 * b) * vif], [0.0, 0.0, 0.0, 0.0], [0.0; 4]);
            self.zone(Zone::Tempo, [axe - 7.0, y - 26.0, axe + lg + 34.0, y + 14.0]);
            y += 48.0;
        }
        nom(p, y, "Volume");
        let (v, tenu) = (self.vus[VOLUME], matches!(self.tient, Tient::Glisse { p: VOLUME, .. }));
        let c = if tenu { 1.0 } else { self.chaud(Zone::Volume) };
        let (lg, q) = (216.0, haut_goutte(v));
        p.brin(axe, y - 3.0, lg, std::f32::consts::FRAC_PI_2, -13.0, 4.8, q, c, vif);
        p.goutte(axe + q * lg, y - 3.0 - 13.0 * q * q, 10.5 + 1.5 * c, c, self.tremble[VOLUME], vif);
        if c > 0.02 {
            p.halo(axe + q * lg, y - 28.0 - 13.0 * q * q, 50.0, 26.0, 0.55 * c * vif);
            p.texte(Police::Texte, 20.0, axe + q * lg, y - 22.0 - 13.0 * q * q, Cale::Centre, voile(CLAIR, c * vif), &texte(VOLUME, v, false).replace(' ', ""));
        }
        self.zone(Zone::Volume, [axe, y - 34.0, axe + lg, y + 16.0]);
        y += 48.0;
        if etat.app {
            nom(p, y, "MIDI");
            let s = match (&etat.clavier, etat.midi.len()) { (Some(s), _) => s.clone(), (_, 0) if etat.pris.is_some() => dit("Used by another app", "Pris par un autre logiciel").to_string(), (_, 0) => dit("Plug in a keyboard", "Branche un clavier").to_string(), (_, 1) => etat.midi[0].clone(), (_, n) => format!("{n} {}", dit("inputs ready", "entrées prêtes")) };
            let mut s = s;
            while largeur(Police::Texte, 20.0, &s) > 226.0 { s.pop(); if !s.ends_with('…') { s.pop(); s.push('…'); } }
            p.texte(Police::Texte, 20.0, axe, y, Cale::Gauche, voile(if etat.midi.is_empty() { CLAIR } else { VERT }, if etat.midi.is_empty() { 0.86 } else { 1.0 } * vif), &s);
        }
        bord
    }

    /// Les boutons du haut, de droite à gauche. Signe : 1 écouter, 2 enregistrer, 3 exporter, 4 sculpter, 5 les sons. Rend leur bord gauche.
    fn barre(&mut self, p: &mut Pinceau, etat: &Etat, boutons: Vec<(Zone, &str, u8)>, vl: f32, vif: f32) -> f32 {
        let mut x = vl - MARGE;
        let fait = if let Travail::EnCours(v) = etat.travail { Some((v, format!("{} %", (v * 100.0) as u32))) } else { None };
        for (z, nom, signe) in boutons {
            let c = self.chaud(z);
            let droite = x;
            let actif = (signe == 1 && etat.joue) || (signe == 2 && etat.prise.is_some());
            let lg = if signe == 3 && let Some((v, s)) = &fait {
                // un export se fait : il avance ici, à la place du mot, et rien d'autre ne bouge
                let lg = largeur(Police::Titre, 28.0 * p.e, nom) / p.e;
                p.texte(Police::Titre, 28.0, x - lg * 0.5, 70.0, Cale::Centre, voile(VERT, vif), s);
                p.brin(x - lg, 86.0, lg, std::f32::consts::FRAC_PI_2, -4.0, 2.6, *v, 0.0, vif);
                lg
            } else {
                p.texte(Police::Titre, 28.0, x, 70.0, Cale::Droite, voile(if actif { VERT } else { CLAIR }, if actif { 1.0 } else { 0.84 + 0.16 * c } * vif), nom)
            };
            x -= lg;
            let (sx, sy, b) = (x - 16.0, 61.0, voile(if actif { VERT } else { CLAIR }, vif));
            match signe {
                1 if etat.joue => p.forme(1.0, [sx, sy, 7.0, 7.0], 0.0, b, [1.5 * p.e, 0.0, 0.0, 0.0], [0.0; 4]),
                1 => p.forme(7.0, [sx, sy, 10.0, 10.0], 0.0, b, [0.0; 4], [0.0; 4]),
                2 => { let k = if actif { 0.65 + 0.35 * (self.temps * 5.0).sin() } else { 1.0 }; p.forme(1.0, [sx, sy, 8.0, 8.0], 0.0, [1.0, 0.36, 0.26, vif * k], [7.0 * p.e, 0.0, 0.0, 0.0], [0.0; 4]) }
                4 => p.feuille(12.0, [sx - 9.0, sy + 13.0], 38.0 + 5.0 * c, 0.62 + 0.10 * c + 0.05 * (self.temps * 1.3).sin(), 1.0, vif, [0.0, 1.0, 0.0, 1.0], [c, 0.0, 0.0, 0.0]),
                5 => p.goutte(sx - 1.0, sy - 1.0, 10.0 + 1.5 * c, c, 0.0, vif),
                _ => {}
            }
            if matches!(signe, 1 | 2 | 4 | 5) { x -= 28.0; }
            self.zone(z, [x - 12.0, 36.0, droite + 12.0, 88.0]);
            x -= 40.0;
        }
        x + 40.0
    }

    fn clavier(&mut self, p: &mut Pinceau, scene: &Scene, commun: &Commun, etat: &Etat, vl: f32, vh: f32) {
        let (e, l) = (p.e, vl / 36.0);
        let haut = vh - CLAVIER;
        p.forme(1.0, [vl * 0.5, haut + 8.0, vl * 0.5 + 60.0, 34.0], 0.0, [0.0, 0.015, 0.0, 0.75], [0.0, 0.0, 26.0 * e, 0.0], [0.0; 4]);
        p.forme(1.0, [vl * 0.5, haut + CLAVIER * 0.5, vl * 0.5 + 9.0, CLAVIER * 0.5 + 6.0], 0.0, [0.035, 0.040, 0.030, 1.0], [0.0; 4], [0.0; 4]);
        let c = scene.note();
        for noires in [false, true] {
            for t in GRAVE..=AIGU {
                if noire(t) != noires { continue; }
                let en = scene.touches[t as usize].min(1.0);
                let tenue = commun.touches[t as usize].load(std::sync::atomic::Ordering::Relaxed) > 0;
                let bas = if tenue { 1.0 } else { (en * 0.6).min(1.0) };
                let en = if tenue { en.max(0.72) } else { en };
                let (x, y, dl, dh) = if noires { (rang(t) * l, haut + 46.0, l * 0.29, 46.0) } else { ((rang(t) + 0.5) * l, haut + CLAVIER * 0.5, l * 0.5, CLAVIER * 0.5) };
                let ch = self.chaud(Zone::Touche(t)) * 0.10;
                p.forme(if noires { 5.0 } else { 4.0 }, [x, y, dl, dh], 0.0, [0.0, 0.0, 0.0, 1.0], [bas, (en + ch).min(1.0), t as f32 * 0.137, 0.0], [c[0], c[1], c[2], 0.0]);
                self.zone(Zone::Touche(t), [x - dl, y - dh, x + dl, y + dh]);
            }
        }
        // les lettres du clavier de l'ordinateur
        if etat.app && matches!(self.panneau, Panneau::Aucun | Panneau::Branche | Panneau::Sons) {
            for (k, s) in etat.lettres.iter().enumerate() {
                let t = self.octave + k as u8;
                if !(GRAVE..=AIGU).contains(&t) || *s == ' ' { continue; }
                let s = s.to_string();
                let en = scene.touches[t as usize].min(1.0);
                let (x, y, c) = if noire(t) { (rang(t) * l, haut + 74.0, voile(CLAIR, 0.85)) } else { ((rang(t) + 0.5) * l, vh - 17.0, [0.05, 0.07, 0.04, 0.92 + 0.08 * en]) };
                p.lettres.ecrit(&mut *p.gpu, &mut p.f, Police::Texte, 18.0 * e, x * e, y * e, Cale::Centre, c, &s);
            }
        }
    }

    fn panneau(&mut self, p: &mut Pinceau, commun: &Commun, etat: &Etat, vl: f32, vh: f32, a: f32) {
        let fr = etat.fr;
        let dit = |en: &'static str, f: &'static str| if fr { f } else { en };
        let (cx, haut) = (vl * 0.5, (vh * 0.5 - 300.0).max(90.0));
        let titre = |p: &mut Pinceau, s: &str| { p.texte(Police::Titre, 72.0, cx, haut + 40.0, Cale::Centre, voile(CLAIR, a), s); };
        match self.dernier {
            Panneau::Tonalite => {
                titre(p, dit("Key", "Tonalité"));
                for k in 0..24 {
                    let (x, y) = (cx + if k % 2 == 0 { -150.0 } else { 150.0 }, haut + 112.0 + (k / 2) as f32 * 39.0);
                    let z = Zone::Choix(TONALITE, k);
                    let (oui, c) = (commun.p.cran(TONALITE) == k, self.chaud(z));
                    p.texte(Police::Titre, 30.0, x, y, Cale::Centre, voile(if oui { VERT } else { CLAIR }, a * if oui { 1.0 } else { 0.74 + 0.26 * c }), &texte(TONALITE, valeur(TONALITE, k), fr));
                    if self.panneau == Panneau::Tonalite { self.zone(z, [x - 120.0, y - 28.0, x + 120.0, y + 11.0]); }
                }
            }
            Panneau::Reglages => {
                titre(p, dit("Settings", "Réglages"));
                let axe = cx - 90.0;
                let mut y = haut + 130.0;
                // beaucoup de claviers et de sorties : les lignes se serrent, pour finir au-dessus du retour à la forêt
                let k = if etat.app { ((vh - 110.0 - y) /(40.0 * (6 + etat.sorties.len().min(7) + etat.midi.len().min(4)) as f32 + 60.0)).min(1.0) } else { 1.0 };
                let mut groupe = |ui: &mut Ui, nom: &str, lignes: Vec<(Option<Fait>, String, bool)>| {
                    p.texte(Police::Texte, 22.0 * k, axe - 26.0, y, Cale::Droite, voile(CLAIR, a * 0.72), nom);
                    for (f, s, oui) in lignes {
                        let c = f.map_or(0.0, |f| ui.chaud(Zone::Fait(f)));
                        let lg = p.texte(Police::Titre, 30.0 * k, axe, y, Cale::Gauche, voile(if oui { VERT } else { CLAIR }, a * if oui { 1.0 } else { 0.74 + 0.26 * c }), &s);
                        if let Some(f) = f && ui.panneau == Panneau::Reglages { ui.zone(Zone::Fait(f), [axe - 12.0, y - 28.0 * k, axe + lg + 12.0, y + 11.0 * k]); }
                        y += 40.0 * k;
                    }
                    y += 20.0 * k;
                };
                if etat.app {
                    groupe(self, dit("Sound output", "Sortie du son"), etat.sorties.iter().enumerate().take(7).map(|(k, s)| (Some(Fait::Sortie(k)), s.clone(), k == etat.sortie)).collect());
                    let mut m: Vec<_> = etat.midi.iter().take(4).map(|s| (None, s.clone(), true)).collect();
                    if let Some(s) = &etat.pris { m.push((None, format!("{s}{}", dit(": used by another app", " : pris par un autre logiciel")), false)); }
                    if m.is_empty() { m.push((None, dit("Plug in a keyboard, it works right away", "Branche un clavier, il marche tout de suite").to_string(), false)); }
                    // sur Windows 10, un clavier ne parle qu'à un logiciel à la fois
                    if cfg!(windows) && !etat.midi.is_empty() { m.push((None, dit("Silent in FL Studio? Close this app first", "Muet dans FL Studio ? Ferme d'abord cette app").to_string(), false)); }
                    m.push((None, dit("Right-click a blade of grass to link it to a knob", "Clic droit sur un brin d'herbe : lie-le à un bouton du clavier").to_string(), false));
                    groupe(self, "MIDI", m);
                }
                groupe(self, dit("Language", "Langue"), vec![(Some(Fait::Langue(false)), "English".into(), !fr), (Some(Fait::Langue(true)), "Français".into(), fr)]);
                groupe(self, "Version", vec![(None, format!("Peace Melody {}, Pure Art Maker", env!("CARGO_PKG_VERSION")), false), (Some(Fait::Licences), dit("Licenses", "Licences").into(), false)]);
            }
            _ => {
                titre(p, dit("Export", "Exporter"));
                let quoi = match &etat.source { Some(s) => s.clone(), None => { let n = texte(LIEU, commun.p.lit(LIEU), fr); if fr { format!("Le morceau « {n} »") } else { format!("The {n} piece") } } };
                p.texte(Police::Texte, 23.0, cx, haut + 80.0, Cale::Centre, voile(VERT, a), &quoi);
                let mut y = haut + 160.0;
                match &etat.travail {
                    Travail::EnCours(v) => {
                        p.texte(Police::Titre, 40.0, cx, y + 60.0, Cale::Centre, voile(CLAIR, a), &format!("{} %", (v * 100.0) as u32));
                        p.brin(cx - 300.0, y + 130.0, 600.0, std::f32::consts::FRAC_PI_2, -26.0, 9.0, *v, 0.0, a);
                        p.goutte(cx - 300.0 + 600.0 * v, y + 130.0 - 26.0 * v * v, 17.0, 0.0, 0.1, a);
                        let z = Zone::Fait(Fait::Annule);
                        let lg = p.texte(Police::Titre, 28.0, cx, y + 210.0, Cale::Centre, voile(CLAIR, a * (0.78 + 0.22 * self.chaud(z))), dit("Cancel", "Annuler"));
                        self.zone(z, [cx - lg * 0.5 - 16.0, y + 180.0, cx + lg * 0.5 + 16.0, y + 224.0]);
                        return;
                    }
                    Travail::Fini(s) => {
                        p.texte(Police::Texte, 22.0, cx, haut + 520.0, Cale::Centre, voile(CLAIR, a), &format!("{}  {s}", dit("Saved:", "Enregistré :")));
                        let z = Zone::Fait(Fait::Dossier);
                        let lg = p.texte(Police::Titre, 28.0, cx, haut + 556.0, Cale::Centre, voile(VERT, a * (0.86 + 0.14 * self.chaud(z))), dit("Show in folder", "Voir dans le dossier"));
                        if self.panneau == Panneau::Export { self.zone(z, [cx - lg * 0.5 - 16.0, haut + 530.0, cx + lg * 0.5 + 16.0, haut + 568.0]); }
                    }
                    Travail::Rate(s) => { p.texte(Police::Texte, 22.0, cx, haut + 520.0, Cale::Centre, [1.0, 0.72, 0.55, a], s); }
                    Travail::Aucun => {}
                }
                for (f, nom, detail) in [
                    (Format::Paysage, dit("Video 16:9", "Vidéo 16:9"), "YouTube, 1920 × 1080"), (Format::Portrait, dit("Video 9:16", "Vidéo 9:16"), "TikTok, Reels, Shorts, 1080 × 1920"), (Format::Carre, dit("Video 1:1", "Vidéo 1:1"), "Instagram, 1080 × 1080"),
                    (Format::Son, dit("Sound", "Son"), "WAV, 48 kHz, 24 bit"), (Format::Notes, "Notes", dit("MIDI file for your music software", "Fichier MIDI pour ton logiciel de musique")),
                ] {
                    let z = Zone::Fait(Fait::Exporte(f));
                    let c = self.chaud(z);
                    p.texte(Police::Titre, 40.0, cx - 30.0 - 6.0 * c, y, Cale::Droite, voile(CLAIR, a * (0.90 + 0.10 * c)), nom);
                    p.texte(Police::Texte, 22.0, cx + 6.0, y - 2.0, Cale::Gauche, voile(CLAIR, a * (0.68 + 0.32 * c)), detail);
                    if self.panneau == Panneau::Export { self.zone(z, [cx - 300.0, y - 40.0, cx + 400.0, y + 18.0]); }
                    y += 62.0;
                }
                let z = Zone::Fait(Fait::Ailleurs);
                let c = self.chaud(z);
                let mut s = etat.dossier.clone();
                while largeur(Police::Texte, 22.0, &s) > 380.0 { s = s.chars().skip(2).collect(); s.insert(0, '…'); }
                p.texte(Police::Titre, 28.0, cx - 30.0 - 6.0 * c, y, Cale::Droite, voile(CLAIR, a * (0.78 + 0.22 * c)), dit("Save to", "Ranger dans"));
                p.texte(Police::Texte, 22.0, cx + 6.0, y - 1.0, Cale::Gauche, voile(CLAIR, a * (0.68 + 0.32 * c)), &s);
                if self.panneau == Panneau::Export { self.zone(z, [cx - 300.0, y - 28.0, cx + 400.0, y + 14.0]); }
            }
        }
    }
}

/// Un tempo réglé à la main tombe sur un nombre entier.
fn rond(v: f32) -> f32 { tempo(bpm(v).round()) }

fn scene_bat(commun: &Commun) -> f32 {
    let t = f32::from_bits(commun.temps.load(std::sync::atomic::Ordering::Relaxed));
    if commun.niveau(3) > 0.02 { (-t.fract() * 4.0).exp() } else { 0.0 }
}
