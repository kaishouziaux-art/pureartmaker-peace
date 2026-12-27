//! Les réglages : une seule liste pour l'app, le plugin, l'automatisation et la sauvegarde.
//! Toutes les valeurs sont entre 0 et 1, comme le veut VST3.
use crate::son::lieux::LIEUX;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard};

pub struct Param {
    pub cle: &'static str,
    pub en: &'static str,
    pub fr: &'static str,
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
pub const N: usize = 21;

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
    p("pedale", "Sustain", "Pédale", 0.0, 0, true),
    p("pression", "Pressure", "Pression", 0.0, 0, true),
    p("expression", "Expression", "Expression", 1.0, 0, true),
    p("silence", "All notes off", "Silence", 0.0, 0, true),
];

pub const NOTES: [&str; 12] = ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"];
pub const NOTES_FR: [&str; 12] = ["Do", "Do♯", "Ré", "Mi♭", "Mi", "Fa", "Fa♯", "Sol", "La♭", "La", "Si♭", "Si"];

/// Cran d'un réglage à choix.
pub fn cran(i: usize, v: f32) -> usize { (v.clamp(0.0, 1.0) * LISTE[i].pas as f32).round() as usize }
pub fn valeur(i: usize, cran: usize) -> f32 { cran as f32 / LISTE[i].pas.max(1) as f32 }

/// Tempo de l'app, de 20 à 300 battements par minute.
pub fn bpm(v: f32) -> f32 { 20.0 + v.clamp(0.0, 1.0) * 280.0 }
pub fn tempo(bpm: f32) -> f32 { ((bpm - 20.0) / 280.0).clamp(0.0, 1.0) }

/// Tonique (0 à 11) et mode mineur.
pub fn tonalite(v: f32) -> (u8, bool) { let c = cran(TONALITE, v); ((c / 2) as u8, c % 2 == 1) }

/// Ce que l'hôte et l'écran affichent.
pub fn texte(i: usize, v: f32, fr: bool) -> String {
    let c = cran(i, v);
    match i {
        LIEU => { let n = LIEUX[c].nom; (if fr { n.1 } else { n.0 }).into() }
        ACCORDS => (if fr { ["Non", "Accords", "Rêveurs"] } else { ["Off", "Chords", "Dreamy"] })[c].into(),
        ARPEGE => ["Off", "1/4", "1/8", "1/8T", "1/16"][c].replace("Off", if fr { "Non" } else { "Off" }),
        TONALITE => {
            let (t, m) = tonalite(v);
            let t = t as usize;
            if fr { format!("{} {}", NOTES_FR[t], if m { "mineur" } else { "majeur" }) } else { format!("{} {}", NOTES[t], if m { "minor" } else { "major" }) }
        }
        TEMPO => format!("{} BPM", (bpm(v) * 10.0).round() / 10.0),
        INFLEXION => format!("{:+.2}", v * 4.0 - 2.0),
        _ => format!("{} %", (v * 100.0).round()),
    }
}

/// L'inverse, pour les hôtes où l'on tape une valeur.
pub fn depuis_texte(i: usize, t: &str) -> Option<f32> {
    let t = t.trim();
    if LISTE[i].pas > 0 {
        let egal = |c: usize, fr: bool| texte(i, valeur(i, c), fr).to_lowercase() == t.to_lowercase();
        return (0..=LISTE[i].pas as usize).find(|&c| egal(c, false) || egal(c, true)).map(|c| valeur(i, c));
    }
    let n: f32 = t.trim_end_matches(|c: char| !c.is_ascii_digit()).replace(',', ".").trim().parse().ok()?;
    n.is_finite().then(|| match i { TEMPO => tempo(n), INFLEXION => (n + 2.0) / 4.0, _ => n / 100.0 }.clamp(0.0, 1.0))
}

/// Ce que chaque lieu retient : ses neuf brins d'herbe, puis son arpège et son tempo.
const RETENUS: [usize; 11] = [LUMIERE, ECLOSION, DERIVE, DISTANCE, MEMOIRE, VENT, EAU, OISEAUX, NUIT, ARPEGE, TEMPO];
type Retenu = [f32; 11];
fn origine(lieu: usize) -> Retenu { let l = &LIEUX[lieu]; std::array::from_fn(|k| match k { 9 => valeur(ARPEGE, l.arpege), 10 => tempo(l.bpm), _ => l.depart[k] }) }

/// Valeurs partagées entre le son, l'image et l'hôte.
pub struct Valeurs { v: [AtomicU32; N], /** Jamais touché par le son. */ lieux: Mutex<[Retenu; 8]> }

impl Default for Valeurs {
    fn default() -> Valeurs { Valeurs { v: std::array::from_fn(|i| AtomicU32::new(LISTE[i].defaut.to_bits())), lieux: Mutex::new(std::array::from_fn(origine)) } }
}

impl Valeurs {
    pub fn lit(&self, i: usize) -> f32 { f32::from_bits(self.v[i].load(Relaxed)) }
    pub fn ecrit(&self, i: usize, v: f32) { if v.is_finite() { self.v[i].store(v.clamp(0.0, 1.0).to_bits(), Relaxed) } }
    pub fn cran(&self, i: usize) -> usize { cran(i, self.lit(i)) }
    fn lieux(&self) -> MutexGuard<'_, [Retenu; 8]> { self.lieux.lock().unwrap_or_else(|e| e.into_inner()) }

    /// Change de lieu : celui qu'on quitte garde ses réglages, l'autre retrouve les siens. Rend les réglages à prendre.
    /// `neuf` : ceux d'origine. `libre` : faux quand un morceau est ouvert, l'arpège et le tempo du moment sont alors les siens, pas ceux du lieu.
    pub fn va(&self, lieu: usize, neuf: bool, libre: bool) -> Vec<(usize, f32)> {
        let (mut l, ici) = (self.lieux(), self.cran(LIEU));
        for (k, p) in RETENUS.into_iter().enumerate().take(if libre { 11 } else { 9 }) { l[ici][k] = self.lit(p); }
        if neuf { l[lieu] = origine(lieu); }
        std::iter::once((LIEU, valeur(LIEU, lieu))).chain(RETENUS.into_iter().zip(l[lieu])).collect()
    }

    /// Sauvegarde lisible : une ligne par réglage, puis une par lieu. Les commandes MIDI n'y sont pas.
    pub fn sauve(&self) -> String {
        let mut s = String::from("PEACE MELODY 1\n");
        for (i, p) in LISTE.iter().enumerate().take(INFLEXION) { s += &format!("{}={}\n", p.cle, self.lit(i)); }
        for (k, l) in self.lieux().iter().enumerate() { s += &format!("lieu{k}={}\n", l.map(|v| v.to_string()).join(" ")); }
        s
    }
    /// Un réglage absent ou illisible garde sa valeur : les vieux projets s'ouvrent toujours.
    pub fn charge(&self, s: &str) -> bool {
        if !s.starts_with("PEACE MELODY") { return false; }
        for (c, v) in s.lines().filter_map(|l| l.split_once('=')) {
            if let Some(i) = LISTE.iter().take(INFLEXION).position(|p| p.cle == c) { if let Ok(v) = v.trim().parse() { self.ecrit(i, v); } }
            else if let Some(k) = c.strip_prefix("lieu").and_then(|k| k.parse::<usize>().ok()).filter(|k| *k < 8) {
                for (a, v) in self.lieux()[k].iter_mut().zip(v.split_whitespace()) { if let Ok(v) = v.parse::<f32>() && v.is_finite() { *a = v.clamp(0.0, 1.0); } }
            }
        }
        true
    }
}

#[test]
fn aller_retour() {
    let (a, b) = (Valeurs::default(), Valeurs::default());
    a.ecrit(LIEU, valeur(LIEU, 6));
    a.ecrit(NUIT, 0.123);
    assert!(b.charge(&a.sauve()));
    assert_eq!((b.cran(LIEU), b.lit(NUIT)), (6, 0.123));
    assert!(!b.charge("n'importe quoi"));
    // chaque lieu garde ses réglages, même après une sauvegarde ; un morceau ouvert ne touche ni au tempo ni à l'arpège du lieu
    let va = |v: &Valeurs, l, neuf, libre| for (p, x) in v.va(l, neuf, libre) { if libre || !matches!(p, ARPEGE | TEMPO) { v.ecrit(p, x); } };
    va(&a, 7, false, true);
    assert_eq!((a.cran(ARPEGE), bpm(a.lit(TEMPO))), (4, 96.0));
    a.ecrit(LUMIERE, 0.9);
    a.ecrit(TEMPO, tempo(93.0));
    va(&a, 6, false, true);
    assert_eq!((a.lit(NUIT), a.lit(LUMIERE)), (0.123, 0.5));
    a.ecrit(TEMPO, tempo(240.0));
    assert!(b.charge(&a.sauve()));
    va(&b, 7, false, false);
    assert_eq!((b.lit(LUMIERE), texte(TEMPO, b.lit(TEMPO), false)), (0.9, "240 BPM".to_string()));
    va(&b, 7, false, true);
    va(&b, 6, true, true);
    assert_eq!((b.lit(NUIT), bpm(b.lit(TEMPO))), (0.0, 132.0));
    for i in 0..INFLEXION { for k in [0.0, 0.5, 1.0] {
        let v = if LISTE[i].pas > 0 { valeur(i, cran(i, k)) } else { k };
        for fr in [false, true] { assert!((depuis_texte(i, &texte(i, v, fr)).unwrap() - v).abs() < 0.01, "{} {k}", LISTE[i].cle); }
    } }
}
