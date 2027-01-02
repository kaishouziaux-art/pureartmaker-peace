//! L'app : la même chose que le plugin, avec sa fenêtre, sa carte son et les claviers MIDI.
use crate::atelier::{Atelier, memoire, retient, retient_langue, souvenir};
use crate::boucle::{Hote, joue};
use crate::son::echantillon::Echantillon;
use crate::son::banque::Banque;
use crate::son::{Commun, Moteur};
use crate::sys;
use crate::vue::ui::{Etat, Fait};
use std::path::PathBuf;
use std::sync::Arc;

const PROJET: &str = "PEACE Sample Maker.etang";
/// La phrase du bouton Écouter : des notes et leur moment, en secondes.
const PHRASE: [(f32, u8); 5] = [(0.0, 60), (1.6, 64), (3.2, 67), (4.8, 60), (4.8, 72)];

/// Une petite phrase jouée toute seule, dans l'app comme dans le plugin.
#[derive(Default)]
pub struct Ecoute { t: Option<f32>, tenues: Vec<(u8, f32)> }
impl Ecoute {
    pub fn change(&mut self, c: &Commun) { if self.t.is_some() { self.finit(c); } else { self.t = Some(0.0); } }
    pub fn finit(&mut self, c: &Commun) { self.t = None; for (t, _) in self.tenues.drain(..) { joue(c, Fait::Lache(t)); } }
    pub fn avance(&mut self, dt: f32, c: &Commun) -> bool {
        let Some(t) = &mut self.t else { return false };
        let (avant, ici) = (*t, *t + dt);
        *t = ici;
        for (q, n) in PHRASE { if q >= avant && q < ici { joue(c, Fait::Appuie(n, 0.75)); self.tenues.push((n, q + if q > 4.0 { 2.6 } else { 1.5 })); } }
        self.tenues.retain(|(n, f)| { let reste = *f > ici; if !reste { joue(c, Fait::Lache(*n)); } reste });
        if ici > 7.6 { self.t = Some(0.0); }
        true
    }
}

pub struct App { a: Atelier, ecoute: Ecoute, son: Option<sys::Son>, midi: Option<sys::Midi>, depuis: f32, sale: f32 }

impl App {
    pub fn lance() -> App {
        let (commun, moteur) = Moteur::nouveau(48_000.0);
        if let Some((e, _)) = std::fs::read(memoire(PROJET)).ok().and_then(|d| Banque::relit(&d, &commun.p)) { commun.change(|x| *x = e); }
        let mut app = App { son: Some(sys::Son::demarre(moteur, souvenir("sortie").unwrap_or_default())), midi: Some(sys::Midi::demarre(commun.clone())), ..App::nouvelle(commun) };
        app.a.etat.lettres = sys::lettres();
        app
    }
    /// Sans carte son ni clavier, pour les scénarios.
    pub fn nouvelle(commun: Arc<Commun>) -> App { App { a: Atelier::nouveau(commun), ecoute: Ecoute::default(), son: None, midi: None, depuis: 9.0, sale: 0.0 } }
    /// Le projet s'enregistre tout seul : à côté, puis à la place, pour qu'une panne ne laisse jamais un fichier à moitié écrit.
    pub fn enregistre(&mut self) {
        self.sale = 0.0;
        let (f, c) = (memoire(PROJET), &self.a.commun);
        if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
        let neuf = f.with_extension("new");
        if std::fs::write(&neuf, c.banque().range(&c.p, (0, 0))).is_ok() { let _ = std::fs::rename(&neuf, &f); }
    }
    /// La fenêtre est fermée.
    pub fn range(&mut self) { self.ecoute.finit(&self.a.commun); self.enregistre(); self.midi = None; self.son = None; }
}

impl Hote for App {
    fn commun(&self) -> Arc<Commun> { self.a.commun.clone() }
    fn fichier(&mut self, p: PathBuf) { self.a.fichier(p); }
    fn arrives(&mut self) -> Vec<Arc<Echantillon>> { self.a.arrives() }
    fn plein(&mut self) { self.a.plein(); }
    fn cherche(&mut self) -> bool { self.a.cherche() }
    fn occupe(&self) -> bool { self.a.occupe() }
    fn fait(&mut self, f: Fait) {
        if matches!(f, Fait::Change | Fait::Fin(_)) { self.sale = self.sale.max(0.001); }
        if self.a.fait(&f) { return; }
        match f {
            Fait::Ecoute => self.ecoute.change(&self.a.commun),
            Fait::Langue(fr) => { self.a.etat.fr = fr; retient_langue(fr); }
            Fait::Sortie => if let Some(s) = &self.son { let n = s.sorties().len() + 1; s.choisit((s.choix() + 1) % n); retient("sortie", &s.identifiant()); self.depuis = 9.0; },
            f => joue(&self.a.commun, f),
        }
    }
    fn etat(&mut self, dt: f32) -> &Etat {
        self.a.avance(dt);
        self.a.etat.joue = self.ecoute.avance(dt, &self.a.commun);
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
