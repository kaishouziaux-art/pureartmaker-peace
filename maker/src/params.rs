//! Les réglages : une seule liste pour l'app, le plugin, l'automatisation et la sauvegarde. Tous vont de 0 à 1.
//! Leur numéro est leur place dans la liste : il ne change jamais, les projets des clients s'en servent. Un nouveau va à la fin.
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

pub struct Param { pub cle: &'static str, pub en: &'static str, pub fr: &'static str, pub origine: f32, /** Nombre de crans, zéro pour un réglage continu. */ pub pas: i32, pub cache: bool }
const fn p(cle: &'static str, en: &'static str, fr: &'static str, origine: f32, pas: i32) -> Param { Param { cle, en, fr, origine, pas, cache: false } }
const fn c(cle: &'static str, en: &'static str, origine: f32) -> Param { Param { cle, en, fr: en, origine, pas: 0, cache: true } }

pub const X: usize = 0;
pub const Y: usize = 1;
pub const CHEMIN: usize = 2;
pub const DUREE: usize = 3;
pub const TOUR: usize = 4;
pub const ATTAQUE: usize = 5;
pub const RELACHE: usize = 6;
pub const TENIR: usize = 7;
pub const REFLET: usize = 8;
pub const VOLUME: usize = 9;
pub const INFLEXION: usize = 10;
pub const PEDALE: usize = 11;
pub const MOLETTE: usize = 12;
pub const EXPRESSION: usize = 13;
pub const SILENCE: usize = 14;
pub const LEVE: usize = 15;
pub const N: usize = 16;

pub static LISTE: [Param; N] = [
    p("x", "Drop X", "Goutte X", 0.5, 0), p("y", "Drop Y", "Goutte Y", 0.5, 0),
    p("chemin", "Path", "Chemin", 0.0, 1), p("duree", "Path time", "Durée du chemin", 0.5, 0), p("tour", "Path end", "Fin du chemin", 0.0, 2),
    p("attaque", "Attack", "Attaque", 0.0, 0), p("relache", "Release", "Relâche", 0.4, 0), p("tenir", "Hold", "Tenir", 1.0, 1),
    p("reflet", "Reverb", "Réverbe", 0.18, 0), p("volume", "Volume", "Volume", 0.7, 0),
    c("inflexion", "Pitch bend", 0.5), c("pedale", "Sustain pedal", 0.0), c("molette", "Mod wheel", 0.0), c("expression", "Expression", 1.0), c("silence", "All sound off", 0.0), c("leve", "All notes off", 0.0),
];
/// Ceux qu'on garde dans un projet.
pub fn garde(i: usize) -> bool { i < INFLEXION }

pub fn secondes(i: usize, v: f32) -> f32 {
    match i { DUREE => 0.1 * 200f32.powf(v), ATTAQUE => 3.0 * v * v * v, RELACHE => 0.01 * 500f32.powf(v), _ => v }
}
pub fn force(v: f32) -> f32 { if v <= 0.0 { 0.0 } else { 10f32.powf((v * 54.0 - 42.0) / 20.0) * (v * 20.0).min(1.0) } }
pub fn cran(i: usize, v: f32) -> usize { (v.clamp(0.0, 1.0) * LISTE[i].pas as f32).round() as usize }

pub fn texte(i: usize, v: f32, fr: bool) -> String {
    let (vg, s) = (|s: String| if fr { s.replace('.', ",") } else { s }, secondes(i, v));
    match i {
        DUREE | ATTAQUE | RELACHE => vg(if s < 0.0995 { format!("{:.0} ms", s * 1000.0) } else { format!("{s:.1} s") }),
        CHEMIN | TENIR => [["Off", "Non"], ["On", "Oui"]][cran(i, v)][fr as usize].into(),
        TOUR => [["Once", "Une fois"], ["Back and forth", "Aller-retour"], ["Loop", "En boucle"]][cran(i, v)][fr as usize].into(),
        VOLUME if v <= 0.0 => "-∞ dB".into(),
        VOLUME => vg(format!("{:.1} dB", 20.0 * force(v).log10())),
        SILENCE | LEVE => String::new(),
        _ => format!("{:.0} %", v * 100.0),
    }
}
/// Ce qu'une personne écrit dans son logiciel de musique.
pub fn depuis_texte(i: usize, t: &str) -> Option<f32> {
    let t = t.trim().to_lowercase().replace(',', ".");
    if LISTE[i].pas > 0 { let n = LISTE[i].pas; if let Some(k) = (0..=n).find(|k| { let v = *k as f32 / n as f32; [false, true].iter().any(|f| texte(i, v, *f).to_lowercase() == t) }) { return Some(k as f32 / n as f32); } }
    let fin = t.find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-').unwrap_or(t.len());
    let (x, unite) = (t[..fin].parse::<f32>().ok()?, t[fin..].trim());
    let s = if unite.starts_with("ms") { x / 1000.0 } else { x };
    Some(match i { DUREE => (s.max(0.1) / 0.1).log(200.0), ATTAQUE => (s.max(0.0) / 3.0).cbrt(), RELACHE => (s.max(0.01) / 0.01).log(500.0), VOLUME => (x + 42.0) / 54.0, _ => x / 100.0 }.clamp(0.0, 1.0))
}

pub struct Valeurs([AtomicU32; N]);
impl Default for Valeurs { fn default() -> Self { Valeurs(std::array::from_fn(|i| AtomicU32::new(LISTE[i].origine.to_bits()))) } }
impl Valeurs {
    pub fn lit(&self, i: usize) -> f32 { f32::from_bits(self.0[i].load(Relaxed)) }
    pub fn ecrit(&self, i: usize, v: f32) { if v.is_finite() { self.0[i].store(v.clamp(0.0, 1.0).to_bits(), Relaxed); } }
}

#[test]
fn textes_et_retours() {
    for i in 0..INFLEXION { for v in [0.1, 0.5, 0.9, 1.0] { for fr in [false, true] {
        let (t, v) = (texte(i, v, fr), if LISTE[i].pas > 0 { cran(i, v) as f32 / LISTE[i].pas as f32 } else { v });
        let r = depuis_texte(i, &t).unwrap();
        assert!((r - v).abs() < 0.06 || texte(i, r, fr) == t, "{i} {t} {v} {r}");
    } } }
}
