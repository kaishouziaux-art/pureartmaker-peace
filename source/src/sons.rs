//! Les sons tout prêts, et ceux qu'on garde. Un son, c'est un lieu et vingt-cinq réglages ; les ambiances, l'arpège et le tempo restent à la personne.
use crate::params::*;
use crate::son::lieux::LIEUX;
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Ce qu'un son règle : cinq brins d'herbe, puis toute la branche.
pub const TENUS: [usize; 25] = { let (mut r, mut k) = ([0; 25], 0); while k < 25 { r[k] = if k < 5 { LUMIERE + k } else { ATTAQUE + k - 5 }; k += 1; } r };
/// Par lieu : l'original, puis six autres.
pub const PAR_LIEU: usize = 7;
/// shortcut: quinze sons gardés, ce que la liste montre sans défiler ; la faire défiler si quelqu'un en veut davantage.
pub const PLACES: usize = 15;
/// Les familles, pour s'y retrouver.
pub const FAMILLES: [(&str, &str); 7] = [("Bass", "Basses"), ("Keys", "Claviers"), ("Plucks", "Plucks"), ("Bells", "Cloches"), ("Pads", "Nappes"), ("Leads", "Leads"), ("Voices and flutes", "Voix et flûtes")];
/// Celle de chaque son, dans l'ordre de `PRETS`, l'original du lieu en premier.
const RANGS: [[u8; PAR_LIEU]; 8] = [[1, 2, 5, 4, 1, 0, 1], [4, 4, 4, 1, 5, 3, 4], [3, 1, 3, 4, 2, 4, 2], [6, 6, 6, 1, 4, 2, 3], [3, 3, 2, 6, 3, 0, 1], [6, 6, 6, 3, 5, 6, 4], [2, 5, 0, 2, 2, 0, 4], [1, 1, 3, 4, 1, 0, 1]];
/// `k` : sa place parmi les sons tout prêts.
pub fn famille(k: usize) -> usize { RANGS[k / PAR_LIEU][k % PAR_LIEU] as usize }

#[derive(Clone, PartialEq, Debug)]
pub struct Son { pub lieu: usize, pub en: String, pub fr: String, pub a_moi: bool, pub v: [f32; 25] }

/// Nom anglais, nom français, et ce qui change par rapport au son du lieu.
type Pret = (&'static str, &'static str, &'static [(usize, &'static str)]);

static PRETS: [[Pret; PAR_LIEU - 1]; 8] = [
    // ------------------------------------------------ Clairière
    [
        ("Morning pluck", "Pluck du matin", &[(LUMIERE, "42 %"), (MEMOIRE, "12 %"), (DECLIN, "700 ms"), (MAINTIEN, "0 %"), (RELACHE, "500 ms"), (CLOCHE, "20 %"), (ONDE, "62 %"), (ESSAIM, "3"), (LARGEUR, "65 %"), (BALAYAGE, "+2.5"), (DUREE, "260 ms"), (ECHO, "56 %")]),
        ("Sunbeam lead", "Lead plein soleil", &[(LUMIERE, "58 %"), (MEMOIRE, "8 %"), (ATTAQUE, "8 ms"), (DECLIN, "3 s"), (MAINTIEN, "78 %"), (RELACHE, "420 ms"), (SUB, "30 %"), (ONDE, "72 %"), (ESSAIM, "3"), (LARGEUR, "40 %"), (GLISSE, "150 ms"), (VIBRATO, "14"), (ECHO, "50 %"), (TEMPS_ECHO, "1/4")]),
        ("Meadow pad", "Nappe des prés", &[(LUMIERE, "42 %"), (DISTANCE, "60 %"), (MEMOIRE, "20 %"), (ATTAQUE, "900 ms"), (DECLIN, "6 s"), (MAINTIEN, "90 %"), (RELACHE, "4 s"), (SUB, "35 %"), (SOUFFLE, "22 %"), (ONDE, "38 %"), (ESSAIM, "7"), (LARGEUR, "100 %"), (BALAYAGE, "-1"), (DUREE, "3 s")]),
        ("Toy piano", "Piano jouet", &[(LUMIERE, "56 %"), (DISTANCE, "22 %"), (MEMOIRE, "35 %"), (DECLIN, "1.8 s"), (RELACHE, "600 ms"), (CORPS, "14 %"), (SUB, "0 %"), (CLOCHE, "92 %"), (FRAPPE, "45 %"), (ECHO, "20 %")]),
        ("Oak bass", "Basse de chêne", &[(LUMIERE, "26 %"), (DERIVE, "20 %"), (DISTANCE, "5 %"), (MEMOIRE, "0 %"), (DECLIN, "2.4 s"), (MAINTIEN, "55 %"), (RELACHE, "180 ms"), (CORPS, "80 %"), (SUB, "100 %"), (ESSAIM, "1"), (LARGEUR, "0 %"), (BALAYAGE, "+1.8"), (DUREE, "300 ms"), (CHALEUR, "38 %"), (ECHO, "0 %")]),
        ("Found cassette", "Cassette retrouvée", &[(LUMIERE, "42 %"), (DERIVE, "75 %"), (MEMOIRE, "88 %"), (DECLIN, "2.5 s"), (CLOCHE, "18 %"), (ONDE, "36 %"), (CHALEUR, "25 %")]),
    ],
    // ------------------------------------------------ Aube
    [
        ("First light", "Première lueur", &[(LUMIERE, "50 %"), (DISTANCE, "72 %"), (ATTAQUE, "1.6 s"), (MAINTIEN, "92 %"), (RELACHE, "6 s"), (CLOCHE, "34 %"), (SOUFFLE, "15 %")]),
        ("Chamber strings", "Cordes de chambre", &[(LUMIERE, "60 %"), (DISTANCE, "34 %"), (ATTAQUE, "90 ms"), (RELACHE, "600 ms"), (SUB, "20 %"), (FRAPPE, "10 %"), (ESSAIM, "3"), (LARGEUR, "55 %"), (BALAYAGE, "0"), (VIBRATO, "13")]),
        ("Dawn keys", "Touches de l'aube", &[(LUMIERE, "40 %"), (DERIVE, "10 %"), (DISTANCE, "26 %"), (MEMOIRE, "12 %"), (ATTAQUE, "1.5 ms"), (DECLIN, "4.5 s"), (MAINTIEN, "0 %"), (RELACHE, "400 ms"), (CORPS, "95 %"), (SUB, "25 %"), (CLOCHE, "8 %"), (SOUFFLE, "0 %"), (FRAPPE, "20 %"), (ONDE, "22 %"), (ESSAIM, "1"), (LARGEUR, "30 %"), (BALAYAGE, "+1.6"), (DUREE, "600 ms"), (VIBRATO, "0"), (CHALEUR, "20 %"), (ECHO, "0 %")]),
        ("Golden brass", "Cuivres dorés", &[(LUMIERE, "58 %"), (DISTANCE, "24 %"), (ATTAQUE, "45 ms"), (DECLIN, "1.2 s"), (MAINTIEN, "70 %"), (RELACHE, "360 ms"), (SUB, "55 %"), (SOUFFLE, "0 %"), (ONDE, "88 %"), (ESSAIM, "2"), (LARGEUR, "35 %"), (RESONANCE, "16 %"), (BALAYAGE, "-2"), (DUREE, "240 ms"), (VIBRATO, "6"), (CHALEUR, "48 %"), (ECHO, "14 %")]),
        ("Dew bells", "Cloches de rosée", &[(DISTANCE, "45 %"), (ATTAQUE, "1.5 ms"), (DECLIN, "6 s"), (MAINTIEN, "0 %"), (RELACHE, "2 s"), (CORPS, "0 %"), (SUB, "0 %"), (CLOCHE, "100 %"), (SOUFFLE, "0 %"), (FRAPPE, "12 %")]),
        ("Low cellos", "Violoncelles", &[(LUMIERE, "36 %"), (DISTANCE, "38 %"), (ATTAQUE, "160 ms"), (RELACHE, "900 ms"), (SUB, "75 %"), (SOUFFLE, "14 %"), (ESSAIM, "3"), (LARGEUR, "35 %"), (BALAYAGE, "-0.6"), (VIBRATO, "16"), (CHALEUR, "15 %")]),
    ],
    // ------------------------------------------------ Source
    [
        ("Ice keys", "Touches de glace", &[(LUMIERE, "62 %"), (DISTANCE, "40 %"), (DECLIN, "2.4 s"), (RELACHE, "900 ms"), (CORPS, "45 %"), (CLOCHE, "72 %"), (ESSAIM, "3"), (ECHO, "45 %"), (TEMPS_ECHO, "1/8")]),
        ("Singing bowl", "Bol chantant", &[(LUMIERE, "40 %"), (DISTANCE, "72 %"), (ATTAQUE, "350 ms"), (DECLIN, "20 s"), (RELACHE, "8 s"), (SUB, "20 %"), (CLOCHE, "100 %"), (FRAPPE, "0 %"), (VIBRATO, "9"), (ECHO, "0 %")]),
        ("Deep pool", "Bassin profond", &[(LUMIERE, "24 %"), (DISTANCE, "66 %"), (DECLIN, "8 s"), (MAINTIEN, "30 %"), (CORPS, "30 %"), (SUB, "85 %"), (CLOCHE, "45 %"), (ONDE, "30 %")]),
        ("Dripping cave", "Grotte qui goutte", &[(LUMIERE, "58 %"), (DISTANCE, "62 %"), (DECLIN, "300 ms"), (RELACHE, "240 ms"), (CLOCHE, "90 %"), (FRAPPE, "60 %"), (ECHO, "84 %"), (TEMPS_ECHO, "1/8T")]),
        ("Crystal pad", "Nappe de cristal", &[(LUMIERE, "56 %"), (DISTANCE, "60 %"), (ATTAQUE, "1.2 s"), (DECLIN, "6 s"), (MAINTIEN, "85 %"), (RELACHE, "5 s"), (CORPS, "78 %"), (CLOCHE, "40 %"), (ONDE, "62 %"), (ESSAIM, "7"), (LARGEUR, "100 %")]),
        ("Frost pluck", "Pluck de givre", &[(LUMIERE, "52 %"), (DISTANCE, "36 %"), (DECLIN, "520 ms"), (RELACHE, "400 ms"), (CORPS, "85 %"), (CLOCHE, "35 %"), (ONDE, "72 %"), (ESSAIM, "3"), (BALAYAGE, "+2"), (DUREE, "220 ms"), (ECHO, "60 %"), (TEMPS_ECHO, "1/8.")]),
    ],
    // ------------------------------------------------ Brume
    [
        ("Close choir", "Chœur tout près", &[(LUMIERE, "60 %"), (DISTANCE, "26 %"), (ATTAQUE, "110 ms"), (RELACHE, "700 ms"), (ESSAIM, "5"), (LARGEUR, "70 %"), (VIBRATO, "14")]),
        ("One voice", "Une seule voix", &[(LUMIERE, "52 %"), (DISTANCE, "50 %"), (ATTAQUE, "130 ms"), (RELACHE, "900 ms"), (SOUFFLE, "26 %"), (ESSAIM, "1"), (LARGEUR, "0 %"), (VIBRATO, "32"), (GLISSE, "240 ms")]),
        ("Ghost organ", "Orgue fantôme", &[(LUMIERE, "55 %"), (DISTANCE, "60 %"), (ATTAQUE, "12 ms"), (MAINTIEN, "100 %"), (RELACHE, "300 ms"), (SUB, "60 %"), (ONDE, "68 %"), (ESSAIM, "2"), (LARGEUR, "40 %"), (VIBRATO, "0")]),
        ("Breathing fog", "Souffle de brume", &[(DISTANCE, "78 %"), (ATTAQUE, "1.8 s"), (RELACHE, "7 s"), (CORPS, "50 %"), (SOUFFLE, "85 %"), (BALAYAGE, "-2"), (DUREE, "5 s")]),
        ("Vocal pluck", "Pluck de voix", &[(LUMIERE, "68 %"), (DISTANCE, "34 %"), (ATTAQUE, "1.5 ms"), (DECLIN, "1.2 s"), (MAINTIEN, "0 %"), (RELACHE, "600 ms"), (CORPS, "100 %"), (SUB, "30 %"), (FRAPPE, "30 %"), (BALAYAGE, "+1"), (DUREE, "400 ms"), (ESSAIM, "3"), (ECHO, "62 %"), (TEMPS_ECHO, "1/8.")]),
        ("Frozen bells", "Cloches gelées", &[(LUMIERE, "56 %"), (DISTANCE, "72 %"), (ATTAQUE, "1.5 ms"), (DECLIN, "6 s"), (MAINTIEN, "25 %"), (CORPS, "28 %"), (CLOCHE, "90 %")]),
    ],
    // ------------------------------------------------ Pluie
    [
        ("Rosewood marimba", "Marimba", &[(LUMIERE, "46 %"), (DISTANCE, "40 %"), (DECLIN, "2.5 s"), (SUB, "45 %"), (CLOCHE, "76 %"), (FRAPPE, "55 %"), (ECHO, "14 %")]),
        ("Rain on leaves", "Pluie sur les feuilles", &[(LUMIERE, "68 %"), (DISTANCE, "50 %"), (DECLIN, "260 ms"), (RELACHE, "200 ms"), (CLOCHE, "76 %"), (FRAPPE, "70 %"), (ECHO, "88 %"), (TEMPS_ECHO, "1/16")]),
        ("Bamboo flute", "Flûte de bambou", &[(LUMIERE, "54 %"), (DISTANCE, "50 %"), (ATTAQUE, "45 ms"), (DECLIN, "3 s"), (MAINTIEN, "78 %"), (RELACHE, "380 ms"), (CORPS, "88 %"), (CLOCHE, "0 %"), (SOUFFLE, "50 %"), (FRAPPE, "30 %"), (ESSAIM, "1"), (LARGEUR, "15 %"), (BALAYAGE, "0"), (VIBRATO, "16"), (GLISSE, "90 ms"), (ECHO, "35 %")]),
        ("Old music box", "Vieille boîte à musique", &[(LUMIERE, "84 %"), (DERIVE, "60 %"), (MEMOIRE, "62 %"), (CLOCHE, "70 %"), (FRAPPE, "18 %"), (ECHO, "30 %")]),
        ("Log drum", "Tambour de bois", &[(LUMIERE, "34 %"), (DISTANCE, "16 %"), (MEMOIRE, "8 %"), (DECLIN, "900 ms"), (RELACHE, "260 ms"), (SUB, "100 %"), (CLOCHE, "48 %"), (FRAPPE, "100 %"), (BALAYAGE, "+2"), (DUREE, "120 ms"), (CHALEUR, "42 %"), (ECHO, "10 %")]),
        ("Wooden organ", "Orgue de bois", &[(LUMIERE, "50 %"), (DISTANCE, "36 %"), (ATTAQUE, "10 ms"), (DECLIN, "3 s"), (MAINTIEN, "90 %"), (RELACHE, "240 ms"), (CORPS, "90 %"), (CLOCHE, "18 %"), (FRAPPE, "26 %"), (ONDE, "58 %"), (ESSAIM, "2"), (BALAYAGE, "0"), (ECHO, "0 %")]),
    ],
    // ------------------------------------------------ Lucioles
    [
        ("Ocarina", "Ocarina", &[(LUMIERE, "62 %"), (ATTAQUE, "25 ms"), (RELACHE, "300 ms"), (SOUFFLE, "16 %"), (ONDE, "24 %"), (VIBRATO, "14"), (ECHO, "40 %")]),
        ("Wind in a bottle", "Vent en bouteille", &[(LUMIERE, "36 %"), (DISTANCE, "60 %"), (ATTAQUE, "80 ms"), (RELACHE, "700 ms"), (CORPS, "100 %"), (SOUFFLE, "42 %"), (FRAPPE, "20 %"), (ONDE, "0 %"), (RESONANCE, "60 %"), (VIBRATO, "0"), (GLISSE, "Off")]),
        ("Night music box", "Boîte à musique", &[(LUMIERE, "72 %"), (MEMOIRE, "20 %"), (ATTAQUE, "1.5 ms"), (DECLIN, "2.4 s"), (MAINTIEN, "0 %"), (RELACHE, "1.6 s"), (CORPS, "0 %"), (CLOCHE, "100 %"), (SOUFFLE, "0 %"), (FRAPPE, "40 %"), (GLISSE, "Off"), (ECHO, "15 %")]),
        ("Firefly lead", "Lead luciole", &[(LUMIERE, "62 %"), (MAINTIEN, "92 %"), (SOUFFLE, "8 %"), (ONDE, "82 %"), (ESSAIM, "3"), (LARGEUR, "45 %"), (VIBRATO, "24"), (GLISSE, "210 ms"), (CHALEUR, "18 %"), (ECHO, "62 %"), (TEMPS_ECHO, "1/4.")]),
        ("Owl call", "Appel du hibou", &[(LUMIERE, "30 %"), (DISTANCE, "76 %"), (ATTAQUE, "90 ms"), (SUB, "62 %"), (SOUFFLE, "48 %"), (ONDE, "14 %"), (VIBRATO, "8"), (GLISSE, "300 ms")]),
        ("Moon pad", "Nappe de lune", &[(LUMIERE, "54 %"), (DISTANCE, "74 %"), (ATTAQUE, "1.4 s"), (MAINTIEN, "90 %"), (RELACHE, "5 s"), (SOUFFLE, "30 %"), (ONDE, "58 %"), (ESSAIM, "5"), (LARGEUR, "95 %"), (GLISSE, "Off")]),
    ],
    // ------------------------------------------------ Miroir
    [
        ("Supersaw sky", "Ciel de supersaw", &[(LUMIERE, "80 %"), (ATTAQUE, "10 ms"), (MAINTIEN, "100 %"), (RELACHE, "800 ms"), (SUB, "35 %"), (ONDE, "56 %"), (BALAYAGE, "0"), (ECHO, "45 %")]),
        ("Acid dew", "Rosée acide", &[(LUMIERE, "36 %"), (DISTANCE, "20 %"), (DECLIN, "900 ms"), (MAINTIEN, "35 %"), (RELACHE, "150 ms"), (SUB, "30 %"), (ESSAIM, "1"), (LARGEUR, "0 %"), (RESONANCE, "72 %"), (BALAYAGE, "+3.2"), (DUREE, "450 ms"), (GLISSE, "120 ms"), (CHALEUR, "52 %"), (ECHO, "40 %")]),
        ("Rave stab", "Stab de rave", &[(LUMIERE, "70 %"), (DISTANCE, "36 %"), (DECLIN, "480 ms"), (MAINTIEN, "0 %"), (RELACHE, "260 ms"), (SUB, "10 %"), (ONDE, "78 %"), (BALAYAGE, "+1.6"), (DUREE, "240 ms"), (CHALEUR, "45 %"), (ECHO, "40 %")]),
        ("Crystal arp", "Arp de cristal", &[(LUMIERE, "58 %"), (DECLIN, "1.1 s"), (MAINTIEN, "0 %"), (CORPS, "36 %"), (SUB, "10 %"), (CLOCHE, "85 %"), (ESSAIM, "3"), (ECHO, "72 %")]),
        ("Growling bass", "Basse qui gronde", &[(LUMIERE, "28 %"), (DERIVE, "75 %"), (DISTANCE, "8 %"), (MEMOIRE, "0 %"), (DECLIN, "3 s"), (MAINTIEN, "92 %"), (RELACHE, "200 ms"), (SUB, "78 %"), (ESSAIM, "3"), (LARGEUR, "30 %"), (BALAYAGE, "+0.8"), (CHALEUR, "55 %"), (ECHO, "0 %")]),
        ("Slow sunrise", "Soleil lent", &[(LUMIERE, "70 %"), (DISTANCE, "62 %"), (ATTAQUE, "2 s"), (MAINTIEN, "95 %"), (RELACHE, "3 s"), (RESONANCE, "30 %"), (BALAYAGE, "-3"), (DUREE, "6 s")]),
    ],
    // ------------------------------------------------ Rivière
    [
        ("Electric piano", "Piano électrique", &[(DERIVE, "18 %"), (DISTANCE, "20 %"), (MEMOIRE, "8 %"), (DECLIN, "5 s"), (MAINTIEN, "0 %"), (RELACHE, "450 ms"), (CORPS, "30 %"), (SUB, "15 %"), (CLOCHE, "50 %"), (ONDE, "0 %"), (ESSAIM, "1"), (LARGEUR, "40 %"), (CHALEUR, "38 %"), (ECHO, "0 %")]),
        ("Vibraphone", "Vibraphone", &[(LUMIERE, "44 %"), (DISTANCE, "50 %"), (DECLIN, "9 s"), (RELACHE, "3 s"), (CORPS, "0 %"), (CLOCHE, "88 %"), (FRAPPE, "14 %"), (ONDE, "26 %"), (VIBRATO, "8"), (ECHO, "0 %")]),
        ("Drifting pad", "Nappe qui dérive", &[(DERIVE, "70 %"), (DISTANCE, "62 %"), (ATTAQUE, "1.1 s"), (MAINTIEN, "88 %"), (RELACHE, "5 s"), (CORPS, "80 %"), (CLOCHE, "20 %"), (ESSAIM, "7"), (LARGEUR, "100 %")]),
        ("Reed organ", "Harmonium", &[(LUMIERE, "54 %"), (ATTAQUE, "60 ms"), (DECLIN, "3 s"), (MAINTIEN, "95 %"), (RELACHE, "300 ms"), (CORPS, "88 %"), (CLOCHE, "0 %"), (SOUFFLE, "14 %"), (ONDE, "72 %"), (ECHO, "0 %")]),
        ("Soft sub", "Sub tout doux", &[(LUMIERE, "30 %"), (DISTANCE, "6 %"), (MEMOIRE, "0 %"), (DECLIN, "4 s"), (MAINTIEN, "80 %"), (RELACHE, "220 ms"), (CORPS, "22 %"), (SUB, "100 %"), (CLOCHE, "16 %"), (ESSAIM, "1"), (LARGEUR, "0 %"), (CHALEUR, "24 %"), (ECHO, "0 %")]),
        ("Rainy day keys", "Clavier de pluie", &[(LUMIERE, "42 %"), (DERIVE, "62 %"), (MEMOIRE, "78 %"), (CLOCHE, "72 %"), (CHALEUR, "30 %"), (ECHO, "20 %")]),
    ],
];

/// Les sons des huit lieux, sept par lieu, puis ceux de la personne.
pub fn tous() -> Vec<Son> {
    let mut l = Vec::with_capacity(8 * PAR_LIEU + PLACES);
    for (lieu, prets) in PRETS.iter().enumerate() {
        let (en, fr) = LIEUX[lieu].son;
        for &(en, fr, regle) in [(en, fr, &[][..])].iter().chain(prets) {
            let mut v = TENUS.map(|p| origine(lieu, p));
            for &(p, t) in regle { v[TENUS.iter().position(|q| *q == p).unwrap()] = depuis_texte(p, t).unwrap_or_else(|| panic!("{en} : {t}")); }
            l.push(Son { lieu, en: en.into(), fr: fr.into(), a_moi: false, v });
        }
    }
    l.extend(lit(&std::fs::read_to_string(fichier()).unwrap_or_default()));
    l
}

/// Un scénario et un essai ont leur propre liste : jamais celle de la personne.
pub static AILLEURS: OnceLock<PathBuf> = OnceLock::new();
fn fichier() -> PathBuf { AILLEURS.get().cloned().unwrap_or_else(|| crate::app::memoire().with_file_name("Peace Melody - Sons.txt")) }

/// Un son par ligne : nom anglais|nom français|lieu|réglages.
fn lit(t: &str) -> Vec<Son> {
    t.lines().filter_map(|l| {
        let mut m = l.split('|');
        let (en, fr, lieu, regle) = (m.next()?, m.next()?, m.next()?.parse().ok().filter(|l| *l < 8usize)?, m.next()?);
        let mut v = TENUS.map(|p| origine(lieu, p));
        for (cle, x) in regle.split_whitespace().filter_map(|r| r.split_once('=')) {
            if let (Some(k), Ok(x)) = (TENUS.iter().position(|p| LISTE[*p].cle == cle), x.parse::<f32>()) && x.is_finite() { v[k] = x.clamp(0.0, 1.0); }
        }
        Some(Son { lieu, en: en.into(), fr: fr.into(), a_moi: true, v })
    }).collect()
}

/// Garde un son. Il prend le nom de celui d'où il vient, avec un numéro. None : la liste est pleine.
pub fn garde(de: &Son, v: [f32; 25]) -> std::io::Result<Option<Son>> {
    let racine = |n: &str| n.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ').to_string();
    let t = std::fs::read_to_string(fichier()).unwrap_or_default();
    let (en, fr, l) = (racine(&de.en), racine(&de.fr), lit(&t));
    if l.len() >= PLACES { return Ok(None); }
    let n = (2..).find(|n| l.iter().all(|s| s.en != format!("{en} {n}"))).unwrap_or(2);
    let s = Son { lieu: de.lieu, en: format!("{en} {n}"), fr: format!("{fr} {n}"), a_moi: true, v };
    ajoute(&s, &t)?;
    Ok(Some(s))
}

/// Écrit un son à la suite de `t`, sans jamais réécrire ceux d'avant, et sur une ligne à lui même si la dernière est coupée.
fn ajoute(s: &Son, t: &str) -> std::io::Result<()> {
    let f = fichier();
    let regle: Vec<String> = TENUS.iter().zip(s.v).map(|(p, v)| format!("{}={v}", LISTE[*p].cle)).collect();
    if let Some(d) = f.parent() { std::fs::create_dir_all(d)?; }
    let bout = if t.is_empty() || t.ends_with('\n') { "" } else { "\n" };
    writeln!(std::fs::OpenOptions::new().create(true).append(true).open(f)?, "{bout}{}|{}|{}|{}", s.en, s.fr, s.lieu, regle.join(" "))
}

/// Remet un son qu'on avait retiré. Faux : la liste est pleine.
pub fn remet(s: &Son) -> std::io::Result<bool> {
    let t = std::fs::read_to_string(fichier()).unwrap_or_default();
    let l = lit(&t);
    if l.iter().all(|q| q.en != s.en) { if l.len() >= PLACES { return Ok(false); } ajoute(s, &t)?; }
    Ok(true)
}

/// Réécrit la liste ligne par ligne, sans jamais laisser un fichier à moitié écrit.
fn reecrit(ligne: impl Fn(&str) -> Option<String>) -> std::io::Result<()> {
    let f = fichier();
    let t: String = std::fs::read_to_string(&f)?.lines().filter_map(|l| ligne(l).map(|l| l + "\n")).collect();
    let neuf = f.with_extension("neuf");
    std::fs::write(&neuf, t)?;
    std::fs::rename(neuf, f)
}

pub fn jette(en: &str) -> std::io::Result<()> { reecrit(|l| (l.split('|').next() != Some(en)).then(|| l.into())) }

/// Donne à un son gardé le nom choisi, le même dans les deux langues. Faux : un autre son l'a déjà.
pub fn renomme(en: &str, nom: &str) -> std::io::Result<bool> {
    if tous().iter().any(|s| s.en != en && (s.en == nom || s.fr == nom)) { return Ok(false); }
    reecrit(|l| Some(match l.splitn(3, '|').collect::<Vec<_>>()[..] { [e, _, reste] if e == en => format!("{nom}|{nom}|{reste}"), _ => l.into() }))?;
    Ok(true)
}

#[test]
fn sons_prets_et_gardes() {
    use crate::vue::texte::{Police, largeur, sait_ecrire};
    let f = std::env::temp_dir().join(format!("peace-melody-sons-{}.txt", std::process::id()));
    AILLEURS.set(f.clone()).unwrap();
    let l = tous();
    assert_eq!(l.len(), 8 * PAR_LIEU);
    for (k, s) in l.iter().enumerate() {
        assert_eq!(s.lieu, k / PAR_LIEU);
        for n in [&s.en, &s.fr] {
            assert!(sait_ecrire(n), "{n}");
            assert!(largeur(Police::Texte, 21.0, n) < 205.0, "{n} : {}", largeur(Police::Texte, 21.0, n));
        }
        for t in &l[..k] { assert!(s.en != t.en && s.fr != t.fr, "{} deux fois", s.en); assert!(s.lieu != t.lieu || s.v.iter().zip(t.v).map(|(a, b)| (a - b).abs()).sum::<f32>() > 0.8, "{} et {} se ressemblent", s.en, t.en); }
    }
    // garder, retrouver, garder encore, retirer
    let mut v = l[1].v;
    v[7] = 0.123;
    let a = garde(&l[1], v).unwrap().unwrap();
    let b = garde(&a, l[1].v).unwrap().unwrap();
    assert_eq!((a.en.as_str(), b.en.as_str(), b.fr.as_str()), ("Morning pluck 2", "Morning pluck 3", "Pluck du matin 3"));
    assert_eq!(tous()[8 * PAR_LIEU..], [a.clone(), b.clone()]);
    jette(&a.en).unwrap();
    assert!(remet(&a).unwrap() && remet(&a).unwrap());
    assert_eq!(tous()[8 * PAR_LIEU..], [b.clone(), a.clone()]);
    jette(&a.en).unwrap();
    // son nom à soi, sauf si un autre son l'a déjà
    assert!(renomme(&b.en, "Forêt = à moi").unwrap() && !renomme("Forêt = à moi", "Pluck du matin").unwrap());
    assert_eq!(tous()[8 * PAR_LIEU..], [Son { en: "Forêt = à moi".into(), fr: "Forêt = à moi".into(), ..b.clone() }]);
    assert!(renomme("Forêt = à moi", &b.en).unwrap());
    assert_eq!(garde(&b, v).unwrap().unwrap().en, "Morning pluck 2");
    for _ in 2..PLACES { garde(&b, v).unwrap().unwrap(); }
    assert!(garde(&b, v).unwrap().is_none() && !remet(&l[1]).unwrap());
    // une ligne abîmée n'emporte pas les autres
    std::fs::write(&f, "n'importe quoi\nA|A|9|\nB 2|B 2|3|sub=0.5 inconnu=1 echo=NaN").unwrap();
    let l = tous();
    assert_eq!((l.len(), l[56].lieu, l[56].v[10], l[56].v[23]), (57, 3, 0.5, origine(3, ECHO)));
    assert_eq!(garde(&b, v).unwrap(), tous().get(57).cloned());
    std::fs::remove_file(f).unwrap();
}
