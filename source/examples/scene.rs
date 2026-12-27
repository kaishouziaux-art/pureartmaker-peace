//! Outil d'atelier : dessine chaque lieu pendant son morceau, sans interface.
//! cargo run --release --example scene -- <dossier> [largeur hauteur secondes nuit]
use peace_melody::params::*;
use peace_melody::son::{Moteur, lieux::LIEUX, morceau};
use peace_melody::vue::{d3d11::D3d11, gpu::Gpu, png::png, scene::Scene};
use std::sync::Arc;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n = |i: usize, d: f32| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(d);
    let (l, h, secondes, nuit) = (n(2, 1600.0) as u32, n(3, 900.0) as u32, n(4, 6.0), a.get(5).and_then(|v| v.parse::<f32>().ok()));
    std::fs::create_dir_all(&a[1]).unwrap();
    let mut gpu = D3d11::nouveau(None).unwrap();
    for (k, lieu) in LIEUX.iter().enumerate() {
        let (c, mut m) = Moteur::nouveau(48000.0);
        c.p.ecrit(LIEU, valeur(LIEU, k));
        for (i, v) in lieu.depart.iter().enumerate() { c.p.ecrit(LUMIERE + i, *v); }
        if let Some(v) = nuit { c.p.ecrit(NUIT, v); }
        c.p.ecrit(ARPEGE, valeur(ARPEGE, lieu.arpege));
        c.p.ecrit(TEMPO, tempo(lieu.bpm));
        m.cale();
        c.joue(Some(Arc::new(morceau(k, 2, true))));
        let mut s = Scene::nouvelle(&mut gpu);
        let t = std::time::Instant::now();
        let n = (secondes * 60.0) as usize;
        let mut r = None;
        for _ in 0..n {
            let (mut g, mut d) = ([0.0; 800], [0.0; 800]);
            m.rend(&mut g, &mut d, &[], None);
            let vus: Vec<_> = c.vus.lock().unwrap().try_iter().collect();
            s.avance(1.0 / 60.0, &c, &vus, true);
            r = Some(s.rend(&mut gpu, l, h, 1.0 / 60.0));
        }
        let image = gpu.lit(r.unwrap().image);
        println!("{} : {:.2} ms par image", lieu.nom.0, t.elapsed().as_secs_f32() * 1000.0 / n as f32);
        std::fs::write(format!("{}/{}.png", a[1], lieu.nom.0.to_lowercase()), png(l, h, &image)).unwrap();
    }
}
