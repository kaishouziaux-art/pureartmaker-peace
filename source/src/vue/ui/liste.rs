//! Les sons : le nom de celui qu'on joue, et la liste de tous les autres.
use super::*;
use crate::sons::{self, FAMILLES, PAR_LIEU, PLACES, TENUS, famille};
use std::f32::consts::PI;

const PLEINE: (&str, &str) = ("Your list is full. Remove a sound first", "Ta liste est pleine. Retire d'abord un son");
const ILLISIBLE: (&str, &str) = ("This sound could not be written on the disk", "Impossible d'écrire ce son sur le disque");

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
    pub(super) fn prend(&self, k: usize, commun: &Commun, o: &mut Vec<Fait>) {
        let Some(s) = self.sons.get(k) else { return };
        let ici = commun.p.cran(LIEU);
        let mut v: Vec<(usize, f32)> = TENUS.into_iter().zip(s.v).filter(|&(p, v)| s.lieu != ici || v != commun.p.lit(p)).collect();
        if s.lieu != ici {
            o.push(Fait::Lieu(s.lieu, false));
            // un son ne change ni le tempo ni l'arpège ; seul l'arpège qu'un lieu donne de lui-même reste dans ce lieu. Un morceau ouvert a déjà les siens
            let arpege = commun.p.lit(ARPEGE);
            if self.morceau.is_none() { v.extend([(TEMPO, commun.p.lit(TEMPO)), (ARPEGE, if arpege == origine(ici, ARPEGE) { 0.0 } else { arpege })]); }
        }
        o.extend(v.into_iter().flat_map(|(p, v)| [Fait::Debut(p), Fait::Valeur(p, v), Fait::Fin(p)]));
        commun.p.nomme(s.lieu, if !s.a_moi && k % PAR_LIEU == 0 { "" } else { &s.en });
    }
    /// Le son d'à côté, dans le même lieu.
    pub(super) fn voisin(&self, d: i32, commun: &Commun, o: &mut Vec<Fait>) {
        let l: Vec<usize> = (0..self.sons.len()).filter(|k| self.sons[*k].lieu == commun.p.cran(LIEU)).collect();
        let k = self.son_ici(commun).0.and_then(|k| l.iter().position(|q| *q == k)).map_or(0, |k| (k as i32 + d).rem_euclid(l.len() as i32) as usize);
        self.prend(l[k], commun, o);
    }

    pub(super) fn garde(&mut self, commun: &Commun) {
        let lieu = commun.p.cran(LIEU);
        let de = self.son_ici(commun).0.unwrap_or(lieu * PAR_LIEU);
        let (en, fr) = match sons::garde(&self.sons[de], TENUS.map(|p| commun.p.lit(p))) {
            Ok(Some(s)) => { commun.p.nomme(lieu, &s.en); self.sons = sons::tous(); ("Kept. Give it a name in Sounds", "Gardé. Donne-lui un nom dans Sons") }
            Ok(None) => PLEINE,
            Err(_) => ILLISIBLE,
        };
        self.avis = Some((if self.fr { fr } else { en }, 4.0));
    }
    /// Retire un son gardé, au deuxième clic seulement.
    pub(super) fn jette(&mut self, k: usize, sur: bool, commun: &Commun) {
        if !sur { self.efface = Some(k); return; }
        if let Some(s) = self.sons.get(k).filter(|s| s.a_moi).cloned() && self.jette_ou_remet(&s, true) { self.retiens_jete(s, commun); }
    }
    /// Sort un son de la liste, ou l'y remet. Faux si ça n'a pas marché.
    pub(super) fn jette_ou_remet(&mut self, s: &Son, jette: bool) -> bool {
        let r = if jette { sons::jette(&s.en).map(|_| true) } else { sons::remet(s) };
        let (en, fr) = match (&r, jette) {
            (Ok(true), true) => ("Removed. Undo brings it back", "Retiré. Annuler le ramène"),
            (Ok(true), false) => ("It is back in your list", "Il est revenu dans ta liste"),
            (Ok(false), _) => PLEINE,
            (Err(_), true) => ("This sound could not be removed", "Impossible de retirer ce son"),
            _ => ILLISIBLE,
        };
        self.avis = Some((if self.fr { fr } else { en }, 4.0));
        self.sons = sons::tous();
        matches!(r, Ok(true))
    }

    /// Un nom s'écrit : les touches de l'ordinateur ne font plus rien d'autre.
    pub fn ecrit(&self) -> bool { self.plume.is_some() }
    /// Une touche de plus dans ce nom.
    pub fn lettre(&mut self, c: char, commun: &Commun) {
        let Some((_, t)) = &mut self.plume else { return };
        match c {
            // Entrée, puis celle du pavé des chiffres sur Mac
            '\r' | '\u{3}' => self.finit(commun),
            '\u{1b}' => self.plume = None,
            // effacer, sous Windows puis sur Mac
            '\u{8}' | '\u{7f}' => { t.pop(); }
            // le trait sépare les noms dans le fichier
            c if c.is_control() || c == '|' || (c == ' ' && t.is_empty()) => {}
            c => { t.push(c); if !sait_ecrire(t) || largeur(Police::Texte, 22.0, t) > 195.0 { t.pop(); } }
        }
    }
    /// Ce nom est fini. Rien d'écrit : le son garde l'ancien.
    pub fn finit(&mut self, commun: &Commun) {
        let Some((en, t)) = self.plume.take() else { return };
        let (nom, Some(lieu)) = (t.trim(), self.sons.iter().find(|s| s.a_moi && s.en == en).map(|s| s.lieu)) else { return };
        if nom.is_empty() { return; }
        let (dit, f) = match sons::renomme(&en, nom) {
            Ok(true) => {
                if commun.p.nom(lieu) == en { commun.p.nomme(lieu, nom); }
                self.gestes.renomme(lieu, &en, nom);
                self.sons = sons::tous();
                return;
            }
            Ok(false) => ("Another sound already has this name", "Un autre son a déjà ce nom"),
            Err(_) => ILLISIBLE,
        };
        self.avis = Some((if self.fr { f } else { dit }, 4.0));
    }

    /// Le nom du son d'un lieu. `actif` : avec ses deux flèches, et une petite feuille pousse au bout quand on l'a retouché.
    pub(super) fn nom_du_son(&mut self, p: &mut Pinceau, commun: &Commun, lieu: usize, y: f32, a: f32, actif: bool) {
        let cle = commun.p.nom(lieu);
        let s = if cle.is_empty() { self.sons.get(lieu * PAR_LIEU) } else { self.sons.iter().find(|s| s.lieu == lieu && s.en == cle) };
        let nom = s.map_or(cle.clone(), |s| if self.fr { s.fr.clone() } else { s.en.clone() });
        // les flèches sont devant le nom : elles ne bougent pas sous la souris quand il change
        let (x, z) = (MARGE + 52.0, Zone::Panneau(Panneau::Sons));
        let lg = p.texte(Police::Texte, 21.0, x, y, Cale::Gauche, voile(VERT, a * (0.92 + 0.08 * self.chaud(z))), &nom);
        if !actif { return; }
        self.zone(z, [x - 4.0, y - 24.0, x + lg + 6.0, y + 11.0]);
        for (d, gx) in [(-1, MARGE + 6.0), (1, MARGE + 30.0)] {
            let z = Zone::Pas(d);
            let c = self.chaud(z);
            p.forme(7.0, [gx + 2.0 * c * d as f32, y - 7.0, 8.0 + 1.5 * c, 8.0 + 1.5 * c], if d < 0 { PI } else { 0.0 }, voile(VERT, a * (0.78 + 0.22 * c)), [0.0; 4], [0.0; 4]);
            self.zone(z, [gx - 12.0 - 6.0 * (d < 0) as u8 as f32, y - 24.0, gx + 12.0, y + 11.0]);
        }
        if self.retouche > 0.02 {
            p.feuille(12.0, [x + lg + 14.0, y + 1.0], 32.0 * self.retouche, 0.62 + 0.06 * (self.temps * 1.3).sin(), 1.0, a, [0.0, 1.0, 0.0, 1.0], [0.0; 4]);
            p.texte(Police::Texte, 18.0, x + lg + 40.0, y, Cale::Gauche, voile(CLAIR, 0.80 * a * self.retouche), if self.fr { "modifié" } else { "edited" });
        }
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
                let nom = if col < 4 { texte(LIEU, valeur(LIEU, col + 4 * l), fr) } else { dit("Your sounds", "Tes sons").into() };
                let lg = p.texte(Police::Titre, 30.0, x, haut + 25.0 + bloc * l as f32, Cale::Gauche, voile(CLAIR, a * vu(col, 0)), &nom);
                if col == 4 { p.texte(Police::Texte, 20.0, x + lg + 12.0, haut + 25.0, Cale::Gauche, voile(CLAIR, 0.74 * a * vu(col, 0)), &format!("{} / {PLACES}", self.sons.len() - 8 * PAR_LIEU)); }
            }
        }
        // les familles : on n'en regarde qu'une, ou toutes
        let mut x = MARGE;
        for f in std::iter::once(None).chain((0..FAMILLES.len()).map(Some)) {
            let (z, oui) = (Zone::Famille(f), self.famille == f);
            let c = self.chaud(z);
            let mot = f.map_or(("All", "Tous"), |f| FAMILLES[f]);
            let lg = p.texte(Police::Texte, 21.0, x, 130.0, Cale::Gauche, voile(if oui { VERT } else { CLAIR }, a * if oui { 1.0 } else { 0.80 + 0.20 * c }), dit(mot.0, mot.1));
            if oui { p.brin(x - 3.0, 138.0, lg + 8.0, PI * 0.5, -3.0, 1.9, 1.0, 0.0, a); }
            if ouverte { self.zone(z, [x - 11.0, 106.0, x + lg + 11.0, 144.0]); }
            x += lg + 26.0;
        }
        let (l, plume) = (std::mem::take(&mut self.sons), self.plume.clone());
        for (k, s) in l.iter().enumerate() {
            let (col, rang, j) = if s.a_moi { (4, 0, k - 8 * PAR_LIEU) } else { (s.lieu % 4, s.lieu / 4, k % PAR_LIEU) };
            // ceux des autres familles restent là, à peine visibles
            let montre = if s.a_moi { 1.0 } else { self.familles[famille(k)] };
            let entre = vu(col, j);
            let vu = entre * (0.13 + 0.87 * montre);
            let (x, y) = (MARGE + pas * col as f32, haut + 25.0 + bloc * rang as f32 + ligne * (j + 1) as f32);
            let (z, oui, c) = (Zone::Son(k), ici == Some(k), self.chaud(Zone::Son(k)));
            // tant que rien n'est écrit, l'ancien nom attend, tout pâle, et un brin d'herbe pousse où la lettre viendra
            let ecrit = plume.as_ref().filter(|e| e.0 == s.en).map(|e| e.1.as_str());
            let nom = ecrit.filter(|t| !t.is_empty()).unwrap_or(if fr { &s.fr } else { &s.en });
            let pale = if ecrit == Some("") { 0.38 } else { 1.0 };
            let dx = 7.0 * c - 16.0 * (1.0 - entre);
            let lg = p.texte(Police::Texte, 22.0, x + dx, y, Cale::Gauche, voile(if oui { VERT } else { CLAIR }, a * vu * pale * if oui { 1.0 } else { 0.84 + 0.16 * c }), nom);
            if ecrit.is_some() { p.brin(x + dx + if pale < 1.0 { -4.0 } else { lg + 4.0 }, y + 6.0, 26.0, 0.0, 3.0, 2.2, 1.0, 1.0, a * (0.80 + 0.20 * (self.temps * 5.0).sin())); }
            if oui {
                p.brin(x - 3.0, y + 8.0, lg + 8.0, PI * 0.5, -3.0, 1.9, 1.0, 0.0, a * vu);
                if retouche { p.feuille(12.0, [x + lg + 12.0, y + 1.0], 32.0 * self.retouche, 0.62 + 0.06 * (self.temps * 1.3).sin(), 1.0, a * vu, [0.0, 1.0, 0.0, 1.0], [0.0; 4]); }
            }
            if !ouverte || montre < 0.5 { continue; }
            self.zone(z, [x - 8.0, y - ligne * 0.70, x + pas - 24.0, y + ligne * 0.30]);
            if s.a_moi {
                let (z, sur) = (Zone::Jette(k), self.efface == Some(k));
                let c = self.chaud(z).max(c);
                let mot = if sur { dit("Remove?", "Retirer ?") } else { "×" };
                let droite = x + pas - 20.0;
                let lg = p.texte(Police::Texte, 22.0, droite, y, Cale::Droite, if sur { [1.0, 0.72, 0.55, a] } else { voile(CLAIR, a * vu * (0.55 + 0.45 * c)) }, mot);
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

    /// « Annuler », « Rétablir » et « Garder » n'apparaissent que s'ils servent.
    pub(super) fn fin_de_barre(&self, boutons: &mut Vec<(Zone, &str, u8)>, retouche: bool) {
        if self.gestes.peut_annuler() { boutons.push((Zone::Revient, if self.fr { "Annuler" } else { "Undo" }, 0)); }
        if self.gestes.peut_refaire() { boutons.push((Zone::Refait, if self.fr { "Rétablir" } else { "Redo" }, 0)); }
        if retouche { boutons.push((Zone::Garde, if self.fr { "Garder" } else { "Keep" }, 0)); }
    }
}

#[test]
fn un_son_d_ailleurs_garde_le_tempo() {
    let (c, ..) = Commun::nouveau(48_000.0);
    let ui = Ui::nouvelle();
    let fait = |o: Vec<Fait>| { gestes::applique(&c, o); (c.p.cran(LIEU), bpm(c.p.lit(TEMPO)).round(), c.p.cran(ARPEGE)) };
    let prend = |k: usize| { let mut o = Vec::new(); ui.prend(k, &c, &mut o); fait(o) };
    c.p.ecrit(TEMPO, tempo(100.0));
    assert_eq!(prend(6 * PAR_LIEU + 1), (6, 100.0, 0));
    // la Rivière a un arpège à elle : il y reste. Celui qu'on a choisi nous suit
    assert_eq!(fait(vec![Fait::Lieu(7, false)]), (7, 96.0, 4));
    assert_eq!(prend(PAR_LIEU + 1), (1, 96.0, 0));
    c.p.ecrit(ARPEGE, valeur(ARPEGE, 2));
    assert_eq!(prend(7 * PAR_LIEU + 1), (7, 96.0, 2));
    // les flèches font le tour du lieu
    let mut o = Vec::new();
    ui.voisin(-2, &c, &mut o);
    fait(o);
    assert_eq!((c.p.cran(LIEU), ui.son_ici(&c)), (7, (Some(8 * PAR_LIEU - 1), false)));
}

/// Le double clic, puis les touches telles que Windows et le Mac les envoient.
#[test]
fn un_nom_s_ecrit() {
    let (c, ..) = Commun::nouveau(48_000.0);
    let mut ui = Ui::nouvelle();
    let tape = |ui: &mut Ui, t: &str| { ui.plume = Some(("Rien".into(), String::new())); for l in t.chars() { ui.lettre(l, &c); } ui.plume.take().map(|e| e.1) };
    assert_eq!(tape(&mut ui, "  Ma |basse\t\u{8}\u{7f}é 🌲2").as_deref(), Some("Ma basé 2"));
    assert_eq!((tape(&mut ui, "Ma\u{1b}basse"), tape(&mut ui, "Ma\rbasse")), (None, None));
    let long = tape(&mut ui, &"m".repeat(60)).unwrap();
    assert!((8..20).contains(&long.len()) && largeur(Police::Texte, 22.0, &long) <= 195.0);
}

#[test]
fn double_clic_revient_au_son_choisi() {
    let (c, ..) = Commun::nouveau(48_000.0);
    let ui = Ui::nouvelle();
    assert_eq!(ui.debut(&c, CLOCHE), origine(0, CLOCHE));
    c.p.nomme(0, "Morning pluck");
    assert!((ui.debut(&c, CLOCHE) - 0.20).abs() < 0.001 && ui.debut(&c, VENT) == origine(0, VENT));
}
