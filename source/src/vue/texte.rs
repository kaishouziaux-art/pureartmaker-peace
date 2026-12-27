//! Les lettres : trois polices, dessinées à la taille exacte de l'écran et rangées dans une seule image.
use super::gpu::*;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq)]
pub enum Police { Texte, Titre, Marque }
#[derive(Clone, Copy, PartialEq)]
pub enum Cale { Gauche, Centre, Droite }

const COTE: u32 = 2048;
/// En dessous de cette taille, en pixels, les lettres se placent au quart de pixel : sinon les espaces entre elles sont inégaux.
const PETIT: f32 = 40.0;

#[derive(Clone, Copy)]
struct Lettre { x: u32, y: u32, l: u32, h: u32, dx: f32, haut: f32 }

pub struct Lettres { pub tex: Tex, cases: HashMap<(u8, u32, char, u8), Lettre>, x: u32, y: u32, rang: u32, plein: bool }

/// Lues une fois pour toutes, même avec dix plugins ouverts.
fn polices() -> &'static [fontdue::Font; 3] {
    static P: OnceLock<[fontdue::Font; 3]> = OnceLock::new();
    P.get_or_init(|| {
        [&include_bytes!("../../assets/polices/Grenze-500.ttf")[..], &include_bytes!("../../assets/polices/Grenze-400.ttf")[..], &include_bytes!("../../assets/polices/GrenzeGotisch-500.ttf")[..]]
            .map(|d| fontdue::Font::from_bytes(d, fontdue::FontSettings { scale: 48.0, ..Default::default() }).expect("police"))
    })
}

/// Les caractères que la police sait écrire. Un émoji s'en va, avec l'espace en trop qu'il laisserait.
fn lisibles<'a>(f: &'a fontdue::Font, s: &'a str) -> impl Iterator<Item = char> + 'a {
    let (mut avant, mut trou) = (' ', false);
    s.chars().filter(move |&c| {
        if !f.has_glyph(c) { trou = true; return false; }
        if trou && c == ' ' && avant == ' ' { return false; }
        (avant, trou) = (c, false);
        true
    })
}
/// Reste-t-il quelque chose à lire ?
pub fn lisible(s: &str) -> bool { lisibles(&polices()[0], s).any(|c| c != ' ') }
/// Aucune lettre ne manque.
#[cfg(test)]
pub fn sait_ecrire(s: &str) -> bool { polices()[..2].iter().all(|f| lisibles(f, s).count() == s.chars().count()) }

/// Une petite lettre décalée de `quart` quarts de pixel : dessinée quatre fois trop grande, puis réduite. Rend largeur, hauteur, bord gauche, haut au-dessus de la ligne, image.
fn reduite(f: &fontdue::Font, c: char, t: f32, quart: u8) -> (usize, usize, i32, i32, Vec<u8>) {
    let (m, grande) = f.rasterize(c, t * 4.0);
    if grande.is_empty() { return (0, 0, 0, 0, grande); }
    let (x, y) = (m.xmin + quart as i32, -m.ymin - m.height as i32);
    let (ox, oy) = (x.rem_euclid(4) as usize, y.rem_euclid(4) as usize);
    let (l, h) = ((ox + m.width).div_ceil(4), (oy + m.height).div_ceil(4));
    let mut o = vec![0u16; l * h];
    for (k, v) in grande.iter().enumerate() { o[(k / m.width + oy) / 4 * l + (k % m.width + ox) / 4] += *v as u16; }
    (l, h, x.div_euclid(4), -y.div_euclid(4), o.into_iter().map(|v| (v / 16) as u8).collect())
}

/// Largeur d'un texte, en pixels. `t` : taille des lettres en pixels.
pub fn largeur(p: Police, t: f32, s: &str) -> f32 {
    let f = &polices()[p as usize];
    let (mut x, mut avant) = (0.0, None);
    for c in lisibles(f, s) {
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

    fn lettre(&mut self, gpu: &mut dyn Gpu, p: Police, t: f32, c: char, quart: u8) -> Option<Lettre> {
        let cle = (p as u8, (t * 4.0) as u32, c, quart);
        if let Some(l) = self.cases.get(&cle) { return Some(*l); }
        let f = &polices()[p as usize];
        let (l, h, dx, haut, image) = if t < PETIT { reduite(f, c, t, quart) } else { let (m, i) = f.rasterize(c, t); (m.width, m.height, m.xmin, m.ymin + m.height as i32, i) };
        let (l, h) = (l as u32, h as u32);
        if self.x + l + 1 > COTE { self.x = 1; self.y += self.rang + 1; self.rang = 0; }
        if self.y + h + 1 > COTE { self.plein = true; return None; }
        if l > 0 && h > 0 { gpu.ecrit(self.tex, self.x, self.y, l, h, &image); }
        let r = Lettre { x: self.x, y: self.y, l, h, dx: dx as f32, haut: haut as f32 };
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
        for c in lisibles(f, s) {
            if let Some(a) = avant { cx += f.horizontal_kern(a, c, t).unwrap_or(0.0); }
            avant = Some(c);
            let ici = if t < PETIT { (cx * 4.0).round() / 4.0 } else { cx.round() };
            if let Some(g) = self.lettre(gpu, p, t, c, ((ici - ici.floor()) * 4.0) as u8) && g.l > 0 {
                let (gl, gh) = (g.l as f32, g.h as f32);
                let (gx, gy) = (ici.floor() + g.dx, y.round() - g.haut);
                let k = COTE as f32;
                formes.push(Forme { r: [gx + gl * 0.5, gy + gh * 0.5, gl * 0.5, gh * 0.5], a: [0.0; 4], b: couleur, c: [g.x as f32 / k, g.y as f32 / k, (g.x + g.l) as f32 / k, (g.y + g.h) as f32 / k], d: [0.0; 4] });
            }
            cx += f.metrics(c, t).advance_width;
        }
        total
    }
}
