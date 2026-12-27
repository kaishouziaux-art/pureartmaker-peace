//! Ondes à bande limitée, précalculées : deux tables par octave, jamais de repliement.
use std::sync::OnceLock;

const N: usize = 2048;
const NIVEAUX: usize = 18;
const ONDES: usize = 9;
const PAS: usize = N + 3;

#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(usize)]
pub enum Onde { Sinus, Triangle, Carre, Scie, Fente, Anche, Verre, Creux, Vive }

pub struct Tables(Vec<f32>);

/// Nombre d'harmoniques d'un niveau : 512, 384, 256, 192 … 2, 1.
fn harmoniques(niveau: usize) -> usize {
    let b = 512 >> (niveau / 2);
    if niveau % 2 == 0 { b } else { (b * 3 / 4).max(1) }
}

/// Amplitude de l'harmonique `h` de chaque onde.
fn amplitude(o: usize, h: usize) -> f32 {
    let x = h as f32;
    let impair = h % 2 == 1;
    match o {
        0 => if h == 1 { 1.0 } else { 0.0 },
        1 => if impair { if h % 4 == 1 { 1.0 / (x * x) } else { -1.0 / (x * x) } } else { 0.0 },
        2 => if impair { 1.0 / x } else { 0.0 },
        3 => 1.0 / x,
        4 => (std::f32::consts::PI * x * 0.25).sin() / x,
        5 => (1.0 + 1.6 * (-((x - 5.0) / 2.6).powi(2)).exp()) / x,
        6 => if h % 3 == 1 { 1.0 / x.powf(1.15) } else { 0.0 },
        7 => if impair { 1.0 / x.powf(1.7) } else { 0.0 },
        // des bosses, comme deux ondes accrochées l'une à l'autre : ça grogne
        _ => (0.25 + [(3.0, 1.2, 1.4), (7.0, 1.8, 1.1), (13.0, 3.0, 0.7), (22.0, 5.0, 0.4)].iter().map(|(c, l, f)| f * (-((x - c) / l).powi(2)).exp()).sum::<f32>()) / x.sqrt() * if x > 40.0 { (40.0 / x).powi(2) } else { 1.0 },
    }
}

impl Tables {
    pub fn commune() -> &'static Tables {
        static T: OnceLock<Tables> = OnceLock::new();
        T.get_or_init(Tables::nouvelle)
    }

    fn nouvelle() -> Tables {
        let sin: Vec<f32> = (0..N).map(|i| (i as f64 / N as f64 * std::f64::consts::TAU).sin() as f32).collect();
        let mut t = vec![0.0; ONDES * NIVEAUX * PAS];
        for o in 0..ONDES {
            let mut s = [0.0f32; N];
            let mut fait = 0;
            let mut gain = 1.0;
            for niv in (0..NIVEAUX).rev() {
                for h in fait + 1..=harmoniques(niv) {
                    let a = amplitude(o, h);
                    if a != 0.0 { for (i, v) in s.iter_mut().enumerate() { *v += a * sin[(h * i) % N]; } }
                }
                fait = harmoniques(niv);
                if niv == NIVEAUX - 1 {
                    // même force pour toutes les ondes, mesurée sur l'onde complète
                    let p: f32 = (1..=512).map(|h| amplitude(o, h).powi(2)).sum::<f32>() * 0.5;
                    gain = 0.5 / p.sqrt();
                }
                let d = &mut t[(o * NIVEAUX + niv) * PAS..][..PAS];
                for (i, v) in d.iter_mut().enumerate() { *v = s[(i + N - 1) % N] * gain; }
            }
        }
        Tables(t)
    }

    /// Table la plus riche qui reste sous la moitié de la fréquence d'échantillonnage. `inc` : tours par échantillon.
    #[inline]
    pub fn table(&self, o: Onde, inc: f32) -> &[f32] {
        let max = 0.48 / inc.max(1e-6);
        let mut niv = 0;
        while niv < NIVEAUX - 1 && harmoniques(niv) as f32 > max { niv += 1; }
        &self.0[(o as usize * NIVEAUX + niv) * PAS..][..PAS]
    }
}

/// Lecture cubique. La phase est un tour complet sur 32 bits.
#[inline(always)]
pub fn lit(t: &[f32], ph: u32) -> f32 {
    let i = (ph >> 21) as usize;
    let f = (ph & 0x1F_FFFF) as f32 * (1.0 / 2_097_152.0);
    let q: &[f32; 4] = t[i..i + 4].try_into().unwrap();
    let [a, b, c, d] = *q;
    b + 0.5 * f * ((c - a) + f * ((2.0 * a - 5.0 * b + 4.0 * c - d) + f * (3.0 * (b - c) + d - a)))
}

/// Tours par échantillon vers pas de phase 32 bits.
#[inline(always)]
pub fn pas(inc: f32) -> u32 { (inc as f64 * 4_294_967_296.0) as u32 }
