//! L'image : une carte graphique, une scène, des lettres, une interface.
#[cfg(windows)]
pub mod d3d11;
pub mod gpu;
#[cfg(target_os = "macos")]
pub mod metal;
pub mod nuanceurs;
pub mod png;
pub mod scene;
pub mod texte;
pub mod ui;

use crate::son::{Commun, Vu};
use gpu::*;
use scene::{Decor, Rendu, Scene};
use texte::Lettres;
use ui::{Etat, Ui};

pub struct Vue {
    pub gpu: Box<dyn Gpu>,
    pub scene: Scene,
    pub ui: Ui,
    lettres: Lettres,
    interface: Prog,
    /// Finesse du paysage : baisse toute seule si la carte graphique peine.
    pub finesse: f32,
    lent: f32,
    film: Option<(u32, u32, Tex)>,
}

impl Vue {
    pub fn nouvelle(mut gpu: Box<dyn Gpu>, decors: &'static [Decor]) -> Vue {
        let g = &mut *gpu;
        let (scene, lettres, interface) = (Scene::nouvelle(g, decors), Lettres::nouvelles(g), g.programme(nuanceurs::INTERFACE));
        Vue { scene, lettres, interface, ui: Ui::nouvelle(), gpu, finesse: 1.0, lent: 0.0, film: None }
    }

    /// Dessine la fenêtre. `cible` : None pour l'écran. `attend` : temps simulé, rien ne se charge en arrière-plan.
    #[allow(clippy::too_many_arguments)]
    pub fn fenetre(&mut self, l: u32, h: u32, dt: f32, commun: &Commun, vus: &[Vu], etat: &Etat, cible: Option<Tex>, attend: bool) {
        self.scene.avance(dt, commun, vus, attend);
        // au-delà de 1440 lignes, la photo n'a plus rien à montrer de plus
        let k = self.finesse * (1440.0 / h as f32).min(1.0);
        let r = self.scene.rend(&mut *self.gpu, (l as f32 * k) as u32, (h as f32 * k) as u32, dt);
        self.lettres.debut();
        let formes = self.ui.dessine(&mut *self.gpu, &mut self.lettres, &mut self.scene, commun, etat, l as f32, h as f32, dt);
        self.pose(r, l, h, cible, &formes);
    }

    fn pose(&mut self, r: Rendu, l: u32, h: u32, cible: Option<Tex>, formes: &[Forme]) {
        let mut u = self.scene.u;
        u[0] = [l as f32, h as f32, self.scene.temps, l as f32 / h as f32];
        self.gpu.dessine(cible, self.interface, &[r.image, self.lettres.tex, r.bruit, r.flou, r.petit], &u, Some(formes), true);
    }

    /// À faire avant la première image d'un film : le lieu est déjà là, la lumière réglée, l'air plein de poussières.
    pub fn chauffe(&mut self, l: u32, h: u32, commun: &Commun) {
        self.scene.avance(1.0 / 60.0, commun, &[], true);
        self.scene.rend(&mut *self.gpu, l, h, 1.0 / 60.0);
        self.scene.flash = 0.0;
        for _ in 0..300 { self.scene.avance(1.0 / 60.0, commun, &[], true); }
    }

    /// Une image de film, sans interface. Rend les pixels.
    pub fn image(&mut self, l: u32, h: u32, dt: f32, commun: &Commun, vus: &[Vu]) -> Vec<u8> {
        self.scene.avance(dt, commun, vus, true);
        self.scene.ombre = [0.0; 4];
        let r = self.scene.rend(&mut *self.gpu, l, h, dt);
        let (fl, fh) = (l as f32, h as f32);
        let t = match self.film { Some((a, b, t)) if (a, b) == (l, h) => t, _ => { if let Some(f) = self.film { self.gpu.jette(f.2); } self.gpu.texture(l, h, Format::Rgba8, true, false, None) } };
        self.film = Some((l, h, t));
        let mut formes = vec![Forme { r: [fl * 0.5, fh * 0.5, fl * 0.5, fh * 0.5], a: [0.0, 10.0, 0.0, 0.0], ..Default::default() }];
        formes.extend(self.scene.sur_objectif(fl, fh));
        self.pose(r, l, h, Some(t), &formes);
        self.gpu.lit(t)
    }

    /// À appeler à chaque image montrée : si elles arrivent trop lentement, on allège.
    pub fn rythme(&mut self, dt: f32) {
        self.lent = (self.lent + if dt > 1.0 / 48.0 { 1.0 } else { -0.35 }).max(0.0);
        if self.lent > 24.0 && self.finesse > 0.5 { self.finesse = (self.finesse * 0.84).max(0.5); self.lent = 0.0; }
    }
}
