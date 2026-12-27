//! Les gestes entrent, une image sort. Le même code pour l'app, le plugin, Windows, Mac et les scénarios.
use crate::app::App;
use crate::params::{NATURE, NUIT, VENT};
use crate::son::{Commun, Ev, Vu};
use crate::vue::Vue;
use crate::vue::gpu::{Gpu, Tex};
use crate::vue::scene::{DECORS, Decor};
use crate::vue::ui::{Etat, Fait, Format, Panneau, Souris};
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
    /// La même touche, en toutes lettres : elle ne sert qu'à écrire un nom.
    Lettre(char),
    Taille(u32, u32),
    Fichier(PathBuf),
    /// Où ranger les exports.
    Dossier(PathBuf),
    /// La fenêtre n'a plus le clavier.
    Perdu,
}

pub trait Hote {
    /// Les paysages qu'il emporte.
    const DECORS: &'static [Decor] = &DECORS;
    /// Part de l'écran que prend sa fenêtre, en largeur et en hauteur.
    const PART: (f32, f32) = (0.84, 0.90);
    fn commun(&self) -> Arc<Commun>;
    /// L'app, pour les scénarios : elle seule a des exports et un clavier.
    fn app(&mut self) -> Option<&mut App> { None }
    /// L'installeur est au travail, pour les scénarios.
    fn occupe(&self) -> bool { false }
    fn fait(&mut self, f: Fait);
    fn fichier(&mut self, _: PathBuf) {}
    fn dossier(&mut self, _: PathBuf) {}
    /// Des messages attendent, à passer depuis le fil de la fenêtre.
    fn a_dire(&self) -> bool { false }
    /// Appelé avant chaque image, avec ce que le son vient de jouer.
    fn etat(&mut self, dt: f32, vus: &[Vu]) -> &Etat;
}

pub struct Boucle<H: Hote> { pub vue: Vue, pub hote: H, pub taille: (u32, u32), commun: Arc<Commun>, piano: [Option<u8>; 24], vus: Vec<Vu> }

impl<H: Hote> Boucle<H> {
    pub fn nouvelle(gpu: Box<dyn Gpu>, hote: H, taille: (u32, u32)) -> Boucle<H> { Boucle { vue: Vue::nouvelle(gpu, H::DECORS), commun: hote.commun(), hote, taille, piano: [None; 24], vus: Vec::new() } }

    /// La carte graphique a disparu (mise à jour, veille) : on refait tout, l'interface garde sa place.
    pub fn repare(&mut self, gpu: Box<dyn Gpu>) { let ui = std::mem::take(&mut self.vue.ui); self.vue = Vue::nouvelle(gpu, H::DECORS); self.vue.ui = ui; }

    pub fn entree(&mut self, e: Entree) {
        let faits = match e {
            Entree::Souris(x, y, s) => {
                let (l, h) = self.taille;
                self.vue.scene.regard = if matches!(s, Souris::Sort) { [0.0; 2] } else { [(x / l as f32 * 2.0 - 1.0).clamp(-1.0, 1.0), (y / h as f32 * 2.0 - 1.0).clamp(-1.0, 1.0)] };
                self.vue.ui.souris(x, y, s, &self.commun)
            }
            Entree::Lettre(c) => { self.vue.ui.lettre(c, &self.commun); vec![] }
            Entree::Piano(_, true) | Entree::Raccourci(_) if self.vue.ui.ecrit() => vec![],
            Entree::Piano(k, bas) => {
                let k = k as usize % 24;
                let avant = if bas { let t = self.vue.ui.octave.saturating_add(k as u8).min(127); self.piano[k].replace(t) } else { self.piano[k].take() };
                let mut f: Vec<Fait> = avant.map(Fait::Lache).into_iter().collect();
                if let (true, Some(t)) = (bas, self.piano[k]) { f.push(Fait::Appuie(t, 0.78)); }
                f
            }
            Entree::Raccourci(r) => match r {
                Raccourci::Espace => vec![Fait::Ecoute],
                Raccourci::Enregistre => vec![Fait::Enregistre],
                Raccourci::Ouvre => vec![Fait::Ouvre],
                Raccourci::Annule => self.vue.ui.annule(false, &self.commun),
                Raccourci::Refait => self.vue.ui.annule(true, &self.commun),
                Raccourci::Exporte => { self.vue.ui.panneau = Panneau::Export; vec![] }
                Raccourci::Echap if self.vue.ui.apprend => vec![Fait::Renonce],
                Raccourci::Echap => { self.vue.ui.panneau = Panneau::Aucun; vec![] }
                Raccourci::Octave(d) => { self.vue.ui.octave = (self.vue.ui.octave as i32 + 12 * d as i32).clamp(36, 84) as u8; vec![] }
                Raccourci::Lieu(l) => self.vue.ui.va(l as usize % 8, &self.commun),
            },
            Entree::Taille(l, h) => { self.taille = (l, h); vec![] }
            Entree::Fichier(p) => { self.hote.fichier(p); vec![] }
            Entree::Dossier(p) => { self.hote.dossier(p); vec![] }
            Entree::Perdu => { self.vue.ui.finit(&self.commun); self.piano.iter_mut().filter_map(|p| p.take()).map(Fait::Lache).collect() }
        };
        for f in faits {
            // une ambiance qu'on règle à la main s'entend tout de suite, même quand rien ne joue
            if matches!(f, Fait::Valeur(VENT..=NUIT | NATURE, _)) { self.commun.eveille.store(true, Relaxed); }
            self.hote.fait(f);
        }
    }

    /// Avance de `dt` secondes et dessine. `cible` : None pour l'écran. `attend` : temps simulé.
    pub fn tic(&mut self, dt: f32, cible: Option<Tex>, attend: bool) {
        self.vus.clear();
        if let Ok(r) = self.commun.vus.lock() { self.vus.extend(r.try_iter()); }
        let etat = self.hote.etat(dt, &self.vus);
        let (l, h) = self.taille;
        if l > 0 && h > 0 { self.vue.fenetre(l, h, dt, &self.commun, &self.vus, etat, cible, attend); }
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
    /// Un nom commence à s'écrire, ou il est fini : dans un plugin, le clavier passe à nous puis revient au logiciel de musique.
    fn clavier(&self, oui: bool);
}

/// Le fil de l'image : il dessine sans jamais faire attendre la fenêtre. `main` : la souris est sur quelque chose. `fin` : la fenêtre se ferme.
pub fn tourne<H: Hote>(toile: &impl Toile, rx: Receiver<Entree>, mut b: Boucle<H>, main: &AtomicBool, fin: &AtomicBool) -> Boucle<H> {
    b.vue.gpu.taille(b.taille.0, b.taille.1);
    let mut mesure = Mesure { fichier: std::env::var_os("PM_MESURE"), premiere: 0, ms: Vec::new() };
    let (mut avant, mut n, mut ecrit) = (Instant::now(), 0u32, false);
    while !fin.load(Relaxed) {
        // un redimensionnement envoie des dizaines de tailles : seule la dernière compte
        for e in rx.try_iter() { b.entree(e); }
        if ecrit != b.vue.ui.ecrit() { ecrit = !ecrit; toile.clavier(ecrit); }
        b.vue.gpu.taille(b.taille.0, b.taille.1);
        let t = Instant::now();
        let dt = (t - avant).as_secs_f32();
        avant = t;
        b.tic(dt.clamp(0.0005, 0.1), None, false);
        main.store(b.vue.ui.touchable(), Relaxed);
        if b.hote.a_dire() { toile.parle(); }
        if !b.vue.gpu.montre() {
            match toile.carte() { Some(g) => { b.repare(g); b.vue.gpu.taille(b.taille.0, b.taille.1); } None => std::thread::sleep(Duration::from_millis(300)) }
            continue;
        }
        n += 1;
        mesure.image(dt);
        if n == 2 { toile.prete(); }
        // fenêtre cachée ou écran très rapide : on ne dépasse pas 75 images par seconde
        let passe = t.elapsed();
        if n > 2 && (b.taille.0 == 0 || toile.cachee()) { std::thread::sleep(Duration::from_millis(33)); avant = Instant::now() - Duration::from_millis(33); }
        else if passe < Duration::from_micros(13_300) { std::thread::sleep(Duration::from_micros(13_300) - passe); }
        else if n > 30 { b.vue.rythme(dt); }
    }
    // la fenêtre se ferme : les derniers gestes comptent, et un nom en train de s'écrire est gardé
    for e in rx.try_iter() { b.entree(e); }
    b.entree(Entree::Souris(-1.0, -1.0, Souris::Lache));
    b.vue.ui.finit(&b.commun);
    b
}

/// PM_MESURE=fichier : note la vitesse d'affichage en quittant, pour les essais.
struct Mesure { fichier: Option<std::ffi::OsString>, premiere: u128, ms: Vec<f32> }
impl Mesure {
    fn image(&mut self, dt: f32) {
        if self.fichier.is_none() { return; }
        if self.ms.is_empty() { self.premiere = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis()); }
        self.ms.push(dt * 1000.0);
    }
}
impl Drop for Mesure {
    fn drop(&mut self) {
        let (Some(f), true) = (&self.fichier, self.ms.len() > 2) else { return };
        // les cent premières images, ou la moitié sur un ordinateur lent : la fenêtre s'ouvre encore
        let mut v = self.ms[(self.ms.len() / 2).min(100)..].to_vec();
        let (moyenne, longues) = (v.iter().sum::<f32>() / v.len() as f32, v.iter().filter(|x| **x > 25.0).count());
        v.sort_by(f32::total_cmp);
        let q = |k: f32| v[((v.len() - 1) as f32 * k) as usize];
        let _ = std::fs::write(f, format!("premiere {}\nimages {}\nmoyenne {moyenne:.2} ms\nmediane {:.2}\n99% {:.2}\nmax {:.2}\nplus de 25 ms : {longues}\nson en retard : {}\n", self.premiere, v.len(), q(0.5), q(0.99), q(1.0), crate::sys::RETARDS.load(Relaxed)));
    }
}

/// Ce que l'app et le plugin font pareil.
pub fn joue(commun: &Commun, f: Fait) {
    match f {
        Fait::Appuie(touche, vel) => commun.envoie(Ev::Note { touche, vel, canal: 0, id: -1 }),
        Fait::Lache(touche) => commun.envoie(Ev::Fin { touche, canal: 0, id: -1 }),
        Fait::Valeur(p, v) => { commun.mains.fetch_or(1 << p, Relaxed); commun.regle(p, v); }
        _ => {}
    }
}

/// Dimensions d'un film.
pub fn dimensions(f: Format) -> (u32, u32) { match f { Format::Portrait => (1080, 1920), Format::Carre => (1080, 1080), _ => (1920, 1080) } }
