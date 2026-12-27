//! L'app : écouter, enregistrer, ouvrir un fichier MIDI, exporter.
pub mod export;
pub mod scenario;

use crate::boucle::{Hote, joue};
use crate::midi::{self, Refus};
use crate::params::*;
use crate::son::{Commun, Ev, Morceau, Moteur, Quoi, Vu, morceau};
use crate::sys;
use crate::vue::texte::lisible;
use crate::vue::ui::{Etat, Fait, Format, Travail};
use export::{Commande, Echec, Suivi};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

/// Un enregistrement en train de se faire. Les moments sont ceux du son, à l'échantillon près. `depart` : les réglages à la première note.
struct Prise { debut: Option<u64>, depart: [f32; N], evs: Vec<(u64, Ev)>, duree: f32 }

impl Prise {
    /// L'enregistrement devient un morceau, compté en temps. Seuls les réglages qui ont bougé en font partie : pour le reste, il suit la personne.
    fn morceau(&self, sr: f64) -> Option<Morceau> {
        let regle = |e: Ev| if let Ev::Reglage(i, _) = e { i as usize } else { N };
        let bouge = |i: usize| i != VOLUME && self.evs.iter().any(|e| regle(e.1) == i);
        let mut notes: Vec<(f64, Ev)> = (0..N).filter(|i| bouge(*i)).map(|i| (0.0, Ev::Reglage(i as u8, self.depart[i]))).collect();
        // temps par échantillon. Un souffle avant la première note, pour que les réglages soient en place
        let mut v = bpm(self.depart[TEMPO]) as f64 / 60.0 / sr;
        let (mut avant, mut t, mut touches, mut pedale) = (self.debut?, 0.12 * sr * v, 0u128, false);
        for &(q, e) in &self.evs {
            t += q.saturating_sub(avant) as f64 * v;
            avant = q.max(avant);
            match e {
                Ev::Note { touche, .. } => touches |= 1 << (touche & 127),
                Ev::Fin { touche, .. } => touches &= !(1 << (touche & 127)),
                Ev::Leve => touches = 0,
                Ev::Pedale(p) => pedale = p,
                Ev::Repos => pedale = false,
                Ev::Silence | Ev::Arrete => (touches, pedale) = (0, false),
                _ => {}
            }
            if regle(e) == VOLUME { continue; }
            if let Ev::Reglage(_, x) = e && regle(e) == TEMPO { v = bpm(x) as f64 / 60.0 / sr; }
            notes.push((t, e));
        }
        // une touche ou la pédale encore enfoncée à l'arrêt : la prise va jusque-là
        let reste = if touches > 0 || pedale { self.duree as f64 * sr - (avant - self.debut?) as f64 } else { 0.0 };
        Some(Morceau { notes, duree: t + reste.max(0.3 * sr) * v, boucle: false, brut: true })
    }
}

/// Une prise ou un fichier MIDI, à la place du morceau du lieu.
struct Source {
    nom: String,
    /// Début du nom des fichiers exportés.
    fichier: String,
    morceau: Arc<Morceau>,
    /// Son tempo de départ.
    tempo: f32,
    /// Les accords choisis avant de l'ouvrir, à rendre quand on le ferme.
    accords: f32,
}

pub struct App {
    commun: Arc<Commun>,
    etat: Etat,
    prise: Option<Prise>,
    source: Option<Source>,
    /// Lieu et tonalité du morceau du lieu qui joue, pour le suivre quand on change.
    joue: Option<(usize, usize)>,
    export: Option<Suivi>,
    fichier: Option<PathBuf>,
    message: Option<(String, f32)>,
    /// Réglage qui attend un bouton du clavier.
    apprend: Option<usize>,
    /// La pédale et les molettes, telles que les mains les ont laissées : une prise commence avec elles.
    tenus: [Option<Ev>; 5],
    /// Absents dans un scénario : ni carte son, ni clavier, ni vraie fenêtre.
    pub son: Option<sys::Son>,
    pub midi: Option<sys::Midi>,
    /// Où vont les exports.
    pub dossier: PathBuf,
    regarde: f32,
}

impl App {
    pub fn nouvelle(commun: Arc<Commun>, fr: bool) -> App {
        App {
            commun, etat: Etat { app: true, fr, lettres: sys::lettres(), sorties: vec![(if fr { "Celle de l'ordinateur" } else { "Computer default" }).into()], ..Default::default() },
            prise: None, source: None, joue: None, export: None, fichier: None, message: None, apprend: None, tenus: [None; 5], son: None, midi: None, dossier: sys::dossier_videos().join("Peace Melody"), regarde: 0.0,
        }
    }

    fn dit(&self, en: &str, fr: &str) -> String { (if self.etat.fr { fr } else { en }).into() }
    fn annonce(&mut self, en: &str, fr: &str) { self.message = Some((self.dit(en, fr), 6.0)); }

    fn morceau(&self) -> (Arc<Morceau>, bool) {
        if let Some(s) = &self.source { return (s.morceau.clone(), false); }
        let (ton, mineur) = tonalite(self.commun.p.lit(TONALITE));
        (Arc::new(morceau(self.commun.p.cran(LIEU), ton, mineur)), true)
    }

    fn ecoute(&mut self) {
        if self.etat.joue { self.arrete(); return; }
        if self.prise.is_some() { self.enregistre(); }
        let (m, lieu) = self.morceau();
        self.commun.joue(Some(m));
        self.joue = lieu.then(|| self.lieu());
        self.etat.joue = true;
    }
    fn lieu(&self) -> (usize, usize) { (self.commun.p.cran(LIEU), self.commun.p.cran(TONALITE)) }
    fn arrete(&mut self) { self.commun.joue(None); self.etat.joue = false; self.joue = None; }

    fn enregistre(&mut self) {
        let Some(p) = self.prise.take() else {
            self.arrete();
            self.prise = Some(Prise { debut: None, depart: std::array::from_fn(|i| self.commun.p.lit(i)), evs: Vec::new(), duree: 0.0 });
            self.annonce("Recording: play something", "Ça enregistre : joue quelque chose");
            return;
        };
        self.etat.prise = None;
        let Some(m) = p.morceau(f32::from_bits(self.commun.sr.load(Relaxed)) as f64) else { self.annonce("Nothing was played", "Rien n'a été joué"); return; };
        let s = p.duree as u32;
        self.prend(self.dit(&format!("Your take {}:{:02}", s / 60, s % 60), &format!("Ta prise {}:{:02}", s / 60, s % 60)), self.dit("Take", "Prise"), m, p.depart[TEMPO]);
        self.annonce("Got it. Press Listen to hear it, or Export", "C'est enregistré. Appuie sur Écouter, ou sur Exporter");
    }

    fn ouvre(&mut self, p: &Path) {
        // un fichier MIDI pèse quelques kilo-octets : au-delà de 32 Mo, ce n'en est pas un
        let lu = std::fs::metadata(p).ok().filter(|m| m.len() < 32 << 20).and_then(|_| std::fs::read(p).ok());
        let m = match lu.map_or(Err(Refus::PasMidi), |d| midi::lit(&d)) {
            Ok(m) => m,
            Err(Refus::PasMidi) => return self.annonce("This is not a MIDI file with notes", "Ce n'est pas un fichier MIDI avec des notes"),
            Err(Refus::Batterie) => return self.annonce("This file only has drums, and Peace Melody plays melodies", "Ce fichier n'a que de la batterie, et Peace Melody joue des mélodies"),
        };
        self.arrete();
        (self.prise, self.etat.prise, self.message) = (None, None, None);
        let fichier = p.file_stem().map_or(String::new(), a_lire);
        let nom = if !lisible(&fichier) { self.dit("MIDI file", "Fichier MIDI") } else if fichier.chars().count() > 28 { fichier.chars().take(27).chain(['…']).collect() } else { fichier.clone() };
        let t = m.notes.iter().take_while(|n| n.0 <= 0.0).filter_map(|n| match n.1 { Ev::Reglage(_, v) => Some(v), _ => None }).last().unwrap_or(LISTE[TEMPO].defaut);
        self.prend(nom, fichier, m, t);
        // le fichier se joue d'abord tel qu'il est écrit : à la personne d'ajouter des accords ou un arpège
        for (p, v) in [(ACCORDS, 0.0), (ARPEGE, 0.0), (TEMPO, t)] { self.commun.regle(p, v); }
        self.ecoute();
    }

    /// Une prise ou un fichier s'ouvre. Le lieu garde de côté son arpège et son tempo.
    fn prend(&mut self, nom: String, fichier: String, m: Morceau, tempo: f32) {
        let p = &self.commun.p;
        let accords = match &self.source { Some(s) => s.accords, None => { p.va(p.cran(LIEU), false, true); p.lit(ACCORDS) } };
        self.source = Some(Source { nom, fichier, morceau: Arc::new(m), tempo, accords });
        self.commun.mains.store(0, Relaxed);
    }
    /// On ferme la prise ou le fichier : le lieu reprend son morceau, son arpège et son tempo.
    fn oublie(&mut self) {
        self.arrete();
        let Some(s) = self.source.take() else { return };
        for (p, v) in self.commun.p.va(self.commun.p.cran(LIEU), false, false) { if matches!(p, ARPEGE | TEMPO) { self.commun.regle(p, v); } }
        self.commun.regle(ACCORDS, s.accords);
    }

    fn exporte(&mut self, format: Format) {
        if self.export.is_some() { return; }
        self.arrete();
        let (m, _) = self.morceau();
        let morceau = Arc::new(Morceau { notes: m.notes.clone(), duree: m.duree, boucle: false, brut: m.brut });
        let lieu = texte(LIEU, self.commun.p.lit(LIEU), self.etat.fr);
        let nom = match &self.source { Some(s) => format!("{} - {lieu}", s.fichier), None => lieu };
        self.export = Some(export::lance(Commande { morceau, mains: self.commun.mains.load(Relaxed), reglages: self.commun.p.sauve(), format, dossier: self.dossier.clone(), nom }));
        self.etat.travail = Travail::EnCours(0.0);
    }
    pub fn exporte_encore(&self) -> bool { self.export.is_some() }
    pub fn regarde_export(&mut self) {
        let Some(e) = &self.export else { return };
        let Some(r) = e.fini() else { self.etat.travail = Travail::EnCours(e.progres()); return };
        self.export = None;
        self.etat.travail = match r {
            Ok(p) => {
                let s = p.file_name().map_or(String::new(), a_lire);
                self.annonce(&format!("Saved: {s}"), &format!("Enregistré : {s}"));
                self.fichier = Some(p);
                Travail::Fini(s)
            }
            Err(Echec::Annule) => Travail::Aucun,
            Err(e) => {
                let (en, fr) = match e {
                    Echec::Dossier => ("Can't write in this folder. Choose another one", "Impossible d'écrire dans ce dossier. Choisis-en un autre"),
                    Echec::Plein => ("The disk is full. Make some room, then try again", "Le disque est plein. Fais de la place, puis réessaie"),
                    Echec::Video if cfg!(windows) => ("This PC can't write videos. On Windows N, add the free Media Feature Pack", "Ce PC ne sait pas écrire de vidéos. Sur Windows N, ajoute le « Media Feature Pack », gratuit"),
                    Echec::Video => ("This Mac could not write the video", "Ce Mac n'a pas réussi à écrire la vidéo"),
                    _ => ("The export stopped. Try again", "L'export s'est arrêté. Réessaie"),
                };
                self.annonce(en, fr);
                Travail::Rate(self.dit(en, fr))
            }
        };
    }
}

impl Hote for App {
    fn commun(&self) -> Arc<Commun> { self.commun.clone() }
    fn app(&mut self) -> Option<&mut App> { Some(self) }

    fn fait(&mut self, f: Fait) {
        match f {
            Fait::Ecoute => self.ecoute(),
            Fait::Enregistre => self.enregistre(),
            Fait::Ouvre => sys::choisit_midi(self.etat.fr),
            Fait::Oublie => self.oublie(),
            Fait::Lieu(l, neuf) => {
                // avec un fichier ou une prise, l'arpège et le tempo sont les siens, pas ceux du lieu
                let libre = self.source.is_none();
                // une prise qui change de lieu apporte aussi les réglages de ses lieux : ils ne sont pas pour celui qu'on choisit
                let voyage = self.source.as_ref().is_some_and(|s| s.morceau.notes.iter().any(|n| matches!(n.1, Ev::Reglage(p, _) if p as usize == LIEU)));
                for (p, v) in self.commun.p.va(l, neuf, libre) {
                    if !libre && matches!(p, ARPEGE | TEMPO) { continue; }
                    if voyage || p == LIEU { self.commun.mains.fetch_or(1 << p, Relaxed); }
                    self.commun.regle(p, v);
                }
            }
            Fait::Exporte(f) => self.exporte(f),
            Fait::Annule => if let Some(e) = &self.export { e.annule(); },
            Fait::Dossier => if let Some(p) = &self.fichier { sys::montre_fichier(p); },
            Fait::Ailleurs => sys::choisit_dossier(self.etat.fr),
            Fait::Licences => licences(),
            Fait::Sortie(k) => { if let Some(s) = &self.son { s.choisit(k); } self.etat.sortie = k; }
            Fait::Langue(fr) => { self.etat.fr = fr; if let Some(s) = self.etat.sorties.first_mut() { *s = (if fr { "Celle de l'ordinateur" } else { "Computer default" }).into(); } }
            Fait::Apprend(_) if self.etat.midi.is_empty() && self.etat.pris.is_some() => self.annonce("Your keyboard is used by another app: close it first", "Un autre logiciel utilise ton clavier : ferme-le d'abord"),
            Fait::Apprend(_) if self.etat.midi.is_empty() => self.annonce("Plug in a MIDI keyboard first", "Branche d'abord un clavier MIDI"),
            Fait::Apprend(p) => { self.commun.apprend.store(p as u8, Relaxed); self.apprend = Some(p); self.annonce("Now turn a knob on your MIDI keyboard", "Maintenant, tourne un bouton de ton clavier MIDI"); }
            Fait::Renonce => if self.apprend.take().is_some() { self.commun.apprend.store(255, Relaxed); self.message = None; },
            f => {
                joue(&self.commun, f);
                // le tempo remis exactement à celui du morceau : le morceau reprend la main
                if let (Fait::Valeur(TEMPO, v), Some(s)) = (f, &self.source) && v == s.tempo { self.commun.mains.fetch_and(!(1 << TEMPO), Relaxed); }
            }
        }
    }

    fn fichier(&mut self, p: PathBuf) { self.ouvre(&p); }
    fn dossier(&mut self, p: PathBuf) { self.dossier = p; self.regarde = 0.0; }

    fn etat(&mut self, dt: f32, vus: &[Vu]) -> &Etat {
        for v in vus { if let Quoi::Entree(e) = v.quoi {
            if let Some(p) = &mut self.prise {
                if p.debut.is_none() {
                    if let Ev::Note { .. } = e { p.debut = Some(v.quand); p.evs = self.tenus.iter().flatten().map(|e| (v.quand, *e)).collect(); }
                    else if let Ev::Reglage(i, x) = e && let Some(d) = p.depart.get_mut(i as usize) { *d = x; }
                }
                // shortcut: une heure de jeu au plus, à écrire sur le disque si quelqu'un en veut davantage
                if p.debut.is_some() && p.evs.len() < 2_000_000 { p.evs.push((v.quand, e)); }
            }
            let k = match e { Ev::Pedale(_) => 0, Ev::Molette(_) => 1, Ev::Inflexion(_) => 2, Ev::Pression(_) => 3, Ev::Expression(_) => 4, Ev::Repos => { self.tenus = [None; 5]; continue; } Ev::Silence | Ev::Arrete => { self.tenus[0] = None; continue; } _ => continue };
            self.tenus[k] = Some(e);
        } }
        if let Some(p) = &mut self.prise {
            if p.debut.is_some() { p.duree += dt; }
            self.etat.prise = Some(p.duree);
        }
        if self.etat.joue {
            if self.commun.fini.load(Relaxed) > 0 { self.arrete(); }
            // le morceau suit le lieu et la tonalité qu'on choisit pendant l'écoute
            else if let Some(l) = self.joue && l != self.lieu() { let (m, _) = self.morceau(); self.commun.joue(Some(m)); self.joue = Some(self.lieu()); }
        }
        self.regarde_export();
        self.etat.source = self.source.as_ref().map(|s| s.nom.clone());
        self.etat.tempo = self.source.as_ref().map(|s| s.tempo);

        if let Some((_, t)) = &mut self.message { *t -= dt; if *t <= 0.0 { self.message = None; } }
        if let Some(p) = self.apprend {
            if self.commun.apprend.load(Relaxed) == 255 { self.apprend = None; self.annonce(&format!("This knob now moves {}", LISTE[p].en), &format!("Ce bouton bouge maintenant {}", LISTE[p].fr)); }
            else if self.message.is_none() { self.commun.apprend.store(255, Relaxed); self.apprend = None; }
        }
        self.etat.message = self.message.as_ref().map(|m| m.0.clone());
        self.etat.apprend = self.apprend.is_some();
        self.regarde -= dt;
        if self.regarde <= 0.0 {
            self.regarde = 0.5;
            // les deux derniers dossiers du chemin suffisent pour s'y retrouver
            let mut l: Vec<_> = self.dossier.components().filter(|c| *c != Component::RootDir).map(|c| a_lire(c.as_os_str())).collect();
            self.etat.dossier = l.split_off(l.len().saturating_sub(2)).join(std::path::MAIN_SEPARATOR_STR);
            if let Some(m) = &self.midi { let o = &m.oreille; (self.etat.midi, self.etat.clavier, self.etat.pris) = (o.noms(), o.clavier(), o.pris()); }
            if let Some(s) = &self.son { let l = s.sorties(); self.etat.sorties.truncate(1); self.etat.sorties.extend(l); self.etat.sortie = s.choix(); }
        }
        &self.etat
    }
}

/// Un nom de fichier, tel qu'on le lit.
fn a_lire(n: &OsStr) -> String { sys::recolle(&n.to_string_lossy()) }
/// Le Finder donne « Été » avec ses accents à part.
#[test]
fn accents_d_un_mac() { for n in ["E\u{301}te\u{301} a\u{300} l'e\u{301}tang", "Été à l'étang"] { assert_eq!(a_lire(n.as_ref()), "Été à l'étang"); } }

/// Le tout premier lancement : la clairière, avec ses réglages.
pub fn premier(commun: &Commun) { for (p, v) in commun.p.va(0, true, true) { commun.p.ecrit(p, v); } }

/// La langue choisie, sinon celle de l'ordinateur.
pub fn langue() -> bool { std::fs::read_to_string(memoire()).ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("langue=").map(|l| l == "fr"))).unwrap_or_else(sys::francais) }
pub fn retient_langue(fr: bool) {
    let f = memoire();
    let t: String = std::fs::read_to_string(&f).unwrap_or_default().lines().filter(|l| !l.starts_with("langue=")).map(|l| format!("{l}\n")).collect();
    if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
    let _ = std::fs::write(f, format!("{t}langue={}\n", if fr { "fr" } else { "en" }));
}
/// L'app est un seul fichier : elle porte ses licences et les ouvre dans le bloc-notes.
pub fn licences() {
    let f = memoire().with_file_name("Peace Melody - Licences.txt");
    if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
    if std::fs::write(&f, include_str!("../../installateur/Licences.txt")).is_ok() { sys::ouvre_fichier(&f); }
}
/// Réglages gardés d'une fois sur l'autre : langue, sortie du son, boutons liés, et le dernier paysage.
/// PM_ESSAI=dossier : un essai a ses réglages et ses sons à lui, jamais ceux de la personne.
pub fn memoire() -> PathBuf { std::env::var_os("PM_ESSAI").map_or_else(sys::dossier_reglages, PathBuf::from).join("Pure Art Maker").join("Peace Melody.txt") }

impl App {
    /// L'app telle qu'on l'a laissée, avec le son et les claviers.
    pub fn lance() -> App {
        let (commun, mut moteur) = Moteur::nouveau(48_000.0);
        let garde = std::fs::read_to_string(memoire()).unwrap_or_default();
        // l'installeur et le plugin n'y écrivent que la langue
        if !garde.starts_with("PEACE MELODY") { premier(&commun); }
        let (fr, sortie, dossier) = App::retrouve(&commun, &garde);
        moteur.cale();
        let mut app = App::nouvelle(commun.clone(), fr.unwrap_or_else(sys::francais));
        // un dossier qui n'existe plus (une clé USB enlevée) : on revient à celui du début
        if let Some(d) = dossier.filter(|d| d.is_dir()) { app.dossier = d; }
        app.son = Some(sys::Son::demarre(moteur, sortie));
        app.midi = Some(sys::Midi::demarre(commun));
        app
    }
    pub fn retrouve(commun: &Commun, texte: &str) -> (Option<bool>, String, Option<PathBuf>) {
        commun.p.charge(texte);
        // on ne rouvre jamais une app muette
        if commun.p.lit(VOLUME) < 0.2 { commun.p.ecrit(VOLUME, LISTE[VOLUME].defaut); }
        let liens: Vec<(usize, u8)> = texte.lines().filter_map(|l| l.strip_prefix("bouton=")?.split_once(' ')).filter_map(|(a, b)| Some((a.parse().ok().filter(|a| *a < 128)?, b.trim().parse().ok().filter(|b| reglable(*b as usize))?))).collect();
        // la 1.0 ne connaissait que les boutons des brins d'herbe : ceux de la branche gardent leur place
        let complet = texte.contains("\nattaque=");
        if !liens.is_empty() { for (cc, b) in commun.boutons.iter().enumerate() { if complet || (21..30).contains(&cc) { b.store(255, Relaxed); } } for (cc, p) in liens { commun.boutons[cc].store(p, Relaxed); } }
        let cherche = |c: &str| texte.lines().find_map(|l| l.strip_prefix(c)).map(|s| s.trim().to_string());
        (cherche("langue=").map(|l| l == "fr"), cherche("sortie=").unwrap_or_default(), cherche("dossier=").map(PathBuf::from))
    }
    /// La fenêtre se ferme : on garde les réglages, et un export pas fini ne laisse rien derrière lui.
    pub fn range(&mut self) {
        if let Some(e) = &self.export { e.annule(); for _ in 0..200 { if e.fini().is_some() { break; } std::thread::sleep(std::time::Duration::from_millis(10)); } }
        self.oublie();
        let f = memoire();
        if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
        let sortie = self.son.as_ref().map(|s| s.identifiant()).unwrap_or_default();
        let liens: String = self.commun.boutons.iter().enumerate().filter_map(|(cc, p)| { let p = p.load(Relaxed); (p != 255).then(|| format!("bouton={cc} {p}\n")) }).collect();
        let _ = std::fs::write(f, format!("{}langue={}\nsortie={sortie}\ndossier={}\n{liens}", self.commun.p.sauve(), if self.etat.fr { "fr" } else { "en" }, self.dossier.display()));
    }
}

#[test]
fn boutons_de_la_1_0() {
    let boutons = |t: &str| { let (c, ..) = Commun::nouveau(48_000.0); App::retrouve(&c, t); [21, 22, 73, 74].map(|cc: usize| c.boutons[cc].load(Relaxed) as usize) };
    assert_eq!(boutons("PEACE MELODY 1\nbouton=21 7\nbouton=74 6\n"), [EAU, 255, ATTAQUE, VENT]);
    assert_eq!(boutons("PEACE MELODY 1\nattaque=0.5\nbouton=21 7\n"), [EAU, 255, 255, 255]);
}

#[test]
fn prise_en_temps() {
    let depart = std::array::from_fn(|i| if i == TEMPO { tempo(60.0) } else { 0.5 });
    let note = Ev::Note { touche: 60, vel: 0.8, canal: 0, id: -1 };
    let evs = vec![(1000, note), (49_000, Ev::Reglage(LUMIERE as u8, 0.9)), (49_000, Ev::Reglage(VOLUME as u8, 0.1)), (49_000, Ev::Reglage(TEMPO as u8, tempo(180.0))), (97_000, note)];
    let m = Prise { debut: Some(1000), depart, evs, duree: 5.0 }.morceau(48_000.0).unwrap();
    // une seconde à 60, puis une seconde à 180 : quatre temps. Le volume n'y est pas, et le lieu, qui n'a pas bougé, non plus
    assert_eq!(m.notes[..2].iter().map(|n| n.1).collect::<Vec<_>>(), [Ev::Reglage(LUMIERE as u8, 0.5), Ev::Reglage(TEMPO as u8, tempo(60.0))]);
    let t: Vec<f64> = m.notes[2..].iter().map(|n| (n.0 * 100.0).round() / 100.0).collect();
    assert_eq!(t, [0.12, 1.12, 1.12, 4.12]);
    // la dernière note est encore tenue à l'arrêt, trois secondes plus tard : neuf temps de plus
    assert_eq!((m.duree * 100.0).round(), 1312.0);
}

/// Une prise qui change de lieu ne touche plus à celui qu'on choisit ensuite. Une prise sans voyage y garde ses gestes.
#[test]
fn prise_et_lieu_choisi() {
    for (voyage, attendu) in [(true, 1), (false, 0)] {
        let mut a = App::nouvelle(Moteur::nouveau(48_000.0).0, false);
        let mut notes = vec![(0.0, Ev::Reglage(ATTAQUE as u8, 0.9)), (0.0, Ev::Note { touche: 60, vel: 0.8, canal: 0, id: -1 })];
        if voyage { notes.insert(0, (0.0, Ev::Reglage(LIEU as u8, valeur(LIEU, 5)))); }
        a.prend("".into(), "".into(), Morceau { notes, duree: 1.0, boucle: false, brut: true }, 0.5);
        a.fait(Fait::Lieu(3, false));
        let mains = a.commun.mains.load(Relaxed);
        assert_eq!((mains >> LIEU & 1, mains >> ATTAQUE & 1, a.commun.p.cran(LIEU)), (1, attendu, 3));
    }
}

/// La pédale et la molette posées avant la première note font partie de la prise.
#[test]
fn prise_avec_sa_pedale() {
    let mut a = App::nouvelle(Moteur::nouveau(48_000.0).0, false);
    let vu = |quand, e| Vu { quand, quoi: Quoi::Entree(e) };
    let note = Ev::Note { touche: 60, vel: 0.8, canal: 0, id: -1 };
    a.etat(0.01, &[vu(1, Ev::Molette(0.4)), vu(2, Ev::Pedale(true))]);
    a.fait(Fait::Enregistre);
    a.etat(0.01, &[vu(5, Ev::Expression(0.7)), vu(9, note)]);
    assert_eq!(a.prise.unwrap().evs, [(9, Ev::Pedale(true)), (9, Ev::Molette(0.4)), (9, Ev::Expression(0.7)), (9, note)]);
}
