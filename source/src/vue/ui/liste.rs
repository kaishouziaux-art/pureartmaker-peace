//! Les sons : le nom de celui qu'on joue, et la liste de tous les autres.
use super::*;
use crate::sons::{self, PAR_LIEU, TENUS};
use std::f32::consts::PI;

impl Ui {
    /// Le son qu'on joue : sa place dans la liste, et s'il a été retouché.
    pub(super) fn son_ici(&self, commun: &Commun) -> (Option<usize>, bool) {
        let lieu = commun.p.cran(LIEU);
        let nom = commun.p.nom(lieu);
        let k = if nom.is_empty() { Some(lieu * PAR_LIEU) } else { self.sons.iter().position(|s| s.lieu == lieu && s.en == nom) };
        (k, k.is_none_or(|k| self.sons[k].v.iter().zip(TENUS).any(|(v, p)| (v - commun.p.lit(p)).abs() > 0.002)))
    }

    /// Ce que vaut un réglage dans le son choisi, avant qu'on le retouche.
    pub(super) fn debut(&self, commun: &Commun, p: usize) -> f32 {
        match (self.son_ici(commun).0, TENUS.iter().position(|q| *q == p)) { (Some(k), Some(j)) => self.sons[k].v[j], _ => origine(commun.p.cran(LIEU), p) }
    }

    /// Met un son en place. Ailleurs, on y va d'abord.
    pub(super) fn met(&self, lieu: usize, nom: &str, v: &[f32; 25], commun: &Commun, o: &mut Vec<Fait>) {
        let ailleurs = lieu != commun.p.cran(LIEU);
        if ailleurs { o.push(Fait::Lieu(lieu, false)); }
        for (p, &v) in TENUS.into_iter().zip(v) { if ailleurs || v != commun.p.lit(p) { o.extend([Fait::Debut(p), Fait::Valeur(p, v), Fait::Fin(p)]); } }
        commun.p.nomme(lieu, nom);
    }
    pub(super) fn prend(&mut self, k: usize, commun: &Commun, o: &mut Vec<Fait>) {
        let Some(s) = self.sons.get(k).cloned() else { return };
        self.branche.retiens(commun);
        self.met(s.lieu, if !s.a_moi && k % PAR_LIEU == 0 { "" } else { &s.en }, &s.v, commun, o);
    }
    /// Le son d'à côté. Au bout d'un lieu, on passe au suivant.
    pub(super) fn voisin(&mut self, d: i32, commun: &Commun, o: &mut Vec<Fait>) {
        let k = self.son_ici(commun).0.map_or(commun.p.cran(LIEU) * PAR_LIEU, |k| (k as i32 + d).rem_euclid(self.sons.len() as i32) as usize);
        self.prend(k, commun, o);
    }

    /// Le son d'avant le dernier geste, sauf au milieu d'un geste.
    pub fn annule(&mut self, commun: &Commun) -> Vec<Fait> {
        let mut o = Vec::new();
        if !self.occupe() && let Some(a) = self.branche.revient(commun) { self.met(a.lieu, &a.nom, &a.v, commun, &mut o); }
        o
    }

    pub(super) fn garde(&mut self, commun: &Commun) {
        let lieu = commun.p.cran(LIEU);
        let de = self.son_ici(commun).0.unwrap_or(lieu * PAR_LIEU);
        let (en, fr) = match sons::garde(&self.sons[de], TENUS.map(|p| commun.p.lit(p))) {
            Ok(Some(s)) => { commun.p.nomme(lieu, &s.en); self.sons = sons::tous(); ("Kept. It waits for you in Sounds", "Gardé. Il t'attend dans Sons") }
            Ok(None) => ("Your list is full. Remove a sound first", "Ta liste est pleine. Retire d'abord un son"),
            Err(_) => ("This sound could not be written on the disk", "Impossible d'écrire ce son sur le disque"),
        };
        self.avis = Some((if self.fr { fr } else { en }, 4.0));
    }
    /// Retire un son gardé, au deuxième clic seulement.
    pub(super) fn jette(&mut self, k: usize, sur: bool) {
        if !sur { self.efface = Some(k); return; }
        if let Some(s) = self.sons.get(k) && s.a_moi && sons::jette(&s.en).is_err() { self.avis = Some((if self.fr { "Impossible de retirer ce son" } else { "This sound could not be removed" }, 4.0)); }
        self.sons = sons::tous();
    }

    /// Le nom du son d'un lieu. `actif` : entre ses deux flèches, et une petite feuille pousse au bout quand on l'a retouché.
    pub(super) fn nom_du_son(&mut self, p: &mut Pinceau, commun: &Commun, lieu: usize, y: f32, a: f32, actif: bool) {
        let cle = commun.p.nom(lieu);
        let s = if cle.is_empty() { self.sons.get(lieu * PAR_LIEU) } else { self.sons.iter().find(|s| s.lieu == lieu && s.en == cle) };
        let nom = s.map_or(cle.clone(), |s| if self.fr { s.fr.clone() } else { s.en.clone() });
        let (x, z) = (MARGE + 21.0, Zone::Panneau(Panneau::Sons));
        let lg = p.texte(Police::Texte, 21.0, x, y, Cale::Gauche, voile(VERT, a * (0.92 + 0.08 * self.chaud(z))), &nom);
        if !actif { return; }
        self.zone(z, [x - 2.0, y - 24.0, x + lg + 2.0, y + 11.0]);
        for (d, gx) in [(-1, MARGE + 5.0), (1, x + lg + 16.0)] {
            let z = Zone::Pas(d);
            let c = self.chaud(z);
            p.forme(7.0, [gx + 2.0 * c * d as f32, y - 7.0, 7.5 + 1.5 * c, 7.5 + 1.5 * c], if d < 0 { PI } else { 0.0 }, voile(VERT, a * (0.74 + 0.26 * c)), [0.0; 4], [0.0; 4]);
            self.zone(z, [gx - 14.0, y - 24.0, gx + 14.0, y + 11.0]);
        }
        if self.retouche > 0.02 { p.feuille(12.0, [x + lg + 34.0, y + 1.0], 32.0 * self.retouche, 0.62 + 0.06 * (self.temps * 1.3).sin(), 1.0, a, [0.0, 1.0, 0.0, 1.0], [0.0; 4]); }
    }

    /// Tous les sons d'un coup d'œil : quatre lieux, quatre lieux, puis ceux qu'on a gardés.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn liste(&mut self, p: &mut Pinceau, commun: &Commun, etat: &Etat, vl: f32, vh: f32, a: f32) {
        let fr = self.fr;
        let dit = |en: &'static str, f: &'static str| if fr { f } else { en };
        let ouverte = self.panneau == Panneau::Sons;
        let (ici, retouche) = self.son_ici(commun);
        let (pas, haut) = ((vl - 2.0 * MARGE + 20.0) / 5.0, 146.0);
        let bloc = ((vh - CLAVIER - 30.0 - haut) * 0.5).min(340.0);
        let ligne = (bloc - 66.0) / PAR_LIEU as f32;
        // les colonnes arrivent l'une après l'autre
        let arrive = self.liste_vu * 1.9;
        let vu = |col: usize, k: usize| { let t = (arrive - 0.14 * col as f32 - 0.02 * k as f32).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
        for col in 0..5 {
            let x = MARGE + pas * col as f32;
            for l in 0..if col < 4 { 2 } else { 1 } {
                let nom = if col < 4 { texte(LIEU, valeur(LIEU, col + 4 * l), fr) } else { dit("Yours", "À toi").into() };
                p.texte(Police::Titre, 30.0, x, haut + 25.0 + bloc * l as f32, Cale::Gauche, voile(CLAIR, a * vu(col, 0)), &nom);
            }
        }
        let l = std::mem::take(&mut self.sons);
        for (k, s) in l.iter().enumerate() {
            let (col, rang, j) = if s.a_moi { (4, 0, k - 8 * PAR_LIEU) } else { (s.lieu % 4, s.lieu / 4, k % PAR_LIEU) };
            let vu = vu(col, j);
            let (x, y) = (MARGE + pas * col as f32, haut + 25.0 + bloc * rang as f32 + ligne * (j + 1) as f32);
            let (z, oui, c) = (Zone::Son(k), ici == Some(k), self.chaud(Zone::Son(k)));
            let nom = if fr { &s.fr } else { &s.en };
            let dx = 7.0 * c - 16.0 * (1.0 - vu);
            let lg = p.texte(Police::Texte, 22.0, x + dx, y, Cale::Gauche, voile(if oui { VERT } else { CLAIR }, a * vu * if oui { 1.0 } else { 0.84 + 0.16 * c }), nom);
            if oui {
                p.brin(x - 3.0, y + 8.0, lg + 8.0, PI * 0.5, -3.0, 1.9, 1.0, 0.0, a * vu);
                if retouche { p.feuille(12.0, [x + lg + 12.0, y + 1.0], 32.0 * self.retouche, 0.62 + 0.06 * (self.temps * 1.3).sin(), 1.0, a * vu, [0.0, 1.0, 0.0, 1.0], [0.0; 4]); }
            }
            if !ouverte { continue; }
            self.zone(z, [x - 8.0, y - ligne * 0.70, x + pas - 24.0, y + ligne * 0.30]);
            if s.a_moi {
                let (z, sur) = (Zone::Jette(k), self.efface == Some(k));
                let c = self.chaud(z).max(c).max(sur as u8 as f32);
                let mot = if sur { dit("Remove?", "Retirer ?") } else { "×" };
                let droite = x + pas - 34.0;
                let lg = p.texte(Police::Texte, 22.0, droite, y, Cale::Droite, if sur { [1.0, 0.72, 0.55, a] } else { voile(CLAIR, a * c * 0.9) }, mot);
                self.zone(z, [droite - lg - 12.0, y - ligne * 0.70, droite + 10.0, y + ligne * 0.30]);
            }
        }
        if l.len() == 8 * PAR_LIEU {
            for (j, s) in [dit("Sculpt a sound,", "Sculpte un son,"), dit("then press Keep.", "puis appuie sur Garder.")].into_iter().enumerate() {
                p.texte(Police::Texte, 22.0, MARGE + pas * 4.0, haut + 25.0 + ligne * (j + 1) as f32, Cale::Gauche, voile(CLAIR, 0.74 * a * vu(4, j)), s);
            }
        }
        self.sons = l;

        p.texte(Police::Titre, 66.0, MARGE - 3.0, 92.0, Cale::Gauche, voile(CLAIR, a), dit("Sounds", "Sons"));
        let mut boutons = vec![(Zone::Ferme, dit("Back to the forest", "Retour à la forêt"), 0), (Zone::Fait(Fait::Ecoute), if etat.joue { "Stop" } else { dit("Listen", "Écouter") }, 1), (Zone::Panneau(Panneau::Branche), dit("Sculpt", "Sculpter"), 4)];
        self.fin_de_barre(&mut boutons, retouche);
        self.barre(p, etat, boutons, vl, a);
    }

    /// « Annuler » et « Garder » n'apparaissent que s'ils servent.
    pub(super) fn fin_de_barre(&self, boutons: &mut Vec<(Zone, &str, u8)>, retouche: bool) {
        if self.branche.peut_revenir() { boutons.push((Zone::Revient, if self.fr { "Annuler" } else { "Undo" }, 0)); }
        if retouche { boutons.push((Zone::Garde, if self.fr { "Garder" } else { "Keep" }, 0)); }
    }
}

#[test]
fn double_clic_revient_au_son_choisi() {
    let (c, ..) = Commun::nouveau(48_000.0);
    let ui = Ui::nouvelle();
    assert_eq!(ui.debut(&c, CLOCHE), origine(0, CLOCHE));
    c.p.nomme(0, "Morning pluck");
    assert!((ui.debut(&c, CLOCHE) - 0.20).abs() < 0.001 && ui.debut(&c, VENT) == origine(0, VENT));
}
