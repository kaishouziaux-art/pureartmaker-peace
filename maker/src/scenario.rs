//! --scenario fichier.txt : joue des gestes tout seul, hors de l'écran, en temps simulé. Pour les essais et les images du site.
use crate::app::App;
use crate::boucle::{Boucle, Entree, Hote, Raccourci};
use crate::son::{Commun, Ev, Moteur};
use crate::sys;
use crate::vue::ui::{Fait, Souris};
use crate::vue::{gpu::{Format, Tex}, png::png};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// Ce qui remplit un bout de son, à gauche et à droite.
type Son = Box<dyn FnMut(&mut [f32], &mut [f32])>;
struct Scene<H: Hote> { b: Boucle<H>, commun: Arc<Commun>, son: Son, cible: Tex, souris: (f32, f32), prise: Option<Vec<[f32; 2]>> }

impl<H: Hote> Scene<H> {
    fn avance(&mut self, images: usize) -> Result<(), String> {
        for _ in 0..images {
            let (mut g, mut d) = ([0.0; 800], [0.0; 800]);
            (self.son)(&mut g, &mut d);
            if let Some(p) = &mut self.prise { p.extend(g.iter().zip(&d).map(|x| [*x.0, *x.1])); }
            self.b.tic(1.0 / 60.0, Some(self.cible));
            // chaque image part tout de suite : le Mac arrête un travail qui en regroupe des centaines
            if !self.b.vue.gpu.montre() { return Err("la carte graphique a refusé une image".into()); }
        }
        Ok(())
    }
    fn souris(&mut self, s: Souris) { let (x, y) = self.souris; self.b.entree(Entree::Souris(x, y, s)); }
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
    fn commande(&mut self, ligne: &str) -> Result<(), String> {
        let (nom, reste) = ligne.split_once(char::is_whitespace).unwrap_or((ligne, ""));
        let reste = reste.trim();
        let mots: Vec<&str> = reste.split_whitespace().collect();
        let n = |i: usize| -> Result<f32, String> { mots.get(i).and_then(|m| m.parse().ok()).ok_or_else(|| format!("nombre attendu : {ligne}")) };
        let ou = |i: usize, d: f32| mots.get(i).and_then(|m| m.parse().ok()).unwrap_or(d);
        match nom {
            "taille" => {
                let (l, h) = ((n(0)? as u32).clamp(320, 7680), (n(1)? as u32).clamp(240, 4320));
                self.b.vue.gpu.jette(self.cible);
                self.cible = self.b.vue.gpu.texture(l, h, Format::Rgba8, true, false, None);
                self.b.entree(Entree::Taille(l, h));
            }
            "langue" => self.b.hote.fait(Fait::Langue(reste == "fr")),
            "attends" => self.avance((n(0)? * 0.06).round() as usize)?,
            "bouge" => self.bouge(n(0)?, n(1)?, ou(2, 300.0))?,
            "clic" | "droit" => { self.bouge(n(0)?, n(1)?, 1.0)?; self.souris(if nom == "clic" { Souris::Appuie { double: false } } else { Souris::Droit }); self.avance(4)?; self.souris(Souris::Lache); self.avance(2)?; }
            "glisse" => { self.bouge(n(0)?, n(1)?, 1.0)?; self.souris(Souris::Appuie { double: false }); self.bouge(n(2)?, n(3)?, ou(4, 500.0))?; self.souris(Souris::Lache); self.avance(1)?; }
            // la souris reste appuyée : on la bouge ensuite, puis on relâche
            "tiens" => { self.bouge(n(0)?, n(1)?, 1.0)?; self.souris(Souris::Appuie { double: false }); self.avance(1)?; }
            "relache" => { self.souris(Souris::Lache); self.avance(1)?; }
            "appuie" => for m in &mots { let touche = m.parse().map_err(|_| format!("note attendue : {ligne}"))?; self.commun.envoie(Ev::Note { touche, vel: 0.8, canal: 0, id: -1 }); },
            "lache" => for m in &mots { let touche = m.parse().map_err(|_| format!("note attendue : {ligne}"))?; self.commun.envoie(Ev::Fin { touche, canal: 0, id: -1 }); },
            "touche" => self.b.entree(Entree::Raccourci(match reste { "espace" => Raccourci::Espace, "echap" => Raccourci::Echap, "exporte" => Raccourci::Exporte, "annule" => Raccourci::Annule, "refait" => Raccourci::Refait, _ => return Err(format!("touche inconnue : {ligne}")) })),
            "ouvre" => self.b.entree(Entree::Fichier(PathBuf::from(reste))),
            // un son se lit, une boucle s'étire, le plugin se pose : on attend pour de vrai
            "attends_travail" => { let t = std::time::Instant::now(); while self.b.hote.occupe() || !self.commun.a_jour() { if t.elapsed() > Duration::from_secs(120) { return Err("le travail ne finit pas".into()); } std::thread::sleep(Duration::from_millis(16)); self.avance(1)?; } self.avance(2)?; }
            "double" => { self.bouge(n(0)?, n(1)?, 1.0)?; for double in [false, true] { self.souris(Souris::Appuie { double }); self.avance(2)?; self.souris(Souris::Lache); self.avance(2)?; } }
            "molette" => { self.souris(Souris::Molette(n(0)?)); self.avance(1)?; }
            "piano" => { let k = n(0)? as u8; self.b.entree(Entree::Piano(k, true)); self.avance(6)?; self.b.entree(Entree::Piano(k, false)); }
            // le tempo et la tonalité du sample, puis ceux qu'on entend
            "sample" | "voulu" => { let p = self.commun.projet(); let t = if nom == "sample" { (p.bpm_son, crate::son::sample::nom_ton(p.ton, p.mineur)) } else { (p.bpm, p.nom_ton()) }; if (t.0 - n(0)?).abs() > 1.0 || mots.get(1).is_some_and(|m| *m != t.1) { return Err(format!("{t:?} : {ligne}")); } }
            "chops" => { let k = self.commun.projet().coupes.len(); if k < n(0)? as usize || k > ou(1, n(0)?) as usize { return Err(format!("{k} chops : {ligne}")); } }
            "style" => { let p = self.commun.projet(); if p.style != n(0)? as usize || p.cases.is_empty() { return Err(format!("{} : {ligne}", p.style)); } }
            "sonne" => if !self.commun.sonne() { return Err("rien ne joue".into()); },
            // arrêté pour de bon : le prochain dixième de seconde est tout à zéro
            "silence" => { self.prise = Some(vec![]); self.avance(6)?; let m = self.prise.take().unwrap_or_default().iter().skip(1600).flatten().fold(0.0f32, |a, v| a.max(v.abs())); if m > 1e-4 || self.commun.sonne() { return Err(format!("on entend encore {m}")); } }
            "capture" => {
                self.avance(1)?;
                let ((l, h), i) = (self.b.taille, self.b.vue.gpu.lit(self.cible));
                // rien que des zéros : la carte graphique a refusé le travail, l'essai doit le dire
                if i.iter().all(|o| *o == 0) { return Err(format!("image vide : {reste}")); }
                std::fs::write(reste, png(l, h, &i)).map_err(|e| format!("{e} : {reste}"))?;
            }
            "enregistre" => self.prise = Some(vec![]),
            "son" => {
                let p = self.prise.take().unwrap_or_default();
                if p.iter().all(|x| x[0].abs() < 0.01) { return Err("on n'entend rien".into()); }
                std::fs::write(reste, crate::fichier::en_wav(48_000, &p)).map_err(|e| format!("{e} : {reste}"))?;
            }
            _ => return Err(format!("commande inconnue : {ligne}")),
        }
        Ok(())
    }
}

/// Joue un scénario avec l'app. Sans PM_ESSAI, il a un dossier à lui : jamais le projet de la personne.
pub fn app(fichier: &Path) {
    if std::env::var_os("PM_ESSAI").is_none() { unsafe { std::env::set_var("PM_ESSAI", fichier.with_extension("essai")); } }
    let (commun, mut m) = Moteur::nouveau(48_000.0);
    lance(fichier, App::nouvelle(commun), Box::new(move |g, d| m.rend(g, d, &[], None)));
}

/// Joue un scénario. Une erreur s'écrit à côté de lui : ces programmes n'ont pas de console.
pub fn lance(fichier: &Path, hote: impl Hote, son: Son) {
    let journal = fichier.with_extension("erreur.txt");
    let _ = std::fs::remove_file(&journal);
    if let Err(e) = joue(fichier, hote, son) { let _ = std::fs::write(journal, e); std::process::exit(1); }
}

fn joue(fichier: &Path, hote: impl Hote, son: Son) -> Result<(), String> {
    let texte = std::fs::read_to_string(fichier).map_err(|e| format!("{} : {e}", fichier.display()))?;
    let mut gpu = sys::carte()?;
    let cible = gpu.texture(1600, 900, Format::Rgba8, true, false, None);
    let commun = hote.commun();
    let mut s = Scene { b: Boucle::nouvelle(gpu, hote, (1600, 900)), commun, son, cible, souris: (-1.0, -1.0), prise: None };
    s.commande("langue en")?;
    for (k, l) in texte.trim_start_matches('\u{feff}').lines().enumerate() {
        let l = l.trim();
        if !l.is_empty() && !l.starts_with('#') { s.commande(l).map_err(|e| format!("ligne {} : {e}", k + 1))?; }
    }
    Ok(())
}
