//! L'app : la même chose que le plugin, avec sa fenêtre, sa carte son et les claviers MIDI.
use crate::atelier::{Atelier, memoire, retient, retient_langue, souvenir};
use crate::boucle::{Hote, joue};
use crate::son::projet::Projet;
use crate::son::sample::Sample;
use crate::son::{Commun, Moteur};
use crate::sys;
use crate::vue::ui::{Etat, Fait};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;

const PROJET: &str = "PEACE Sample Maker.etang";

pub struct App { a: Atelier, son: Option<sys::Son>, midi: Option<sys::Midi>, depuis: f32, sale: f32, ecrit: Option<JoinHandle<()>> }

impl App {
    pub fn lance() -> App {
        let (commun, moteur) = Moteur::nouveau(48_000.0);
        if let Some((e, _)) = std::fs::read(memoire(PROJET)).ok().and_then(|d| Projet::relit(&d, &commun.p)) { commun.change(|x| *x = e); }
        let mut app = App { son: Some(sys::Son::demarre(moteur, souvenir("sortie").unwrap_or_default())), midi: Some(sys::Midi::demarre(commun.clone())), ..App::nouvelle(commun) };
        app.a.etat.lettres = sys::lettres();
        app
    }
    /// Sans carte son ni clavier, pour les scénarios.
    pub fn nouvelle(commun: Arc<Commun>) -> App { App { a: Atelier::nouveau(commun), son: None, midi: None, depuis: 9.0, sale: 0.0, ecrit: None } }
    /// Le projet s'enregistre tout seul, sans faire attendre l'image : à côté, puis à la place, pour qu'une panne ne laisse jamais un fichier à moitié écrit.
    pub fn enregistre(&mut self) {
        self.sale = 0.0;
        if let Some(t) = self.ecrit.take() { let _ = t.join(); }
        let (f, c) = (memoire(PROJET), self.a.commun.clone());
        self.ecrit = Some(std::thread::spawn(move || {
            if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
            let neuf = f.with_extension("new");
            if std::fs::write(&neuf, c.projet().range(&c.p, (0, 0))).is_ok() { let _ = std::fs::rename(&neuf, &f); }
        }));
    }
    /// La fenêtre est fermée.
    pub fn range(&mut self) { self.enregistre(); if let Some(t) = self.ecrit.take() { let _ = t.join(); } self.midi = None; self.son = None; }
}

impl Hote for App {
    fn commun(&self) -> Arc<Commun> { self.a.commun.clone() }
    fn fichier(&mut self, p: PathBuf) { self.a.fichier(p); }
    fn arrives(&mut self) -> Vec<Arc<Sample>> { self.a.arrives() }
    fn cherche(&mut self) -> bool { self.a.cherche() }
    fn occupe(&self) -> bool { self.a.occupe() }
    fn fait(&mut self, f: Fait) {
        if matches!(f, Fait::Change | Fait::Fin(_)) { self.sale = self.sale.max(0.001); }
        if self.a.fait(&f) { return; }
        match f {
            Fait::Langue(fr) => { self.a.etat.fr = fr; retient_langue(fr); }
            Fait::Sortie => if let Some(s) = &self.son { let n = s.sorties().len() + 1; s.choisit((s.choix() + 1) % n); retient("sortie", &s.identifiant()); self.depuis = 9.0; },
            f => joue(&self.a.commun, f),
        }
    }
    fn etat(&mut self, dt: f32) -> &Etat {
        self.a.avance(dt);
        if self.sale > 0.0 { self.sale += dt; if self.sale > 4.0 { self.enregistre(); } }
        self.depuis += dt;
        if self.depuis > 0.5 {
            self.depuis = 0.0;
            let fr = self.a.etat.fr;
            if let Some(s) = &self.son { let l = s.sorties(); self.a.etat.sortie = (!l.is_empty()).then(|| match s.choix() { 0 => if fr { "Sortie : ordinateur" } else { "Output: computer" }.to_string(), k => l[k - 1].clone() }); }
            if let Some(m) = &self.midi {
                let (noms, pris) = (m.oreille.noms(), m.oreille.pris());
                self.a.etat.midi = Some(if let Some(p) = pris { if fr { format!("{p} est pris par un autre logiciel") } else { format!("{p} is used by another program") } } else if noms.is_empty() { if fr { "Branche un clavier MIDI, ou joue sur les lettres du clavier" } else { "Plug in a MIDI keyboard, or play on the letter keys" }.into() } else { noms.join(", ") });
            }
        }
        &self.a.etat
    }
}
