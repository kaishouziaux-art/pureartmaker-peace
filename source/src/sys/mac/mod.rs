//! Tout ce qui est propre au Mac. Les mêmes fonctions que sur Windows, sous les mêmes noms.
mod fenetre;
mod film;
mod midi;
pub mod pose;
pub(crate) mod son;
pub use fenetre::Fenetre;
pub use film::Film;
pub use midi::Midi;

use crate::app::{App, langue};
use crate::boucle::{Boucle, Entree, Hote};
use crate::vue::gpu::Gpu;
use crate::vue::metal::Metal;
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::autoreleasepool;
use objc2::runtime::Sel;
use objc2::{MainThreadMarker, MainThreadOnly, msg_send, sel};
use objc2_app_kit::*;
use objc2_core_foundation::{CFData, CFRetained, CFString, CFType};
use objc2_foundation::*;
use std::cell::RefCell;
use std::ffi::{CStr, c_void};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;

/// Le genre de fenêtre qu'un hôte VST3 nous donne.
pub const GENRE_FENETRE: &CStr = c"NSView";

/// Place des touches de piano sur un clavier de Mac, quel que soit son alphabet : do, do dièse, ré…
pub const PIANO: [u16; 17] = [0, 13, 1, 14, 2, 3, 17, 5, 16, 4, 32, 38, 40, 31, 37, 35, 41];

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: *const CFString;
    fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> *mut CFType;
    fn TISGetInputSourceProperty(clavier: *const CFType, quoi: *const CFString) -> *const CFData;
    fn UCKeyTranslate(plan: *const c_void, touche: u16, geste: u16, avec: u32, genre: u32, options: u32, morte: *mut u32, max: usize, n: *mut usize, o: *mut u16) -> i32;
    fn LMGetKbdType() -> u8;
}

/// Ce qui est écrit sur ces touches. À demander depuis le fil principal.
pub fn lettres() -> Vec<char> {
    unsafe {
        let clavier = NonNull::new(TISCopyCurrentASCIICapableKeyboardLayoutInputSource()).map(|c| CFRetained::from_raw(c));
        let plan = clavier.as_ref().and_then(|c| TISGetInputSourceProperty(&**c, kTISPropertyUnicodeKeyLayoutData).as_ref());
        PIANO.iter().map(|t| {
            let (mut morte, mut n, mut o) = (0, 0, [0u16; 4]);
            // 3 : ce que la touche affiche ; 1 : sans attendre une deuxième touche pour les accents
            let e = plan.map(|p| UCKeyTranslate(p.byte_ptr() as _, *t, 3, 0, LMGetKbdType() as u32, 1, &mut morte, 4, &mut n, o.as_mut_ptr()));
            if e == Some(0) && n > 0 { char::from_u32(o[0] as u32) } else { None }.filter(|c| !c.is_control()).unwrap_or(' ').to_ascii_uppercase()
        }).collect()
    }
}

pub fn francais() -> bool { NSLocale::preferredLanguages().firstObject().is_some_and(|l| l.to_string().starts_with("fr")) }

/// Un Mac range les accents à part de leur lettre dans les noms de fichiers. Les recolle, sinon la police ne sait pas les écrire.
pub fn recolle(s: &str) -> String { autoreleasepool(|_| NSString::from_str(s).precomposedStringWithCanonicalMapping().to_string()) }

fn maison(d: &str) -> PathBuf { std::env::home_dir().unwrap_or_else(std::env::temp_dir).join(d) }
pub fn dossier_videos() -> PathBuf { maison("Movies") }
pub fn dossier_reglages() -> PathBuf { maison("Library/Application Support") }

pub fn montre_fichier(p: &Path) {
    let p = p.to_path_buf();
    std::thread::spawn(move || { let _ = std::process::Command::new("/usr/bin/open").arg("-R").arg(p).status(); });
}

pub fn ouvre_fichier(p: &Path) {
    let p = p.to_path_buf();
    std::thread::spawn(move || { let _ = std::process::Command::new("/usr/bin/open").arg(p).status(); });
}

thread_local! {
    /// La fenêtre de l'app. Elle ne vit que sur le fil principal.
    static FENETRE: RefCell<Option<Fenetre>> = const { RefCell::new(None) };
}
/// Fait quelque chose avec la fenêtre de l'app, depuis n'importe quel fil. Rien ne se passe dans un plugin.
fn avec_fenetre(f: impl FnOnce(&Fenetre, MainThreadMarker) + Send + 'static) {
    DispatchQueue::main().exec_async(move || if let Some(m) = MainThreadMarker::new() { FENETRE.with_borrow(|x| if let Some(x) = x { f(x, m) }) });
}

pub fn choisit_midi(_: bool) { choisit(false); }
pub fn choisit_dossier(_: bool) { choisit(true); }
/// La boîte « Ouvrir » du Mac : un fichier MIDI, ou un dossier.
fn choisit(dossier: bool) {
    avec_fenetre(move |f, m| {
        let Some(sur) = &f.fenetre else { return };
        let d = NSOpenPanel::openPanel(m);
        #[allow(deprecated)] // la nouvelle façon demande un paquet de plus, pour le même résultat
        if dossier { d.setCanChooseDirectories(true); d.setCanChooseFiles(false); d.setCanCreateDirectories(true); } else { d.setAllowedFileTypes(Some(&NSArray::from_slice(&[ns_string!("mid"), ns_string!("midi")]))); }
        let boite = d.clone();
        d.beginSheetModalForWindow_completionHandler(sur, &RcBlock::new(move |r: NSModalResponse| {
            if r == NSModalResponseOK && let Some(p) = boite.URL().and_then(|u| u.path()) { let p = PathBuf::from(p.to_string()); avec_fenetre(move |f, _| f.dit(if dossier { Entree::Dossier(p) } else { Entree::Fichier(p) })); }
        }));
    });
}

/// Une carte graphique sans fenêtre, pour exporter.
pub fn carte() -> Result<Box<dyn Gpu>, String> { Metal::nouveau(None).map(|g| Box::new(g) as Box<dyn Gpu>) }

/// `midi` : l'app ouvre des fichiers MIDI et exporte, l'installeur non.
fn menu(m: MainThreadMarker, a: &NSApplication, fr: bool, midi: bool) {
    let ligne = |en: &str, francais: &str, action: Sel, touche: &str| unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(m), &NSString::from_str(if fr { francais } else { en }), Some(action), &NSString::from_str(touche)) };
    let plein = ligne("Enter Full Screen", "Plein écran", sel!(toggleFullScreen:), "f");
    plein.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Control);
    let barre = NSMenu::new(m);
    let mut fichier = vec![ligne("Close", "Fermer", sel!(performClose:), "w")];
    if midi { fichier.splice(..0, [ligne("Open MIDI File…", "Ouvrir un fichier MIDI…", sel!(ouvreMidi:), "o"), ligne("Export…", "Exporter…", sel!(exporte:), "e"), NSMenuItem::separatorItem(m)]); }
    for (titre, lignes) in [
        ("Peace Melody", vec![
            ligne("About Peace Melody", "À propos de Peace Melody", sel!(orderFrontStandardAboutPanel:), ""), NSMenuItem::separatorItem(m),
            ligne("Hide Peace Melody", "Masquer Peace Melody", sel!(hide:), "h"), NSMenuItem::separatorItem(m),
            ligne("Quit Peace Melody", "Quitter Peace Melody", sel!(terminate:), "q"),
        ]),
        (if fr { "Fichier" } else { "File" }, fichier),
        (if fr { "Édition" } else { "Edit" }, if midi { vec![ligne("Undo", "Annuler", sel!(annule:), "z"), ligne("Redo", "Rétablir", sel!(refait:), "Z")] } else { vec![] }),
        (if fr { "Fenêtre" } else { "Window" }, vec![ligne("Minimize", "Placer dans le Dock", sel!(performMiniaturize:), "m"), plein]),
    ].into_iter().filter(|m| !m.1.is_empty()) {
        let sous = NSMenu::initWithTitle(NSMenu::alloc(m), &NSString::from_str(titre));
        for l in &lignes { sous.addItem(l); }
        let i = NSMenuItem::new(m);
        i.setSubmenu(Some(&sous));
        barre.addItem(&i);
    }
    a.setMainMenu(Some(&barre));
}

/// `fichier` : un MIDI donné au lancement.
pub fn app(fichier: Option<PathBuf>) { ouvre(true, App::lance, |b| if let Some(f) = fichier { b.entree(Entree::Fichier(f)); }, |mut b| b.hote.range()); }

/// Une vraie fenêtre, jusqu'à ce que la personne la ferme.
pub fn seule<H: Hote + Send + 'static>(hote: impl FnOnce() -> H, avant: impl FnOnce(&mut Boucle<H>) + Send + 'static, apres: impl FnOnce(Boucle<H>) + Send + 'static) { ouvre(false, hote, avant, apres); }

fn ouvre<H: Hote + Send + 'static>(midi: bool, hote: impl FnOnce() -> H, avant: impl FnOnce(&mut Boucle<H>) + Send + 'static, apres: impl FnOnce(Boucle<H>) + Send + 'static) {
    let Some(m) = MainThreadMarker::new() else { return };
    let a = NSApplication::sharedApplication(m);
    a.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    menu(m, &a, langue(), midi);
    // le Mac ne doit pas endormir la musique ni un export quand la fenêtre est cachée
    let _eveil = NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::UserInitiatedAllowingIdleSystemSleep | NSActivityOptions::LatencyCritical, ns_string!("Music"));
    let Some(f) = Fenetre::ouvre(None, 1600, 900, hote(), Box::new(|| {}), avant, apres) else { return };
    unsafe { let _: () = msg_send![&a, setDelegate: &*f.vue]; }
    FENETRE.set(Some(f));
    a.run();
}

/// Ferme la fenêtre, comme avec sa croix.
pub fn quitte() { DispatchQueue::main().exec_async(|| if let Some(m) = MainThreadMarker::new() { NSApplication::sharedApplication(m).terminate(None) }); }

/// Le Mac quitte l'app sans revenir ici : on range tout avant.
fn range() { drop(FENETRE.take()); }

/// Pas de carte graphique : on le dit, puis on ferme.
fn sans_carte() {
    // sans tenir la fenêtre : quitter la range, et elle doit être libre
    DispatchQueue::main().exec_async(|| if let Some(m) = MainThreadMarker::new() && FENETRE.with_borrow(Option::is_some) {
        let b = NSAlert::new(m);
        b.setMessageText(ns_string!("Peace Melody could not start the graphics card."));
        b.runModal();
        NSApplication::sharedApplication(m).terminate(None);
    });
}
