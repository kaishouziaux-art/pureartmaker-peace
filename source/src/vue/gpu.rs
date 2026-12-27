//! Le strict nécessaire pour dessiner : Direct3D 11 sur Windows, Metal sur Mac.
//! Les nuanceurs sont écrits une seule fois ; chaque carte ajoute son en-tête qui traduit les quelques mots différents.
//! Convention : (0,0) est en haut à gauche, partout.

pub type Tex = usize;
pub type Prog = usize;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format { Rgba8, R8, Rgba16f }

/// Un rectangle à dessiner. `r` : centre et demi-taille en pixels. `a.x` : angle. Le reste appartient au nuanceur.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Forme { pub r: [f32; 4], pub a: [f32; 4], pub b: [f32; 4], pub c: [f32; 4], pub d: [f32; 4] }

/// Nombre de vec4 donnés à chaque nuanceur.
pub const U: usize = 64;
pub type Uniformes = [[f32; 4]; U];

pub trait Gpu {
    /// `cible` : on peut dessiner dedans. `repete` : l'image se répète au bord.
    fn texture(&mut self, l: u32, h: u32, f: Format, cible: bool, repete: bool, image: Option<&[u8]>) -> Tex;
    fn ecrit(&mut self, t: Tex, x: u32, y: u32, l: u32, h: u32, image: &[u8]);
    fn jette(&mut self, t: Tex);
    fn programme(&mut self, source: &str) -> Prog;
    /// `cible` : None pour l'écran. Sans formes, un seul grand triangle. `peint` : couleur prémultipliée par-dessus l'existant.
    fn dessine(&mut self, cible: Option<Tex>, p: Prog, textures: &[Tex], u: &Uniformes, formes: Option<&[Forme]>, peint: bool);
    /// Lit une cible Rgba8, ligne du haut en premier.
    fn lit(&mut self, t: Tex) -> Vec<u8>;
    /// Nouvelle taille de l'écran, en pixels.
    fn taille(&mut self, l: u32, h: u32);
    /// Montre l'image à l'écran. Faux : la carte graphique a disparu, il faut tout refaire.
    fn montre(&mut self) -> bool;
}

/// Ce que tous les nuanceurs partagent.
pub const COMMUN: &str = r#"
vec2 v2(float x) { return vec2(x, x); }
vec3 v3(float x) { return vec3(x, x, x); }
vec4 v4(float x) { return vec4(x, x, x, x); }
float lum(vec3 c) { return dot(c, vec3(0.2126, 0.7152, 0.0722)); }
/* les photos sont rangees en log : 0 a 24 fois le blanc */
vec3 lineaire(vec3 c) { return (exp2(c * 8.58871464) - v3(1.0)) / 16.0; }
float hasard(vec2 p) { vec3 q = fract(vec3(p.x, p.y, p.x) * 0.1031); q += v3(dot(q, vec3(q.y, q.z, q.x) + v3(33.33))); return fract((q.x + q.y) * q.z); }
"#;
