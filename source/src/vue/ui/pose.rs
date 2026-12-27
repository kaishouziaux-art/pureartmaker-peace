//! L'installeur, dans la forêt : une goutte grimpe sur son brin d'herbe, le soleil se lève, le plugin et l'app sont là.
use super::*;

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Etape { #[default] Attend, Demande, Pousse, Fini, Refus, Rate, /** Rien à retirer. */ Absent }

/// Où en est l'installeur.
#[derive(Clone, PartialEq, Default)]
pub struct Pose {
    pub etape: Etape,
    /// On retire le plugin, au lieu de l'installer.
    pub retire: bool,
    /// Déjà sur l'ordinateur : cette version-ci (vrai), ou une autre.
    pub deja: Option<bool>,
    /// Il y a quelque chose à retirer, même abîmé.
    pub reste: bool,
    /// Une autre version vient d'être remplacée : un logiciel ouvert joue encore l'ancienne.
    pub maj: bool,
    /// Ce fichier porte de quoi installer. Sinon il ne sait que retirer.
    pub plein: bool,
    /// Place de la goutte : 0, c'est la nuit et rien n'est fait ; 1, il fait jour et tout est posé.
    pub v: f32,
    /// FL Studio, Ableton Live, les autres.
    pub logiciel: usize,
    /// Ce qui a raté, en anglais et en français.
    pub rate: [&'static str; 2],
}

/// Ce qui est écrit à un moment donné.
#[derive(Clone, PartialEq, Default)]
pub(super) struct Page { titre: &'static str, lignes: Vec<&'static str>, /** Les lignes sont des étapes, pour le logiciel choisi. */ etapes: bool, /** En petit, sous les étapes. */ note: &'static str, bouton: &'static str, sous: &'static str, lien: Option<(Fait, &'static str)>, fin: bool }

const LOGICIELS: [(&str, &str); 3] = [("FL Studio", "FL Studio"), ("Ableton Live", "Ableton Live"), ("Others", "Les autres")];

fn etapes(logiciel: usize, fr: bool, maj: bool) -> Vec<&'static str> {
    let rouvre = match (logiciel, fr) {
        (0, false) => Some("Close FL Studio if it is open, then open it again"),
        (0, true) => Some("Ferme FL Studio s'il est ouvert, puis rouvre-le"),
        (1, false) => Some("Close Live if it is open, then open it again"),
        (1, true) => Some("Ferme Live s'il est ouvert, puis rouvre-le"),
        _ => None,
    };
    let suite = match (logiciel, fr) {
        (0, false) => vec!["Open the Options menu, then Manage plugins", "Click Find installed plugins, at the top left", "Click the star next to Peace Melody", "It is now under the + of the Channel Rack"],
        (0, true) => vec!["Ouvre le menu Options, puis Manage plugins", "Clique sur Find installed plugins, en haut à gauche", "Clique sur l'étoile à côté de Peace Melody", "Il est maintenant dans le + du Channel Rack"],
        (1, false) => vec!["Open the settings of Live, then Plug-Ins", "Turn on the VST3 system folders, then rescan", "Drop Peace Melody on a MIDI track"],
        (1, true) => vec!["Ouvre les réglages de Live, puis Plug-ins", "Active les dossiers système VST3, puis relance la recherche", "Glisse Peace Melody sur une piste MIDI"],
        (_, false) => vec!["Close your music software, then open it again", "If it asks, let it look for new VST3 plugins", "Add Peace Melody to an instrument track"],
        (_, true) => vec!["Ferme ton logiciel de musique, puis rouvre-le", "S'il demande, laisse-le chercher les plugins VST3", "Ajoute Peace Melody sur une piste d'instrument"],
    };
    rouvre.filter(|_| maj).into_iter().chain(suite).collect()
}

fn page(i: &Pose, fr: bool) -> Page {
    let d = |en: &'static str, f: &'static str| if fr { f } else { en };
    let demande = if cfg!(windows) { d("Windows will ask for your permission", "Windows te demandera ton accord") } else { d("Your Mac will ask for your password", "Ton Mac te demandera ton mot de passe") };
    let bouton = match (i.retire, i.deja) { (true, _) => d("Remove", "Retirer"), (_, None) => d("Install", "Installer"), (_, Some(false)) => d("Update", "Mettre à jour"), _ => d("Install again", "Réinstaller") };
    let vide = Page::default();
    // un plugin refusé une fois reste caché tant qu'on ne demande pas à FL Studio de le regarder encore
    let note = if i.logiciel == 0 { d("Not there? Tick Rescan plugins with errors, then search again.", "Pas là ? Coche Rescan plugins with errors, puis recherche encore.") } else { "" };
    match (i.etape, i.retire) {
        (Etape::Attend, false) => {
            let (titre, lignes) = match i.deja {
                None => (d("The forest is asleep. Wake it up.", "La forêt dort. Réveille-la."), vec![d("A synth that grows in the forest: 8 places, 56 sounds.", "Un synthé qui pousse dans la forêt : 8 lieux, 56 sons."), d("The plugin, for FL Studio, Ableton Live and the others,", "Le plugin, pour FL Studio, Ableton Live et les autres,"), d("and the app, to play without any of them.", "et l'app, pour jouer sans logiciel de musique.")]),
                Some(false) => (d(concat!("Version ", env!("CARGO_PKG_VERSION"), " is ready."), concat!("La version ", env!("CARGO_PKG_VERSION"), " est prête.")), vec![d("It replaces the one on your computer.", "Elle remplace celle de ton ordinateur."), d("Your projects and your settings stay as they are.", "Tes projets et tes réglages ne changent pas.")]),
                _ => (d("Peace Melody is already installed.", "Peace Melody est déjà installé."), etapes(i.logiciel, fr, i.maj)),
            };
            let la = i.deja == Some(true);
            Page { titre, lignes, etapes: la, note: if la { note } else { "" }, bouton, sous: demande, lien: i.reste.then_some((Fait::Retire(true), d("Remove Peace Melody", "Retirer Peace Melody"))), fin: false }
        }
        (Etape::Attend, true) => Page { titre: d("Remove Peace Melody?", "Retirer Peace Melody ?"), lignes: vec![d("Your projects and your songs are not touched.", "Tes projets et tes morceaux ne sont pas touchés.")], bouton, sous: demande, lien: i.plein.then_some((Fait::Retire(false), d("Keep it", "Le garder"))), ..vide },
        (Etape::Demande, _) => Page { titre: if cfg!(windows) { d("Windows asks for your permission.", "Windows te demande ton accord.") } else { d("Your Mac asks for your permission.", "Ton Mac te demande ton accord.") }, lignes: vec![if cfg!(windows) { d("Answer Yes.", "Réponds Oui.") } else { d("Type your password, or use your fingerprint.", "Tape ton mot de passe, ou pose ton doigt.") }], ..vide },
        (Etape::Pousse, false) => Page { titre: d("The forest is waking up.", "La forêt se réveille."), ..vide },
        (Etape::Pousse, true) => Page { titre: d("The forest falls asleep.", "La forêt s'endort."), ..vide },
        (Etape::Fini, false) => Page { titre: d("It's installed. What comes next:", "C'est installé. Et maintenant :"), lignes: etapes(i.logiciel, fr, i.maj), etapes: true, note, lien: Some((Fait::Lance, d("Or open the app now, on its own", "Ou ouvre l'app maintenant, toute seule"))), fin: true, ..vide },
        (Etape::Fini, true) => Page { titre: d("Peace Melody is gone.", "Peace Melody est retiré."), lignes: vec![d("Your projects, your songs and your settings are still there.", "Tes projets, tes morceaux et tes réglages sont toujours là.")], fin: true, ..vide },
        (Etape::Absent, _) => Page { titre: d("Peace Melody is not installed.", "Peace Melody n'est pas installé."), lignes: vec![d("There is nothing to remove.", "Il n'y a rien à retirer.")], fin: true, ..vide },
        (Etape::Refus, _) => Page { titre: d("Nothing was changed.", "Rien n'a été changé."), lignes: vec![if cfg!(windows) { d("Windows needs your permission: try again and answer Yes.", "Windows a besoin de ton accord : réessaie et réponds Oui.") } else { d("Your Mac needs your permission: try again.", "Ton Mac a besoin de ton accord : réessaie.") }], bouton, fin: true, ..vide },
        (Etape::Rate, _) => Page { titre: d("It did not work.", "Ça n'a pas marché."), lignes: d(i.rate[0], i.rate[1]).lines().collect(), bouton: d("Try again", "Réessayer"), fin: true, ..vide },
    }
}

#[test]
fn les_pages_tiennent() {
    use crate::{pose::Rate, vue::texte::lisible};
    let rates = [Rate::Refus, Rate::Place, Rate::Abime, Rate::Ouvert, Rate::Autre].map(Rate::mots);
    for etape in [Etape::Attend, Etape::Demande, Etape::Pousse, Etape::Fini, Etape::Refus, Etape::Rate, Etape::Absent] {
        for (retire, fr, deja, logiciel, maj, rate) in (0..72).map(|k| (k % 2 == 1, k / 2 % 2 == 1, [None, Some(false), Some(true)][k / 4 % 3], k / 12 % 3, k >= 36, rates[k % 5])) {
            let i = Pose { etape, retire, deja, reste: true, maj, plein: true, v: 0.0, logiciel, rate };
            let p = page(&i, fr);
            // à gauche du grand brin, et du soleil
            assert!(largeur(Police::Titre, 46.0, p.titre) < 640.0, "{}", p.titre);
            for l in &p.lignes { assert!(largeur(Police::Texte, 28.0, l) + if p.etapes { 36.0 } else { 0.0 } < 650.0, "{l}"); }
            assert!(largeur(Police::Texte, 23.0, p.note) < 650.0, "{}", p.note);
            for s in p.lignes.iter().chain([&p.titre, &p.bouton, &p.sous, &p.note]).filter(|s| !s.is_empty()) { assert!(lisible(s), "{s}"); }
        }
    }
}

impl Ui {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn installeur(&mut self, p: &mut Pinceau, scene: &mut Scene, i: &Pose, fr: bool, vl: f32, vh: f32, dt: f32) {
        let dit = |en: &'static str, f: &'static str| if fr { f } else { en };
        // une page s'efface, puis la suivante arrive ligne après ligne
        let veut = page(i, fr);
        if veut == self.page { self.page_vu = (self.page_vu + dt / 1.2).min(1.0); } else { self.page_vu -= dt / 0.22; if self.page_vu <= 0.0 { (self.page, self.page_vu) = (veut, 0.0); } }
        let (page, vu) = (self.page.clone(), self.page_vu);
        let doux = |x: f32| { let x = x.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
        let arrive = |k: f32| doux(vu * 2.4 - 0.20 * k);
        // elle tremble quand elle bouge, comme celles du plugin
        self.tremble_pose = (self.tremble_pose * (-dt / 0.5).exp()).max(((i.v - self.v_pose).abs() / dt.max(1e-3) * 1.6).min(1.0));
        self.v_pose = i.v;
        // la goutte touche le soleil : l'image s'éblouit une seconde
        let fini = i.etape == Etape::Fini && !i.retire;
        if fini && !self.fini { scene.flash = 0.62; }
        self.fini = fini;
        (scene.ombre, scene.bas) = ([0.60, 0.0, 0.30, 0.90], -9.0);

        // l'herbe du premier plan, et le grand brin dont la pointe touche le soleil
        let bouge = vent(scene, self.temps);
        let (sx, sy) = (scene.u[7][3] * vl, scene.u[8][3] * vh);
        let (base, courbe) = (vh + 34.0, 150.0 + 0.5 * bouge(0.4));
        let (x, haut) = (sx - 150.0, base - sy);
        p.forme(1.0, [vl * 0.5, vh + 10.0, vl * 0.6, 70.0], 0.0, [0.0, 0.02, 0.0, 0.50], [40.0 * p.e, 0.0, 60.0 * p.e, 0.0], [0.0; 4]);
        let jour = Some(1.5 * i.v - 0.35);
        p.herbe(-40.0, vl + 80.0, vh + 22.0, 150, 190.0, &bouge, 1.0, jour);
        let z = Zone::Fait(Fait::Installe);
        let c = if page.bouton.is_empty() { 0.0 } else { self.chaud(z) };
        let q = 0.25 + 0.72 * i.v;
        p.brin(x, base, haut, 0.0, courbe, 15.0, q, 0.5 * c, 1.0);
        p.herbe(-40.0, vl + 80.0, vh + 40.0, 90, 120.0, &bouge, 1.0, jour);
        let (gx, gy) = (x + courbe * q * q + (q * 5.0 + x * 1.7).sin() * 15.0 * 0.25, base - q * haut);
        // elle respire tant qu'elle attend qu'on la touche, et tremble pendant que l'ordinateur demande
        let attend = matches!(i.etape, Etape::Attend | Etape::Refus | Etape::Rate) as u8 as f32;
        let souffle = attend * (0.5 + 0.5 * (self.temps * 2.2).sin());
        let lueur = 0.34 + 0.16 * souffle + 0.25 * c + 0.5 * i.v;
        p.forme(8.0, [gx, gy, 190.0, 190.0], 0.0, [0.95, 1.0, 0.62, lueur * 0.42], [0.0; 4], [0.0; 4]);
        p.goutte(gx, gy, 42.0 + 2.0 * souffle + 5.0 * c, 0.35 * attend + 0.65 * c, if i.etape == Etape::Demande { 0.8 } else { self.tremble_pose }, 1.0);

        // le bouton est la goutte, et les mots à côté d'elle
        if !page.bouton.is_empty() {
            let a = arrive(2.0);
            // en plein soleil, une encre sombre se lit mieux qu'une claire
            let soleil = i.v > 0.75;
            let mut ecrit = |f, t: f32, x: f32, y: f32, a: f32, s: &str| if soleil { p.lettres.ecrit(&mut *p.gpu, &mut p.f, f, t * p.e, x * p.e, y * p.e, Cale::Gauche, [0.05, 0.09, 0.02, a], s) / p.e } else { p.texte(f, t, x, y, Cale::Gauche, voile(CLAIR, a), s) };
            let lg = ecrit(Police::Titre, 78.0, gx + 74.0 + 8.0 * c, gy + 18.0, a * (0.92 + 0.08 * c), page.bouton);
            let lg = lg.max(ecrit(Police::Texte, 23.0, gx + 78.0, gy + 58.0, a * if soleil { 0.95 } else { 0.80 }, page.sous));
            self.zone(z, [gx - 90.0, gy - 80.0, gx + 110.0 + lg, gy + 80.0]);
        }

        // à gauche : le nom, puis ce qu'il y a à savoir
        let (g, y) = (96.0, vh * 0.5 - 250.0);
        p.texte(Police::Marque, 112.0, g - 4.0, y, Cale::Gauche, voile(CLAIR, doux(self.temps * 1.4)), "Peace Melody");
        p.texte(Police::Titre, 46.0, g, y + 92.0, Cale::Gauche, voile(CLAIR, arrive(0.0)), page.titre);
        let mut y = y + 150.0;
        if page.etapes {
            let mut x = g;
            for (k, n) in LOGICIELS.iter().enumerate() {
                let z = Zone::Fait(Fait::Logiciel(k));
                let (oui, c) = (k == i.logiciel, self.chaud(z));
                let lg = p.texte(Police::Titre, 34.0, x, y, Cale::Gauche, voile(if oui { VERT } else { CLAIR }, arrive(1.0) * if oui { 1.0 } else { 0.72 + 0.28 * c }), dit(n.0, n.1));
                if oui { p.brin(x - 3.0, y + 12.0, lg + 8.0, std::f32::consts::FRAC_PI_2, -4.0, 2.3, 1.0, 0.0, arrive(1.0)); }
                self.zone(z, [x - 12.0, y - 34.0, x + lg + 12.0, y + 18.0]);
                x += lg + 40.0;
            }
            y += 64.0;
        }
        for (k, s) in page.lignes.iter().enumerate() {
            let a = arrive(2.0 + k as f32);
            let x = if page.etapes { p.texte(Police::Titre, 34.0, g, y, Cale::Gauche, voile(VERT, a), &(k + 1).to_string()); g + 36.0 } else { g };
            p.texte(Police::Texte, 28.0, x, y, Cale::Gauche, voile(CLAIR, a * 0.95), s);
            y += if page.etapes { 48.0 } else { 40.0 };
        }
        p.texte(Police::Texte, 23.0, g, y + 6.0, Cale::Gauche, voile(CLAIR, arrive(2.0 + page.lignes.len() as f32) * 0.80), page.note);

        // en bas, en haut : le reste, en petit
        let mut petit = |ui: &mut Ui, f: Fait, x: f32, y: f32, cale: Cale, t: f32, a: f32, s: &str| {
            let z = Zone::Fait(f);
            let lg = p.texte(Police::Titre, t, x, y, cale, voile(CLAIR, a * (0.80 + 0.20 * ui.chaud(z))), s);
            let x = match cale { Cale::Gauche => x, Cale::Centre => x - lg * 0.5, Cale::Droite => x - lg };
            if a > 0.5 { ui.zone(z, [x - 16.0, y - t - 6.0, x + lg + 16.0, y + 16.0]); }
        };
        if let Some((f, s)) = page.lien { petit(self, f, g, vh - 96.0, Cale::Gauche, if page.fin { 36.0 } else { 28.0 }, arrive(3.0), s); }
        if page.fin { petit(self, Fait::Quitte, vl - 60.0, vh - 58.0, Cale::Droite, 40.0, arrive(5.0), dit("Close", "Fermer")); }
        petit(self, Fait::Langue(!fr), vl - 60.0, 74.0, Cale::Droite, 26.0, 1.0, dit("Français", "English"));
        petit(self, Fait::Licences, vl - 200.0, 74.0, Cale::Droite, 26.0, 1.0, dit("Licenses", "Licences"));
        p.texte(Police::Texte, 20.0, g, vh - 52.0, Cale::Gauche, voile(CLAIR, 0.75), concat!("Version ", env!("CARGO_PKG_VERSION"), ", Pure Art Maker"));
    }
}
