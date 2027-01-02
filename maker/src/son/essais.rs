//! Le moteur, essayé sur des sons fabriqués : on vérifie qu'au milieu il n'y a qu'un seul son.
use super::echantillon::Echantillon;
use super::fft::{C, Fft};
use super::fonte::{MELES, Plan, range_parts};
use super::voix::{Jeu, Voix};
use std::f32::consts::TAU;
use std::sync::Arc;

const SR: f32 = 48_000.0;
fn son(f: impl Fn(f32, usize) -> f32, duree: f32) -> Arc<Echantillon> { let g = (0..(SR * duree) as usize).map(|k| f(k as f32 / SR, k)).collect(); Arc::new(Echantillon::nouveau("essai", SR, g, vec![], None).unwrap()) }
/// Des harmoniques sous une bosse de timbre en `bosse` hertz.
fn timbre(f0: f32, bosse: f32, attaque: f32, chute: f32) -> Arc<Echantillon> {
    son(|t, _| (1..60).map(|k| { let f = k as f32 * f0; if f > 16_000.0 { return 0.0; } let d = (f / bosse).log2(); ((-d * d * 2.0).exp() + 0.02 / k as f32) * (TAU * ((f as f64 * t as f64) % 1.0) as f32 + k as f32 * k as f32).sin() }).sum::<f32>() * (t / attaque).min(1.0) * (-t * chute).exp() * 0.1, 2.0)
}
fn cloche(f0: f32, rapports: &'static [f32]) -> Arc<Echantillon> { son(move |t, _| rapports.iter().enumerate().map(|(k, r)| (TAU * ((f0 * r) as f64 * t as f64 % 1.0) as f32).sin() * (-t * (1.5 + k as f32 * 0.4)).exp() * 0.2).sum::<f32>() * (t / 0.002).min(1.0), 2.0) }
fn souffle() -> Arc<Echantillon> { let h = std::cell::Cell::new(1u32); son(move |t, _| { let mut x = h.get(); let b = super::voix::bruit(&mut x); h.set(x); b * 0.3 * (t / 0.3).min(1.0) }, 2.0) }

fn joue(sons: &[Arc<Echantillon>], w: &[f32], touche: u8, duree: f32) -> Vec<[f32; 2]> {
    let plan = Plan::nouveau(SR);
    let sons: Vec<_> = sons.iter().cloned().map(Some).collect();
    let mut v = Voix::nouvelle(&plan);
    v.demarre(&plan, touche, 1.0, 0, -1);
    let j = Jeu { sons: &sons, parts: range_parts(w.iter().copied()), plie: 0.0, tient: false, attaque: 0.0, relache: 0.1 };
    let mut o = vec![[0.0; 2]; (SR * duree) as usize];
    // des blocs de toutes les tailles
    let (mut i, mut n) = (0, 64);
    while i < o.len() { let f = (i + n).min(o.len()); v.rend(&plan, SR, &j, &mut o[i..f]); i = f; n = n * 7 % 509 + 1; }
    o
}
/// Spectre en décibels, à partir de `t` secondes.
fn spectre(o: &[[f32; 2]], t: f32) -> Vec<f32> {
    let n = 16384;
    let mut x: Vec<C> = (0..n).map(|k| C { re: o[(t * SR) as usize + k][0] * (0.5 - 0.5 * (TAU * k as f32 / n as f32).cos()), im: 0.0 }).collect();
    Fft::nouvelle(n).va(&mut x);
    x[..n / 2].iter().map(|v| 10.0 * (v.carre() + 1e-12).log10()).collect()
}
fn pic(s: &[f32], f: f32) -> f32 { let k = (f / SR * 16384.0).round() as usize; s[k - 2..=k + 2].iter().cloned().fold(-200.0, f32::max) }
fn sommets(s: &[f32], sous: f32) -> Vec<(f32, f32)> {
    let m = s.iter().cloned().fold(-200.0, f32::max);
    (4..s.len() - 4).filter(|&k| s[k] > m - sous && (1..=4).all(|d| s[k] >= s[k - d] && s[k] > s[k + d])).map(|k| (k as f32 * SR / 16384.0, s[k] - m)).collect()
}
fn rms(o: &[[f32; 2]]) -> f32 { (o.iter().map(|x| x[0] * x[0]).sum::<f32>() / o.len() as f32).sqrt() }

#[test]
fn au_bout_du_curseur_le_son_est_intact() {
    let a = timbre(220.0, 900.0, 0.004, 1.0);
    assert!((a.note - 57.0).abs() < 0.03 && a.accorde > 0.9, "{} {}", a.note, a.accorde);
    // à sa note exacte, rien ne change
    let a = Arc::new(Echantillon::nouveau("a", SR, a.gauche().to_vec(), vec![], Some(57.0)).unwrap());
    let o = joue(&[a.clone()], &[1.0], 57, 1.5);
    let d = a.debut as usize;
    let e: Vec<[f32; 2]> = o.iter().enumerate().map(|(k, x)| [x[0] - a.gauche()[d + k] * a.gain; 2]).collect();
    let snr = 20.0 * (rms(&o) / rms(&e)).log10();
    println!("fidélité : {snr:.1} dB");
    assert!(snr > 50.0);
}

#[test]
fn au_milieu_un_seul_son() {
    // deux timbres, l'un à 110 Hz et l'autre à 220 Hz, joués sur la même touche
    let (a, b) = (timbre(110.0, 500.0, 0.005, 1.0), timbre(220.0, 3000.0, 0.2, 0.5));
    let o = [[1.0, 0.0], [0.5, 0.5], [0.0, 1.0]].map(|w| joue(&[a.clone(), b.clone()], &w, 57, 1.2));
    let s = o.each_ref().map(|o| spectre(o, 0.5));
    for (k, s) in s.iter().enumerate() {
        let p = sommets(s, 45.0);
        // toutes les pointes sont des multiples de la note : une seule série
        let faux: Vec<_> = p.iter().filter(|p| { let h = p.0 / 220.0; (h - h.round()).abs() * 220.0 > 6.0 }).collect();
        let fort = (1..40).max_by(|a, b| pic(s, 220.0 * *a as f32).total_cmp(&pic(s, 220.0 * *b as f32))).unwrap() * 220;
        println!("{k} : {} pointes, {} à côté {:?}, bosse {fort} Hz, volume {:.3}, attaque {:.3}", p.len(), faux.len(), faux.iter().take(4).collect::<Vec<_>>(), rms(&o[k]), (0..100).map(|i| (i, rms(&o[k][i * 480..][..480]))).find(|x| x.1 > 0.7 * rms(&o[k][24000..28800])).unwrap().0 as f32 * 0.01);
        assert!(faux.is_empty());
    }
    // la bosse du timbre est entre les deux, et il n'y en a qu'une
    let env = |s: &[f32], f: f32| pic(s, (f / 220.0).round() * 220.0);
    let m = &s[1];
    println!("milieu : 440 {:.0}  880 {:.0}  1320 {:.0}  1760 {:.0}  2200 {:.0}  3080 {:.0}  4400 {:.0}", env(m, 440.0), env(m, 880.0), env(m, 1320.0), env(m, 1760.0), env(m, 2200.0), env(m, 3080.0), env(m, 4400.0));
    assert!(env(m, 1320.0) > env(m, 440.0) && env(m, 1320.0) > env(m, 3960.0));
    // son volume ne bat pas
    let v: Vec<f32> = (0..30).map(|k| rms(&o[1][24000 + k * 960..][..960])).collect();
    let bat = v.windows(2).map(|w| 20.0 * (w[1] / w[0]).log10().abs()).fold(0.0, f32::max);
    println!("battement : {bat:.2} dB");
    assert!(bat < 1.5);
}

#[test]
fn deux_cloches_font_une_cloche() {
    let (a, b) = (cloche(400.0, &[1.0, 2.76, 5.4, 8.93]), cloche(500.0, &[1.0, 2.32, 4.25, 6.63]));
    println!("accord {} {} notes {} {}", a.accorde, b.accorde, a.note, b.note);
    for w in [[1.0, 0.0], [0.5, 0.5], [0.0, 1.0]] { let o = joue(&[a.clone(), b.clone()], &w, 60, 1.0); println!("{w:?} {:.3} {:?}", rms(&o), sommets(&spectre(&o, 0.3), 40.0)); }
}

#[test]
fn note_et_souffle() {
    let (a, b) = (timbre(220.0, 900.0, 0.004, 1.0), souffle());
    println!("accord du souffle {} {}", b.accorde, b.souffle);
    for w in [0.0, 0.25, 0.5, 0.75, 1.0] { let o = joue(&[a.clone(), b.clone()], &[1.0 - w, w], 57, 1.2); let s = spectre(&o, 0.6); println!("{w} volume {:.3} harmonique {:.0} entre deux {:.0}", rms(&o), pic(&s, 880.0), pic(&s, 770.0)); }
}

#[test]
fn vitesse() {
    let (a, b, c) = (timbre(110.0, 500.0, 0.005, 1.0), timbre(220.0, 3000.0, 0.2, 0.5), souffle());
    let t = std::time::Instant::now();
    for _ in 0..8 { joue(&[a.clone(), b.clone(), c.clone()], &[0.3; MELES], 57, 1.0); }
    println!("huit notes de trois sons : {:.1} % d'un cœur", t.elapsed().as_secs_f32() * 100.0);
}

#[test]
fn moteur_entier() {
    use super::*;
    let (c, mut m) = Moteur::nouveau(SR);
    let (mut g, mut d) = (vec![0.0; 24_000], vec![0.0; 24_000]);
    let note = |t| Ev::Note { touche: t, vel: 0.8, canal: 0, id: -1 };
    m.rend(&mut g, &mut d, &[(0, note(60)), (100, note(64)), (7000, note(67)), (20_000, Ev::Leve)], None);
    println!("volume {:.3}, {:?}", c.volume(), c.lecture());
    assert!(c.volume() > 0.05 && g.iter().chain(&d).all(|v| v.abs() < 1.0) && g[..90].iter().all(|v| v.abs() < 0.3));
    // tout s'arrête
    for _ in 0..30 { m.rend(&mut g, &mut d, &[], None); }
    assert!(c.volume() < 1e-3, "{}", c.volume());
    // tenue longtemps, une note ne finit pas ; lâchée, elle finit
    m.rend(&mut g, &mut d, &[(0, note(60))], None);
    for _ in 0..20 { m.rend(&mut g, &mut d, &[], None); }
    assert!(c.volume() > 0.01);
    // un son qu'on retire pendant qu'il joue
    c.change(|e| e.sons = Default::default());
    m.rend(&mut g, &mut d, &[(5, note(70))], None);
}
#[test]
fn garder_et_remelanger() {
    use super::*;
    let (c, _m) = Moteur::nouveau(SR);
    let t = std::time::Instant::now();
    let r = rendu(&c, 60, SR, true);
    println!("{:.2} s de son en {:.2} s", r.len() as f32 / SR, t.elapsed().as_secs_f32());
    let (g, d) = r.iter().map(|x| (x[0], x[1])).unzip();
    let e = Echantillon::nouveau("Mélange", SR, g, d, Some(60.0)).unwrap();
    assert!(e.duree() > 1.0);
}
#[test]
fn un_son_tout_seul() {
    use super::*;
    let (c, mut m) = Moteur::nouveau(SR);
    let (mut g, mut d) = (vec![0.0; 4800], vec![0.0; 4800]);
    m.rend(&mut g, &mut d, &[(0, Ev::Seul { cote: 1, touche: 60 })], None);
    assert!(c.qui.load(Relaxed) == 2 && c.volume() > 0.01 && c.lecture() < 2.0);
    let mut r = [0.0; 64];
    c.recent(&mut r);
    assert!(r.iter().zip(&g[4800 - 64..]).zip(&d[4800 - 64..]).all(|((r, g), d)| (r - g - d).abs() < 1e-6));
    // il joue une fois, puis s'arrête sans qu'on lâche rien
    for _ in 0..200 { m.rend(&mut g, &mut d, &[], None); }
    assert!(!c.joue.load(Relaxed) && c.touches.iter().all(|t| t.load(Relaxed) == 0));
}
