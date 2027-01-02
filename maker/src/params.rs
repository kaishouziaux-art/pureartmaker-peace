//! Les réglages : une seule liste pour l'app, le plugin, l'automatisation et la sauvegarde. Tous vont de 0 à 1.
//! Leur numéro est leur place dans la liste : il ne change jamais, les projets des clients s'en servent. Un nouveau va à la fin.
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

pub struct Param { pub cle: &'static str, pub en: &'static str, pub fr: &'static str, pub origine: f32, /** Nombre de crans, zéro pour un réglage continu. */ pub pas: i32, pub cache: bool }
const fn p(cle: &'static str, en: &'static str, fr: &'static str, origine: f32, pas: i32) -> Param { Param { cle, en, fr, origine, pas, cache: false } }
const fn c(cle: &'static str, en: &'static str, origine: f32) -> Param { Param { cle, en, fr: en, origine, pas: 0, cache: true } }

// Les numéros 0 à 6 servaient aux versions 1.0 et 1.1 : ils restent pris, et cachés.
/// Un morceau s'arrête quand on lâche la touche.
pub const TENIR: usize = 7;
pub const REFLET: usize = 8;
pub const VOLUME: usize = 9;
pub const INFLEXION: usize = 10;
pub const PEDALE: usize = 11;
pub const MOLETTE: usize = 12;
pub const EXPRESSION: usize = 13;
pub const SILENCE: usize = 14;
pub const LEVE: usize = 15;
pub const SWING: usize = 16;
pub const FILTRE: usize = 17;
pub const COULEUR: usize = 18;
pub const N: usize = 19;

pub static LISTE: [Param; N] = [
    c("x", "Unused 0", 0.5), c("y", "Unused 1", 0.5), c("chemin", "Unused 2", 0.0), c("duree", "Unused 3", 0.5), c("tour", "Unused 4", 0.0), c("attaque", "Unused 5", 0.0), c("relache", "Unused 6", 0.4),
    p("lache", "Stop on release", "Couper au relâché", 0.0, 1), p("espace", "Reverb", "Réverbe", 0.0, 0), p("force", "Volume", "Volume", 42.0 / 54.0, 0),
    c("inflexion", "Pitch bend", 0.5), c("pedale", "Sustain pedal", 0.0), c("molette", "Mod wheel", 0.0), c("expression", "Expression", 1.0), c("silence", "All sound off", 0.0), c("leve", "All notes off", 0.0),
    p("swing", "Swing", "Swing", 0.0, 0), p("filtre", "Filter", "Filtre", 0.5, 0), p("couleur", "Style color", "Couleur du style", 0.8, 0),
];
/// Ceux qu'on garde dans un projet.
pub fn garde(i: usize) -> bool { !LISTE[i].cache }

pub fn force(v: f32) -> f32 { if v <= 0.0 { 0.0 } else { 10f32.powf((v * 54.0 - 42.0) / 20.0) * (v * 20.0).min(1.0) } }
pub fn cran(i: usize, v: f32) -> usize { (v.clamp(0.0, 1.0) * LISTE[i].pas as f32).round() as usize }

/// Le filtre : au milieu rien, à gauche on garde les graves, à droite les aigus. Rend les deux coupures, en hertz.
pub fn filtre(v: f32) -> (f32, f32) { let x = v * 2.0 - 1.0; if x.abs() < 0.02 { (20_000.0, 10.0) } else if x < 0.0 { (18_000.0 * (1.0f32 / 120.0).powf(-x), 10.0) } else { (20_000.0, 20.0 * 200f32.powf(x)) } }

pub fn texte(i: usize, v: f32, fr: bool) -> String {
    let vg = |s: String| if fr { s.replace('.', ",") } else { s };
    match i {
        TENIR => [["Off", "Non"], ["On", "Oui"]][cran(i, v)][fr as usize].into(),
        VOLUME if v <= 0.0 => "-∞ dB".into(),
        VOLUME => { let x = (200.0 * force(v).log10()).round() / 10.0; vg(format!("{:.1} dB", if x == 0.0 { 0.0 } else { x })) }
        FILTRE => { let x = (v * 200.0 - 100.0).round(); if x.abs() < 2.0 { ["Off", "Non"][fr as usize].into() } else if x < 0.0 { format!("{} {:.0}", ["Low", "Bas"][fr as usize], -x) } else { format!("{} {x:.0}", ["High", "Haut"][fr as usize]) } }
        SILENCE | LEVE => String::new(),
        _ => format!("{:.0} %", v * 100.0),
    }
}
/// Ce qu'une personne écrit dans son logiciel de musique.
pub fn depuis_texte(i: usize, t: &str) -> Option<f32> {
    let t = t.trim().to_lowercase().replace(',', ".");
    if LISTE[i].pas > 0 { let n = LISTE[i].pas; if let Some(k) = (0..=n).find(|k| { let v = *k as f32 / n as f32; [false, true].iter().any(|f| texte(i, v, *f).to_lowercase() == t) }) { return Some(k as f32 / n as f32); } }
    if i == FILTRE && matches!(t.as_str(), "off" | "non" | "0") { return Some(0.5); }
    let n: f32 = t.chars().skip_while(|c| !c.is_ascii_digit() && *c != '-').take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '-')).collect::<String>().parse().ok()?;
    Some(match i { FILTRE => 0.5 + if t.starts_with(['l', 'b']) { -n } else { n } / 200.0, VOLUME => (n + 42.0) / 54.0, _ => n / 100.0 }.clamp(0.0, 1.0))
}

pub struct Valeurs([AtomicU32; N]);
impl Default for Valeurs { fn default() -> Self { Valeurs(std::array::from_fn(|i| AtomicU32::new(LISTE[i].origine.to_bits()))) } }
impl Valeurs {
    pub fn lit(&self, i: usize) -> f32 { f32::from_bits(self.0[i].load(Relaxed)) }
    pub fn ecrit(&self, i: usize, v: f32) { if v.is_finite() { self.0[i].store(v.clamp(0.0, 1.0).to_bits(), Relaxed); } }
}

#[test]
fn textes_et_retours() {
    for i in (0..N).filter(|i| garde(*i)) { for v in [0.1, 0.5, 0.9, 1.0] { for fr in [false, true] {
        let (t, v) = (texte(i, v, fr), if LISTE[i].pas > 0 { cran(i, v) as f32 / LISTE[i].pas as f32 } else { v });
        let r = depuis_texte(i, &t).unwrap();
        assert!((r - v).abs() < 0.06 || texte(i, r, fr) == t, "{i} {t} {v} {r}");
    } } }
}
