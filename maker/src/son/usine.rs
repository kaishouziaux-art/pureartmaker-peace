//! La boucle du premier lancement : quatre mesures de piano électrique, calculées note par note. Personne d'autre n'y a de droits.
use super::outils::{bruit, coef, svf};
use super::sample::Sample;
use std::f32::consts::TAU;

const SR: f32 = 44_100.0;
pub const BPM: f32 = 86.0;

fn hertz(n: f32) -> f32 { 440.0 * 2f32.powf((n - 69.0) / 12.0) }
/// Une note de piano électrique : une lame, et le petit choc du marteau.
fn lame(o: &mut [[f32; 2]], quand: f32, n: f32, duree: f32, force: f32, cote: f32) {
    let (f, a) = (hertz(n), (quand * SR) as usize);
    for k in 0..((duree + 0.25) * SR) as usize {
        let Some(x) = o.get_mut(a + k) else { break };
        let t = k as f32 / SR;
        let env = (t / 0.003).min(1.0) * (-t * (0.9 + f / 900.0)).exp() * (1.0 - ((t - duree) / 0.25).clamp(0.0, 1.0));
        let m = (TAU * (14.0 * f * t).fract()).sin() * 0.35 * (-t * 22.0).exp() + (TAU * (f * t).fract()).sin() * (0.9 * force * (-t * 2.2).exp() + 0.12);
        let v = (TAU * (f * 1.0008 * t).fract() + m).sin() * env * force * 0.16;
        let pan = cote * 0.35 + 0.25 * (TAU * 4.3 * (quand + t)).sin();
        x[0] += v * (1.0 - pan);
        x[1] += v * (1.0 + pan);
    }
}
pub fn boucle() -> Sample {
    let temps = 60.0 / BPM;
    let n = (16.0 * temps * SR).round() as usize;
    let mut o = vec![[0.0f32; 2]; n];
    // la mineur 9, ré mineur 9, sol 13, do majeur 7 : chaque accord répond au précédent
    let accords: [(f32, &[f32], &[(f32, f32, f32)]); 4] = [
        (45.0, &[60.0, 64.0, 67.0, 71.0], &[(1.5, 76.0, 0.5), (2.5, 74.0, 0.4), (3.0, 72.0, 0.9)]),
        (50.0, &[60.0, 65.0, 69.0, 76.0], &[(1.5, 77.0, 0.5), (2.5, 76.0, 0.4), (3.5, 72.0, 0.5)]),
        (43.0, &[59.0, 65.0, 69.0, 76.0], &[(1.0, 74.0, 0.4), (1.5, 76.0, 0.9), (3.0, 79.0, 0.8)]),
        (48.0, &[59.0, 64.0, 67.0, 74.0], &[(1.5, 71.0, 0.5), (2.0, 72.0, 0.4), (2.5, 74.0, 0.5), (3.25, 76.0, 0.6)]),
    ];
    for (m, (basse, accord, chant)) in accords.iter().enumerate() {
        let d = m as f32 * 4.0 * temps;
        for (q, l, v) in [(0.0, 1.4, 0.85), (1.75, 0.5, 0.5), (2.5, 1.2, 0.65)] { for (k, n) in accord.iter().enumerate() { lame(&mut o, d + q * temps + k as f32 * 0.006, *n, l * temps, v * 0.8, k as f32 - 1.5); } }
        for (q, l) in [(0.0, 1.2), (1.5, 0.4), (2.0, 0.9), (3.5, 0.4)] {
            let (f, a) = (hertz(if q == 3.5 { basse + 7.0 } else { *basse }), ((d + q * temps) * SR) as usize);
            for k in 0..(l * temps * SR) as usize { let Some(x) = o.get_mut(a + k) else { break }; let t = k as f32 / SR; let p = TAU * (f * t).fract(); let v = (p.sin() + 0.28 * (2.0 * p).sin()) * (t / 0.006).min(1.0) * (1.0 - t / (l * temps)).sqrt() * 0.24; x[0] += v; x[1] += v; }
        }
        for (q, n, v) in *chant { lame(&mut o, d + q * temps, *n, 0.55, *v, 0.6); }
        // un souffle de balai sur deux et quatre
        let mut h = 991 + m as u32;
        for q in [1.0, 3.0] {
            let (a, c, mut e) = (((d + q * temps) * SR) as usize, coef(5200.0, 0.9, SR), [[0.0f32; 2]; 2]);
            for k in 0..9000 { let Some(x) = o.get_mut(a + k) else { break }; for (x, e) in x.iter_mut().zip(&mut e) { *x += svf(e, bruit(&mut h), c).1 * (k as f32 / 60.0).min(1.0) * (-(k as f32) / 1700.0).exp() * 0.22; } }
        }
    }
    let (g, d) = o.into_iter().map(|x| (x[0], x[1])).unzip();
    let mut s = Sample::nouveau("PEACE Keys 86bpm Am", SR, g, d, None).expect("la boucle s'entend");
    s.nom = "PEACE Keys".into();
    s
}

#[test]
fn bien_comprise() {
    let s = boucle();
    assert_eq!((s.bpm, s.ton, s.mineur, s.debut), (BPM, 9, true, 0.0));
    assert!(s.frappes.len() > 20, "{}", s.frappes.len());
    // sans rien lui dire, l'analyse trouve la même chose, même si le fichier a du silence devant et une queue
    let bord = |x: &[f32], k: usize| [vec![0.0; 9000], x[..x.len() * k / 8].to_vec(), vec![0.0; 21_000]].concat();
    for k in [8, 7] {
        let t = Sample::nouveau("x", SR, bord(&s.g, k), bord(&s.d, k), None).unwrap();
        println!("{} {} {} {}", t.bpm, t.ton, t.mineur, t.debut);
        assert!((t.bpm - BPM).abs() < 1.0 && ((t.ton, t.mineur) == (9, true) || (t.ton, t.mineur) == (0, false)));
        let phase = ((t.debut - 9000.0) / t.temps(t.bpm)).rem_euclid(1.0);
        assert!(phase.min(1.0 - phase) < 0.06, "{phase}");
    }
}
