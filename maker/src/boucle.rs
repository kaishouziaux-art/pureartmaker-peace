//! Les gestes entrent, une image sort. Le même code pour l'app, le plugin, l'installeur, Windows et Mac.
use crate::params::CHEMIN;
use crate::son::{Commun, Ev};
use crate::vue::Vue;
use crate::vue::gpu::{Gpu, Tex};
use crate::vue::ui::{Etat, Fait, Souris};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Raccourci { Espace, Enregistre, Exporte, Ouvre, Annule, Refait, Echap, Octave(i8), Lieu(u8) }

pub enum Entree {
    Souris(f32, f32, Souris),
    /// Clavier de l'ordinateur : demi-tons au-dessus de l'octave choisie, enfoncée ou non.
    Piano(u8, bool),
    Raccourci(Raccourci),
    Lettre(char),
    Taille(u32, u32),
    Fichier(PathBuf),
    /// La fenêtre n'a plus le clavier.
    Perdu,
}

pub trait Hote {
    /// Part de l'écran que prend sa fenêtre, en largeur et en hauteur.
    const PART: (f32, f32) = (0.84, 0.90);
    fn commun(&self) -> Arc<Commun>;
    fn fait(&mut self, f: Fait);
    /// Un son choisi ou glissé sur la fenêtre. Rend celui à poser sur l'eau.
    fn fichier(&mut self, _: PathBuf) {}
    /// Les sons qui sont prêts à être posés.
    fn arrives(&mut self) -> Vec<Arc<crate::son::echantillon::Echantillon>> { vec![] }
    fn plein(&mut self) {}
    /// La personne veut choisir un fichier : la fenêtre ouvre sa boîte.
    fn cherche(&mut self) -> bool { false }
    /// Un travail est en route : les scénarios l'attendent.
    fn occupe(&self) -> bool { false }
    /// Des messages attendent, à passer depuis le fil de la fenêtre.
    fn a_dire(&self) -> bool { false }
    fn etat(&mut self, dt: f32) -> &Etat;
}

pub struct Boucle<H: Hote> { pub vue: Vue, pub hote: H, pub taille: (u32, u32), commun: Arc<Commun>, piano: [Option<u8>; 24] }

impl<H: Hote> Boucle<H> {
    pub fn nouvelle(gpu: Box<dyn Gpu>, hote: H, taille: (u32, u32)) -> Boucle<H> { Boucle { vue: Vue::nouvelle(gpu), commun: hote.commun(), hote, taille, piano: [None; 24] } }
    /// La carte graphique a disparu (mise à jour, veille) : on refait tout, l'interface garde sa place.
    pub fn repare(&mut self, gpu: Box<dyn Gpu>) { let ui = std::mem::replace(&mut self.vue.ui, crate::vue::ui::Ui::nouvelle()); self.vue = Vue::nouvelle(gpu); self.vue.ui = ui; }

    pub fn entree(&mut self, e: Entree) {
        let ui = &mut self.vue.ui;
        let faits = match e {
            Entree::Souris(x, y, s) => ui.souris(x, y, s, &self.commun),
            Entree::Lettre(_) => vec![],
            Entree::Piano(k, bas) => {
                let k = k as usize % 24;
                let avant = if bas { self.piano[k].replace(ui.octave.saturating_add(k as u8).min(127)) } else { self.piano[k].take() };
                let mut f: Vec<Fait> = avant.map(Fait::Lache).into_iter().collect();
                if let (true, Some(t)) = (bas, self.piano[k]) { f.push(Fait::Appuie(t, 0.78)); }
                f
            }
            Entree::Raccourci(r) => match r {
                Raccourci::Espace => vec![Fait::Ecoute],
                Raccourci::Enregistre => vec![Fait::Garde],
                Raccourci::Ouvre => vec![Fait::Ouvre],
                Raccourci::Annule => ui.annule(false, &self.commun),
                Raccourci::Refait => ui.annule(true, &self.commun),
                Raccourci::Exporte => vec![Fait::Exporte],
                Raccourci::Echap => { ui.echap(); vec![] }
                Raccourci::Octave(d) => { ui.octave = (ui.octave as i32 + 12 * d as i32).clamp(24, 96) as u8; vec![] }
                // un chiffre pose la goutte sur ce son
                Raccourci::Lieu(l) => match self.commun.etang().feuilles.iter().flatten().nth(l as usize) {
                    Some(f) => [(crate::params::X, f.place[0]), (crate::params::Y, f.place[1]), (CHEMIN, 0.0)].into_iter().flat_map(|(p, v)| [Fait::Debut(p), Fait::Valeur(p, v), Fait::Fin(p)]).collect(),
                    None => vec![],
                },
            },
            Entree::Taille(l, h) => { self.taille = (l, h); vec![] }
            Entree::Fichier(p) => { self.hote.fichier(p); vec![] }
            Entree::Perdu => { let mut f = ui.lache_tout(&self.commun); f.extend(self.piano.iter_mut().filter_map(|p| p.take()).map(Fait::Lache)); f }
        };
        for f in faits { self.fait(f); }
    }
    fn fait(&mut self, f: Fait) { let f = if let Fait::Langue(_) = f { Fait::Langue(!self.hote.etat(0.0).fr) } else { f }; self.hote.fait(f); }

    /// Avance de `dt` secondes et dessine. `cible` : None pour l'écran.
    pub fn tic(&mut self, dt: f32, cible: Option<Tex>) {
        for s in self.hote.arrives() { if self.vue.ui.pose(&self.commun, s) { self.hote.fait(Fait::Change); } else { self.hote.plein(); } }
        self.commun.balaie();
        let etat = self.hote.etat(dt);
        let (l, h) = self.taille;
        if l > 0 && h > 0 { self.vue.fenetre(l, h, dt, &self.commun, etat, cible); }
    }
}

/// Ce que la fenêtre de Windows ou du Mac fait pour le fil de l'image.
pub trait Toile {
    fn carte(&self) -> Option<Box<dyn Gpu>>;
    /// Réduite ou derrière les autres : inutile de dessiner vite.
    fn cachee(&self) -> bool;
    /// La première image est prête : on peut montrer la fenêtre.
    fn prete(&self);
    /// Le plugin a quelque chose à dire à l'hôte, depuis le fil de la fenêtre.
    fn parle(&self);
    /// Ouvre la boîte « Choisir un son ».
    fn cherche(&self);
}

/// Le fil de l'image : il dessine sans jamais faire attendre la fenêtre. `main` : la souris est sur quelque chose. `fin` : la fenêtre se ferme.
pub fn tourne<H: Hote>(toile: &impl Toile, rx: Receiver<Entree>, mut b: Boucle<H>, main: &AtomicBool, fin: &AtomicBool) -> Boucle<H> {
    b.vue.gpu.taille(b.taille.0, b.taille.1);
    let mut mesure = Mesure { fichier: std::env::var_os("PM_MESURE"), ms: Vec::new() };
    let (mut avant, mut n) = (Instant::now(), 0u32);
    while !fin.load(Relaxed) {
        for e in rx.try_iter() { b.entree(e); }
        b.vue.gpu.taille(b.taille.0, b.taille.1);
        let t = Instant::now();
        let dt = (t - avant).as_secs_f32();
        avant = t;
        b.tic(dt.clamp(0.0005, 0.1), None);
        main.store(b.vue.ui.touchable(), Relaxed);
        if b.hote.a_dire() { toile.parle(); }
        if b.hote.cherche() { toile.cherche(); }
        if !b.vue.gpu.montre() {
            match toile.carte() { Some(g) => { b.repare(g); b.vue.gpu.taille(b.taille.0, b.taille.1); } None => std::thread::sleep(Duration::from_millis(300)) }
            continue;
        }
        n += 1;
        if mesure.fichier.is_some() { mesure.ms.push(dt * 1000.0); }
        if n == 2 { toile.prete(); }
        // fenêtre cachée ou écran très rapide : on ne dépasse pas 75 images par seconde
        let passe = t.elapsed();
        if n > 2 && (b.taille.0 == 0 || toile.cachee()) { std::thread::sleep(Duration::from_millis(33)); }
        else if passe < Duration::from_micros(13_300) { std::thread::sleep(Duration::from_micros(13_300) - passe); }
        else if n > 30 { b.vue.rythme(dt); }
    }
    // la fenêtre se ferme : les derniers gestes comptent
    for e in rx.try_iter() { b.entree(e); }
    b.entree(Entree::Perdu);
    b
}

/// PM_MESURE=fichier : note la vitesse d'affichage en quittant, pour les essais.
struct Mesure { fichier: Option<std::ffi::OsString>, ms: Vec<f32> }
impl Drop for Mesure {
    fn drop(&mut self) {
        let (Some(f), true) = (&self.fichier, self.ms.len() > 2) else { return };
        let mut v = self.ms[(self.ms.len() / 2).min(100)..].to_vec();
        v.sort_by(f32::total_cmp);
        let q = |k: f32| v[((v.len() - 1) as f32 * k) as usize];
        let _ = std::fs::write(f, format!("images {}\nmediane {:.2} ms\n99% {:.2}\nmax {:.2}\nson en retard : {}\n", v.len(), q(0.5), q(0.99), q(1.0), crate::sys::RETARDS.load(Relaxed)));
    }
}

/// Ce que l'app et le plugin font pareil.
pub fn joue(commun: &Commun, f: Fait) {
    match f {
        Fait::Appuie(touche, vel) => commun.envoie(Ev::Note { touche, vel, canal: 0, id: -1 }),
        Fait::Lache(touche) => commun.envoie(Ev::Fin { touche, canal: 0, id: -1 }),
        Fait::Valeur(p, v) => commun.regle(p, v),
        _ => {}
    }
}
