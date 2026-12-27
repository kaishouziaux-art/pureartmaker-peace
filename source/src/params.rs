//! Les réglages : une seule liste pour l'app, le plugin, l'automatisation et la sauvegarde.
//! Toutes les valeurs sont entre 0 et 1, comme le veut VST3. `vrai` et `norme` font le passage vers les secondes, les octaves ou les cents.
use crate::son::lieux::LIEUX;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard};

pub struct Param {
    pub cle: &'static str,
    pub en: &'static str,
    pub fr: &'static str,
    /// Pour ceux que chaque lieu règle à sa façon, voir `origine`.
    pub defaut: f32,
    /// Nombre de crans moins un. 0 : continu.
    pub pas: i32,
    /// Commande MIDI : l'hôte ne la montre pas.
    pub cache: bool,
}

pub const LIEU: usize = 0;
pub const LUMIERE: usize = 1;
pub const ECLOSION: usize = 2;
pub const DERIVE: usize = 3;
pub const DISTANCE: usize = 4;
pub const MEMOIRE: usize = 5;
pub const VENT: usize = 6;
pub const EAU: usize = 7;
pub const OISEAUX: usize = 8;
pub const NUIT: usize = 9;
pub const ACCORDS: usize = 10;
pub const ARPEGE: usize = 11;
pub const TONALITE: usize = 12;
pub const VOLUME: usize = 13;
pub const TEMPO: usize = 14;
pub const INFLEXION: usize = 15;
pub const MOLETTE: usize = 16;
pub const PEDALE: usize = 17;
pub const PRESSION: usize = 18;
pub const EXPRESSION: usize = 19;
pub const SILENCE: usize = 20;
// un numéro ne change jamais, les projets s'en servent : la suite vient donc après les commandes MIDI
pub const NATURE: usize = 21;
// la branche : quatre nœuds, huit feuilles pour la matière, huit pour le mouvement
pub const ATTAQUE: usize = 22;
pub const DECLIN: usize = 23;
pub const MAINTIEN: usize = 24;
pub const RELACHE: usize = 25;
pub const CORPS: usize = 26;
pub const SUB: usize = 27;
pub const CLOCHE: usize = 28;
pub const SOUFFLE: usize = 29;
pub const FRAPPE: usize = 30;
pub const ONDE: usize = 31;
pub const ESSAIM: usize = 32;
pub const LARGEUR: usize = 33;
pub const RESONANCE: usize = 34;
pub const BALAYAGE: usize = 35;
pub const DUREE: usize = 36;
pub const VIBRATO: usize = 37;
pub const GLISSE: usize = 38;
pub const CHALEUR: usize = 39;
pub const ECHO: usize = 40;
pub const TEMPS_ECHO: usize = 41;
pub const N: usize = 42;

/// Un vrai réglage, et pas une commande MIDI.
pub fn reglable(i: usize) -> bool { i < INFLEXION || (NATURE..N).contains(&i) }

const fn p(cle: &'static str, en: &'static str, fr: &'static str, defaut: f32, pas: i32, cache: bool) -> Param {
    Param { cle, en, fr, defaut, pas, cache }
}

pub static LISTE: [Param; N] = [
    p("lieu", "Place", "Lieu", 0.0, 7, false),
    p("lumiere", "Light", "Lumière", 0.5, 0, false),
    p("eclosion", "Bloom", "Éclosion", 0.0, 0, false),
    p("derive", "Drift", "Dérive", 0.4, 0, false),
    p("distance", "Distance", "Distance", 0.35, 0, false),
    p("memoire", "Memory", "Mémoire", 0.3, 0, false),
    p("vent", "Wind", "Vent", 0.35, 0, false),
    p("eau", "Water", "Eau", 0.2, 0, false),
    p("oiseaux", "Birds", "Oiseaux", 0.5, 0, false),
    p("nuit", "Night", "Nuit", 0.0, 0, false),
    p("accords", "Chords", "Accords", 0.0, 2, false),
    p("arpege", "Arpeggio", "Arpège", 0.0, 4, false),
    p("tonalite", "Key", "Tonalité", 5.0 / 23.0, 23, false),
    p("volume", "Volume", "Volume", 0.75, 0, false),
    p("tempo", "Tempo", "Tempo", 0.375, 0, true),
    p("inflexion", "Pitch bend", "Molette de hauteur", 0.5, 0, true),
    p("molette", "Mod wheel", "Molette de modulation", 0.0, 0, true),
    p("pedale", "Pedal", "Pédale", 0.0, 0, true),
    p("pression", "Pressure", "Pression", 0.0, 0, true),
    p("expression", "Expression", "Expression", 1.0, 0, true),
    p("silence", "All notes off", "Silence", 0.0, 0, true),
    p("nature", "Nature", "Nature", 1.0, 1, false),
    p("attaque", "Attack", "Attaque", 0.0, 0, false),
    p("declin", "Decay", "Déclin", 0.0, 0, false),
    p("maintien", "Sustain", "Maintien", 0.0, 0, false),
    p("relache", "Release", "Relâche", 0.0, 0, false),
    p("corps", "Body", "Corps", 0.0, 0, false),
    p("sub", "Sub", "Sub", 0.0, 0, false),
    p("cloche", "Bell", "Cloche", 0.0, 0, false),
    p("souffle", "Breath", "Souffle", 0.0, 0, false),
    p("frappe", "Strike", "Frappe", 0.0, 0, false),
    p("onde", "Wave", "Onde", 0.0, 0, false),
    p("voix", "Voices", "Voix", 0.0, 6, false),
    p("largeur", "Width", "Largeur", 0.0, 0, false),
    p("resonance", "Resonance", "Résonance", 0.0, 0, false),
    p("balayage", "Sweep", "Balayage", 0.0, 0, false),
    p("duree", "Sweep time", "Durée balayage", 0.0, 0, false),
    p("vibrato", "Vibrato", "Vibrato", 0.0, 0, false),
    p("glisse", "Glide", "Glissé", 0.0, 0, false),
    p("chaleur", "Warmth", "Chaleur", 0.0, 0, false),
    p("echo", "Echo", "Écho", 0.0, 0, false),
    p("temps_echo", "Echo time", "Temps d'écho", 0.0, 7, false),
];

pub const NOTES: [&str; 12] = ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"];
pub const NOTES_FR: [&str; 12] = ["Do", "Do♯", "Ré", "Mi♭", "Mi", "Fa", "Fa♯", "Sol", "La♭", "La", "Si♭", "Si"];
/// Durées de l'écho, en temps.
pub const ECHOS: [f32; 8] = [0.25, 1.0 / 3.0, 0.5, 2.0 / 3.0, 0.75, 1.0, 1.5, 2.0];

/// Cran d'un réglage à choix.
pub fn cran(i: usize, v: f32) -> usize { (v.clamp(0.0, 1.0) * LISTE[i].pas as f32).round() as usize }
pub fn valeur(i: usize, cran: usize) -> f32 { cran as f32 / LISTE[i].pas.max(1) as f32 }

/// Tempo de l'app, de 20 à 300 battements par minute.
pub fn bpm(v: f32) -> f32 { 20.0 + v.clamp(0.0, 1.0) * 280.0 }
pub fn tempo(bpm: f32) -> f32 { ((bpm - 20.0) / 280.0).clamp(0.0, 1.0) }

/// Tonique (0 à 11) et mode mineur.
pub fn tonalite(v: f32) -> (u8, bool) { let c = cran(TONALITE, v); ((c / 2) as u8, c % 2 == 1) }

fn en_secondes(i: usize) -> bool { matches!(i, ATTAQUE | DECLIN | RELACHE | DUREE | GLISSE) }
/// Bornes des réglages qui avancent par multiplications, comme l'oreille.
fn bornes(i: usize) -> Option<(f32, f32)> {
    Some(match i { ATTAQUE => (0.0015, 6.0), DECLIN => (0.02, 8.0), RELACHE => (0.01, 4.0), DUREE => (0.01, 3.0), GLISSE => (0.01, 0.6), RESONANCE => (0.7, 11.2), _ => return None })
}
/// Le moteur compte en constantes de temps ; on montre le temps qu'on entend, trois fois plus long.
fn entendu(i: usize) -> f32 { if i == ATTAQUE { 1.0 } else { 3.0 } }
/// La valeur dans son unité : secondes, octaves, cents, facteur de résonance. Sinon, telle quelle.
pub fn vrai(i: usize, v: f32) -> f32 {
    if i == GLISSE && v < 0.01 { return 0.0; }
    if let Some((a, b)) = bornes(i) { return a * (b / a).powf(v); }
    match i { BALAYAGE => v * 8.0 - 4.0, VIBRATO => 100.0 * v * v, _ => v }
}
/// Le chemin inverse.
pub fn norme(i: usize, x: f32) -> f32 {
    if i == GLISSE && x <= 0.0 { return 0.0; }
    if let Some((a, b)) = bornes(i) { return ((x / a).max(1.0).ln() / (b / a).ln()).min(1.0); }
    match i { BALAYAGE => (x + 4.0) / 8.0, VIBRATO => (x.max(0.0) / 100.0).sqrt(), _ => x }.clamp(0.0, 1.0)
}

/// Un réglage tel qu'il est au départ dans un lieu : la branche montre les vraies valeurs de l'instrument.
pub fn origine(lieu: usize, i: usize) -> f32 {
    let l = &LIEUX[lieu];
    let t = &l.timbre;
    match i {
        LUMIERE..=NUIT => l.depart[i - LUMIERE],
        ARPEGE => valeur(ARPEGE, l.arpege),
        TEMPO => tempo(l.bpm),
        // l'attaque comprend celle qu'Éclosion donne au départ
        ATTAQUE => norme(i, 0.0015 + 3.0 * l.depart[1].powi(3)),
        DECLIN => norme(i, t.enveloppe.0),
        MAINTIEN => t.enveloppe.1,
        RELACHE => norme(i, t.enveloppe.2),
        CORPS => t.nappe.3,
        SUB => t.grave.1 / t.voyelles(),
        CLOCHE => t.cloche,
        SOUFFLE => (t.souffle.0 / t.souffle_max()).sqrt(),
        FRAPPE => (t.choc.0 / t.choc_max()).sqrt(),
        ONDE => 0.5,
        ESSAIM => valeur(ESSAIM, t.unisson - 1),
        LARGEUR => t.largeur,
        RESONANCE => norme(i, t.filtre.1),
        BALAYAGE => norme(i, t.filtre.2),
        DUREE => norme(i, t.filtre.3),
        VIBRATO => norme(i, t.vibrato.1),
        GLISSE => norme(i, t.glisse),
        ECHO => (l.echo.1 / 0.9).sqrt(),
        TEMPS_ECHO => valeur(TEMPS_ECHO, ECHOS.iter().position(|e| *e == l.echo.0).unwrap_or(4)),
        _ => LISTE[i].defaut,
    }
}

/// Un nombre comme on l'écrit : une virgule en français.
fn nombre(x: f32, decimales: usize, fr: bool) -> String { let s = format!("{x:.decimales$}"); if fr { s.replace('.', ",") } else { s } }

/// Ce que l'hôte et l'écran affichent.
pub fn texte(i: usize, v: f32, fr: bool) -> String {
    let c = cran(i, v);
    let non = if fr { "Non" } else { "Off" };
    match i {
        LIEU => { let n = LIEUX[c].nom; (if fr { n.1 } else { n.0 }).into() }
        ACCORDS => (if fr { ["Non", "Accords", "Rêveurs"] } else { ["Off", "Chords", "Dreamy"] })[c].into(),
        ARPEGE => [non, "1/4", "1/8", "1/8T", "1/16"][c].into(),
        NATURE => [non, if fr { "Oui" } else { "On" }][c].into(),
        TEMPS_ECHO => ["1/16", "1/8T", "1/8", "1/4T", "1/8.", "1/4", "1/4.", "1/2"][c].into(),
        ESSAIM => (c + 1).to_string(),
        TONALITE => {
            let (t, m) = tonalite(v);
            let t = t as usize;
            if fr { format!("{} {}", NOTES_FR[t], if m { "mineur" } else { "majeur" }) } else { format!("{} {}", NOTES[t], if m { "minor" } else { "major" }) }
        }
        TEMPO => format!("{} BPM", (bpm(v) * 10.0).round() / 10.0),
        INFLEXION => format!("{:+.2}", v * 4.0 - 2.0),
        BALAYAGE => { let x = (vrai(i, v) * 10.0).round() / 10.0; format!("{}{} oct", if x > 0.0 { "+" } else { "" }, nombre(x + 0.0, if x == 0.0 { 0 } else { 1 }, fr)) }
        VIBRATO => { let x = vrai(i, v); format!("{} cents", nombre(x, (x > 0.05 && x < 9.95) as usize, fr)) }
        _ if en_secondes(i) => match vrai(i, v) * entendu(i) {
            0.0 => non.into(),
            s if s < 0.9995 => format!("{} ms", nombre(s * 1000.0, (s < 0.00995) as usize, fr)),
            s => format!("{} s", nombre(s, 1, fr)),
        },
        _ => format!("{} %", (v * 100.0).round()),
    }
}

/// L'inverse, pour les hôtes où l'on tape une valeur, et pour les sons tout prêts.
pub fn depuis_texte(i: usize, t: &str) -> Option<f32> {
    let t = t.trim().to_lowercase();
    if LISTE[i].pas > 0 {
        let egal = |c: usize, fr: bool| texte(i, valeur(i, c), fr).to_lowercase() == t;
        return (0..=LISTE[i].pas as usize).find(|&c| egal(c, false) || egal(c, true)).map(|c| valeur(i, c));
    }
    if i == GLISSE && ["off", "non"].contains(&t.as_str()) { return Some(0.0); }
    let n: f32 = t.trim_end_matches(|c: char| !c.is_ascii_digit()).replace(',', ".").trim().parse().ok()?;
    n.is_finite().then(|| match i {
        TEMPO => tempo(n),
        INFLEXION => (n + 2.0) / 4.0,
        BALAYAGE | VIBRATO => norme(i, n),
        _ if en_secondes(i) => norme(i, if t.ends_with('s') && !t.ends_with("ms") { n } else { n / 1000.0 } / entendu(i)),
        _ => n / 100.0,
    }.clamp(0.0, 1.0))
}

/// Ce que chaque lieu retient : ses neuf brins d'herbe, son arpège, son tempo, puis toute la branche.
const NB: usize = 11 + N - ATTAQUE;
const RETENUS: [usize; NB] = {
    let (debut, mut r, mut k) = ([LUMIERE, ECLOSION, DERIVE, DISTANCE, MEMOIRE, VENT, EAU, OISEAUX, NUIT, ARPEGE, TEMPO], [0; NB], 0);
    while k < NB { r[k] = if k < 11 { debut[k] } else { ATTAQUE + k - 11 }; k += 1; }
    r
};
type Retenu = [f32; NB];
fn retenu(lieu: usize) -> Retenu { RETENUS.map(|i| origine(lieu, i)) }

/// Valeurs partagées entre le son, l'image et l'hôte.
pub struct Valeurs {
    v: [AtomicU32; N],
    /// Le son n'y touche que si l'hôte change de lieu, et n'attend jamais.
    lieux: Mutex<[Retenu; 8]>,
    /// Le son choisi dans chaque lieu, par son nom anglais. Vide : celui du lieu.
    noms: Mutex<[String; 8]>,
    /// Le lieu à qui sont les réglages du moment : l'hôte peut changer de lieu sans eux.
    ici: AtomicUsize,
    /// Un bit par réglage que l'hôte mène lui-même. Il ne redit pas une courbe plate : un lieu qui arrive n'y touche pas.
    pub pilote: AtomicU64,
}

impl Default for Valeurs {
    fn default() -> Valeurs { Valeurs { v: std::array::from_fn(|i| AtomicU32::new(origine(0, i).to_bits())), lieux: Mutex::new(std::array::from_fn(retenu)), noms: Default::default(), ici: AtomicUsize::new(0), pilote: AtomicU64::new(0) } }
}

impl Valeurs {
    pub fn lit(&self, i: usize) -> f32 { f32::from_bits(self.v[i].load(Relaxed)) }
    pub fn ecrit(&self, i: usize, v: f32) { if v.is_finite() { self.v[i].store(v.clamp(0.0, 1.0).to_bits(), Relaxed) } }
    pub fn cran(&self, i: usize) -> usize { cran(i, self.lit(i)) }
    fn lieux(&self) -> MutexGuard<'_, [Retenu; 8]> { self.lieux.lock().unwrap_or_else(|e| e.into_inner()) }
    fn noms(&self) -> MutexGuard<'_, [String; 8]> { self.noms.lock().unwrap_or_else(|e| e.into_inner()) }
    pub fn nom(&self, lieu: usize) -> String { self.noms()[lieu].clone() }
    pub fn nomme(&self, lieu: usize, nom: &str) { self.noms()[lieu] = nom.into(); }

    /// Change de lieu : celui qu'on quitte garde ses réglages, l'autre retrouve les siens. Rend les réglages à prendre, le lieu en premier.
    /// `neuf` : ceux d'origine. `libre` : faux quand un morceau est ouvert, l'arpège et le tempo du moment sont alors les siens, pas ceux du lieu.
    pub fn va(&self, lieu: usize, neuf: bool, libre: bool) -> Vec<(usize, f32)> {
        let mut l = self.lieux();
        let ici = self.ici.swap(lieu, Relaxed);
        for (k, p) in RETENUS.into_iter().enumerate() { if libre || !matches!(p, ARPEGE | TEMPO) { l[ici][k] = self.lit(p); } }
        if neuf { l[lieu] = retenu(lieu); self.nomme(lieu, ""); }
        std::iter::once((LIEU, valeur(LIEU, lieu))).chain(RETENUS.into_iter().zip(l[lieu])).collect()
    }
    /// Un morceau a changé de lieu, et ses réglages suivent : ils sont à ce lieu-là.
    pub fn apporte(&self) { self.ici.store(self.cran(LIEU), Relaxed); }
    /// L'hôte a changé le lieu, et rien d'autre : celui qu'on quitte garde ses réglages, l'autre retrouve les siens. N'attend jamais : faux si c'est occupé.
    pub fn rejoint(&self) -> bool {
        let lieu = self.cran(LIEU);
        if lieu == self.ici.load(Relaxed) { return true; }
        let Ok(mut l) = self.lieux.try_lock() else { return false };
        // le tempo est celui du projet
        let pris = self.pilote.load(Relaxed) | 1 << TEMPO;
        let libres = || RETENUS.into_iter().enumerate().filter(|x| pris >> x.1 & 1 == 0);
        // sous le verrou : l'autre fil a pu changer de lieu entre-temps
        let ici = self.ici.swap(lieu, Relaxed);
        for (k, p) in libres() { l[ici][k] = self.lit(p); }
        for (k, p) in libres() { self.ecrit(p, l[lieu][k]); }
        true
    }

    /// Sauvegarde lisible : une ligne par réglage, puis une par lieu. Les commandes MIDI n'y sont pas.
    pub fn sauve(&self) -> String {
        let mut s = String::from("PEACE MELODY 1\n");
        for (i, p) in LISTE.iter().enumerate().filter(|(i, _)| reglable(*i)) { s += &format!("{}={}\n", p.cle, self.lit(i)); }
        // une copie : le son peut en avoir besoin pendant qu'on écrit
        let lieux = *self.lieux();
        for (k, l) in lieux.iter().enumerate() { s += &format!("lieu{k}={}\n", l.map(|v| v.to_string()).join(" ")); }
        for (k, n) in self.noms().iter().enumerate().filter(|n| !n.1.is_empty()) { s += &format!("son{k}={n}\n"); }
        s
    }
    /// Les vieux projets s'ouvrent toujours : ce qu'ils ne disent pas prend la valeur de départ du lieu, et leur son ne change pas.
    pub fn charge(&self, s: &str) -> bool {
        if !s.starts_with("PEACE MELODY") { return false; }
        let cherche = |cle: &str| s.lines().filter_map(|l| l.split_once('=')).find(|l| l.0 == cle).map(|l| l.1);
        let mut l = self.lieux();
        for (k, r) in l.iter_mut().enumerate() {
            *r = retenu(k);
            self.nomme(k, cherche(&format!("son{k}")).unwrap_or(""));
            for (a, v) in r.iter_mut().zip(cherche(&format!("lieu{k}")).unwrap_or("").split_whitespace()) { if let Ok(v) = v.parse::<f32>() && v.is_finite() { *a = v.clamp(0.0, 1.0); } }
        }
        for i in (0..N).filter(|i| reglable(*i)) {
            match cherche(LISTE[i].cle).and_then(|v| v.trim().parse().ok()) {
                Some(v) => self.ecrit(i, v),
                None => self.ecrit(i, RETENUS.iter().position(|r| *r == i).map_or_else(|| origine(self.cran(LIEU), i), |k| l[self.cran(LIEU)][k])),
            }
        }
        self.apporte();
        self.pilote.store(0, Relaxed);
        true
    }
}

#[test]
fn aller_retour() {
    let (a, b) = (Valeurs::default(), Valeurs::default());
    a.ecrit(LIEU, valeur(LIEU, 6));
    a.apporte();
    a.ecrit(NUIT, 0.123);
    a.ecrit(NATURE, 0.0);
    assert!(b.charge(&a.sauve()));
    assert_eq!((b.cran(LIEU), b.lit(NUIT), b.cran(NATURE)), (6, 0.123, 0));
    assert!(!b.charge("n'importe quoi"));
    // chaque lieu garde ses réglages, même après une sauvegarde ; un morceau ouvert ne touche ni au tempo ni à l'arpège du lieu
    let va = |v: &Valeurs, l, neuf, libre| for (p, x) in v.va(l, neuf, libre) { if libre || !matches!(p, ARPEGE | TEMPO) { v.ecrit(p, x); } };
    va(&a, 7, false, true);
    assert_eq!((a.cran(ARPEGE), bpm(a.lit(TEMPO))), (4, 96.0));
    a.ecrit(LUMIERE, 0.9);
    a.ecrit(CLOCHE, 0.31);
    a.ecrit(TEMPO, tempo(93.0));
    va(&a, 6, false, true);
    assert_eq!((a.lit(NUIT), a.lit(LUMIERE), a.lit(CLOCHE), a.cran(NATURE)), (0.123, 0.5, 0.0, 0));
    a.ecrit(TEMPO, tempo(240.0));
    assert!(b.charge(&a.sauve()));
    va(&b, 7, false, false);
    assert_eq!((b.lit(LUMIERE), b.lit(CLOCHE), texte(TEMPO, b.lit(TEMPO), false)), (0.9, 0.31, "240 BPM".to_string()));
    va(&b, 7, false, true);
    b.nomme(6, "Acid dew");
    b.nomme(7, "Harmonium");
    assert!(a.charge(&b.sauve()));
    va(&b, 6, true, true);
    assert_eq!((b.lit(NUIT), bpm(b.lit(TEMPO))), (0.0, 132.0));
    assert_eq!([a.nom(0), a.nom(6), a.nom(7), b.nom(6), b.nom(7)], ["", "Acid dew", "Harmonium", "", "Harmonium"]);
    for i in (0..N).filter(|i| reglable(*i)) { for k in [0.0, 0.3, 0.5, 0.77, 1.0] {
        let v = if LISTE[i].pas > 0 { valeur(i, cran(i, k)) } else { k };
        for fr in [false, true] { let t = texte(i, v, fr); assert!((depuis_texte(i, &t).unwrap() - v).abs() < 0.01, "{} {k} : {t}", LISTE[i].cle); }
        if i != GLISSE || v > 0.0 { assert!((norme(i, vrai(i, v)) - v).abs() < 1e-4, "{} {k}", LISTE[i].cle); }
    } }
}

/// L'hôte automatise le lieu : chacun garde quand même ce qu'on y a sculpté.
#[test]
fn lieu_change_par_l_hote() {
    let v = Valeurs::default();
    v.ecrit(CLOCHE, 0.9);
    v.ecrit(LIEU, valeur(LIEU, 3));
    assert!(v.rejoint() && v.lit(CLOCHE) == origine(3, CLOCHE));
    v.ecrit(LIEU, valeur(LIEU, 0));
    assert!(v.rejoint() && v.lit(CLOCHE) == 0.9);
    assert_eq!(v.va(3, false, true)[12 + CLOCHE - ATTAQUE], (CLOCHE, origine(3, CLOCHE)));
}

/// Un projet de la version 1.0, qui ne connaît pas la branche, garde le son de son lieu.
#[test]
fn projet_de_la_1_0() {
    let v = Valeurs::default();
    v.ecrit(CLOCHE, 0.9);
    v.ecrit(NATURE, 0.0);
    assert!(v.charge("PEACE MELODY 1\nlieu=0.42857143\nlumiere=0.7\nvolume=0.75\nlieu3=0.45 0.56 0.5 0.65 0.2 0.5 0 0.15 0 0 0.157\nfenetre=1200 675\n"));
    assert_eq!((v.cran(LIEU), v.lit(LUMIERE), v.cran(NATURE)), (3, 0.7, 1));
    for i in ATTAQUE..N { assert_eq!(v.lit(i), origine(3, i), "{}", LISTE[i].cle); }
    assert_eq!(texte(ATTAQUE, v.lit(ATTAQUE), false), "528 ms");
}
