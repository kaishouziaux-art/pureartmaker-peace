//! Étirer sans changer la hauteur, transposer sans changer la durée. Un vocodeur de phase : chaque sommet du spectre tourne d'un bloc, et chaque frappe repart à neuf pour rester nette.
use super::fft::{C, Fft};
use super::sample::Sample;
use std::f32::consts::{PI, TAU};

/// Un morceau de sample au bon tempo et dans la bonne tonalité, à la fréquence du moteur.
pub struct Morceau { pub son: Vec<[f32; 2]>, /** Points par temps. */ pub temps: f64 }

/// `p0` : départ dans le sample. `n` : points à rendre. `v` : points du sample avalés par point rendu. `haut` : 2 pour une octave de plus.
pub fn etire(s: &Sample, p0: f64, n: usize, v: f64, haut: f64, sr: f32) -> Vec<[f32; 2]> {
    let rho = haut * s.sr as f64 / sr as f64;
    let alpha = v / rho;
    let lu = |k: isize| usize::try_from(k).ok().filter(|k| *k < s.g.len()).map_or([0.0; 2], |k| [s.g[k] * s.gain, s.d[k] * s.gain]);
    if (alpha - 1.0).abs() < 0.0015 { return relit(n, v, p0, lu); }
    let m = (n as f64 * rho) as usize + 64;
    let x = tourne(s, p0, m, alpha, lu);
    relit(n, rho, 0.0, |k| usize::try_from(k).ok().and_then(|k| x.get(k)).copied().unwrap_or([0.0; 2]))
}

/// Lit `n` points de `r` en `r`, sans repliement.
fn relit(n: usize, r: f64, p0: f64, lu: impl Fn(isize) -> [f32; 2]) -> Vec<[f32; 2]> {
    if (r - 1.0).abs() < 1e-9 && p0.fract() == 0.0 { return (0..n as isize).map(|k| lu(k + p0 as isize)).collect(); }
    const PHASES: usize = 256;
    let coupe = (0.97 / r.max(1.0)).min(0.97) as f32;
    let b = (12.0 / coupe).ceil() as usize;
    let t: Vec<Vec<f32>> = (0..=PHASES).map(|p| {
        let f = p as f32 / PHASES as f32;
        let mut l: Vec<f32> = (0..2 * b).map(|k| { let x = k as f32 - (b - 1) as f32 - f; let w = (x / b as f32).abs().min(1.0); let y = PI * x * coupe; (if y.abs() < 1e-6 { 1.0 } else { y.sin() / y }) * (0.42 + 0.5 * (PI * w).cos() + 0.08 * (TAU * w).cos()) }).collect();
        let s: f32 = l.iter().sum();
        for v in &mut l { *v /= s; }
        l
    }).collect();
    (0..n).map(|i| {
        let x = p0 + r * i as f64;
        let (e, z) = (x.floor(), &t[((x - x.floor()) * PHASES as f64).round() as usize]);
        let mut o = [0.0; 2];
        for (k, c) in z.iter().enumerate() { let v = lu(e as isize + k as isize - (b as isize - 1)); o[0] += c * v[0]; o[1] += c * v[1]; }
        o
    }).collect()
}

fn tourne(s: &Sample, p0: f64, m: usize, alpha: f64, lu: impl Fn(isize) -> [f32; 2]) -> Vec<[f32; 2]> {
    let n = ((s.sr * 0.06) as usize).next_power_of_two();
    let (f, h, demi) = (Fft::nouvelle(n), n / 8, n / 2);
    let w: Vec<f32> = (0..n).map(|k| 0.5 - 0.5 * (TAU * k as f32 / n as f32).cos()).collect();
    let prend = |p: isize, x: &mut [C]| { for (k, (x, w)) in x.iter_mut().zip(&w).enumerate() { let v = lu(p - demi as isize + k as isize); *x = C { re: v[0] * w, im: v[1] * w }; } f.va(x); };
    // gauche et droite sortent ensemble d'une seule transformée
    let deux = |x: &[C], k: usize| { let (a, b) = (x[k], x[(n - k) % n].conj()); ((a + b).fois(0.5), (a - b).fois(0.5)) };
    let (mut ici, mut avant, mut recul) = (vec![C::default(); n], vec![C::default(); n], vec![C::default(); n]);
    let un = C { re: 1.0, im: 0.0 };
    let (mut r, mut neuf, mut force) = (vec![un; demi + 1], vec![un; demi + 1], vec![0.0f32; demi + 1]);
    let mut o = vec![[0.0f32; 2]; m + 2 * n];
    let mut frappe = s.frappes.partition_point(|x| x.0 < p0 - demi as f64);
    let (mut premier, k0) = (true, 1.0 / (3.0 * n as f32));
    for t in 0..(m + n) / h + 1 {
        // l'image est centrée sur `c`, en points rendus ; la première l'est juste avant le début
        let c = (t * h) as f64 - demi as f64;
        let p = p0 + c * alpha;
        prend(p.round() as isize, &mut ici);
        let mut net = premier;
        while let Some(x) = s.frappes.get(frappe) && x.0 <= p + 0.06 * n as f64 { net |= x.1 > 0.3; frappe += 1; }
        if net { r.fill(un); }
        else {
            prend(p.round() as isize - h as isize, &mut recul);
            for (k, v) in force.iter_mut().enumerate() { *v = ici[k].carre() + ici[(n - k) % n].carre(); }
            // chaque sommet, et les points qui l'entourent jusqu'au creux suivant
            let sommet = |k: usize| k >= 2 && k + 2 <= demi && force[k] > force[k - 1] && force[k] >= force[k + 1] && force[k] > force[k - 2] && force[k] >= force[k + 2];
            let tour = |k: usize| { let ((ag, ad), (bg, bd)) = (deux(&avant, k), deux(&recul, k)); (r[k] * (ag * bg.conj() + ad * bd.conj()).unite()).unite() };
            let (mut debut, mut dernier) = (0, None::<usize>);
            for k in 0..=demi {
                if k < demi && !sommet(k) { continue; }
                let fin = match (dernier, k == demi) { (_, true) => demi + 1, (None, _) => 0, (Some(d), _) => (d + 1..k).min_by(|a, b| force[*a].total_cmp(&force[*b])).unwrap_or(k) };
                if fin > debut { let q = dernier.map_or(un, tour); neuf[debut..fin].fill(q); debut = fin; }
                dernier = Some(k);
            }
            std::mem::swap(&mut r, &mut neuf);
        }
        premier = false;
        avant.copy_from_slice(&ici);
        for k in 0..=demi { ici[k] = ici[k] * r[k]; if k > 0 && k < demi { ici[n - k] = ici[n - k] * r[k].conj(); } }
        f.revient(&mut ici);
        let z = t * h;
        // `o` commence une demi-fenêtre et un centre plus tôt que ce qu'on rend
        if z + n <= o.len() { for (k, x) in ici.iter().enumerate() { let g = w[k] * k0; o[z + k][0] += x.re * g; o[z + k][1] += x.im * g; } }
    }
    o.drain(..n);
    o.truncate(m);
    o
}

#[test]
fn etire_et_transpose() {
    let sr = 44_100.0;
    let g: Vec<f32> = (0..88_200).map(|k| { let t = k as f32 / sr; (TAU * 220.0 * t).sin() * 0.3 + (TAU * 554.4 * t).sin() * 0.2 }).collect();
    let d = g.iter().map(|v| v * 0.5).collect();
    let mut s = Sample::brut("", sr, g, d, None).unwrap();
    s.gain = 1.0;
    for (v, haut) in [(0.7, 1.0), (1.3, 1.0), (1.0, 1.4983), (0.8, 0.5)] {
        let n = (60_000.0 / v) as usize;
        let o = etire(&s, 2000.0, n, v, haut, sr);
        let z = &o[8000..8000 + 32_768.min(n - 12_000)];
        let force = |f: f32| { let (mut a, mut b) = (0.0, 0.0); for (k, x) in z.iter().enumerate() { let p = TAU * (f * k as f32 / sr).fract(); a += x[0] * p.cos(); b += x[0] * p.sin(); } 2.0 * (a * a + b * b).sqrt() / z.len() as f32 };
        let (a, b) = (force(220.0 * haut as f32), force(554.4 * haut as f32));
        assert!((a - 0.3).abs() < 0.03 && (b - 0.2).abs() < 0.03, "{v} {haut} : {a} {b}");
        // la stéréo ne bouge pas
        assert!(z.iter().all(|x| (x[1] - x[0] * 0.5).abs() < 0.01));
    }
}
#[test]
fn une_frappe_reste_nette() {
    let sr = 44_100.0;
    let mut h = 7;
    let mut g = vec![0.0f32; 132_300];
    for p in [22_050, 44_100, 66_150, 88_200] { for k in 0..6000 { g[p + k] += super::outils::bruit(&mut h) * (-(k as f32) / 900.0).exp() * 0.8; } }
    let s = Sample::nouveau("", sr, g, vec![], None).unwrap();
    let o = etire(&s, 0.0, 160_000, 0.8, 1.0, sr);
    for p in [22_050.0f64, 44_100.0, 66_150.0, 88_200.0] {
        let c = (p / 0.8) as usize;
        let e = |a: usize, b: usize| (o[a..b].iter().map(|x| x[0] * x[0]).sum::<f32>() / (b - a) as f32).sqrt();
        let (av, ap) = (e(c - 1200, c - 250), e(c, c + 800));
        println!("avant {av:.4} après {ap:.4}");
        assert!(ap > 5.0 * av);
    }
}
