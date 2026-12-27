//! Le paysage vivant : une vraie photo par lieu, que chaque note anime à sa façon.
use super::gpu::*;
use super::nuanceurs as nu;
use crate::params::*;
use crate::son::lieux::LIEUX;
use crate::son::{Commun, Quoi, Vu, enveloppe};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, channel};

pub struct Decor {
    photo: &'static [u8],
    masque: &'static [u8],
    ciel: &'static [u8],
    /// Centre du cadre dans la photo.
    centre: [f32; 2],
    /// Position dans la photo et force.
    soleil: [f32; 3],
    couleur: [f32; 3],
    brume: [f32; 4],
    /// Courant de l'eau : direction, vitesse, reflets.
    courant: [f32; 4],
    note: [f32; 3],
    /// Étroitesse, rayon, halo, surface.
    lueur: [f32; 4],
    ouverture: f32,
    /// Hauteur de l'horizon de l'eau dans la photo.
    horizon: f32,
    /// Rouge, vert, bleu, saturation.
    teinte: [f32; 4],
    /// Où tombent les ronds dans l'eau : u de, à, v de, à.
    eau: [f32; 4],
}

macro_rules! images { ($n:literal) => { [include_bytes!(concat!("../../assets/lieux/", $n, ".jpg")), include_bytes!(concat!("../../assets/lieux/", $n, "_m.jpg")), include_bytes!(concat!("../../assets/lieux/", $n, "_c.jpg"))] } }

const fn decor([photo, masque, ciel]: [&'static [u8]; 3]) -> Decor {
    Decor {
        photo, masque, ciel, centre: [0.5, 0.48], soleil: [0.5, 0.2, 0.3], couleur: [1.0, 0.95, 0.85], brume: [0.5, 0.55, 0.55, 0.1], courant: [0.0, 0.0, 0.3, 0.5], note: [1.0, 1.0, 1.0],
        lueur: [6.0, 0.02, 1.0, 1.0], ouverture: 1.0, teinte: [1.0, 1.0, 1.0, 1.15], horizon: 0.5, eau: [0.0; 4],
    }
}

const CLAIRIERE: Decor = Decor { centre: [0.50, 0.45], soleil: [0.56, 0.40, 0.42], couleur: [1.0, 0.88, 0.62], brume: [0.85, 0.80, 0.55, 0.05], note: [1.0, 0.75, 0.95], ouverture: 0.84, teinte: [1.03, 1.0, 0.86, 1.25], ..decor(images!("clearing")) };
/// L'installeur n'emporte que la clairière.
pub static CLAIRIERE_SEULE: [Decor; 1] = [CLAIRIERE];
pub static DECORS: [Decor; 8] = [
    CLAIRIERE,
    Decor { centre: [0.58, 0.55], soleil: [0.64, 0.455, 0.9], couleur: [1.0, 0.66, 0.34], brume: [0.95, 0.62, 0.40, 0.20], note: [1.0, 0.72, 0.30], ouverture: 1.10, teinte: [1.10, 0.96, 0.78, 1.35], ..decor(images!("dawn")) },
    Decor { centre: [0.52, 0.53], soleil: [0.58, 0.10, 0.20], couleur: [0.85, 1.0, 0.95], brume: [0.30, 0.46, 0.44, 0.0], courant: [0.0, 0.075, 0.85, 0.9], note: [0.55, 1.0, 0.95], ouverture: 1.55, teinte: [0.86, 1.03, 1.02, 1.30], horizon: 0.55, eau: [0.24, 0.95, 0.67, 0.80], ..decor(images!("spring")) },
    Decor { centre: [0.55, 0.47], soleil: [0.45, 0.30, 0.10], couleur: [0.85, 0.95, 1.0], brume: [0.62, 0.70, 0.70, 0.75], note: [1.0, 0.70, 0.34], lueur: [13.0, 0.008, 1.5, 1.6], ouverture: 0.62, teinte: [0.86, 0.98, 1.08, 1.30], ..decor(images!("mist")) },
    Decor { centre: [0.60, 0.46], soleil: [0.58, 0.22, 0.30], couleur: [0.90, 1.0, 0.75], brume: [0.46, 0.60, 0.44, 0.10], note: [0.70, 1.0, 0.80], ouverture: 0.80, teinte: [0.84, 1.02, 0.86, 1.25], ..decor(images!("rain")) },
    Decor { centre: [0.45, 0.47], soleil: [0.88, 0.25, 0.35], couleur: [0.75, 0.90, 1.0], brume: [0.42, 0.52, 0.55, 0.22], note: [0.78, 1.0, 0.28], lueur: [15.0, 0.0030, 0.55, 3.4], ouverture: 1.25, ..decor(images!("fireflies")) },
    Decor { centre: [0.47, 0.49], soleil: [0.42, 0.33, 0.30], couleur: [1.0, 0.74, 0.78], brume: [0.66, 0.50, 0.68, 0.04], courant: [0.0, 0.0, 0.3, 0.8], note: [0.80, 0.86, 1.0], ouverture: 0.70, teinte: [1.12, 0.84, 1.12, 1.75], horizon: 0.50, eau: [0.03, 0.70, 0.56, 0.74], ..decor(images!("mirror")) },
    Decor { centre: [0.52, 0.52], soleil: [0.55, 0.08, 0.24], couleur: [0.95, 1.0, 0.80], brume: [0.50, 0.64, 0.42, 0.02], courant: [0.060, 0.026, 0.60, 1.0], note: [0.95, 1.0, 0.70], ouverture: 1.10, teinte: [0.96, 1.03, 0.84, 1.25], horizon: 0.58, eau: [0.03, 0.70, 0.70, 0.84], ..decor(images!("river")) },
];

/// Première et dernière touche dessinées : 5 octaves, de do2 à do7.
pub const GRAVE: u8 = 36;
pub const AIGU: u8 = 96;
const BLANCHES: f32 = 36.0;
pub fn noire(t: u8) -> bool { matches!(t % 12, 1 | 3 | 6 | 8 | 10) }
/// Rang de la touche blanche, ou du trait entre deux blanches pour une noire.
pub fn rang(t: u8) -> f32 { (t as i32 / 12 - 3) as f32 * 7.0 + [0.0, 0.92, 1.0, 2.08, 2.0, 3.0, 3.90, 4.0, 5.0, 5.0, 6.10, 6.0][t as usize % 12] }
/// Place d'une touche à l'écran, de 0 à 1.
pub fn x_touche(t: u8) -> f32 { ((rang(t) + if noire(t) { 0.0 } else { 0.5 }) / BLANCHES).clamp(-0.02, 1.02) }

#[derive(Clone, Copy, Default)]
struct Eclat { genre: u8, x: f32, y: f32, vx: f32, vy: f32, t: f32, vie: f32, taille: f32, prof: f32, c: [f32; 4], graine: f32 }
#[derive(Clone, Copy, Default)]
struct Lueur { touche: u8, x: f32, y: f32, vx: f32, vy: f32, prof: f32, e: f32, liee: bool, graine: f32 }
/// Goutte posée sur l'objectif.
#[derive(Clone, Copy, Default)]
struct Perle { x: f32, y: f32, r: f32, t: f32, vie: f32, v: f32, graine: f32 }

struct Images { lieu: usize, photo: (u32, u32, Vec<u8>), masque: (u32, u32, Vec<u8>) }

pub fn decode(d: &[u8]) -> (u32, u32, Vec<u8>) {
    use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
    let mut j = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(d), DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA));
    let p = j.decode().expect("photo");
    let (l, h) = j.dimensions().expect("photo");
    (l as u32, h as u32, p)
}

/// Bruit doux qui se répète (rouge, vert, bleu) et grain (alpha), 256 × 256.
fn image_bruit() -> Vec<u8> {
    let mut h = 0x1234_5678u32;
    let mut o = vec![0u8; 256 * 256 * 4];
    for c in 0..3 {
        let mut somme = vec![0f32; 256 * 256];
        for (n, f) in [(8usize, 1.0f32), (16, 0.55), (32, 0.28)] {
            let g: Vec<f32> = (0..n * n).map(|_| crate::son::voix::bruit(&mut h)).collect();
            for y in 0..256 { for x in 0..256 {
                let (fx, fy) = (x as f32 * n as f32 / 256.0, y as f32 * n as f32 / 256.0);
                let (i, j) = (fx as usize, fy as usize);
                let s = |v: f32| { let v = v.fract(); v * v * v * (v * (v * 6.0 - 15.0) + 10.0) };
                let (a, b) = (s(fx), s(fy));
                let v = |i: usize, j: usize| g[(j % n) * n + i % n];
                somme[y * 256 + x] += f * ((v(i, j) * (1.0 - a) + v(i + 1, j) * a) * (1.0 - b) + (v(i, j + 1) * (1.0 - a) + v(i + 1, j + 1) * a) * b);
            } }
        }
        let (m, x) = somme.iter().fold((f32::MAX, f32::MIN), |(m, x), v| (m.min(*v), x.max(*v)));
        for (k, v) in somme.iter().enumerate() { o[k * 4 + c] = ((v - m) / (x - m) * 255.0) as u8; }
    }
    for k in 0..256 * 256 { o[k * 4 + 3] = ((crate::son::voix::bruit(&mut h) * 0.5 + 0.5) * 255.0) as u8; }
    o
}

struct Cibles { l: u32, h: u32, scene: Tex, bas: Vec<Tex>, tailles: Vec<(u32, u32)>, haut: Vec<Tex>, rayons: Tex, coulure: Tex, image: Tex }
struct Progs { scene: Prog, eclats: Prog, reduit: Prog, monte: Prog, rayons: Prog, coulure: Prog, fin: Prog }

/// Ce que la scène donne à l'interface.
#[derive(Clone, Copy)]
pub struct Rendu { pub image: Tex, pub flou: Tex, pub petit: Tex, pub bruit: Tex }

pub struct Scene {
    decors: &'static [Decor],
    progs: Progs,
    bruit: Tex,
    photo: Tex,
    masque: Tex,
    dim_photo: (u32, u32),
    cibles: Option<Cibles>,
    rx: Option<Receiver<Images>>,
    pretes: Option<Images>,
    /// Lieu affiché. 8 : aucun encore.
    pub lieu: usize,
    vise: usize,
    /// Éblouissement pendant un changement de lieu, de 0 à 1.
    pub flash: f32,
    pub temps: f32,
    vent: f32,
    camera: [f32; 2],
    /// Souris, de -1 à 1, pour bouger un peu la caméra.
    pub regard: [f32; 2],
    regard_doux: [f32; 2],
    pub touches: [f32; 128],
    pub tenues: [bool; 128],
    /// Depuis combien de secondes la note est née.
    pub age: [f32; 128],
    eclats: Vec<Eclat>,
    lueurs: Vec<Lueur>,
    perles: Vec<Perle>,
    ronds: [[f32; 4]; 8],
    rond: usize,
    energie: f32,
    graves: f32,
    eveil: f32,
    battement: f32,
    rafale: f32,
    p: [f32; N],
    h: u32,
    reste: [f32; 4],
    /// Ombre sous les textes : à gauche, à droite, en bas, force. Et le bas du bloc de droite.
    pub ombre: [f32; 4],
    pub bas: f32,
    /// Où commencent les boutons du haut, en part de la largeur.
    pub barre: f32,
    pub u: Uniformes,
}

impl Scene {
    pub fn nouvelle(gpu: &mut dyn Gpu, decors: &'static [Decor]) -> Scene {
        let progs = Progs { scene: gpu.programme(nu::SCENE), eclats: gpu.programme(nu::ECLATS), reduit: gpu.programme(nu::REDUIT), monte: gpu.programme(nu::MONTE), rayons: gpu.programme(nu::RAYONS), coulure: gpu.programme(nu::COULURE), fin: gpu.programme(nu::FINAL) };
        let bruit = gpu.texture(256, 256, Format::Rgba8, false, true, Some(&image_bruit()));
        let gris = gpu.texture(1, 1, Format::Rgba8, false, false, Some(&[90, 90, 90, 255]));
        let noir = gpu.texture(1, 1, Format::Rgba8, false, false, Some(&[0, 0, 0, 255]));
        Scene {
            decors, progs, bruit, photo: gris, masque: noir, dim_photo: (4, 3), cibles: None, rx: None, pretes: None, lieu: 8, vise: 8, flash: 1.0, temps: 0.0, vent: 0.0, camera: [0.0; 2], regard: [0.0; 2], regard_doux: [0.0; 2],
            touches: [0.0; 128], tenues: [false; 128], age: [0.0; 128], eclats: Vec::new(), lueurs: Vec::new(), perles: Vec::new(), ronds: [[0.0; 4]; 8], rond: 0, energie: 0.0, graves: 0.0, eveil: 0.0, battement: 0.0, rafale: 0.12,
            p: std::array::from_fn(|i| LISTE[i].defaut), h: 0x9E37_79B9, reste: [0.0; 4], ombre: [0.0; 4], bas: 0.0, barre: 0.72, u: [[0.0; 4]; U],
        }
    }

    fn decor(&self) -> &'static Decor { &self.decors[self.lieu.min(self.decors.len() - 1)] }
    fn r(&mut self) -> f32 { crate::son::voix::bruit(&mut self.h) * 0.5 + 0.5 }
    fn e(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.r() }

    /// Charge les photos d'un lieu. `attend` : sans passer par un autre fil (export, essais).
    fn vise(&mut self, lieu: usize, attend: bool) {
        if self.vise == lieu { return; }
        self.vise = lieu;
        self.pretes = None;
        let d = &self.decors[lieu];
        let charge = move || {
            let mut masque = decode(d.masque);
            for (m, c) in masque.2.chunks_exact_mut(4).zip(decode(d.ciel).2.chunks_exact(4)) { m[3] = c[0]; }
            Images { lieu, photo: decode(d.photo), masque }
        };
        if attend { self.pretes = Some(charge()); return; }
        let (tx, rx) = channel();
        std::thread::spawn(move || { let _ = tx.send(charge()); });
        self.rx = Some(rx);
    }

    fn ajoute(&mut self, e: Eclat) { if self.eclats.len() < 900 { self.eclats.push(e); } }
    fn rond(&mut self, u: f32, v: f32, force: f32) { self.ronds[self.rond % 8] = [u, v, 0.0, force]; self.rond += 1; }

    /// Une note naît : chaque lieu la montre autrement.
    fn nait(&mut self, t: u8, vel: f32) {
        let (x, f) = (x_touche(t), 0.35 + 0.65 * vel);
        let d = self.decor();
        (self.tenues[t as usize], self.age[t as usize]) = (true, 0.0);
        self.touches[t as usize] = f;
        self.energie = (self.energie + 0.35 * f).min(1.0);
        let c = d.note;
        // Bloom : ce qui naît est plus grand et dure plus longtemps
        let plus = self.au_dela(1);
        let (long, grand) = (1.0 + 1.6 * plus, 1.0 + plus);
        match self.lieu {
            1 => for _ in 0..16 {
                let (dx, v, s) = (self.e(-0.03, 0.03), self.e(0.05, 0.26), self.r());
                let e = Eclat { genre: 0, x: x + dx, y: self.e(0.74, 0.86), vx: self.e(-0.02, 0.03), vy: -v, vie: self.e(2.2, 5.0) * long, taille: (0.004 + 0.010 * s * s) * grand, prof: self.e(0.6, 1.1), c: [c[0] * f * 1.7, c[1] * f * 1.7, c[2] * f * 1.7, 0.0], graine: self.r(), t: 0.0 };
                self.ajoute(e);
            },
            2 => {
                let e = d.eau;
                let (u, v) = (e[0] + (e[1] - e[0]) * x, self.e(e[2], e[3]));
                self.rond(u, v, f * 1.15);
                let (sx, sy) = self.ecran(u, v);
                for _ in 0..7 {
                    let g = Eclat { genre: 4, x: sx + self.e(-0.03, 0.03), y: sy + self.e(-0.012, 0.012), vx: 0.0, vy: 0.0, vie: self.e(0.5, 1.6) * long, taille: self.e(0.012, 0.034) * grand, prof: 1.2, c: [c[0] * 3.0 * f, c[1] * 3.0 * f, c[2] * 3.0 * f, 0.0], graine: self.r(), t: -self.e(0.0, 0.35) };
                    self.ajoute(g);
                }
            }
            3 | 5 => {
                let feu = self.lieu == 5;
                let (y, prof) = (if feu { self.e(0.48, 0.70) } else { self.e(0.26, 0.56) }, if feu { self.e(0.35, 1.05) } else { self.e(0.10, 0.42) });
                let l = Lueur { touche: t, x: x + self.e(-0.035, 0.035), y, vx: self.e(-0.012, 0.012), vy: if feu { -self.e(0.012, 0.05) } else { -0.006 }, prof, e: 0.0, liee: true, graine: self.r() };
                if self.lueurs.len() >= 16 { let k = (0..self.lueurs.len()).min_by(|&a, &b| self.lueurs[a].e.total_cmp(&self.lueurs[b].e)).unwrap(); self.lueurs.swap_remove(k); }
                self.lueurs.push(l);
            }
            4 => for k in 0..3 {
                let gros = if k == 0 { 1.0 } else { 0.42 };
                let p = Perle { x: x + self.e(-0.03, 0.03) * (1 + k) as f32 * 0.6, y: self.e(0.08, 0.62), r: gros * (0.012 + 0.026 * f * self.e(0.5, 1.0)) * (1.0 + 0.6 * plus), t: -0.05 * k as f32, vie: self.e(2.6, 6.0) * long, v: 0.0, graine: self.e(0.0, 6.28) };
                if self.perles.len() < 80 { self.perles.push(p); }
            },
            6 => { let e = d.eau; let v = self.e(e[2], e[3]); self.rond(e[0] + (e[1] - e[0]) * x, v, f * 0.8); }
            7 => {
                let e = d.eau;
                let u = e[0] + (e[1] - e[0]) * x;
                let v = e[2] + self.e(0.0, 0.05);
                self.rond(u, v, f * 0.5);
                let (sx, sy) = self.ecran(u, v);
                for _ in 0..9 {
                    let k = self.e(0.6, 1.5);
                    let g = Eclat { genre: 4, x: sx + self.e(-0.035, 0.035), y: sy + self.e(-0.01, 0.05), vx: 0.105 * k, vy: 0.052 * k, vie: self.e(0.9, 2.6) * long, taille: self.e(0.010, 0.030) * grand, prof: 1.2, c: [c[0] * 3.2 * f, c[1] * 3.2 * f, c[2] * 3.2 * f, 0.0], graine: self.r(), t: -self.e(0.0, 0.25) };
                    self.ajoute(g);
                }
            }
            _ => {}
        }
    }

    /// Couleur des notes du lieu.
    pub fn note(&self) -> [f32; 3] { self.decor().note }

    /// Point de la photo vers l'écran.
    fn ecran(&self, u: f32, v: f32) -> (f32, f32) { let c = self.u[6]; (((u - c[2]) / c[0] - 0.5) / 0.955 + 0.5, ((v - c[3]) / c[1] - 0.5) / 0.955 + 0.5) }

    /// Fait vivre la scène pendant `dt` secondes. `attend` : tout doit être prêt tout de suite.
    pub fn avance(&mut self, dt: f32, commun: &Commun, vus: &[Vu], attend: bool) {
        self.temps += dt;
        for i in 0..N { let v = commun.p.lit(i); self.p[i] += (v - self.p[i]) * if attend && self.temps <= dt { 1.0 } else { 1.0 - (-dt / 0.10).exp() }; }
        let premier = self.lieu == 8;
        self.vise(cran(LIEU, commun.p.lit(LIEU)), attend && premier);
        if let Some(i) = self.rx.as_ref().and_then(|r| if attend { r.recv().ok() } else { r.try_recv().ok() }) { self.pretes = Some(i); self.rx = None; }

        let niv = |i| commun.niveau(i);
        let lisse = |t: f32| 1.0 - (-dt / t).exp();
        self.graves += ((niv(1) * 5.0).min(1.0) - self.graves) * lisse(if niv(1) * 5.0 > self.graves { 0.02 } else { 0.18 });
        self.eveil += (niv(3) - self.eveil) * lisse(0.25);
        self.energie *= (-dt / 0.9).exp();
        let rafale = niv(2).max(0.12);
        self.rafale = rafale;
        self.vent += dt * (0.6 + 1.9 * rafale * (0.35 + self.p[VENT]));
        let temps = f32::from_bits(commun.temps.load(Relaxed));
        self.battement = if self.eveil > 0.05 { (-(temps.fract()) * 5.0).exp() * self.eveil } else { 0.0 };

        for v in vus {
            match v.quoi {
                Quoi::Note(t, vel) => self.nait(t, vel),
                Quoi::Fin(t) => self.tenues[t as usize] = false,
                Quoi::Goutte(pan, f) => self.goutte(pan, f),
                Quoi::Oiseau(pan, f) => self.oiseau(pan, f),
                Quoi::Entree(_) => {}
            }
        }
        let [_, declin, maintien, relache, _] = self.enveloppe();
        for t in 0..128 {
            self.age[t] += dt;
            // tant que la touche est tenue, on la voit, même si le son s'est éteint
            let (but, tau) = if self.tenues[t] { ((maintien * 0.8).max(0.30), declin.max(0.7)) } else { (0.0, relache.max(0.22)) };
            self.touches[t] += (but - self.touches[t]).min(0.0) * lisse(tau);
        }
        self.particules(dt, rafale);

        // caméra tenue à la main, qui regarde un peu où va la souris
        let (t, k) = (self.temps, 0.35 + 0.9 * self.loin_du_depart(2));
        for i in 0..2 { self.regard_doux[i] += (self.regard[i] - self.regard_doux[i]) * lisse(0.5); }
        self.camera = [((t * 0.31).sin() * 0.6 + (t * 0.83 + 1.0).sin() * 0.25) * k + self.regard_doux[0] * 0.9, ((t * 0.27 + 2.0).sin() * 0.5 + (t * 0.71).sin() * 0.2) * k + self.regard_doux[1] * 0.6];
    }

    /// Un brin d'herbe pour l'image. À son réglage de départ, le lieu garde son image ; plus on s'en éloigne, plus ça se voit.
    fn loin_du_depart(&self, brin: usize) -> f32 { let (v, d) = (self.p[LUMIERE + brin], LIEUX[self.lieu.min(7)].depart[brin]); (v + 1.5 * (v - d)).max(0.0) }
    /// De 0, au réglage de départ ou plus bas, à 1, tout en haut.
    fn au_dela(&self, brin: usize) -> f32 { let d = LIEUX[self.lieu.min(7)].depart[brin]; ((self.p[LUMIERE + brin] - d) / (1.0 - d)).max(0.0) }
    fn enveloppe(&self) -> [f32; 5] { enveloppe(self.lieu.min(7), |i| self.p[i]) }
    /// Une note met le même temps à s'ouvrir à l'image que dans le son.
    fn ouvre(&self, t: usize) -> f32 {
        let x = (self.age[t] / self.enveloppe()[0].max(0.01)).min(1.0);
        x * x * (3.0 - 2.0 * x)
    }

    fn goutte(&mut self, pan: f32, f: f32) {
        let x = pan * 0.5 + 0.5;
        let e = self.decor().eau;
        if e[1] > 0.0 {
            let v = self.e(e[2], e[3]);
            self.rond(e[0] + (e[1] - e[0]) * x, v, f * 0.55);
        } else if self.perles.len() < 80 && (self.lieu == 4 || self.r() < self.au_dela(6)) {
            // ailleurs, l'eau qu'on ajoute perle sur l'objectif
            let p = Perle { x, y: self.e(0.05, 0.8), r: (0.005 + 0.010 * f) * if self.lieu == 4 { 1.0 } else { 2.0 }, t: 0.0, vie: self.e(2.0, 6.0), v: 0.0, graine: self.e(0.0, 6.28) };
            self.perles.push(p);
        }
    }

    fn oiseau(&mut self, pan: f32, f: f32) {
        // la nuit, on les entend sans les voir
        if self.p[NUIT] > 0.45 || !matches!(self.lieu, 0 | 1 | 3 | 6 | 7) || self.r() > 0.35 + self.p[OISEAUX] { return; }
        let sens = if pan > 0.0 { -1.0 } else { 1.0 };
        let (y, v, taille) = (self.e(0.10, 0.34), self.e(0.06, 0.13), 0.009 + 0.013 * f);
        // plus Birds est haut, plus la bande est grande
        for k in 0..1 + (self.r() * (1.5 + 5.0 * self.p[OISEAUX] * self.p[OISEAUX])) as usize {
            let e = Eclat { genre: 2, x: 0.5 - sens * (0.58 + 0.03 * k as f32), y: y + self.e(-0.04, 0.04), vx: sens * v * self.e(0.93, 1.07), vy: self.e(-0.012, 0.004), vie: 22.0, taille: taille * self.e(0.80, 1.15), prof: 0.16, c: [0.010, 0.014, 0.012, 0.985], graine: self.r(), t: -0.15 * k as f32 };
            self.ajoute(e);
        }
    }

    fn particules(&mut self, dt: f32, rafale: f32) {
        let lieu = self.lieu.min(7);
        let (nuit, vent) = (self.p[NUIT], self.p[VENT]);
        // poussière dans le soleil, pluie, feuilles, lucioles : autant par seconde
        let jour = (1.0 - nuit * 1.4).max(0.0);
        let debits = [
            jour * [7.0, 12.0, 2.0, 1.5, 3.0, 2.0, 1.0, 5.0][lieu] * (0.4 + 0.6 * self.eveil),
            if lieu == 4 { 190.0 * self.p[EAU] * (0.25 + 0.75 * self.eveil) } else { 0.0 },
            [0.9, 0.0, 0.25, 0.0, 0.0, 0.10, 0.15, 0.55][lieu] * vent * rafale * 1.4,
            if nuit > 0.35 { 3.2 * nuit } else { 0.0 },
        ];
        for (k, d) in debits.into_iter().enumerate() {
            self.reste[k] += d * dt;
            while self.reste[k] >= 1.0 {
                self.reste[k] -= 1.0;
                let s = self.decor().couleur;
                let e = match k {
                    0 => { let f = self.e(0.25, 0.8); Eclat { genre: 0, x: self.r() * 1.1 - 0.05, y: self.e(0.15, 0.9), vx: self.e(-0.01, 0.02), vy: self.e(-0.018, 0.006), vie: self.e(4.0, 9.0), taille: self.e(0.002, 0.007), prof: self.e(0.4, 1.2), c: [s[0] * f, s[1] * f, s[2] * f, 0.0], graine: self.r(), t: 0.0 } }
                    1 => { let z = self.r(); Eclat { genre: 1, x: self.r() * 1.2 - 0.1, y: -0.12, vx: 0.02 + 0.08 * rafale * vent, vy: 1.25 + 0.9 * z, vie: 1.1, taille: 0.030 + 0.050 * z, prof: 0.25 + 0.9 * z, c: { let f = (0.10 + 0.20 * z) * (1.0 - 0.8 * nuit); [f * 0.9, f, f, 0.0] }, graine: z, t: 0.0 } }
                    2 => { let c = [[0.55, 0.42, 0.03], [0.50, 0.24, 0.03], [0.32, 0.42, 0.05]][(self.r() * 2.99) as usize]; let j = (1.0 - 0.93 * nuit) * 0.9; Eclat { genre: 3, x: self.e(-0.05, 0.95), y: self.e(-0.1, 0.25), vx: 0.03 + 0.12 * rafale, vy: self.e(0.05, 0.11), vie: 9.0, taille: self.e(0.008, 0.017), prof: self.e(0.55, 1.2), c: [c[0] * j, c[1] * j, c[2] * j, 1.0], graine: self.r(), t: 0.0 } }
                    _ => { let f = self.e(0.5, 1.6); Eclat { genre: 0, x: self.r(), y: self.e(0.35, 0.85), vx: self.e(-0.02, 0.02), vy: self.e(-0.02, 0.01), vie: self.e(3.0, 7.0), taille: self.e(0.004, 0.011), prof: self.e(0.2, 1.1), c: [0.75 * f, 1.0 * f, 0.22 * f, 0.0], graine: -self.r() - 0.01, t: 0.0 } }
                };
                self.ajoute(e);
            }
        }
        let t = self.temps;
        for e in &mut self.eclats {
            e.t += dt;
            if e.t < 0.0 { continue; }
            let g = e.graine * 40.0;
            let errance = match e.genre { 0 => 0.022, 3 => 0.05, _ => 0.0 };
            e.x += dt * (e.vx + errance * (t * 0.9 + g).sin() + if matches!(e.genre, 0 | 3) { rafale * vent * 0.05 } else { 0.0 });
            e.y += dt * (e.vy + errance * 0.7 * (t * 1.3 + g * 1.7).cos());
        }
        self.eclats.retain(|e| e.t < e.vie && e.x > -0.4 && e.x < 1.4 && e.y < 1.2);

        let touches = self.touches;
        let tenues = self.tenues;
        let feu = lieu == 5;
        let battement = self.battement;
        let ouvre = 0.06 + 1.2 * self.p[ECLOSION].powi(3);
        for l in &mut self.lueurs {
            let k = touches[l.touche as usize];
            if l.liee && !tenues[l.touche as usize] && k < 0.15 { l.liee = false; }
            let but = if l.liee { k.max(0.25) * (1.0 + 0.15 * battement) } else { 0.0 };
            l.e += (but - l.e) * (1.0 - (-dt / if but > l.e { ouvre } else if feu { 1.1 } else { 0.8 }).exp());
            l.x += dt * (l.vx + 0.02 * (t * 1.1 + l.graine * 50.0).sin());
            l.y += dt * (l.vy + 0.014 * (t * 1.7 + l.graine * 90.0).cos());
        }
        self.lueurs.retain(|l| l.liee || l.e > 0.004);
        for r in &mut self.ronds { r[2] += dt; if r[2] > 5.0 { r[3] = 0.0; } }
        for p in &mut self.perles {
            p.t += dt;
            // une goutte lourde finit par glisser
            if p.t > 0.7 && p.r > 0.016 { p.v += dt * (0.05 + 1.2 * p.r); p.y += p.v * dt * (0.5 + 0.5 * (p.t * 5.0 + p.graine).sin().max(0.0)); }
        }
        self.perles.retain(|p| p.t < p.vie && p.y < 1.1);
    }

    fn cibles(&mut self, gpu: &mut dyn Gpu, l: u32, h: u32) {
        if self.cibles.as_ref().is_some_and(|c| c.l == l && c.h == h) { return; }
        if let Some(c) = self.cibles.take() { for t in [c.scene, c.rayons, c.coulure, c.image].into_iter().chain(c.bas).chain(c.haut) { gpu.jette(t); } }
        let mut tex = |l: u32, h: u32, f| gpu.texture(l, h, f, true, false, None);
        let tailles: Vec<(u32, u32)> = (1..=6).map(|k| ((l >> k).max(2), (h >> k).max(2))).collect();
        self.cibles = Some(Cibles {
            l, h, scene: tex(l, h, Format::Rgba16f), bas: tailles.iter().map(|t| tex(t.0, t.1, Format::Rgba16f)).collect(), haut: tailles[..5].iter().map(|t| tex(t.0, t.1, Format::Rgba16f)).collect(),
            rayons: tex(tailles[1].0, tailles[1].1, Format::Rgba16f), coulure: tex((l / 3).max(2), 1, Format::Rgba16f), image: tex(l, h, Format::Rgba8), tailles,
        });
    }

    /// Dessine le paysage en `l` × `h`.
    pub fn rend(&mut self, gpu: &mut dyn Gpu, l: u32, h: u32, dt: f32) -> Rendu {
        // changement de lieu : la lumière monte jusqu'au blanc, puis l'appareil se règle sur le nouveau paysage
        let change = self.vise != self.lieu;
        self.flash = if change { (self.flash + dt / 0.20).min(1.0) } else { (self.flash - dt / 0.85).max(0.0) };
        if change && self.flash >= 1.0 && let Some(i) = self.pretes.take() {
            gpu.jette(self.photo);
            gpu.jette(self.masque);
            self.photo = gpu.texture(i.photo.0, i.photo.1, Format::Rgba8, false, false, Some(&i.photo.2));
            self.masque = gpu.texture(i.masque.0, i.masque.1, Format::Rgba8, false, false, Some(&i.masque.2));
            self.dim_photo = (i.photo.0, i.photo.1);
            self.lieu = i.lieu;
            self.eclats.clear();
            self.lueurs.clear();
            self.perles.clear();
            self.ronds = [[0.0; 4]; 8];
        }
        self.cibles(gpu, l, h);
        self.uniformes(l, h);
        let c = self.cibles.as_ref().unwrap();
        let (sl, sh) = (l as f32, h as f32);
        let mut u = self.u;
        gpu.dessine(Some(c.scene), self.progs.scene, &[self.photo, self.masque, self.bruit], &u, None, false);
        let formes = self.formes(sl, sh);
        if !formes.is_empty() { gpu.dessine(Some(c.scene), self.progs.eclats, &[self.photo, self.masque, self.bruit], &u, Some(&formes), true); }
        let mut avant = c.scene;
        for (t, d) in c.bas.iter().zip(&c.tailles) { u[0] = [d.0 as f32, d.1 as f32, 0.0, 0.0]; gpu.dessine(Some(*t), self.progs.reduit, &[avant], &u, None, false); avant = *t; }
        for k in (0..5).rev() {
            let d = c.tailles[k];
            u[0] = [d.0 as f32, d.1 as f32, 0.0, 0.0];
            u[1][0] = 0.62;
            gpu.dessine(Some(c.haut[k]), self.progs.monte, &[if k == 4 { c.bas[5] } else { c.haut[k + 1] }, c.bas[k]], &u, None, false);
        }
        u = self.u;
        u[0] = [c.tailles[1].0 as f32, c.tailles[1].1 as f32, self.temps, sl / sh];
        gpu.dessine(Some(c.rayons), self.progs.rayons, &[c.bas[1]], &u, None, false);
        gpu.dessine(Some(c.coulure), self.progs.coulure, &[c.bas[2]], &u, None, false);
        gpu.dessine(Some(c.image), self.progs.fin, &[c.scene, c.haut[0], self.bruit, c.rayons, c.coulure], &self.u, None, false);
        Rendu { image: c.image, flou: c.haut[3], petit: c.bas[2], bruit: self.bruit }
    }

    fn uniformes(&mut self, l: u32, h: u32) {
        let (d, p) = (self.decor(), &self.p);
        let asp = l as f32 / h as f32;
        let photo = self.dim_photo.0 as f32 / self.dim_photo.1 as f32;
        let e = if asp > photo { [1.0, photo / asp] } else { [asp / photo, 1.0] };
        let o = [0, 1].map(|i| (d.centre[i] - e[i] * 0.5).clamp(0.0, 1.0 - e[i]));
        let finesse = (self.dim_photo.1 as f32 * e[1] * 0.955 / h as f32).log2() - 0.4;
        // l'appareil cherche sa lumière : ouverture très forte puis normale
        let f = self.flash * self.flash;
        let ouverture = d.ouverture * (0.80 + 0.20 * self.eveil) * (1.0 + 0.035 * self.battement + 0.05 * self.energie) * (f * 5.0).exp2();
        let (eclot, derive) = (self.loin_du_depart(1), self.loin_du_depart(2));
        let plus = self.au_dela(1);
        let u = &mut self.u;
        u[0] = [l as f32, h as f32, self.temps, asp];
        u[1] = [self.lieu.min(7) as f32, ouverture, self.eveil, finesse.max(0.0)];
        u[2] = [p[LUMIERE], eclot, derive, p[DISTANCE]];
        u[3] = [p[MEMOIRE], p[VENT], p[EAU], p[OISEAUX]];
        u[4] = [p[NUIT], self.rafale, self.graves, self.energie];
        u[5] = [self.camera[0], self.camera[1], self.vent, self.battement];
        u[6] = [e[0], e[1], o[0], o[1]];
        let sx = ((d.soleil[0] - o[0]) / e[0] - 0.5) / 0.955 + 0.5;
        let sy = ((d.soleil[1] - o[1]) / e[1] - 0.5) / 0.955 + 0.5;
        u[7] = [d.soleil[0], d.soleil[1], d.soleil[2] * (1.0 + 0.10 * self.battement), sx];
        u[8] = [d.couleur[0], d.couleur[1], d.couleur[2], sy];
        u[9] = d.brume;
        u[10] = d.courant;
        u[11] = [d.note[0], d.note[1], d.note[2], self.energie * if self.lieu == 1 { 2.4 } else { 0.7 }];
        u[12] = [d.lueur[0] / (1.0 + 0.7 * plus), d.lueur[1] * (1.0 + 2.5 * plus), d.lueur[2], d.lueur[3]];
        u[13] = self.ombre;
        u[14] = d.teinte;
        u[15] = [d.horizon, self.barre, (-0.4 - finesse).exp2().max(1.0), self.bas];
        u[16..24].copy_from_slice(&self.ronds);
        for k in 0..16 { self.u[24 + k] = self.lueurs.get(k).map_or([0.0; 4], |l| [l.x, l.y, l.prof, l.e]); }
        // les touches les plus fortes de la clairière montent en faisceaux
        for k in 40..56 { self.u[k] = [0.0; 4]; }
        if self.lieu == 0 {
            let mut t: Vec<usize> = (0..128).filter(|&t| self.touches[t] > 0.01).collect();
            t.sort_by(|a, b| self.touches[*b].total_cmp(&self.touches[*a]));
            for (k, &t) in t.iter().take(16).enumerate() { self.u[40 + k] = [x_touche(t as u8), self.touches[t] * self.ouvre(t) * 0.85 / (1.0 + plus), (0.0022 + 0.0022 * (1.0 - (t as f32 / 100.0).min(1.0))) * (1.0 + 6.0 * plus), if t % 12 % 5 == 2 { 0.75 } else { 0.0 }]; }
        }
    }

    fn formes(&self, l: f32, h: f32) -> Vec<Forme> {
        let mut o = Vec::with_capacity(self.eclats.len() + 64);
        let (t, asp) = (self.temps, l / h);
        for e in &self.eclats {
            if e.t < 0.0 { continue; }
            let fondu = (e.t / 0.35).min(1.0) * ((e.vie - e.t) / (e.vie * 0.45)).min(1.0);
            let s = e.taille * h;
            let (mut c, mut angle, mut hx, mut hy, mut reglages) = (e.c, 0.0, s, s, [1.0, 1.6, 0.0, 0.0]);
            let mut force = fondu;
            match e.genre {
                0 if e.graine < 0.0 => { force *= (0.5 + 0.5 * (t * 2.1 + e.graine * 70.0).sin()).powi(3) * 2.0; hx *= 2.2; hy *= 2.2; reglages = [0.35, 6.0, 0.0, 0.0]; }
                0 => force *= 0.65 + 0.35 * (t * 1.7 + e.graine * 50.0).sin(),
                1 => { angle = -(e.vx / e.vy).atan(); hx = (h * 0.0011).max(0.8); force = 1.0; }
                2 => { force = (e.t / 0.3).min(1.0); let b = t * (13.0 + 5.0 * e.graine) + e.graine * 30.0; reglages[0] = if (t * 0.5 + e.graine * 9.0).sin() > 0.45 { -0.25 } else { b.sin() * 0.95 }; angle = e.vy * 2.0; }
                3 => { angle = t * (1.2 + 2.0 * e.graine) + e.graine * 9.0; reglages[0] = (t * (2.3 + e.graine * 2.0)).sin().abs() * 0.9 + 0.1; }
                _ => { hy *= 0.8; force *= 0.35 + 0.65 * (t * (9.0 + 8.0 * e.graine) + e.graine * 40.0).sin().max(0.0); }
            }
            for v in &mut c { *v *= force; }
            if e.genre == 2 || e.genre == 3 { c[3] = e.c[3] * force; }
            o.push(Forme { r: [e.x * l, e.y * h, hx, hy], a: [angle, e.genre as f32, e.prof, e.graine], b: c, c: reglages, d: [0.0; 4] });
        }
        if self.lieu == 5 || self.lieu == 3 { for g in &self.lueurs {
            let f = g.e * 2.4;
            o.push(Forme { r: [g.x * l, g.y * h, h * 0.030, h * 0.030], a: [0.0, 0.0, g.prof, 0.0], b: if self.lieu == 3 { [f, 0.80 * f, 0.50 * f, 0.0] } else { [0.85 * f, f, 0.35 * f, 0.0] }, c: [0.25, 7.0, 0.0, 0.0], d: [0.0; 4] });
        } }
        if self.lieu == 6 { for n in 0..128 {
            // une boule de lumière au-dessus du lac, et son reflet
            let f = self.touches[n] * self.ouvre(n);
            if f < 0.01 { continue; }
            let e = self.decor().eau;
            let u = e[0] + (e[1] - e[0]) * x_touche(n as u8);
            let (x, y) = self.ecran(u, 0.512);
            let haut = 0.018 + 0.13 * ((n as f32 - 36.0) / 60.0).clamp(0.0, 1.0);
            let c = [[0.62, 0.86, 1.0], [1.0, 0.72, 0.92], [0.92, 0.92, 1.0]][n % 3].map(|v| v * f);
            let r = h * 0.012 * (1.0 + 0.6 * f) * (1.0 + 1.3 * self.au_dela(1));
            o.push(Forme { r: [x * l, (y - haut) * h, r * 5.0, r * 5.0], a: [0.0, 0.0, 0.30, 0.0], b: [c[0] * 3.4, c[1] * 3.4, c[2] * 3.4, 0.0], c: [0.30, 5.0, 0.0, 0.0], d: [0.0; 4] });
            let bas = 0.40;
            o.push(Forme { r: [x * l, (y + bas * 0.5) * h, l * 0.030 / asp * 1.7, bas * 0.5 * h], a: [0.0, 5.0, 0.0, 0.0], b: [c[0] * 3.0, c[1] * 3.0, c[2] * 3.0, 0.0], c: [0.0, n as f32 * 0.37, 0.0, 0.0], d: [0.0; 4] });
        } }
        o
    }

    /// Les gouttes posées sur l'objectif, à dessiner par-dessus l'image finie avec le nuanceur de l'interface.
    pub fn sur_objectif(&self, l: f32, h: f32) -> Vec<Forme> {
        // la couleur des notes sous la pluie
        let c = [0.70, 1.0, 0.80];
        self.perles.iter().filter(|p| p.t > 0.0).map(|p| {
            let r = p.r * h * (1.0 - (-p.t * 30.0).exp() * 0.75) * (1.0 + 0.25 * (-p.t * 9.0).exp() * (p.t * 55.0).sin());
            let a = ((p.vie - p.t) / 0.7).min(1.0);
            Forme { r: [p.x * l, p.y * h, r * 1.25, r * 1.4], a: [0.0, 6.0, 0.0, 0.0], b: [c[0], c[1], c[2], a], c: [r, p.graine, (p.v * 9.0).min(1.0), 0.0], d: [0.0; 4] }
        }).collect()
    }
}
