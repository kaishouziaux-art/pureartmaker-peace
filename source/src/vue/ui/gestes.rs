//! Annuler et rétablir : chaque geste garde ce qu'il y avait avant lui.
use super::*;

/// Un moment d'avant : tout ce qu'on règle à la main sauf le volume. Ou bien un son qu'on vient de retirer de la liste.
struct Avant { lieu: usize, nom: String, v: [f32; N], morceau: Option<String>, jete: Option<Son> }

#[derive(Default)]
pub struct Gestes { avant: Vec<Avant>, apres: Vec<Avant>, en_cours: Option<Avant>, molette: f32 }

impl Gestes {
    pub fn peut_annuler(&self) -> bool { !self.avant.is_empty() }
    pub fn peut_refaire(&self) -> bool { !self.apres.is_empty() }
    /// Un son a changé de nom : on le retrouve en annulant.
    pub fn renomme(&mut self, lieu: usize, de: &str, nom: &str) { for a in self.avant.iter_mut().chain(&mut self.apres) { if a.lieu == lieu && a.nom == de { a.nom = nom.into(); } } }
}

impl Ui {
    fn maintenant(&self, commun: &Commun) -> Avant {
        let lieu = commun.p.cran(LIEU);
        Avant { lieu, nom: commun.p.nom(lieu), v: std::array::from_fn(|p| commun.p.lit(p)), morceau: self.morceau.clone(), jete: None }
    }
    /// Les réglages que ce moment remet en place. Les accords, l'arpège et le tempo d'un autre morceau n'en sont pas.
    fn remis(&self, a: &Avant) -> impl Iterator<Item = usize> + use<> {
        let meme = a.morceau == self.morceau;
        (0..N).filter(move |&p| reglable(p) && !matches!(p, LIEU | VOLUME) && (meme || !matches!(p, ACCORDS | ARPEGE | TEMPO)))
    }
    fn pareil(&self, a: &Avant, commun: &Commun) -> bool { a.jete.is_none() && a.lieu == commun.p.cran(LIEU) && self.remis(a).all(|p| a.v[p] == commun.p.lit(p)) }
    fn note(&mut self, a: Avant) {
        let g = &mut self.gestes;
        if g.avant.len() >= 50 { g.avant.remove(0); }
        g.avant.push(a);
        g.apres.clear();
    }

    /// Juste avant un geste.
    pub(super) fn retiens(&mut self, commun: &Commun) { if self.gestes.en_cours.is_none() { self.gestes.en_cours = Some(self.maintenant(commun)); } }
    /// Une suite de crans de molette ne fait qu'un geste.
    pub(super) fn retiens_molette(&mut self, commun: &Commun) { if self.temps - self.gestes.molette > 0.7 { self.retiens(commun); } self.gestes.molette = self.temps; }
    /// Le geste est fini. S'il n'a rien changé, il ne compte pas.
    pub(super) fn conclut(&mut self, commun: &Commun) { if let Some(a) = self.gestes.en_cours.take() && !self.pareil(&a, commun) { self.note(a); } }
    /// Un son vient de quitter la liste.
    pub(super) fn retiens_jete(&mut self, s: Son, commun: &Commun) { let a = Avant { jete: Some(s), ..self.maintenant(commun) }; self.note(a); }

    /// Revient d'un geste en arrière, ou refait celui qu'on vient d'annuler. Jamais au milieu d'un geste.
    pub fn annule(&mut self, refait: bool, commun: &Commun) -> Vec<Fait> {
        let mut o = Vec::new();
        if self.occupe() { return o; }
        self.conclut(commun);
        while let Some(a) = if refait { self.gestes.apres.pop() } else { self.gestes.avant.pop() } {
            if self.pareil(&a, commun) { continue; }
            let mut ici = self.maintenant(commun);
            if let Some(s) = a.jete {
                if !self.jette_ou_remet(&s, refait) { break; }
                ici.jete = Some(s);
            } else {
                let ailleurs = a.lieu != ici.lieu;
                if ailleurs { o.push(Fait::Lieu(a.lieu, false)); }
                for p in self.remis(&a) { if ailleurs || a.v[p] != ici.v[p] { o.extend([Fait::Debut(p), Fait::Valeur(p, a.v[p]), Fait::Fin(p)]); } }
                commun.p.nomme(a.lieu, &a.nom);
            }
            if refait { self.gestes.avant.push(ici); } else { self.gestes.apres.push(ici); }
            break;
        }
        o
    }

    /// Une touche du clavier choisit un lieu.
    pub fn va(&mut self, lieu: usize, commun: &Commun) -> Vec<Fait> { self.retiens(commun); vec![Fait::Lieu(lieu, false)] }
}

/// Fait à la place de l'app ce que l'écran demande.
#[cfg(test)]
pub(super) fn applique(commun: &Commun, faits: Vec<Fait>) {
    for f in faits { match f { Fait::Lieu(l, neuf) => for (p, v) in commun.p.va(l, neuf, true) { commun.p.ecrit(p, v); }, Fait::Valeur(p, v) => commun.p.ecrit(p, v), _ => {} } }
}

#[test]
fn annule_et_refait() {
    let (c, ..) = Commun::nouveau(48_000.0);
    let mut ui = Ui::nouvelle();
    let geste = |ui: &mut Ui, p: usize, v: f32| { ui.retiens(&c); c.p.ecrit(p, v); ui.conclut(&c); };
    let vu = || (c.p.cran(LIEU), c.p.lit(CLOCHE), c.p.lit(VENT));
    let (vent, cloche) = (c.p.lit(VENT), c.p.lit(CLOCHE));
    geste(&mut ui, CLOCHE, 0.9);
    geste(&mut ui, VENT, 0.8);
    // un clic pour rien ne compte pas, un changement de lieu oui
    ui.retiens(&c);
    let f = ui.va(2, &c);
    applique(&c, f);
    let source = vu();
    for (refait, voulu) in [(false, (0, 0.9, 0.8)), (false, (0, 0.9, vent)), (false, (0, cloche, vent)), (true, (0, 0.9, vent)), (true, (0, 0.9, 0.8)), (true, source), (false, (0, 0.9, 0.8))] {
        let f = ui.annule(refait, &c);
        applique(&c, f);
        assert_eq!(vu(), voulu);
    }
    // un nouveau geste efface ce qu'on pouvait refaire
    geste(&mut ui, CLOCHE, 0.4);
    assert!(ui.annule(true, &c).is_empty() && ui.gestes.peut_annuler());
    // un morceau ouvert entre-temps garde son tempo
    geste(&mut ui, TEMPO, tempo(90.0));
    ui.morceau = Some("fichier".into());
    c.p.ecrit(TEMPO, tempo(150.0));
    geste(&mut ui, CLOCHE, 0.1);
    for _ in 0..2 { let f = ui.annule(false, &c); applique(&c, f); }
    assert_eq!((c.p.lit(CLOCHE), c.p.lit(TEMPO)), (0.9, tempo(150.0)));
}
