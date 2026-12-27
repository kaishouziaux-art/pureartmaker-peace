//! Les lettres : trois polices, dessinées à la taille exacte de l'écran et rangées dans une seule image.
use super::gpu::*;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq)]
pub enum Police { Texte, Titre, Marque }
#[derive(Clone, Copy, PartialEq)]
pub enum Cale { Gauche, Centre, Droite }

const COTE: u32 = 2048;

#[derive(Clone, Copy)]
struct Lettre { x: u32, y: u32, l: u32, h: u32, dx: f32, haut: f32 }

pub struct Lettres { pub tex: Tex, cases: HashMap<(u8, u32, char), Lettre>, x: u32, y: u32, rang: u32, plein: bool }

/// Lues une fois pour toutes, même avec dix plugins ouverts.
fn polices() -> &'static [fontdue::Font; 3] {
    static P: OnceLock<[fontdue::Font; 3]> = OnceLock::new();
    P.get_or_init(|| {
        [&include_bytes!("../../assets/polices/Grenze-500.ttf")[..], &include_bytes!("../../assets/polices/Grenze-400.ttf")[..], &include_bytes!("../../assets/polices/GrenzeGotisch-500.ttf")[..]]
            .map(|d| fontdue::Font::from_bytes(d, fontdue::FontSettings { scale: 48.0, ..Default::default() }).expect("police"))
    })
}

/// Largeur d'un texte, en pixels. `t` : taille des lettres en pixels.
pub fn largeur(p: Police, t: f32, s: &str) -> f32 {
    let f = &polices()[p as usize];
    let (mut x, mut avant) = (0.0, None);
    for c in s.chars() {
        if let Some(a) = avant { x += f.horizontal_kern(a, c, t).unwrap_or(0.0); }
        x += f.metrics(c, t).advance_width;
        avant = Some(c);
    }
    x
}

impl Lettres {
    pub fn nouvelles(gpu: &mut dyn Gpu) -> Lettres {
        Lettres { tex: gpu.texture(COTE, COTE, Format::R8, false, false, None), cases: HashMap::new(), x: 1, y: 1, rang: 0, plein: false }
    }

    /// À chaque nouvelle image : si la place manque, on repart de zéro.
    pub fn debut(&mut self) { if self.plein { self.cases.clear(); (self.x, self.y, self.rang, self.plein) = (1, 1, 0, false); } }

    fn lettre(&mut self, gpu: &mut dyn Gpu, p: Police, t: f32, c: char) -> Option<Lettre> {
        let cle = (p as u8, (t * 4.0) as u32, c);
        if let Some(l) = self.cases.get(&cle) { return Some(*l); }
        let (m, image) = polices()[p as usize].rasterize(c, t);
        let (l, h) = (m.width as u32, m.height as u32);
        if self.x + l + 1 > COTE { self.x = 1; self.y += self.rang + 1; self.rang = 0; }
        if self.y + h + 1 > COTE { self.plein = true; return None; }
        if l > 0 && h > 0 { gpu.ecrit(self.tex, self.x, self.y, l, h, &image); }
        let r = Lettre { x: self.x, y: self.y, l, h, dx: m.xmin as f32, haut: (m.ymin + m.height as i32) as f32 };
        self.x += l + 1;
        self.rang = self.rang.max(h);
        self.cases.insert(cle, r);
        Some(r)
    }

    /// Écrit un texte. `y` : ligne de base. Rend sa largeur.
    #[allow(clippy::too_many_arguments)]
    pub fn ecrit(&mut self, gpu: &mut dyn Gpu, formes: &mut Vec<Forme>, p: Police, t: f32, x: f32, y: f32, cale: Cale, couleur: [f32; 4], s: &str) -> f32 {
        let (f, total) = (&polices()[p as usize], largeur(p, t, s));
        let mut cx = match cale { Cale::Gauche => x, Cale::Centre => x - total * 0.5, Cale::Droite => x - total };
        let mut avant = None;
        for c in s.chars() {
            if let Some(a) = avant { cx += f.horizontal_kern(a, c, t).unwrap_or(0.0); }
            avant = Some(c);
            if let Some(g) = self.lettre(gpu, p, t, c) && g.l > 0 {
                let (gl, gh) = (g.l as f32, g.h as f32);
                let (gx, gy) = ((cx + g.dx).round(), (y - g.haut).round());
                let k = COTE as f32;
                formes.push(Forme { r: [gx + gl * 0.5, gy + gh * 0.5, gl * 0.5, gh * 0.5], a: [0.0; 4], b: couleur, c: [g.x as f32 / k, g.y as f32 / k, (g.x + g.l) as f32 / k, (g.y + g.h) as f32 / k], d: [0.0; 4] });
            }
            cx += f.metrics(c, t).advance_width;
        }
        total
    }
}
