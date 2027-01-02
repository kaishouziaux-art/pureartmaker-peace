//! Un sample, et ce qu'on a compris de lui : ses frappes, son tempo, sa tonalité.
use super::fft::{C, Fft};
use std::f32::consts::TAU;

/// Une chanson entière tient dedans ; le reste est coupé.
pub const DUREE_MAX: f32 = 600.0;
/// Points par sommet, pour dessiner l'onde.
pub const CRETE: usize = 128;

#[derive(Clone)]
pub struct Sample {
    pub nom: String,
    pub sr: f32,
    pub g: Vec<f32>,
    pub d: Vec<f32>,
    pub gain: f32,
    pub bpm: f32,
    /// Où tombe le premier temps, en points.
    pub debut: f64,
    /// La tonique (0 : do) et le mode.
    pub ton: u8,
    pub mineur: bool,
    /// Chaque frappe : où, et sa force de 0 à 1.
    pub frappes: Vec<(f64, f32)>,
    pub cretes: Vec<f32>,
    /// Le fichier d'origine, s'il est déjà compressé : on le range tel quel dans le projet.
    pub fichier: Option<Vec<u8>>,
}

/// Le tempo et la tonalité écrits dans un nom de fichier : « Soul loop 92bpm F#m ».
pub fn indices(nom: &str) -> (Option<f32>, Option<(u8, bool)>) {
    let bas = nom.to_lowercase();
    let bpm = bas.find("bpm").and_then(|k| {
        let avant: String = bas[..k].trim_end_matches([' ', '_', '-']).chars().rev().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<Vec<_>>().into_iter().rev().collect();
        let apres: String = bas[k + 3..].trim_start_matches([' ', '_', '-']).chars().take_while(char::is_ascii_digit).collect();
        avant.parse().ok().or_else(|| apres.parse().ok()).filter(|b: &f32| (40.0..=240.0).contains(b))
    });
    let mots: Vec<&str> = nom.split(|c: char| !c.is_ascii_alphanumeric() && c != '#').filter(|m| !m.is_empty()).collect();
    let ton = mots.iter().enumerate().find_map(|(k, m)| {
        let mut c = m.chars();
        let base = match c.next()? { 'C' => 0, 'D' => 2, 'E' => 4, 'F' => 5, 'G' => 7, 'A' => 9, 'B' => 11, _ => return None };
        let r = c.as_str();
        let (a, r) = if let Some(r) = r.strip_prefix('#') { (1, r) } else if let Some(r) = r.strip_prefix('b') { (11, r) } else { (0, r) };
        let suite = mots.get(k + 1).map(|m| m.to_lowercase()).unwrap_or_default();
        let mineur = match r { "m" => true, "" => match suite.as_str() { "min" | "minor" | "mineur" => true, "maj" | "major" | "majeur" => false, _ if a > 0 && bpm.is_some() => false, _ => return None }, r => match r.to_lowercase().as_str() { "min" | "minor" => true, "maj" | "major" => false, _ => return None } };
        Some((((base + a) % 12) as u8, mineur))
    });
    (bpm, ton)
}

const SAUT: usize = 512;
/// La force des attaques, tous les 512 points.
fn attaques(m: &[f32]) -> Vec<f32> {
    const N: usize = 2048;
    let (f, mut x, mut avant) = (Fft::nouvelle(N), vec![C::default(); N], vec![0.0f32; N / 2]);
    let w: Vec<f32> = (0..N).map(|k| 0.5 - 0.5 * (TAU * k as f32 / N as f32).cos()).collect();
    let mut o: Vec<f32> = (0..m.len().div_ceil(SAUT)).map(|t| {
        let z = (t * SAUT) as isize - N as isize / 2;
        for (k, (x, w)) in x.iter_mut().zip(&w).enumerate() { *x = C { re: usize::try_from(z + k as isize).ok().and_then(|k| m.get(k)).copied().unwrap_or(0.0) * w, im: 0.0 }; }
        f.va(&mut x);
        let mut s = 0.0;
        for (a, x) in avant.iter_mut().zip(&x) { let v = (1.0 + 8.0 * x.carre().sqrt()).ln(); s += (v - *a).max(0.0); *a = v; }
        s
    }).collect();
    // ce qui dépasse de la moyenne autour
    let mut somme = vec![0.0f64; o.len() + 1];
    for (k, v) in o.iter().enumerate() { somme[k + 1] = somme[k] + *v as f64; }
    let n = o.len();
    for (k, v) in o.iter_mut().enumerate() { let (a, b) = (k.saturating_sub(18), (k + 19).min(n)); *v = (*v - ((somme[b] - somme[a]) / (b - a) as f64) as f32 * 1.15).max(0.0); }
    let fort = { let mut v: Vec<f32> = o.iter().copied().filter(|v| *v > 0.0).collect(); v.sort_by(f32::total_cmp); v.get(v.len() * 98 / 100).copied().unwrap_or(1.0).max(1e-6) };
    for v in &mut o { *v = (*v / fort).min(1.5); }
    o
}

/// À quel point les attaques tombent `f` fois par image.
fn pouls(e: &[f32], f: f64) -> f32 {
    let (mut re, mut im) = (0.0f64, 0.0f64);
    let (s, c) = (std::f64::consts::TAU * f).sin_cos();
    let (mut a, mut b) = (1.0f64, 0.0f64);
    for v in e { re += *v as f64 * a; im += *v as f64 * b; (a, b) = (a * c - b * s, a * s + b * c); }
    (re * re + im * im).sqrt() as f32
}
fn tempo(e: &[f32], ips: f32) -> f32 {
    // une grande minute au milieu suffit pour le chercher
    let n = (ips * 70.0) as usize;
    let e = if e.len() > n { &e[(e.len() - n) / 2..][..n] } else { e };
    let score = |b: f32| { let f = (b / 60.0 / ips) as f64; let gout = (-0.5 * ((b / 104.0).log2() / 0.75).powi(2)).exp(); (pouls(e, f) + 0.7 * pouls(e, 2.0 * f) + 0.5 * pouls(e, 4.0 * f)) * gout };
    let pas = (20.0 / (e.len() as f32 / ips)).clamp(0.15, 1.0);
    let gros = (0..).map(|k| 62.0 + k as f32 * pas).take_while(|b| *b < 190.0).map(|b| (b, score(b))).fold((90.0, 0.0), |a, b| if b.1 > a.1 { b } else { a }).0;
    let fin = (-60..=60).map(|k| gros + pas * k as f32 / 40.0).map(|b| (b, score(b))).fold((gros, 0.0), |a, b| if b.1 > a.1 { b } else { a }).0;
    if (fin - fin.round()).abs() < 0.12 { fin.round() } else { (fin * 10.0).round() / 10.0 }
}

/// La tonalité : quelles notes on entend le plus.
fn tonalite(m: &[f32], sr: f32) -> (u8, bool) {
    let n = ((sr * 0.18) as usize).next_power_of_two();
    let f = Fft::nouvelle(n);
    let (tours, mut chroma) = ((m.len() / n).clamp(1, 260), [0.0f32; 12]);
    let mut x = vec![C::default(); n];
    for t in 0..tours {
        let z = (m.len().saturating_sub(n)) / tours.max(1) * t;
        for (k, x) in x.iter_mut().enumerate() { *x = C { re: m.get(z + k).copied().unwrap_or(0.0) * (0.5 - 0.5 * (TAU * k as f32 / n as f32).cos()), im: 0.0 }; }
        f.va(&mut x);
        let s: Vec<f32> = x[..n / 2].iter().map(|v| v.carre().sqrt()).collect();
        let (hz, mut ici) = (sr / n as f32, [0.0f32; 12]);
        for k in ((60.0 / hz) as usize).max(2)..((2100.0 / hz) as usize).min(s.len() - 2) {
            if s[k] < s[k - 1] || s[k] <= s[k + 1] { continue; }
            let (a, b, c) = ((s[k - 1] + 1e-9).ln(), (s[k] + 1e-9).ln(), (s[k + 1] + 1e-9).ln());
            let note = 69.0 + 12.0 * ((k as f32 + 0.5 * (a - c) / (a - 2.0 * b + c).min(-1e-6)) * hz / 440.0).log2();
            let juste = 1.0 - 1.6 * (note - note.round()).abs();
            if juste > 0.0 { ici[(note.round() as i32).rem_euclid(12) as usize] += s[k].sqrt() * juste; }
        }
        let t = ici.iter().sum::<f32>().max(1e-9);
        let force = s.iter().sum::<f32>().sqrt();
        for (c, i) in chroma.iter_mut().zip(ici) { *c += i / t * force; }
    }
    // les profils de Krumhansl : combien on attend chaque note dans une tonalité
    const MAJ: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MIN: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let accord = |p: &[f32; 12], t: usize| {
        let (mp, mc) = (p.iter().sum::<f32>() / 12.0, chroma.iter().sum::<f32>() / 12.0);
        let (mut ab, mut bb) = (0.0, 0.0);
        for k in 0..12 { let (a, b) = (chroma[(k + t) % 12] - mc, p[k] - mp); ab += a * b; bb += b * b; }
        ab / bb.sqrt()
    };
    (0..24).map(|k| (k, accord(if k < 12 { &MAJ } else { &MIN }, k % 12))).fold((9, f32::MIN), |a, b| if b.1 > a.1 { b } else { a }).0.pipe()
}
trait Pipe { fn pipe(self) -> (u8, bool); }
impl Pipe for usize { fn pipe(self) -> (u8, bool) { ((self % 12) as u8, self >= 12) } }

impl Sample {
    /// Écoute le son et le comprend. `d` : vide s'il est mono.
    pub fn nouveau(nom: &str, sr: f32, mut g: Vec<f32>, mut d: Vec<f32>, fichier: Option<Vec<u8>>) -> Option<Sample> {
        let mut s = Self::brut(nom, sr, std::mem::take(&mut g), std::mem::take(&mut d), fichier)?;
        let m: Vec<f32> = s.g.iter().zip(&s.d).map(|(a, b)| (a + b) * 0.5 * s.gain).collect();
        let (e, ips) = (attaques(&m), sr / SAUT as f32);
        s.frappes = (1..e.len().saturating_sub(1)).filter(|k| e[*k] > 0.16 && e[*k] >= e[k - 1] && e[*k] > e[k + 1]).map(|k| (s.affine(&m, k * SAUT), e[k].min(1.0))).collect();
        s.frappes.dedup_by(|b, a| b.0 - a.0 < sr as f64 * 0.045);
        let duree = s.g.len() as f32 / sr;
        let (dit, ton) = indices(nom);
        s.bpm = dit.unwrap_or_else(|| tempo(&e, ips));
        // une boucle bien coupée dure un nombre rond de mesures
        let boucle = [4.0f32, 8.0, 16.0, 32.0, 64.0].iter().map(|t| t * 60.0 / duree).find(|b| (60.0..190.0).contains(b) && [0.5, 1.0, 2.0].iter().any(|k| (b / (s.bpm * k)).log2().abs() < if *k == 1.0 { 0.035 } else { 0.012 }) && (dit.is_none() || (b / s.bpm - 1.0).abs() < 0.02));
        // combien ça frappe en moyenne sur les temps de cette grille : `o` et `pas` en images de l'analyse
        let somme = |o: f32, pas: f32| { let (mut k, mut v, mut n) = (o, 0.0, 0.0f32); while (k as usize) < e.len() { let i = k as usize; v += e[i].max(e.get(i + 1).copied().unwrap_or(0.0)); k += pas; n += 1.0; } v / n.max(1.0) };
        let mieux = |t: f32, max: f32| (0..64).map(|k| k as f32 / 64.0 * max).map(|o| (o, somme(o, t))).fold((0.0, -1.0), |a, b| if b.1 > a.1 { b } else { a });
        // et ses temps tombent sur les frappes dès le début, sinon c'est un extrait coupé n'importe où
        let libre = mieux(ips * 60.0 / s.bpm, ips * 60.0 / s.bpm).1;
        // une durée qui donne un tempo rond est déjà presque une preuve
        let boucle = boucle.filter(|b| dit.is_some() || (b - b.round()).abs() < 0.02 || mieux(ips * 60.0 / b, ips * 0.05).1 >= libre * 0.85 - 0.02);
        if let Some(b) = boucle { s.bpm = if (b - b.round()).abs() < 0.06 { b.round() } else { (b * 100.0).round() / 100.0 }; s.debut = 0.0; }
        else {
            // où tombent les temps : on essaie tous les décalages, puis lequel des quatre est le premier
            let t = ips * 60.0 / s.bpm;
            let o = mieux(t, t).0;
            // après un silence, la première frappe est presque toujours le premier temps
            let tot = s.frappes.iter().find(|f| f.1 > 0.3).map_or(-1e9, |f| f.0 as f32 / SAUT as f32);
            // la caisse claire frappe fort sur deux et quatre : ce sont les graves qui disent où est le un
            let (mut a, mut b, pole) = (0.0f32, 0.0f32, 1.0 - (-TAU * 130.0 / sr).exp());
            let graves: Vec<f32> = m.chunks(SAUT).map(|c| (c.iter().map(|v| { a += (v - a) * pole; b += (a - b) * pole; b * b }).sum::<f32>() / c.len() as f32).sqrt()).collect();
            let monte = |o: f32| { let (mut k, mut v, mut n) = (o, 0.0, 0.0f32); while (k as usize) < graves.len() { let i = k as usize; let l = |i: usize| graves.get(i).copied().unwrap_or(0.0); v += (l(i + 3).max(l(i + 5)) - l(i.saturating_sub(3))).max(0.0) + 0.3 * l(i + 5); k += 4.0 * t; n += 1.0; } v / n.max(1.0) };
            let un = (0..4).map(|k| { let p = o + k as f32 * t; (k, somme(p, 4.0 * t).max(0.02).powf(0.35) * monte(p).max(1e-5) * if (p - tot).abs() < t * 0.12 { 1.4 } else { 1.0 }) }).fold((0, -1.0), |a, b| if b.1 > a.1 * 1.04 { b } else { a }).0;
            s.debut = s.colle((o + un as f32 * t) as f64 * SAUT as f64, 0.1);
        }
        (s.ton, s.mineur) = ton.unwrap_or_else(|| tonalite(&m, sr));
        Some(s)
    }
    /// Sans rien chercher : un projet rouvert sait déjà tout.
    pub fn brut(nom: &str, sr: f32, mut g: Vec<f32>, mut d: Vec<f32>, fichier: Option<Vec<u8>>) -> Option<Sample> {
        if !(4_000.0..=768_000.0).contains(&sr) { return None; }
        g.truncate((sr * DUREE_MAX) as usize);
        for v in g.iter_mut().chain(&mut d) { if !v.is_finite() { *v = 0.0; } }
        if d.is_empty() { d = g.clone(); }
        d.resize(g.len(), 0.0);
        let crete = g.iter().chain(&d).fold(0.0f32, |a, v| a.max(v.abs()));
        if g.len() < (sr * 0.05) as usize || crete < 1e-5 { return None; }
        // tous les samples sortent à peu près aussi fort
        let n = (sr * 0.4) as usize;
        let mut r: Vec<f32> = g.chunks(n).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).collect();
        r.sort_by(f32::total_cmp);
        let gain = (0.17 / r[r.len() * 9 / 10].max(1e-6)).min(0.92 / crete);
        let cretes = g.chunks(CRETE).zip(d.chunks(CRETE)).map(|(a, b)| a.iter().chain(b).fold(0.0f32, |m, v| m.max(v.abs())) * gain).collect();
        Some(Sample { nom: nom.into(), sr, g, d, gain, bpm: 90.0, debut: 0.0, ton: 9, mineur: true, frappes: vec![], cretes, fichier })
    }
    /// Le vrai départ d'une frappe, au millième près : là où le volume monte le plus vite.
    fn affine(&self, m: &[f32], p: usize) -> f64 {
        let pas = (self.sr * 0.0015) as usize;
        let (a, b) = (p.saturating_sub(SAUT * 2), (p + SAUT).min(m.len()));
        let v: Vec<f32> = m[a..b].chunks(pas.max(1)).map(|c| c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32 + 1e-7).collect();
        let k = (2..v.len()).map(|k| (k, (v[k] + v.get(k + 1).unwrap_or(&v[k])) / (v[k - 1] + v[k - 2]))).fold((0, 0.0), |x, y| if y.1 > x.1 { y } else { x }).0;
        (a + k * pas).saturating_sub(pas) as f64
    }
    pub fn temps(&self, bpm: f32) -> f64 { self.sr as f64 * 60.0 / bpm as f64 }
    /// La frappe la plus proche, à moins de `part` temps. Sinon l'endroit demandé.
    pub fn colle(&self, p: f64, part: f64) -> f64 {
        let max = self.temps(self.bpm) * part;
        let k = self.frappes.partition_point(|f| f.0 < p - max);
        self.frappes[k..].iter().take_while(|f| f.0 <= p + max).max_by(|a, b| (a.1 as f64 - 0.6 * (a.0 - p).abs() / max).total_cmp(&(b.1 as f64 - 0.6 * (b.0 - p).abs() / max))).map_or(p, |f| f.0).max(0.0)
    }
    /// Le plus haut de l'onde entre deux endroits.
    pub fn crete(&self, a: f64, b: f64) -> f32 {
        let (a, b) = ((a.max(0.0) as usize / CRETE).min(self.cretes.len()), (b.max(0.0) as usize / CRETE + 1).min(self.cretes.len()));
        self.cretes[a.min(b)..b].iter().cloned().fold(0.0, f32::max)
    }
}

pub const NOTES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
pub fn nom_ton(t: u8, mineur: bool) -> String { format!("{}{}", NOTES[t as usize % 12], if mineur { "m" } else { "" }) }

#[test]
fn indices_dans_le_nom() {
    assert_eq!(indices("Soul Loop 92bpm F#m"), (Some(92.0), Some((6, true))));
    assert_eq!(indices("BPM 140 - Cmaj pad"), (Some(140.0), Some((0, false))));
    assert_eq!(indices("A Day in the Life"), (None, None));
    assert_eq!(indices("keys_Ab minor_120_bpm"), (Some(120.0), Some((8, true))));
}
