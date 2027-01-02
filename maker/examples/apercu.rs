//! Regarder l'interface sans Windows ni Mac : note ce que la carte graphique devrait faire, et outils/apercu.js le refait dans Chromium.
//! cargo run --release --example apercu -- <dossier> <scène> [largeur hauteur fr]
use peace_maker::params::*;
use peace_maker::son::{Ev, Moteur};
use peace_maker::vue::{Vue, gpu::*, ui::{Etape, Etat, Pose, Souris}};
use std::cell::RefCell;
use std::fmt::Write;
use std::rc::Rc;

#[derive(Default)]
struct Notes { d: std::path::PathBuf, fixe: String, image: String, n: usize, t: usize, p: usize }
struct Papier(Rc<RefCell<Notes>>);
impl Papier {
    fn range(n: &mut Notes, o: &[u8]) -> usize { n.n += 1; std::fs::write(n.d.join(format!("{}.bin", n.n)), o).unwrap(); n.n }
}
impl Gpu for Papier {
    fn texture(&mut self, l: u32, h: u32, f: Format, _: bool, repete: bool, image: Option<&[u8]>) -> Tex {
        let n = &mut *self.0.borrow_mut();
        let k = image.map_or(0, |i| Papier::range(n, i));
        writeln!(n.fixe, "{{\"q\":\"tex\",\"t\":{},\"l\":{l},\"h\":{h},\"r8\":{},\"repete\":{repete},\"f\":{k}}},", n.t, f == Format::R8).unwrap();
        n.t += 1;
        n.t - 1
    }
    fn ecrit(&mut self, t: Tex, x: u32, y: u32, l: u32, h: u32, image: &[u8]) { let n = &mut *self.0.borrow_mut(); let k = Papier::range(n, image); writeln!(n.fixe, "{{\"q\":\"ecrit\",\"t\":{t},\"x\":{x},\"y\":{y},\"l\":{l},\"h\":{h},\"f\":{k}}},").unwrap(); }
    fn jette(&mut self, _: Tex) {}
    fn programme(&mut self, s: &str) -> Prog { let n = &mut *self.0.borrow_mut(); let k = Papier::range(n, format!("{COMMUN}{s}").as_bytes()); writeln!(n.fixe, "{{\"q\":\"prog\",\"f\":{k}}},").unwrap(); n.p += 1; n.p - 1 }
    fn dessine(&mut self, cible: Option<Tex>, p: Prog, t: &[Tex], u: &Uniformes, formes: Option<&[Forme]>, peint: bool) {
        let n = &mut *self.0.borrow_mut();
        let f: Vec<f32> = formes.into_iter().flatten().flat_map(|f| [f.r, f.a, f.b, f.c, f.d].concat()).collect();
        writeln!(n.image, "{{\"q\":\"dessine\",\"cible\":{},\"p\":{p},\"t\":{t:?},\"u\":{:?},\"formes\":{},\"peint\":{peint}}},", cible.map_or(-1, |c| c as i32), u.concat(), if formes.is_some() { format!("{f:?}") } else { "null".into() }).unwrap();
    }
    fn lit(&mut self, _: Tex) -> Vec<u8> { vec![] }
    fn taille(&mut self, _: u32, _: u32) {}
    fn montre(&mut self) -> bool { true }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |k: usize, d: u32| a.get(k).and_then(|x| x.parse().ok()).unwrap_or(d);
    let (l, h, fr) = (n(2, 1600), n(3, 900), a.get(4).is_some_and(|x| x == "fr"));
    let notes = Rc::new(RefCell::new(Notes { d: a[0].clone().into(), ..Default::default() }));
    std::fs::create_dir_all(&a[0]).unwrap();
    let mut v = Vue::nouvelle(Box::new(Papier(notes.clone())));
    let (c, mut m) = Moteur::nouveau(48_000.0);
    let mut e = Etat { fr, sortie: Some(if fr { "Sortie : ordinateur" } else { "Output: computer" }.into()), ..Default::default() };
    let mut joue = |v: &mut Vue, e: &Etat, k: usize| for _ in 0..k { let (mut g, mut d) = ([0.0; 800], [0.0; 800]); m.rend(&mut g, &mut d, &[], None); notes.borrow_mut().image.clear(); v.fenetre(l, h, 1.0 / 60.0, &c, e, None); };
    joue(&mut v, &e, 30);
    let pt = |x: f32, y: f32| (x * l as f32, y * h as f32);
    match a[1].as_str() {
        "jeu" => { let (x, y) = pt(0.42, 0.40); v.ui.souris(x, y, Souris::Bouge, &c); c.envoie(Ev::Note { touche: 60, vel: 0.9, canal: 0, id: -1 }); joue(&mut v, &e, 20); }
        "feuille" => { let p = c.etang().feuilles.iter().flatten().next().unwrap().place; let (x, y) = pt(p[0], p[1] * 0.8 - 0.03); for s in [Souris::Bouge, Souris::Appuie { double: false }, Souris::Lache] { v.ui.souris(x, y, s, &c); } joue(&mut v, &e, 30); }
        "chemin" => { c.change(|e| e.trace(&(0..60).map(|k| { let t = k as f32 / 59.0 * 5.0; [0.2 + 0.12 * t, 0.5 + 0.25 * (t * 1.7).sin()] }).collect::<Vec<_>>())); c.regle(CHEMIN, 1.0); c.envoie(Ev::Note { touche: 60, vel: 0.9, canal: 0, id: -1 }); joue(&mut v, &e, 40); }
        "message" => { (e.message, e.montre) = (Some("PEACE Sample Maker C 1.wav is ready".into()), true); joue(&mut v, &e, 30); }
        "vide" => { c.change(|e| e.feuilles = Default::default()); joue(&mut v, &e, 60); }
        x if x.starts_with("pose") => { let etape = match &x[4..] { "1" => Etape::Travaille, "2" => Etape::Fini, _ => Etape::Attend }; e.pose = Some(Pose { etape, v: match etape { Etape::Attend => 0.0, Etape::Fini => 1.0, _ => 0.6 }, ..Default::default() }); joue(&mut v, &e, 60); }
        _ => joue(&mut v, &e, 30),
    }
    let n = notes.borrow();
    std::fs::write(n.d.join("image.json"), format!("[{}{}{{\"q\":\"fin\",\"l\":{l},\"h\":{h}}}]", n.fixe, n.image)).unwrap();
}
