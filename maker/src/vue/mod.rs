//! L'image : l'étang, puis ce qu'on pose dessus.
#[cfg(windows)]
#[path = "../../../source/src/vue/d3d11.rs"]
pub mod d3d11;
#[path = "../../../source/src/vue/gpu.rs"]
pub mod gpu;
#[cfg(target_os = "macos")]
pub mod metal;
pub mod nuanceurs;
#[path = "../../../source/src/vue/png.rs"]
pub mod png;
#[path = "../../../source/src/vue/texte.rs"]
pub mod texte;
pub mod ui;

use crate::params::CHEMIN;
use crate::son::Commun;
use crate::son::etang::Point;
use gpu::*;
use std::sync::atomic::Ordering::Relaxed;
use texte::Lettres;
use ui::{Etat, Ui};

/// Où commence la rive, en hauteurs de fenêtre.
pub const RIVE: f32 = 0.80;

pub struct Vue {
    pub gpu: Box<dyn Gpu>,
    pub ui: Ui,
    lettres: Lettres,
    eau: Prog,
    interface: Prog,
    bruit: Tex,
    reflet: Tex,
    etang: Option<(u32, u32, Tex)>,
    pub temps: f32,
    /// Les ronds dans l'eau : place, âge, force.
    ronds: [[f32; 4]; 12],
    suivant: usize,
    notes: u32,
    goutte: f32,
    avant: Point,
    /// Finesse de l'eau : baisse toute seule si la carte graphique peine.
    pub finesse: f32,
    lent: f32,
    durees: [f32; 2],
    vain: bool,
}

/// Un bruit doux qui se répète, 256 × 256 : quatre octaves, un dessin par couleur.
fn bruit() -> Vec<u8> {
    let mut h = 0x9E37_79B9u32;
    let mut o = vec![255u8; 256 * 256 * 4];
    for c in 0..3 {
        let mut x = vec![0.0f32; 256 * 256];
        for (n, a) in [(8usize, 0.50), (16, 0.27), (32, 0.15), (64, 0.08)] {
            let g: Vec<f32> = (0..n * n).map(|_| crate::son::voix::bruit(&mut h)).collect();
            for (k, x) in x.iter_mut().enumerate() {
                let (i, j) = ((k % 256) as f32 * n as f32 / 256.0, (k / 256) as f32 * n as f32 / 256.0);
                let (a0, b0, l) = (i as usize, j as usize, |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0));
                let (u, v, q) = (l(i.fract()), l(j.fract()), |i: usize, j: usize| g[(j % n) * n + i % n]);
                let (s, t) = (q(a0, b0) * (1.0 - u) + q(a0 + 1, b0) * u, q(a0, b0 + 1) * (1.0 - u) + q(a0 + 1, b0 + 1) * u);
                *x += a * (s * (1.0 - v) + t * v);
            }
        }
        for (k, x) in x.iter().enumerate() { o[k * 4 + c] = ((x * 0.95 + 0.5).clamp(0.0, 1.0) * 255.0) as u8; }
    }
    o
}

fn photo(d: &[u8]) -> (u32, u32, Vec<u8>) {
    use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
    let mut j = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(d), DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA));
    let p = j.decode().expect("photo");
    let (l, h) = j.dimensions().expect("photo");
    (l as u32, h as u32, p)
}

impl Vue {
    pub fn nouvelle(mut gpu: Box<dyn Gpu>) -> Vue {
        let g = &mut *gpu;
        let (l, h, p) = photo(include_bytes!("../../assets/reflet.jpg"));
        Vue {
            lettres: Lettres::nouvelles(g), eau: g.programme(nuanceurs::EAU), interface: g.programme(nuanceurs::INTERFACE), bruit: g.texture(256, 256, Format::Rgba8, false, true, Some(&bruit())), reflet: g.texture(l, h, Format::Rgba8, false, true, Some(&p)),
            ui: Ui::nouvelle(), gpu, etang: None, temps: 20.0, ronds: [[0.0; 4]; 12], suivant: 0, notes: 0, goutte: 0.0, avant: [0.5; 2], finesse: 1.0, lent: 0.0, durees: [0.0; 2], vain: false,
        }
    }
    /// Un rond part de là. `p` : place sur l'étang.
    pub fn rond(&mut self, p: Point, force: f32) { self.ronds[self.suivant] = [p[0], p[1] * RIVE, 0.0, force]; self.suivant = (self.suivant + 1) % 12; }

    /// Dessine la fenêtre. `cible` : None pour l'écran.
    pub fn fenetre(&mut self, l: u32, h: u32, dt: f32, commun: &Commun, etat: &Etat, cible: Option<Tex>) {
        self.temps += dt;
        for r in &mut self.ronds { r[2] += dt; if r[2] > 5.0 { r[3] = 0.0; } }
        let notes = commun.notes.load(Relaxed);
        let chemin = commun.p.lit(CHEMIN) >= 0.5;
        let ou = if commun.joue.load(Relaxed) && chemin { commun.place() } else { self.ui.goutte };
        if notes != self.notes && etat.pose.is_none() {
            let f = f32::from_bits(commun.frappe.load(Relaxed));
            self.rond(ou, 0.35 + 0.65 * f);
            self.notes = notes;
        }
        // la goutte qui glisse laisse un sillage
        let d = crate::son::etang::distance(ou, self.avant);
        if d > 0.035 { self.rond(ou, (d * 3.0).min(0.30)); self.avant = ou; }
        // de temps en temps, une goutte tombe d'une branche
        self.goutte -= dt;
        if self.goutte < 0.0 { let mut h = (self.temps * 1000.0) as u32 | 1; let mut a = || crate::son::voix::bruit(&mut h) * 0.5 + 0.5; a(); let (x, y, t) = (a(), a(), a()); self.rond([x, y * 0.9], 0.22); self.goutte = 2.5 + 4.0 * t; }

        let mut u: Uniformes = [[0.0; 4]; U];
        u[0] = [l as f32, h as f32, self.temps, l as f32 / h as f32];
        u[1] = [if etat.pose.is_some() { 1.3 } else { RIVE }, commun.volume().min(1.0), 0.0, 0.0];
        u[8..20].copy_from_slice(&self.ronds);
        self.lettres.debut();
        let (feuilles, formes) = self.ui.dessine(&mut *self.gpu, &mut self.lettres, commun, etat, l as f32, h as f32, dt, ou);
        for (k, f) in feuilles.iter().enumerate() { u[24 + k % 8] = [f.r[0] / l as f32, f.r[1] / h as f32, f.r[2] / 1.3 / h as f32, 0.0]; }
        // au-delà de 1440 lignes, l'eau n'a rien de plus à montrer
        let k = self.finesse * (1440.0 / h as f32).min(1.0);
        let (el, eh) = (((l as f32 * k) as u32).max(16), ((h as f32 * k) as u32).max(16));
        let t = match self.etang { Some((a, b, t)) if (a, b) == (el, eh) => t, _ => { if let Some(e) = self.etang { self.gpu.jette(e.2); } self.gpu.texture(el, eh, Format::Rgba8, true, false, None) } };
        self.etang = Some((el, eh, t));
        self.gpu.dessine(Some(t), self.eau, &[self.bruit, self.lettres.tex, self.bruit, self.reflet], &u, None, false);
        let images = [t, self.lettres.tex, self.bruit, self.reflet];
        let fond = Forme { r: [l as f32 * 0.5, h as f32 * 0.5, l as f32 * 0.5, h as f32 * 0.5], a: [0.0, 10.0, 0.0, 0.0], ..Default::default() };
        let mut tout = vec![fond];
        tout.extend(feuilles);
        tout.extend(formes);
        self.gpu.dessine(cible, self.interface, &images, &u, Some(&tout), true);
    }

    /// À appeler à chaque image montrée : si elles arrivent trop lentement, on allège.
    pub fn rythme(&mut self, dt: f32) {
        self.durees[0] += (dt - self.durees[0]) * 0.1;
        self.lent = (self.lent + if dt > 1.0 / 48.0 { 1.0 } else { -0.35 }).max(0.0);
        if self.lent <= 24.0 || self.vain { return; }
        self.lent = 0.0;
        if self.finesse == 1.0 { self.durees[1] = self.durees[0]; }
        if self.finesse > 0.4 { self.finesse = (self.finesse * 0.84).max(0.4); }
        // au plus léger, rien ne va plus vite : c'est l'écran qui est lent, pas la carte
        else if self.durees[0] > 0.85 * self.durees[1] { (self.finesse, self.vain) = (1.0, true); }
    }
}
