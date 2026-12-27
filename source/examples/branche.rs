//! Outil d'atelier : ce que chaque réglage de la branche change vraiment, dans chaque lieu.
//! cargo run --release --example branche
//! Une case : volume à 0 % / à 100 %, en LU, puis ce qui change dans le timbre et dans le temps, en dB.
use peace_melody::params::*;
use peace_melody::son::{Ev, Moteur, lieux::LIEUX};

const SR: f32 = 48_000.0;
const BANDES: usize = 26;

struct Mesure { fort: f32, spectre: [f32; BANDES], temps: Vec<f32>, crete: f32 }

/// Deux notes liées, puis un accord tenu, puis sa fin.
fn mesure(lieu: usize, regle: &[(usize, f32)]) -> Mesure {
    let (c, mut m) = Moteur::nouveau(SR);
    for (i, v) in c.p.va(lieu, true, true).into_iter().chain([(NATURE, 0.0), (ARPEGE, 0.0), (MEMOIRE, 0.0)]).chain(regle.iter().copied()) { c.p.ecrit(i, v); }
    m.cale();
    let (on, off) = (|touche| Ev::Note { touche, vel: 0.8, canal: 0, id: -1 }, |touche| Ev::Fin { touche, canal: 0, id: -1 });
    let l = [(0.1, on(62)), (0.95, on(69)), (1.0, off(62)), (2.1, off(69)), (2.4, on(58)), (2.4, on(62)), (2.4, on(65)), (3.9, off(58)), (3.9, off(62)), (3.9, off(65))];
    let evs: Vec<(u32, Ev)> = l.iter().map(|(t, e)| ((t * SR) as u32, *e)).collect();
    let n = (5.4 * SR) as usize;
    let (mut g, mut d) = (vec![0.0; n], vec![0.0; n]);
    m.rend(&mut g, &mut d, &evs, None);
    let crete = g.iter().chain(&d).fold(0.0f32, |a, v| a.max(v.abs()));
    // filtre K, pour un volume comme l'oreille
    let k: Vec<f32> = [&g, &d].iter().map(|s| {
        let (mut a, mut b, mut o) = ([0.0f64; 4], [0.0f64; 4], Vec::with_capacity(n));
        for &x in s.iter() {
            let x = x as f64;
            let y = 1.53512485958697 * x - 2.69169618940638 * a[0] + 1.19839281085285 * a[1] + 1.69065929318241 * a[2] - 0.73248077421585 * a[3];
            a = [x, a[0], y, a[2]];
            let z = y - 2.0 * b[0] + b[1] + 1.99004745483398 * b[2] - 0.99007225036621 * b[3];
            b = [y, b[0], z, b[2]];
            o.push(z as f32);
        }
        o
    }).fold(vec![0.0; n], |mut a, o| { for (a, v) in a.iter_mut().zip(o) { *a += v * v; } a });
    let fort = -0.691 + 10.0 * (k.iter().sum::<f32>() / n as f32 + 1e-12).log10();
    let temps = k.chunks(2400).map(|b| 10.0 * (b.iter().sum::<f32>() / b.len() as f32 + 1e-9).log10()).collect();
    let spectre = std::array::from_fn(|i| {
        let f = 60.0 * 2f32.powf(i as f32 / 3.0);
        let w = std::f32::consts::TAU * f / SR;
        let (al, c) = (w.sin() / 8.6, w.cos());
        let (mut e, mut z) = (0.0f32, [0.0f32; 4]);
        for (a, b) in g.iter().zip(&d) { let x = a + b; let y = (al * x - al * z[1] + 2.0 * c * z[2] - (1.0 - al) * z[3]) / (1.0 + al); z = [x, z[0], y, z[2]]; e += y * y; }
        10.0 * (e / n as f32 + 1e-10).log10()
    });
    Mesure { fort, spectre, temps, crete }
}

fn ecart(a: &[f32], b: &[f32]) -> f32 {
    let haut = a.iter().chain(b).fold(-200.0f32, |m, v| m.max(*v)) - 45.0;
    let l: Vec<f32> = a.iter().zip(b).filter(|(a, b)| a.max(**b) > haut).map(|(a, b)| (a.max(haut) - b.max(haut)).abs()).collect();
    l.iter().sum::<f32>() / l.len().max(1) as f32
}

fn main() {
    let base: Vec<Mesure> = std::thread::scope(|s| { let l: Vec<_> = (0..8).map(|k| s.spawn(move || mesure(k, &[]))).collect(); l.into_iter().map(|t| t.join().unwrap()).collect() });
    print!("{:15}", "");
    for l in &LIEUX { print!("{:>20}", l.nom.0); }
    println!();
    print!("{:15}", "de base");
    for b in &base { print!("{:>12.1} ({:5.1})", b.fort, 20.0 * b.crete.log10()); }
    println!();
    let mut pire = 0.0f32;
    for p in ATTAQUE..N {
        let base = &base;
        let l: Vec<[Mesure; 2]> = std::thread::scope(|s| { let l: Vec<_> = (0..8).map(|k| s.spawn(move || [0.0, 1.0].map(|v| mesure(k, &[(p, v)])))).collect(); l.into_iter().map(|t| t.join().unwrap()).collect() });
        print!("{:15}", LISTE[p].en);
        for (m, b) in l.iter().zip(base) {
            for m in m { pire = pire.max(m.crete); }
            print!("{:>+7.1}/{:<+5.1}{:3.0}/{:<3.0}", m[0].fort - b.fort, m[1].fort - b.fort, ecart(&m[0].spectre, &b.spectre) + ecart(&m[0].temps, &b.temps), ecart(&m[1].spectre, &b.spectre) + ecart(&m[1].temps, &b.temps));
        }
        println!();
    }
    println!("plus haute crête : {:.1} dB", 20.0 * pire.log10());
}
