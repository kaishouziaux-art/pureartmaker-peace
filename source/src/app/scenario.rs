//! --scenario fichier.txt : joue des gestes tout seul, hors de l'écran, en temps simulé. Pour tester, et pour filmer les démos du site.
//! La liste des commandes est dans SCENARIO.md.
use super::App;
use super::export::{PAR_IMAGE, SR};
use crate::boucle::{Boucle, Entree, Hote, Raccourci};
use crate::son::Commun;
use crate::son::{Ev, Moteur};
use crate::sys;
use crate::vue::ui::{Fait, Panneau, Souris, Travail};
use crate::vue::{gpu::{Format, Tex}, png::png};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Ce qui remplit un bout de son, à gauche et à droite.
type Son = Box<dyn FnMut(&mut [f32], &mut [f32])>;
struct Scene<H: Hote> { b: Boucle<H>, commun: Arc<Commun>, son: Son, cible: Tex, film: Option<sys::Film>, souris: (f32, f32) }

/// Écrit une image. Rien que des zéros : la carte graphique a refusé le travail, l'essai doit le dire.
fn ecrit(p: &str, l: u32, h: u32, i: &[u8]) -> Result<(), String> {
    if i.iter().all(|o| *o == 0) { return Err(format!("image vide : {p}")); }
    std::fs::write(p, png(l, h, i)).map_err(|e| format!("{e} : {p}"))
}

impl<H: Hote> Scene<H> {
    fn avance(&mut self, images: usize) -> Result<(), String> {
        for _ in 0..images {
            let (mut g, mut d) = ([0.0; PAR_IMAGE], [0.0; PAR_IMAGE]);
            (self.son)(&mut g, &mut d);
            self.b.tic(1.0 / 60.0, Some(self.cible), true);
            // chaque image part tout de suite : le Mac arrête un travail qui en regroupe des centaines
            if !self.b.vue.gpu.montre() { return Err("la carte graphique a refusé une image".into()); }
            if let Some(f) = &mut self.film { f.image(&self.b.vue.gpu.lit(self.cible))?; f.son(&g, &d)?; }
        }
        Ok(())
    }
    fn souris(&mut self, s: Souris) { let (x, y) = self.souris; self.b.entree(Entree::Souris(x, y, s)); }
    /// Une main ne va jamais tout droit à vitesse constante.
    fn bouge(&mut self, x: f32, y: f32, ms: f32) -> Result<(), String> {
        let ((a, b), n) = (self.souris, (ms * 0.06).round().max(1.0) as usize);
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let t = t * t * (3.0 - 2.0 * t);
            self.souris = (a + (x - a) * t, b + (y - b) * t);
            self.souris(Souris::Bouge);
            self.avance(1)?;
        }
        Ok(())
    }
    fn clic(&mut self, double: bool) -> Result<(), String> {
        self.souris(Souris::Appuie { double });
        self.avance(5)?;
        self.souris(Souris::Lache);
        self.avance(2)
    }
    fn taille(&mut self, l: u32, h: u32) {
        let g = &mut self.b.vue.gpu;
        g.jette(self.cible);
        self.cible = g.texture(l, h, Format::Rgba8, true, false, None);
        self.b.entree(Entree::Taille(l, h));
    }

    fn commande(&mut self, ligne: &str) -> Result<(), String> {
        let (nom, reste) = ligne.split_once(char::is_whitespace).unwrap_or((ligne, ""));
        let reste = reste.trim();
        let mots: Vec<&str> = reste.split_whitespace().collect();
        let n = |i: usize| -> Result<f32, String> { mots.get(i).and_then(|m| m.parse().ok()).ok_or_else(|| format!("nombre attendu : {ligne}")) };
        let ou = |i: usize, d: f32| mots.get(i).and_then(|m| m.parse().ok()).unwrap_or(d);
        match nom {
            "taille" => self.taille((n(0)? as u32).clamp(320, 7680), (n(1)? as u32).clamp(240, 4320)),
            "langue" => { self.b.hote.fait(Fait::Langue(reste == "fr")); if let Some(a) = self.b.hote.app() { a.etat.lettres = if reste == "fr" { "QZSEDFTGYHUJKOLPM" } else { "AWSEDFTGYHUJKOLP;" }.chars().collect(); } }
            "attends" => self.avance((n(0)? * 0.06).round() as usize)?,
            "bouge" => self.bouge(n(0)?, n(1)?, ou(2, 300.0))?,
            "clic" | "double" => { self.souris = (n(0)?, n(1)?); self.souris(Souris::Bouge); self.avance(1)?; self.clic(false)?; if nom == "double" { self.clic(true)?; } }
            "glisse" => {
                self.souris = (n(0)?, n(1)?);
                self.souris(Souris::Bouge);
                self.avance(1)?;
                self.souris(Souris::Appuie { double: false });
                self.bouge(n(2)?, n(3)?, ou(4, 500.0))?;
                self.souris(Souris::Lache);
                self.avance(1)?;
            }
            // la souris reste appuyée : on la bouge ensuite, puis on relâche
            "tiens" => { self.souris = (n(0)?, n(1)?); self.souris(Souris::Bouge); self.avance(1)?; self.souris(Souris::Appuie { double: false }); self.avance(1)?; }
            "relache" => { self.souris(Souris::Lache); self.avance(1)?; }
            "droit" => { self.souris = (n(0)?, n(1)?); self.souris(Souris::Bouge); self.souris(Souris::Droit); self.avance(1)?; }
            "bouton" => { self.commun.envoie(Ev::Bouton(n(0)? as u8, n(1)?)); self.avance(1)?; }
            "molette" => { self.souris = (n(0)?, n(1)?); self.souris(Souris::Bouge); self.souris(Souris::Molette(n(2)?)); self.avance(1)?; }
            // un clavier MIDI
            "appuie" => { for m in &mots[..mots.len().saturating_sub((mots.last().is_some_and(|m| m.contains('.'))) as usize)] { let touche = m.parse().map_err(|_| format!("note attendue : {ligne}"))?; self.commun.envoie(Ev::Note { touche, vel: mots.last().filter(|m| m.contains('.')).and_then(|m| m.parse().ok()).unwrap_or(0.75), canal: 0, id: -1 }); } }
            "lache" => { for m in &mots { let touche = m.parse().map_err(|_| format!("note attendue : {ligne}"))?; self.commun.envoie(Ev::Fin { touche, canal: 0, id: -1 }); } }
            "pedale" => self.commun.envoie(Ev::Pedale(reste == "oui")),
            "touche" => {
                let r = match reste.to_lowercase().as_str() {
                    "espace" | "entree" => Raccourci::Espace, "echap" => Raccourci::Echap, "gauche" | "bas" => Raccourci::Octave(-1), "droite" | "haut" => Raccourci::Octave(1),
                    "r" => Raccourci::Enregistre, "ctrl+e" => Raccourci::Exporte, "ctrl+z" => Raccourci::Annule, "ctrl+y" => Raccourci::Refait,
                    s => {
                        if let Some(k) = s.parse::<u8>().ok().filter(|k| (1..=8).contains(k)) { self.b.entree(Entree::Raccourci(Raccourci::Lieu(k - 1))); return Ok(()); }
                        let k = self.b.hote.app().and_then(|a| a.etat.lettres.iter().position(|l| l.to_lowercase().to_string() == s)).ok_or_else(|| format!("touche inconnue : {ligne}"))? as u8;
                        self.b.entree(Entree::Piano(k, true));
                        self.avance((ou(1, 300.0) * 0.06) as usize)?;
                        self.b.entree(Entree::Piano(k, false));
                        return Ok(());
                    }
                };
                self.b.entree(Entree::Raccourci(r));
                if let Some(c) = match reste { "espace" => Some(' '), "entree" => Some('\r'), "echap" => Some('\u{1b}'), _ => None } { self.b.entree(Entree::Lettre(c)); }
            }
            "tape" => for c in reste.chars() { self.b.entree(Entree::Lettre(c)); self.avance(4)?; },
            "ouvre" => self.b.entree(Entree::Fichier(PathBuf::from(reste))),
            "dossier" => if let Some(a) = self.b.hote.app() { a.dossier = PathBuf::from(reste); },
            "attends_export" => if let Some(a) = self.b.hote.app() {
                while a.exporte_encore() { std::thread::sleep(std::time::Duration::from_millis(16)); a.regarde_export(); }
                if let Travail::Rate(m) = &a.etat.travail { return Err(m.clone()); }
            },
            "attends_pose" => while self.b.hote.occupe() { std::thread::sleep(std::time::Duration::from_millis(16)); self.avance(1)?; },
            "capture" => { let (l, h) = self.b.taille; self.avance(1)?; ecrit(reste, l, h, &self.b.vue.gpu.lit(self.cible))?; }
            // le paysage seul, sans interface, au format demandé
            "photo" => { let (l, h) = (n(0)? as u32, n(1)? as u32); let c = self.commun.clone(); let i = self.b.vue.image(l, h, 1.0 / 60.0, &c, &[]); ecrit(&mots[2..].join(" "), l, h, &i)?; }
            "filme" => { let (l, h) = self.b.taille; self.film = Some(sys::Film::ouvre(Path::new(reste), l, h)?); }
            "coupe" => if let Some(f) = self.film.take() { f.ferme()?; },
            "boutons" => {
                self.avance(1)?;
                let mut s = format!("Fenetre {} x {}, panneau {:?}\n", self.b.taille.0, self.b.taille.1, self.b.vue.ui.panneau);
                for (nom, x, y) in self.b.vue.ui.carte() { s += &format!("{x:5} {y:5}  {nom}\n"); }
                let avant = std::fs::read_to_string(reste).unwrap_or_default();
                std::fs::write(reste, avant + &s + "\n").map_err(|e| format!("{e} : {ligne}"))?;
            }
            "ferme_panneau" => self.b.vue.ui.panneau = Panneau::Aucun,
            _ => return Err(format!("commande inconnue : {ligne}")),
        }
        Ok(())
    }
}

/// Joue un scénario avec l'app.
pub fn app(fichier: &Path) {
    let (commun, mut m) = Moteur::nouveau(SR as f32);
    super::premier(&commun);
    m.cale();
    lance(fichier, App::nouvelle(commun, false), Box::new(move |g, d| m.rend(g, d, &[], None)));
}

/// Joue un scénario. Une erreur s'écrit à côté de lui : ces programmes n'ont pas de console.
pub fn lance(fichier: &Path, hote: impl Hote, son: Son) {
    let journal = fichier.with_extension("erreur.txt");
    let _ = std::fs::remove_file(&journal);
    let gardes = crate::sons::AILLEURS.get_or_init(|| fichier.with_extension("sons.txt"));
    let _ = std::fs::remove_file(gardes);
    if let Err(e) = joue(fichier, hote, son) { let _ = std::fs::write(journal, e); std::process::exit(1); }
}

fn joue(fichier: &Path, hote: impl Hote, son: Son) -> Result<(), String> {
    let texte = std::fs::read_to_string(fichier).map_err(|e| format!("{} : {e}", fichier.display()))?;
    let mut gpu = sys::carte()?;
    let cible = gpu.texture(1600, 900, Format::Rgba8, true, false, None);
    let commun = hote.commun();
    let mut s = Scene { b: Boucle::nouvelle(gpu, hote, (1600, 900)), commun, son, cible, film: None, souris: (-1.0, -1.0) };
    s.commande("langue en")?;
    for (k, l) in texte.trim_start_matches('\u{feff}').lines().enumerate() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') { continue; }
        s.commande(l).map_err(|e| format!("ligne {} : {e}", k + 1))?;
    }
    if let Some(f) = s.film.take() { f.ferme()?; }
    Ok(())
}
