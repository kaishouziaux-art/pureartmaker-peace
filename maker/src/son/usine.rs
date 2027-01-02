//! Les cinq sons du premier lancement. Ils sont calculés ici, note par note : personne d'autre n'y a de droits.
use super::echantillon::Echantillon;
use super::voix::{bruit, coef, svf};
use std::f32::consts::TAU;

const SR: f32 = 44_100.0;
fn points(s: f32) -> usize { (SR * s) as usize }

/// Une corde de harpe : un grain de bruit qui tourne en rond dans une boucle.
fn harpe() -> (Vec<f32>, Vec<f32>) {
    let corde = |graine: u32, f: f32| {
        let (mut h, p) = (graine, SR / f - 0.5);
        let n = p as usize;
        let c = p.fract();
        let (mut l, mut o, mut d) = (vec![0.0f32; n + 1], vec![0.0; points(3.2)], [0.0f32; 2]);
        for (k, v) in l.iter_mut().enumerate() { let b = bruit(&mut h); d[0] += (b - d[0]) * 0.35; *v = d[0] - if k > n / 7 { 0.0 } else { d[0] * 0.5 }; }
        let m = l.iter().sum::<f32>() / l.len() as f32;
        for v in &mut l { *v -= m; }
        for (k, o) in o.iter_mut().enumerate() {
            let (a, b) = (l[k % (n + 1)], l[(k + 1) % (n + 1)]);
            let x = a * c + b * (1.0 - c);
            l[k % (n + 1)] = (x + d[1]) * 0.5 * 0.9975;
            d[1] = x;
            *o = x;
        }
        o
    };
    let (a, b) = (corde(77, 261.63), corde(991, 261.90));
    (a.iter().zip(&b).map(|(a, b)| a * 0.8 + b * 0.3).collect(), a.iter().zip(&b).map(|(a, b)| a * 0.3 + b * 0.8).collect())
}
/// Un bol de verre, frappé doucement.
fn verre() -> (Vec<f32>, Vec<f32>) {
    let cote = |s: f32| (0..points(4.0)).map(|k| {
        let t = k as f32 / SR;
        [(1.0, 1.0, 0.9), (2.74, 0.5, 1.6), (5.18, 0.28, 2.6), (8.16, 0.14, 4.2), (11.7, 0.06, 7.0)].iter().enumerate().map(|(i, (r, a, c))| {
            let f = (523.25 * r) as f64 * (1.0 + s as f64 * 0.0007 * (i as f64 + 1.0));
            a * (TAU * ((f * t as f64) % 1.0) as f32).sin() * (-t * c).exp()
        }).sum::<f32>() * (t / 0.003).min(1.0) * 0.4
    }).collect();
    (cote(1.0), cote(-1.0))
}
/// Un souffle dans un roseau : une note ronde, son air, un vibrato qui arrive tard.
fn roseau() -> (Vec<f32>, Vec<f32>) {
    let (mut h, mut ph) = (5u32, 0.0f32);
    let (mut e, mut e2) = ([0.0; 2], [0.0; 2]);
    let (mut g, mut d) = (vec![], vec![]);
    for k in 0..points(4.0) {
        let t = k as f32 / SR;
        let v = (t / 0.14).min(1.0).powf(1.4) * ((4.0 - t) / 0.5).clamp(0.0, 1.0);
        ph = (ph + 329.63 * (1.0 + 0.006 * ((t - 0.7) / 1.2).clamp(0.0, 1.0) * (TAU * 5.1 * t).sin() - 0.012 * (-t * 22.0).exp()) / SR).fract();
        let s: f32 = [1.0, 0.22, 0.34, 0.06, 0.10, 0.02, 0.03].iter().enumerate().map(|(i, a)| a * (TAU * ph * (i + 1) as f32).sin()).sum();
        let b = bruit(&mut h);
        let (_, air) = svf(&mut e, b, coef(1900.0, 1.1, SR));
        let (_, air2) = svf(&mut e2, bruit(&mut h), coef(2500.0, 0.9, SR));
        g.push(v * (s * 0.35 + air * 0.045));
        d.push(v * (s * 0.35 + air2 * 0.045));
    }
    (g, d)
}
/// Des voix au loin : plusieurs cordes vocales un peu fausses, sous deux voyelles.
fn voix() -> (Vec<f32>, Vec<f32>) {
    let cote = |s: usize| {
        let (mut ph, mut f) = ([0.0f32; 5], [[0.0f32; 2]; 4]);
        for (k, p) in ph.iter_mut().enumerate() { *p = (k * 37 + s * 11) as f32 * 0.137 % 1.0; }
        (0..points(4.5)).map(|k| {
            let t = k as f32 / SR;
            let mut x = 0.0;
            for (i, p) in ph.iter_mut().enumerate() {
                let hz = 196.0 * (1.0 + 0.0035 * (i as f32 - 2.0) + 0.003 * (TAU * (4.3 + 0.31 * i as f32) * t + i as f32 + s as f32).sin());
                *p = (*p + hz / SR).fract();
                // une dent de scie arrondie, sans faux aigus
                x += (1..18).map(|n| (TAU * *p * n as f32).sin() / (n as f32).powf(1.25)).sum::<f32>();
            }
            let o = [(620.0, 1.0, 9.0), (1080.0, 0.55, 11.0), (2650.0, 0.22, 12.0), (3500.0, 0.10, 12.0)].iter().zip(&mut f).map(|((hz, a, q), e)| a * svf(e, x, coef(*hz, *q, SR)).1).sum::<f32>();
            (o + x * 0.02) * 0.05 * (t / 0.7).min(1.0).powf(1.5) * ((4.5 - t) / 0.9).clamp(0.0, 1.0)
        }).collect()
    };
    (cote(0), cote(1))
}
/// Une vague sur les galets : du souffle qui s'ouvre puis se retire.
fn vague() -> (Vec<f32>, Vec<f32>) {
    let cote = |graine: u32| {
        let (mut h, mut e, mut b) = (graine, [0.0; 2], [0.0; 2]);
        (0..points(4.0)).map(|k| {
            let t = k as f32 / SR;
            let v = (t / 0.9).min(1.0).powi(2) * ((4.0 - t) / 2.6).clamp(0.0, 1.0).powf(1.3);
            let (bas, _) = svf(&mut e, bruit(&mut h), coef(500.0 + 5200.0 * v, 0.7, SR));
            let (_, corps) = svf(&mut b, bruit(&mut h), coef(340.0, 0.8, SR));
            (bas * 0.5 + corps * 0.25) * v
        }).collect()
    };
    (cote(3), cote(8))
}

pub fn sons() -> Vec<Echantillon> {
    let l: [(&str, fn() -> (Vec<f32>, Vec<f32>), f32); 5] = [("Harpe", harpe, 60.0), ("Verre", verre, 72.0), ("Roseau", roseau, 64.0), ("Voix", voix, 55.0), ("Vague", vague, 60.0)];
    let fils: Vec<_> = l.into_iter().map(|(nom, f, note)| std::thread::spawn(move || { let (g, d) = f(); Echantillon::nouveau(nom, SR, g, d, Some(note)) })).collect();
    fils.into_iter().filter_map(|f| f.join().ok().flatten()).collect()
}

#[test]
fn bien_accordes() {
    for s in sons() {
        let e = Echantillon::nouveau("", s.sr, s.gauche().to_vec(), s.droite().to_vec(), None).unwrap();
        println!("{} : note {:.2} trouvée {:.2}, sûr à {:.2}, souffle {}, {:.2} s, attaque {:.0} ms", s.nom, s.note, e.note, e.accorde, e.souffle, s.duree(), (s.attaque - s.debut) as f32 / s.sr * 1000.0);
        assert!(s.nom == "Vague" || (e.note - s.note).abs() < 0.12);
        assert_eq!(e.souffle, s.nom == "Vague");
    }
}
