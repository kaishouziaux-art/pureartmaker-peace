//! L'image : la forêt, puis ce qu'on pose dessus.
#[cfg(windows)]
#[path = "../../../source/src/vue/d3d11.rs"]
pub mod d3d11;
#[path = "../../../source/src/vue/gpu.rs"]
pub mod gpu;
#[cfg(target_os = "macos")]
pub mod metal;
pub mod nuanceurs;
pub mod onde;
#[path = "../../../source/src/vue/png.rs"]
pub mod png;
#[path = "../../../source/src/vue/texte.rs"]
pub mod texte;
pub mod ui;

use crate::params::X;
use crate::son::Commun;
use gpu::*;
use texte::Lettres;
use ui::{Etat, Ui};

pub struct Vue {
    pub gpu: Box<dyn Gpu>,
    pub ui: Ui,
    lettres: Lettres,
    decor: Prog,
    interface: Prog,
    bruit: Tex,
    foret: Tex,
    fond: Option<(u32, u32, Tex)>,
    pub temps: f32,
    volume: f32,
    /// Finesse du décor : baisse toute seule si la carte graphique peine.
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
        let (l, h, p) = photo(include_bytes!("../../assets/foret.jpg"));
        Vue {
            lettres: Lettres::nouvelles(g), decor: g.programme(nuanceurs::DECOR), interface: g.programme(nuanceurs::INTERFACE), bruit: g.texture(256, 256, Format::Rgba8, false, true, Some(&bruit())), foret: g.texture(l, h, Format::Rgba8, false, false, Some(&p)),
            ui: Ui::nouvelle(), gpu, fond: None, temps: 20.0, volume: 0.0, finesse: 1.0, lent: 0.0, durees: [0.0; 2], vain: false,
        }
    }

    /// Dessine la fenêtre. `cible` : None pour l'écran.
    pub fn fenetre(&mut self, l: u32, h: u32, dt: f32, commun: &Commun, etat: &Etat, cible: Option<Tex>) {
        self.temps += dt;
        // la lumière suit le son sans jamais clignoter
        let v = commun.volume().min(1.0);
        self.volume += (v - self.volume) * (1.0 - (-dt * if v > self.volume { 12.0 } else { 3.0 }).exp());
        let mut u: Uniformes = [[0.0; 4]; U];
        u[0] = [l as f32, h as f32, self.temps, l as f32 / h as f32];
        u[1] = [if etat.pose.is_some() { 0.35 } else { 1.0 }, self.volume, commun.p.lit(X), 0.0];
        self.lettres.debut();
        let formes = self.ui.dessine(&mut *self.gpu, &mut self.lettres, commun, etat, l as f32, h as f32, dt);
        // le décor est doux : au-delà de 1080 lignes, il n'a rien de plus à montrer
        let k = self.finesse * (1080.0 / h as f32).min(1.0);
        let (el, eh) = (((l as f32 * k) as u32).max(16), ((h as f32 * k) as u32).max(16));
        let t = match self.fond { Some((a, b, t)) if (a, b) == (el, eh) => t, _ => { if let Some(e) = self.fond { self.gpu.jette(e.2); } self.gpu.texture(el, eh, Format::Rgba8, true, false, None) } };
        self.fond = Some((el, eh, t));
        self.gpu.dessine(Some(t), self.decor, &[self.bruit, self.lettres.tex, self.bruit, self.foret], &u, None, false);
        let fond = Forme { r: [l as f32 * 0.5, h as f32 * 0.5, l as f32 * 0.5, h as f32 * 0.5], a: [0.0, 10.0, 0.0, 0.0], ..Default::default() };
        let mut tout = vec![fond];
        tout.extend(formes);
        self.gpu.dessine(cible, self.interface, &[t, self.lettres.tex, self.bruit, self.foret], &u, Some(&tout), true);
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
