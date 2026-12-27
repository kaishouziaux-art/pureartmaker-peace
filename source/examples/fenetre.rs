//! Outil d'atelier : dessine la fenêtre complète, dans chaque lieu, pendant son morceau.
//! cargo run --release --example fenetre -- <dossier> [largeur hauteur secondes filtre panneau]
use peace_melody::params::*;
use peace_melody::son::{Moteur, lieux::LIEUX, morceau};
use peace_melody::vue::{Vue, d3d11::D3d11, gpu::{Format, Gpu}, png::png, ui::{Etat, Fait, Panneau, Souris, Ui}};
use std::sync::Arc;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n = |i: usize, d: f32| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(d);
    let (l, h, secondes) = (n(2, 1600.0) as u32, n(3, 900.0) as u32, n(4, 4.0));
    let filtre = a.get(5).cloned().unwrap_or_default();
    std::fs::create_dir_all(&a[1]).unwrap();
    for (k, lieu) in LIEUX.iter().enumerate() {
        if !lieu.nom.0.to_lowercase().contains(&filtre) { continue; }
        let mut v = Vue::nouvelle(Box::new(D3d11::nouveau(None).unwrap()));
        let cible = v.gpu.texture(l, h, Format::Rgba8, true, false, None);
        let (c, mut m) = Moteur::nouveau(48000.0);
        for f in Ui::va(k) { if let Fait::Valeur(p, x) = f { c.p.ecrit(p, x); } }
        m.cale();
        c.joue(Some(Arc::new(morceau(k, 2, true))));
        let etat = Etat { app: true, midi: vec!["Launchkey 49".into()], sorties: vec!["Default".into(), "Focusrite Scarlett 2i2".into(), "Realtek Speakers".into()], lettres: "QZSEDFTGYHUJKOLPM".chars().collect(), joue: true, ..Default::default() };
        let t = std::time::Instant::now();
        let n = (secondes * 60.0) as usize;
        for i in 0..n {
            let (mut g, mut d) = ([0.0; 800], [0.0; 800]);
            m.rend(&mut g, &mut d, &[], None);
            let vus: Vec<_> = c.vus.lock().unwrap().try_iter().collect();
            if i == 20 { v.ui.souris(l as f32 * 0.5, h as f32 * 0.6, Souris::Bouge, &c); }
            if i == n / 2 { v.ui.panneau = match a.get(6).map(|s| s.as_str()) { Some("export") => Panneau::Export, Some("reglages") => Panneau::Reglages, Some("tonalite") => Panneau::Tonalite, _ => Panneau::Aucun }; }
            v.fenetre(l, h, 1.0 / 60.0, &c, &vus, &etat, Some(cible), true);
        }
        let image = v.gpu.lit(cible);
        println!("{} : {:.2} ms par image", lieu.nom.0, t.elapsed().as_secs_f32() * 1000.0 / n as f32);
        std::fs::write(format!("{}/{}.png", a[1], lieu.nom.0.to_lowercase()), png(l, h, &image)).unwrap();
    }
}
