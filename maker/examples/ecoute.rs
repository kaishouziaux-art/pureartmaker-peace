//! cargo run --release --example ecoute -- <son ou -> <sortie.wav> <style 0-11> <bpm> <demi-tons> : dit ce que l'analyse a trouvé, et écrit la boucle.
use peace_maker::{fichier, son::*};
use std::sync::Arc;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = std::time::Instant::now();
    let s = if a[1] == "-" { usine::boucle() } else { fichier::lit(a[1].as_ref()).unwrap_or_else(|e| panic!("{:?}", e.mots())) };
    println!("{} : {:.1} s, {} BPM, {}, premier temps {:.3} s, {} frappes ({:.0?})", s.nom, s.g.len() as f32 / s.sr, s.bpm, sample::nom_ton(s.ton, s.mineur), s.debut / s.sr as f64, s.frappes.len(), t.elapsed());
    let Some(sortie) = a.get(2) else { return };
    let (c, _m) = Moteur::avec(48_000.0, projet::Projet::default().avec(Arc::new(s)));
    c.change(|p| { p.style = a[3].parse().unwrap(); if let Some(b) = a.get(4) { p.bpm = b.parse().unwrap(); } if let Some(d) = a.get(5) { p.demi = d.parse().unwrap(); } p.reecrit(); });
    std::fs::write(sortie, fichier::en_wav(48_000, &rendu_boucle(&c, 48_000.0))).unwrap();
}
