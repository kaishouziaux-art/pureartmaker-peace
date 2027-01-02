use peace_maker::son::{echantillon::Echantillon, fft::*, fonte::*};
use std::{sync::Arc, time::Instant};
fn main() {
    let sr = 48000.0;
    let p = Plan::nouveau(sr);
    let s: Vec<_> = [110.0f32, 220.0, 330.0].iter().map(|f| Some(Arc::new(Echantillon::nouveau("", sr, (0..96000).map(|k| ((k as f32 * f / sr) % 1.0) - 0.5).collect(), vec![], None).unwrap()))).collect();
    let mut f = Fonte::nouvelle(&p);
    let mut t = [0.0; 8];
    for k in 0..200 { f.commence(&Demande { sons: &s, parts: range_parts([0.3; 3].into_iter()), p: [20000.0 + k as f64 * 300.0; 3], r: [1.3; 3], note: 220.0 }, sr); for e in 0..8 { let i = Instant::now(); f.avance(&p, e + 1); t[e] += i.elapsed().as_secs_f32() * 5000.0; } }
    println!("µs par étape {t:.1?}");
    let mut x = vec![C::default(); p.n]; let i = Instant::now(); for _ in 0..1000 { p_fft(&p, &mut x); } println!("fft {:.1} µs", i.elapsed().as_secs_f32() * 1000.0);
}
fn p_fft(_: &Plan, x: &mut [C]) { thread_local!(static F: Fft = Fft::nouvelle(4096)); F.with(|f| f.va(x)); }
