//! L'app : écouter, enregistrer, ouvrir un fichier MIDI, exporter.
pub mod export;
pub mod scenario;

use crate::boucle::{Hote, joue};
use crate::midi;
use crate::params::*;
use crate::son::{Commun, Ev, Morceau, Moteur, Quoi, Vu, morceau};
use crate::sys;
use crate::vue::ui::{Etat, Fait, Format, Travail, Ui};
use export::{Commande, Suivi};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

/// Un enregistrement en train de se faire. Les moments sont ceux du son, à l'échantillon près.
struct Prise { debut: Option<u64>, depart: Vec<Ev>, evs: Vec<(u64, Ev)>, duree: f32 }

struct Source { nom: String, morceau: Arc<Morceau> }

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
            prise: None, source: None, joue: None, export: None, fichier: None, message: None, apprend: None, son: None, midi: None, dossier: sys::dossier_videos().join("Peace Melody"), regarde: 0.0,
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
            // l'enregistrement retient tous les réglages : il pourra rejouer à l'identique
            let depart = (0..INFLEXION).map(|i| Ev::Reglage(i as u8, self.commun.p.lit(i))).collect();
            self.prise = Some(Prise { debut: None, depart, evs: Vec::new(), duree: 0.0 });
            self.annonce("Recording: play something", "Ça enregistre : joue quelque chose");
            return;
        };
        self.etat.prise = None;
        let Some(debut) = p.debut else { self.annonce("Nothing was played", "Rien n'a été joué"); return; };
        let sr = f32::from_bits(self.commun.sr.load(Relaxed)) as f64;
        let mut notes: Vec<(f64, Ev)> = p.depart.into_iter().map(|e| (0.0, e)).collect();
        notes.extend(p.evs.iter().map(|(q, e)| (q.saturating_sub(debut) as f64 / sr + 0.12, *e)));
        let duree = notes.last().map_or(0.0, |n| n.0) + 0.3;
        notes.push((duree - 0.01, Ev::Silence));
        let s = duree as u32;
        self.source = Some(Source { nom: self.dit(&format!("Your take {}:{:02}", s / 60, s % 60), &format!("Ta prise {}:{:02}", s / 60, s % 60)), morceau: Arc::new(Morceau { notes, duree, boucle: false, secondes: true, brut: true }) });
        self.annonce("Got it. Press Listen to hear it, or Export", "C'est enregistré. Appuie sur Écouter, ou sur Exporter");
    }

    fn ouvre(&mut self, p: &Path) {
        let nom = p.file_stem().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        // un fichier MIDI pèse quelques kilo-octets : au-delà de 32 Mo, ce n'en est pas un
        let lu = std::fs::metadata(p).ok().filter(|m| m.len() < 32 << 20).and_then(|_| std::fs::read(p).ok()).and_then(|d| midi::lit(&d));
        let Some((m, bpm)) = lu else { self.annonce("This is not a MIDI file with notes", "Ce n'est pas un fichier MIDI avec des notes"); return; };
        self.arrete();
        self.prise = None;
        self.etat.prise = None;
        joue(&self.commun, Fait::Valeur(TEMPO, tempo(bpm)));
        self.source = Some(Source { nom: if nom.chars().count() > 28 { nom.chars().take(27).chain(['…']).collect() } else { nom }, morceau: Arc::new(m) });
        self.ecoute();
    }

    fn exporte(&mut self, format: Format) {
        if self.export.is_some() { return; }
        self.arrete();
        let (m, du_lieu) = self.morceau();
        let m = Morceau { notes: m.notes.clone(), duree: m.duree, boucle: false, secondes: m.secondes, brut: m.brut };
        let lieu = texte(LIEU, self.commun.p.lit(LIEU), self.etat.fr);
        let nom = match &self.source { Some(s) if !du_lieu && !m.brut => format!("{} - {lieu}", s.nom), _ => lieu };
        self.export = Some(export::lance(Commande { morceau: m, reglages: self.commun.p.sauve(), format, dossier: self.dossier.clone(), nom }));
        self.etat.travail = Travail::EnCours(0.0);
    }
    pub fn exporte_encore(&self) -> bool { self.export.is_some() }
    pub fn regarde_export(&mut self) {
        let Some(e) = &self.export else { return };
        let Some(r) = e.fini() else { self.etat.travail = Travail::EnCours(e.progres()); return };
        self.export = None;
        self.etat.travail = match r {
            Ok(p) => { let s = p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()); self.fichier = Some(p); Travail::Fini(s) }
            Err(m) if m.is_empty() => Travail::Aucun,
            Err(m) => Travail::Rate(format!("{} ({m})", self.dit("The export did not work", "L'export n'a pas marché"))),
        };
    }
}

impl Hote for App {
    fn commun(&self) -> Arc<Commun> { self.commun.clone() }

    fn fait(&mut self, f: Fait) {
        match f {
            Fait::Ecoute => self.ecoute(),
            Fait::Enregistre => self.enregistre(),
            Fait::Ouvre => sys::choisit_midi(self.etat.fr),
            Fait::Oublie => { self.arrete(); self.source = None; }
            Fait::Exporte(f) => self.exporte(f),
            Fait::Annule => if let Some(e) = &self.export { e.annule(); },
            Fait::Dossier => if let Some(p) = &self.fichier { sys::montre_fichier(p); },
            Fait::Licences => licences(),
            Fait::Sortie(k) => { if let Some(s) = &self.son { s.choisit(k); } self.etat.sortie = k; }
            Fait::Langue(fr) => { self.etat.fr = fr; if let Some(s) = self.etat.sorties.first_mut() { *s = (if fr { "Celle de l'ordinateur" } else { "Computer default" }).into(); } }
            Fait::Apprend(p) => { self.commun.apprend.store(p as u8, Relaxed); self.apprend = Some(p); self.annonce("Now turn a knob on your MIDI keyboard", "Maintenant, tourne un bouton de ton clavier MIDI"); }
            f => joue(&self.commun, f),
        }
    }

    fn fichier(&mut self, p: PathBuf) { self.ouvre(&p); }

    fn etat(&mut self, dt: f32, vus: &[Vu]) -> &Etat {
        if let Some(p) = &mut self.prise {
            for v in vus { if let Quoi::Entree(e) = v.quoi {
                if p.debut.is_none() {
                    if let Ev::Note { .. } = e { p.debut = Some(v.quand); } else if let Ev::Reglage(i, x) = e { p.depart[(i as usize).min(INFLEXION - 1)] = Ev::Reglage(i, x); continue; }
                }
                // shortcut: une heure de jeu au plus, à écrire sur le disque si quelqu'un en veut davantage
                if p.debut.is_some() && p.evs.len() < 2_000_000 { p.evs.push((v.quand, e)); }
            } }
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

        if let Some((_, t)) = &mut self.message { *t -= dt; if *t <= 0.0 { self.message = None; } }
        if let Some(p) = self.apprend {
            if self.commun.apprend.load(Relaxed) == 255 { self.apprend = None; self.annonce(&format!("This knob now moves {}", LISTE[p].en), &format!("Ce bouton bouge maintenant {}", LISTE[p].fr)); }
            else if self.message.is_none() { self.commun.apprend.store(255, Relaxed); self.apprend = None; }
        }
        self.etat.message = self.message.as_ref().map(|m| m.0.clone());
        self.regarde -= dt;
        if self.regarde <= 0.0 {
            self.regarde = 0.5;
            if let Some(m) = &self.midi { self.etat.midi = m.noms(); self.etat.clavier = m.clavier(); }
            if let Some(s) = &self.son { let l = s.sorties(); self.etat.sorties.truncate(1); self.etat.sorties.extend(l); self.etat.sortie = s.choix(); }
        }
        &self.etat
    }
}

/// Le tout premier lancement : la clairière, avec ses réglages.
pub fn premier(commun: &Commun) { for f in Ui::va(0) { if let Fait::Valeur(p, v) = f { commun.p.ecrit(p, v); } } }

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
pub fn memoire() -> PathBuf { sys::dossier_reglages().join("Pure Art Maker").join("Peace Melody.txt") }

impl App {
    /// L'app telle qu'on l'a laissée, avec le son et les claviers.
    pub fn lance() -> App {
        let (commun, mut moteur) = Moteur::nouveau(48_000.0);
        let garde = std::fs::read_to_string(memoire()).unwrap_or_default();
        if garde.is_empty() { premier(&commun); }
        let (fr, sortie) = App::retrouve(&commun, &garde);
        moteur.cale();
        let mut app = App::nouvelle(commun.clone(), fr.unwrap_or_else(sys::francais));
        app.son = Some(sys::Son::demarre(moteur, sortie));
        app.midi = Some(sys::Midi::demarre(commun));
        app
    }
    pub fn retrouve(commun: &Commun, texte: &str) -> (Option<bool>, String) {
        commun.p.charge(texte);
        // on ne rouvre jamais une app muette
        if commun.p.lit(VOLUME) < 0.2 { commun.p.ecrit(VOLUME, LISTE[VOLUME].defaut); }
        let liens: Vec<(usize, u8)> = texte.lines().filter_map(|l| l.strip_prefix("bouton=")?.split_once(' ')).filter_map(|(a, b)| Some((a.parse().ok().filter(|a| *a < 128)?, b.trim().parse().ok().filter(|b| (*b as usize) < INFLEXION)?))).collect();
        if !liens.is_empty() { for b in &commun.boutons { b.store(255, Relaxed); } for (cc, p) in liens { commun.boutons[cc].store(p, Relaxed); } }
        let cherche = |c: &str| texte.lines().find_map(|l| l.strip_prefix(c)).map(|s| s.trim().to_string());
        (cherche("langue=").map(|l| l == "fr"), cherche("sortie=").unwrap_or_default())
    }
    /// La fenêtre se ferme : on garde les réglages, et un export pas fini ne laisse rien derrière lui.
    pub fn range(&self) {
        if let Some(e) = &self.export { e.annule(); for _ in 0..200 { if e.fini().is_some() { break; } std::thread::sleep(std::time::Duration::from_millis(10)); } }
        let f = memoire();
        if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
        let sortie = self.son.as_ref().map(|s| s.identifiant()).unwrap_or_default();
        let liens: String = self.commun.boutons.iter().enumerate().filter_map(|(cc, p)| { let p = p.load(Relaxed); (p != 255).then(|| format!("bouton={cc} {p}\n")) }).collect();
        let _ = std::fs::write(f, format!("{}langue={}\nsortie={sortie}\n{liens}", self.commun.p.sauve(), if self.etat.fr { "fr" } else { "en" }));
    }
}
