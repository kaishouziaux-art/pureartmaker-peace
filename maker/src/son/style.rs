//! Les styles : dans quel ordre et sur quel rythme les morceaux reviennent, et la couleur du son.
use super::outils::hasard;

/// La couleur d'un style. Les fréquences sont en hertz, le reste va de 0 à 1.
#[derive(Clone, Copy)]
pub struct Couleur { pub bas: f32, pub haut: f32, pub grain: f32, pub chaud: f32, pub bande: f32, pub pompe: f32, pub salle: f32 }
const NET: Couleur = Couleur { bas: 20_000.0, haut: 10.0, grain: 0.0, chaud: 0.0, bande: 0.0, pompe: 0.0, salle: 0.0 };

pub struct Style { pub en: &'static str, pub fr: &'static str, pub dit: [&'static str; 2], /** Les départs possibles dans une mesure, en doubles-croches. */ rythmes: &'static [&'static [u8]], /** Chances qu'un morceau soit à l'envers, roulé, une octave plus haut, tiré au hasard. */ envers: f32, roule: f32, octave: f32, hasard: f32, /** Part de sa place qu'un morceau occupe. */ tient: f32, pub swing: f32, pub couleur: Couleur }

pub static STYLES: [Style; 12] = [
    Style { en: "Original", fr: "Original", dit: ["The sample as it is, at your BPM and in your key", "Le sample tel quel, à ton BPM et dans ta key"], rythmes: &[], envers: 0.0, roule: 0.0, octave: 0.0, hasard: 0.0, tient: 1.0, swing: 0.0, couleur: NET },
    Style { en: "Boom bap", fr: "Boom bap", dit: ["Laid-back chops, warm and a bit dusty", "Des chops qui traînent, chauds et un peu poussiéreux"], rythmes: &[&[0, 6, 8, 14], &[0, 3, 6, 8, 12], &[0, 4, 7, 10, 12], &[0, 6, 10, 12]], envers: 0.0, roule: 0.06, octave: 0.0, hasard: 0.25, tient: 1.0, swing: 0.45, couleur: Couleur { bas: 7_500.0, haut: 45.0, grain: 0.35, chaud: 0.45, bande: 0.18, ..NET } },
    Style { en: "Lo-fi", fr: "Lo-fi", dit: ["Soft, slow, like an old tape", "Doux, lent, comme une vieille cassette"], rythmes: &[&[0, 8], &[0, 6, 8], &[0, 8, 11], &[0, 4, 10]], envers: 0.05, roule: 0.0, octave: 0.0, hasard: 0.15, tient: 1.0, swing: 0.35, couleur: Couleur { bas: 3_200.0, haut: 90.0, grain: 0.25, chaud: 0.35, bande: 0.75, salle: 0.15, ..NET } },
    Style { en: "Soul flip", fr: "Soul flip", dit: ["Quick chops with high answers, like a flipped soul record", "Des chops vifs avec des réponses aiguës, comme un vinyle soul retourné"], rythmes: &[&[0, 2, 4, 8, 10, 12], &[0, 4, 6, 8, 12, 14], &[0, 2, 6, 8, 12]], envers: 0.0, roule: 0.08, octave: 0.22, hasard: 0.3, tient: 1.0, swing: 0.25, couleur: Couleur { bas: 11_000.0, haut: 110.0, grain: 0.15, chaud: 0.4, ..NET } },
    Style { en: "Trap", fr: "Trap", dit: ["Long chops, then fast rolls, with room for the 808", "De longs chops, puis des roulements, avec de la place pour la 808"], rythmes: &[&[0, 8], &[0, 6, 12], &[0, 8, 14], &[0, 10]], envers: 0.10, roule: 0.25, octave: 0.05, hasard: 0.2, tient: 1.0, swing: 0.0, couleur: Couleur { bas: 9_000.0, haut: 190.0, salle: 0.35, chaud: 0.15, ..NET } },
    Style { en: "Drill", fr: "Drill", dit: ["Off-beat chops and backwards ones, dark", "Des chops à contretemps et à l'envers, sombres"], rythmes: &[&[0, 3, 6, 11], &[0, 6, 11, 14], &[0, 3, 8, 11], &[0, 7, 10]], envers: 0.28, roule: 0.10, octave: 0.06, hasard: 0.3, tient: 0.95, swing: 0.0, couleur: Couleur { bas: 5_200.0, haut: 150.0, salle: 0.40, chaud: 0.25, ..NET } },
    Style { en: "Jersey", fr: "Jersey", dit: ["Short chops that bounce on the Jersey club kick", "Des chops courts qui rebondissent sur le kick du Jersey club"], rythmes: &[&[0, 4, 8, 11, 14], &[0, 3, 4, 8, 11, 14], &[0, 4, 8, 10, 12, 14]], envers: 0.03, roule: 0.18, octave: 0.10, hasard: 0.35, tient: 0.75, swing: 0.0, couleur: Couleur { haut: 130.0, pompe: 0.45, chaud: 0.2, ..NET } },
    Style { en: "House", fr: "House", dit: ["Chops on the off-beats that breathe with the kick", "Des chops sur les contretemps qui respirent avec le kick"], rythmes: &[&[0, 2, 6, 10, 14], &[2, 6, 8, 10, 14], &[0, 3, 6, 10, 13]], envers: 0.0, roule: 0.0, octave: 0.04, hasard: 0.2, tient: 0.8, swing: 0.15, couleur: Couleur { bas: 9_500.0, haut: 120.0, pompe: 0.85, chaud: 0.25, salle: 0.15, ..NET } },
    Style { en: "Phonk", fr: "Phonk", dit: ["Crushed and saturated, straight from Memphis tapes", "Écrasé et saturé, comme les cassettes de Memphis"], rythmes: &[&[0, 3, 6, 8, 11, 14], &[0, 4, 6, 8, 12], &[0, 3, 6, 10, 12]], envers: 0.04, roule: 0.15, octave: 0.0, hasard: 0.3, tient: 0.9, swing: 0.1, couleur: Couleur { bas: 6_000.0, haut: 70.0, grain: 0.75, chaud: 0.9, bande: 0.25, pompe: 0.35, ..NET } },
    Style { en: "Jungle", fr: "Jungle", dit: ["Fast cuts everywhere, made for breaks", "Des coupes rapides partout, pour les breaks"], rythmes: &[&[0, 2, 4, 6, 7, 9, 10, 12, 14], &[0, 2, 4, 7, 10, 12, 13, 15], &[0, 4, 6, 8, 10, 11, 12, 14]], envers: 0.06, roule: 0.15, octave: 0.05, hasard: 0.3, tient: 1.0, swing: 0.0, couleur: Couleur { bas: 14_000.0, haut: 40.0, grain: 0.2, chaud: 0.4, ..NET } },
    Style { en: "Glitch", fr: "Glitch", dit: ["Stutters, reverses and surprises", "Des bégaiements, des envers et des surprises"], rythmes: &[&[0, 1, 2, 4, 7, 8, 12, 13], &[0, 3, 4, 6, 9, 10, 12, 15], &[0, 2, 3, 8, 9, 11, 14]], envers: 0.25, roule: 0.40, octave: 0.20, hasard: 0.6, tient: 0.85, swing: 0.0, couleur: Couleur { grain: 0.5, haut: 60.0, salle: 0.10, ..NET } },
    Style { en: "Dreamy", fr: "Rêve", dit: ["Long chops, often backwards, far away in a big space", "De longs chops, souvent à l'envers, loin dans un grand espace"], rythmes: &[&[0], &[0, 8], &[0, 12]], envers: 0.45, roule: 0.0, octave: 0.10, hasard: 0.15, tient: 1.0, swing: 0.0, couleur: Couleur { bas: 4_500.0, haut: 160.0, bande: 0.30, salle: 0.90, ..NET } },
];

/// Une case de la boucle : quand, combien de temps (en doubles-croches), quel morceau.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Case { pub de: u16, pub long: u16, /** `RIEN` : un silence. */ pub coupe: u8, pub envers: bool, /** Joué tant de fois dans sa place. */ pub roule: u8, pub haut: i8 }
pub const RIEN: u8 = 255;

/// Écrit la boucle. `coupes` : où commence chaque morceau, en temps. Le même numéro d'idée redonne la même boucle.
pub fn ecrit(style: usize, idee: u32, mesures: usize, coupes: &[f32]) -> Vec<Case> {
    let (s, pas) = (&STYLES[style.min(STYLES.len() - 1)], mesures * 16);
    if coupes.is_empty() { return vec![]; }
    let finit = |mut v: Vec<Case>| { let n = v.len(); for k in 0..n { v[k].long = v.get(k + 1).map_or(pas as u16, |c| c.de) - v[k].de; } v };
    let proche = |b: f32| (0..coupes.len()).min_by(|x, y| (coupes[*x] - b).abs().total_cmp(&(coupes[*y] - b).abs())).unwrap_or(0) as u8;
    if s.rythmes.is_empty() {
        let mut v: Vec<Case> = vec![];
        for (k, c) in coupes.iter().enumerate() { let de = (c * 4.0).round() as u16; if (de as usize) < pas && v.last().is_none_or(|x| x.de < de) { v.push(Case { de, long: 1, coupe: k as u8, envers: false, roule: 1, haut: 0 }); } }
        return finit(v);
    }
    let mut h = 0x51ED_270B ^ (idee.wrapping_mul(0x9E37_79B9)) ^ ((style as u32) << 20);
    for _ in 0..4 { hasard(&mut h); }
    // quatre phrases d'une mesure : A, sa réponse, et deux fins. Les reprises font la musique
    let phrases: Vec<Vec<(u8, f32, bool, u8, i8)>> = (0..4).map(|q| {
        let r = s.rythmes[(hasard(&mut h) * s.rythmes.len() as f32) as usize % s.rythmes.len()];
        r.iter().enumerate().map(|(k, &de)| {
            // d'où vient le morceau dans sa mesure : le plus souvent d'ici, sinon d'un autre temps
            let ou = if k == 0 || hasard(&mut h) > s.hasard { de as f32 / 4.0 } else { (hasard(&mut h) * 8.0).floor() * 0.5 };
            let long = r.get(k + 1).copied().unwrap_or(16) - de;
            let fin = q >= 2 && k + 2 >= r.len();
            let roule = if hasard(&mut h) < s.roule * if fin { 2.0 } else { 1.0 } { if long >= 4 && hasard(&mut h) < 0.5 { 4 } else { 2 + (long >= 3) as u8 } } else { 1 };
            (de, ou, k > 0 && hasard(&mut h) < s.envers, roule, if k > 0 && hasard(&mut h) < s.octave { 12 } else { 0 })
        }).collect()
    }).collect();
    let mut v = vec![];
    for m in 0..mesures {
        let q = if mesures == 1 { 0 } else if m % 2 == 0 { 0 } else if m + 1 == mesures { 3 } else if m % 4 == 3 { 2 } else { 1 };
        for &(de, ou, envers, roule, haut) in &phrases[q] { v.push(Case { de: m as u16 * 16 + de as u16, long: 1, coupe: proche(m as f32 * 4.0 + ou), envers, roule, haut }); }
    }
    finit(v)
}
/// Ce qui part à un moment : en temps, et d'où dans le morceau étiré.
#[derive(Clone, Copy, Debug)]
pub struct Coup { pub quand: f64, pub ou: f64, pub dure: f64, pub coupe: u8, pub envers: bool, pub haut: i8, /** Décalé par le swing. */ pub faible: bool }
/// Les départs de toute la boucle, roulements compris.
pub fn coups(style: usize, cases: &[Case], coupes: &[f32]) -> Vec<Coup> {
    let s = &STYLES[style.min(STYLES.len() - 1)];
    let mut o = vec![];
    for c in cases.iter().filter(|c| (c.coupe as usize) < coupes.len()) {
        let (k, n) = (c.coupe as usize, c.roule.max(1) as f64);
        let (de, long) = (c.de as f64 / 4.0, c.long as f64 / 4.0);
        // à sa place d'origine, un morceau continue exactement ce qui le précède
        let ou = if s.rythmes.is_empty() && ((coupes[k] as f64 * 4.0).round() - c.de as f64).abs() < 0.5 { de } else { coupes[k] as f64 };
        for r in 0..c.roule.max(1) { o.push(Coup { quand: de + long * r as f64 / n, ou, dure: long / n * s.tient as f64, coupe: c.coupe, envers: c.envers, haut: c.haut, faible: r == 0 && c.de % 2 == 1 }); }
    }
    o
}

#[test]
fn boucles_bien_remplies() {
    let coupes: Vec<f32> = (0..16).map(|k| k as f32).collect();
    for s in 0..STYLES.len() { for m in [1, 2, 4, 8] { for g in 0..50 {
        let v = ecrit(s, g, m, &coupes[..(m * 4).min(16)]);
        assert!(!v.is_empty() && v == ecrit(s, g, m, &coupes[..(m * 4).min(16)]));
        let mut ou = v[0].de;
        for c in &v { assert!(c.de == ou && c.long > 0 && (c.coupe as usize) < coupes.len(), "{s} {m} {c:?}"); ou += c.long; }
        assert_eq!(ou as usize, m * 16);
    } } }
    // l'original rejoue tout dans l'ordre, sans trou
    let c = coups(0, &ecrit(0, 0, 4, &coupes), &coupes);
    assert!(c.len() == 16 && c.iter().all(|c| c.quand == c.ou && c.dure == 1.0));
}
