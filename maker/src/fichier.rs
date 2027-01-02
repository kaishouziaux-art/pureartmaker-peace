//! Les fichiers de son : WAV et AIFF lus, WAV écrit.
use crate::son::echantillon::{DUREE_MAX, Echantillon};
use std::path::Path;

pub enum Refus { Genre, Lecture, Muet }
impl Refus { pub fn mots(&self) -> [&'static str; 2] { match self {
    Refus::Genre => ["Only WAV and AIFF files for now", "Seulement des fichiers WAV et AIFF pour l'instant"],
    Refus::Lecture => ["This file cannot be read", "Ce fichier est illisible"],
    Refus::Muet => ["This file is silent or too short", "Ce fichier est muet ou trop court"],
} } }

struct Brut { sr: f32, canaux: usize, bits: usize, flottant: bool, gros: bool, /** Le 8 bits des WAV n'a pas de signe. */ sans_signe: bool }

fn points(d: &[u8], f: &Brut) -> (Vec<f32>, Vec<f32>) {
    let o = f.bits.div_ceil(8);
    let un = |b: &[u8]| -> f32 {
        let mut t = [0u8; 8];
        for (k, v) in b.iter().enumerate() { t[if f.gros { o - 1 - k } else { k }] = *v; }
        let n = u64::from_le_bytes(t);
        if f.flottant { return if o == 8 { f64::from_bits(n) as f32 } else { f32::from_bits(n as u32) }; }
        if f.sans_signe { return (n as f32 - 128.0) / 128.0; }
        let z = 64 - 8 * o as u32;
        ((n << z) as i64 >> z) as f32 / (1u64 << (8 * o - 1)) as f32
    };
    let (mut g, mut r) = (Vec::new(), Vec::new());
    for i in d.chunks_exact(o * f.canaux).take((f.sr * DUREE_MAX) as usize) { g.push(un(&i[..o])); if f.canaux > 1 { r.push(un(&i[o..2 * o])); } }
    (g, r)
}

/// Les morceaux d'un fichier RIFF ou FORM : leur nom et leur contenu.
fn morceaux(d: &[u8], gros: bool) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut p = 12;
    std::iter::from_fn(move || {
        let t = d.get(p..p + 8)?;
        let n: [u8; 4] = t[4..].try_into().ok()?;
        let n = if gros { u32::from_be_bytes(n) } else { u32::from_le_bytes(n) } as usize;
        let fin = (p + 8).saturating_add(n).min(d.len());
        let r = (&t[..4], &d[p + 8..fin]);
        p = fin + (n & 1);
        Some(r)
    })
}

fn wav(d: &[u8]) -> Option<(f32, Vec<f32>, Vec<f32>)> {
    let mut f = None;
    for (nom, c) in morceaux(d, false) {
        if nom == b"fmt " && c.len() >= 16 {
            let u = |k: usize| u16::from_le_bytes([c[k], c[k + 1]]) as usize;
            let genre = if u(0) == 0xFFFE && c.len() >= 26 { u(24) } else { u(0) };
            if !matches!(genre, 1 | 3) { return None; }
            f = Some(Brut { sr: u32::from_le_bytes(c[4..8].try_into().ok()?) as f32, canaux: u(2), bits: u(14), flottant: genre == 3, gros: false, sans_signe: u(14) <= 8 });
        } else if nom == b"data" { return lis(c, f?); }
    }
    None
}
fn lis(c: &[u8], f: Brut) -> Option<(f32, Vec<f32>, Vec<f32>)> {
    if f.canaux == 0 || !(if f.flottant { matches!(f.bits, 32 | 64) } else { (8..=32).contains(&f.bits) }) { return None; }
    let (g, r) = points(c, &f);
    Some((f.sr, g, r))
}
fn aiff(d: &[u8]) -> Option<(f32, Vec<f32>, Vec<f32>)> {
    let (mut f, mut son) = (None, None);
    for (nom, c) in morceaux(d, true) {
        if nom == b"COMM" && c.len() >= 18 {
            let u = |k: usize| u16::from_be_bytes([c[k], c[k + 1]]);
            // la fréquence est un nombre de 80 bits, comme en 1985
            let sr = u64::from_be_bytes(c[10..18].try_into().ok()?) as f64 * 2f64.powi((u(8) & 0x7FFF) as i32 - 16383 - 63);
            let (gros, flottant) = match c.get(18..22) { None | Some(b"NONE" | b"twos" | b"in24" | b"in32") => (true, false), Some(b"sowt") => (false, false), Some(b"fl32" | b"FL32" | b"fl64" | b"FL64") => (true, true), _ => return None };
            f = Some(Brut { sr: sr as f32, canaux: u(0) as usize, bits: u(6) as usize, flottant, gros, sans_signe: false });
        } else if nom == b"SSND" && c.len() > 8 { son = Some(c.get(8 + u32::from_be_bytes(c[..4].try_into().ok()?) as usize..)?); }
    }
    lis(son?, f?)
}

pub fn lit(p: &Path) -> Result<Echantillon, Refus> {
    let d = std::fs::read(p).map_err(|_| Refus::Lecture)?;
    let nom = crate::sys::recolle(&p.file_stem().unwrap_or_default().to_string_lossy());
    let (sr, g, r) = match (d.get(..4), d.get(8..12)) { (Some(b"RIFF"), Some(b"WAVE")) => wav(&d), (Some(b"FORM"), Some(b"AIFF" | b"AIFC")) => aiff(&d), _ => return Err(Refus::Genre) }.ok_or(Refus::Lecture)?;
    Echantillon::nouveau(&nom, sr, g, r, None).ok_or(Refus::Muet)
}

/// Un WAV stéréo de 24 bits.
pub fn en_wav(sr: u32, s: &[[f32; 2]]) -> Vec<u8> {
    let n = (s.len() * 6) as u32;
    let mut o = Vec::with_capacity(44 + n as usize);
    o.extend(b"RIFF");
    o.extend((36 + n).to_le_bytes());
    o.extend(b"WAVEfmt ");
    o.extend(16u32.to_le_bytes());
    for v in [1u16, 2] { o.extend(v.to_le_bytes()); }
    for v in [sr, sr * 6] { o.extend(v.to_le_bytes()); }
    for v in [6u16, 24] { o.extend(v.to_le_bytes()); }
    o.extend(b"data");
    o.extend(n.to_le_bytes());
    for v in s.iter().flatten() { o.extend(&(((v.clamp(-1.0, 1.0) * 8_388_607.0).round() as i32).to_le_bytes())[..3]); }
    o
}

#[test]
fn wav_ecrit_et_relu() {
    let s: Vec<[f32; 2]> = (0..9000).map(|k| [(k as f32 * 0.05).sin() * 0.5, (k as f32 * 0.03).sin() * 0.25]).collect();
    let d = en_wav(48_000, &s);
    let (sr, g, r) = wav(&d).unwrap();
    assert!(sr == 48_000.0 && g.len() == 9000 && g.iter().zip(&r).zip(&s).all(|((g, r), s)| (g - s[0]).abs() < 1e-6 && (r - s[1]).abs() < 1e-6));
    for k in (0..200).chain([d.len() - 1]) { let _ = wav(&d[..k]); }
    // un AIFF de 16 bits, mono, à 44 100
    let mut a = b"FORM\0\0\0\0AIFFCOMM\0\0\0\x12\0\x01\0\0\0\x02\0\x10\x40\x0E\xAC\x44\0\0\0\0\0\0SSND\0\0\0\x0C\0\0\0\0\0\0\0\0".to_vec();
    a.extend([0x40, 0, 0xC0, 0]);
    assert_eq!(aiff(&a).unwrap(), (44_100.0, vec![0.5, -0.5], vec![]));
}
