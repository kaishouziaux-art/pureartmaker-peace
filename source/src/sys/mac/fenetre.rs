//! Une fenêtre Mac, pour l'app comme pour le plugin. Le fil principal ne fait qu'écouter ; un autre dessine, sans jamais l'attendre.
use super::PIANO;
use crate::boucle::{Boucle, Entree, Hote, Raccourci, Toile, tourne};
use crate::vue::gpu::Gpu;
use crate::vue::metal::Metal;
use crate::vue::ui::Souris;
use dispatch2::DispatchQueue;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
use objc2::{AnyThread, ClassType, MainThreadMarker, MainThreadOnly, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use objc2_quartz_core::CAMetalLayer;
use std::cell::Cell;
use std::ffi::{CStr, CString, c_void};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, OnceLock};

struct Lien { tx: Sender<Entree>, main: Arc<AtomicBool>, app: bool, couche: Retained<CAMetalLayer>, cachee: Arc<AtomicBool>, ecrit: Cell<bool>, /** À qui rendre le clavier ensuite. */ avant: Cell<Option<Retained<NSResponder>>> }
impl Lien { fn dit(&self, e: Entree) { let _ = self.tx.send(e); } }

pub struct Fenetre { pub vue: Retained<NSView>, pub fenetre: Option<Retained<NSWindow>>, lien: *mut Lien, fin: Arc<AtomicBool>, fil: Option<std::thread::JoinHandle<()>> }

// ------------------------------------------------------------ la vue, telle que le Mac l'appelle

const LIEN: &CStr = c"lien";

/// Rien une fois la fenêtre fermée : le Mac peut garder la vue un peu plus longtemps que nous.
fn lien(v: &NSView) -> Option<&Lien> { unsafe { (*classe().instance_variable(LIEN)?.load::<*mut c_void>(v) as *const Lien).as_ref() } }

/// Combien de vrais points d'écran pour un point du Mac.
fn echelle(v: &NSView) -> f64 {
    v.window().map(|f| f.backingScaleFactor()).or_else(|| NSScreen::mainScreen(v.mtm()).map(|e| e.backingScaleFactor())).unwrap_or(2.0)
}
fn points(v: &NSView, k: f64) -> (u32, u32) { let t = v.bounds().size; ((t.width * k).round().max(0.0) as u32, (t.height * k).round().max(0.0) as u32) }

extern "C-unwind" fn evenement(v: &NSView, _: Sel, e: &NSEvent) {
    let Some(l) = lien(v) else { return };
    let genre = e.r#type();
    if matches!(genre, NSEventType::KeyDown | NSEventType::KeyUp) {
        let bas = genre == NSEventType::KeyDown;
        if let Some(e) = touche(e, bas) { l.dit(e); }
        // shortcut: un accent en deux touches (^ puis e) donne la lettre sans accent ; passer par NSTextInputClient si quelqu'un le demande
        if bas && !e.modifierFlags().contains(NSEventModifierFlags::Command) && let Some(t) = e.characters() { for c in t.to_string().chars() { l.dit(Entree::Lettre(c)); } }
        return;
    }
    if genre == NSEventType::FlagsChanged {
        // tant que Commande est tenue, le Mac n'annonce plus les touches qu'on relâche
        if e.modifierFlags().contains(NSEventModifierFlags::Command) { l.dit(Entree::Perdu); }
        return;
    }
    let (p, k) = (v.convertPoint_fromView(e.locationInWindow(), None), echelle(v));
    let s = match genre {
        NSEventType::MouseExited => { l.dit(Entree::Souris(-1.0, -1.0, Souris::Sort)); return; }
        NSEventType::RightMouseDown => Souris::Droit,
        NSEventType::LeftMouseDown if e.modifierFlags().contains(NSEventModifierFlags::Control) => Souris::Droit,
        NSEventType::LeftMouseDown => Souris::Appuie { double: e.clickCount() == 2 },
        NSEventType::LeftMouseUp => Souris::Lache,
        NSEventType::ScrollWheel => {
            let d = e.scrollingDeltaY() as f32;
            // l'élan qui continue après les doigts ne règle rien, ni deux doigts simplement posés. Les reposer pour l'arrêter finit parfois par un grand saut, « annulé »
            if e.momentumPhase() != NSEventPhase::None || e.phase() == NSEventPhase::Cancelled || d == 0.0 { return; }
            // le « défilement naturel » du Mac retourne le signe : vers le haut, un réglage monte toujours
            let d = if e.isDirectionInvertedFromDevice() { -d } else { d };
            // une souris à crans annonce 0,1 pour un cran lent : un cran compte toujours pour un, comme sous Windows
            Souris::Molette(if e.hasPreciseScrollingDeltas() { d / 30.0 } else { d.signum() * d.abs().clamp(1.0, 3.0) })
        }
        _ => { if l.main.load(Relaxed) { NSCursor::pointingHandCursor() } else { NSCursor::arrowCursor() }.set(); Souris::Bouge }
    };
    // la souris est sur nous : on nous voit, même si le Mac a oublié de le dire
    l.cachee.store(false, Relaxed);
    l.dit(Entree::Souris((p.x * k) as f32, (p.y * k) as f32, s));
}

/// Les touches 1 à 8, puis F1 à F8.
const LIEUX: [u16; 16] = [18, 19, 20, 21, 23, 22, 26, 28, 122, 120, 99, 118, 96, 97, 98, 100];

fn touche(e: &NSEvent, bas: bool) -> Option<Entree> {
    let (code, commande, repete) = (e.keyCode(), e.modifierFlags().contains(NSEventModifierFlags::Command), bas && e.isARepeat());
    // un relâchement compte toujours, pour ne jamais laisser une note coincée
    if let Some(k) = PIANO.iter().position(|c| *c == code) && (!commande || !bas) { return (!repete).then_some(Entree::Piano(k as u8, bas)); }
    if !bas || commande || (repete && !(123..=126).contains(&code)) { return None; }
    Some(Entree::Raccourci(match code {
        // espace, et les deux touches Entrée
        49 | 36 | 76 => Raccourci::Espace,
        53 => Raccourci::Echap,
        123 | 125 => Raccourci::Octave(-1),
        124 | 126 => Raccourci::Octave(1),
        _ => match LIEUX.iter().position(|c| *c == code) {
            Some(k) => Raccourci::Lieu(k as u8 % 8),
            None if e.charactersIgnoringModifiers().is_some_and(|c| c.to_string().eq_ignore_ascii_case("r")) => Raccourci::Enregistre,
            None => return None,
        },
    }))
}

extern "C-unwind" fn change_taille(v: &NSView, _: Sel, t: NSSize) {
    unsafe { let _: () = msg_send![super(v, NSView::class()), setFrameSize: t]; }
    mesure(v);
}
/// La vue vient d'entrer dans une fenêtre, ou de passer sur un autre écran.
extern "C-unwind" fn change_ecran(v: &NSView, s: Sel) {
    unsafe { if s == sel!(viewDidMoveToWindow) { let _: () = msg_send![super(v, NSView::class()), viewDidMoveToWindow]; } else { let _: () = msg_send![super(v, NSView::class()), viewDidChangeBackingProperties]; } }
    mesure(v);
}
fn mesure(v: &NSView) {
    let Some(l) = lien(v) else { return };
    let k = echelle(v);
    l.couche.setContentsScale(k);
    // passée dans une fenêtre déjà visible : aucun avis ne viendra
    if v.window().is_some_and(|f| f.occlusionState().contains(NSWindowOcclusionState::Visible)) { l.cachee.store(false, Relaxed); }
    let (x, y) = points(v, k);
    l.dit(Entree::Taille(x, y));
}

/// Une fenêtre a changé d'état : est-ce qu'on voit encore la nôtre, a-t-elle encore le clavier ?
extern "C-unwind" fn change_etat(v: &NSView, _: Sel, _: &AnyObject) {
    let (Some(l), Some(f)) = (lien(v), v.window()) else { return };
    l.cachee.store(!f.occlusionState().contains(NSWindowOcclusionState::Visible), Relaxed);
    if (l.app || l.ecrit.get()) && !f.isKeyWindow() { l.dit(Entree::Perdu); }
}

extern "C-unwind" fn oui(_: &NSView, _: Sel) -> Bool { Bool::YES }
extern "C-unwind" fn oui_pour(_: &NSView, _: Sel, _: *mut AnyObject) -> Bool { Bool::YES }
/// Dans un plugin, le clavier reste au logiciel de musique, sauf le temps d'écrire un nom.
extern "C-unwind" fn prend_clavier(v: &NSView, _: Sel) -> Bool { Bool::new(lien(v).is_some_and(|l| l.app || l.ecrit.get())) }
extern "C-unwind" fn ouvre_midi(v: &NSView, _: Sel, _: *mut AnyObject) { if let Some(l) = lien(v) { l.dit(Entree::Raccourci(Raccourci::Ouvre)); } }
extern "C-unwind" fn exporte(v: &NSView, _: Sel, _: *mut AnyObject) { if let Some(l) = lien(v) { l.dit(Entree::Raccourci(Raccourci::Exporte)); } }
extern "C-unwind" fn annule(v: &NSView, _: Sel, _: *mut AnyObject) { if let Some(l) = lien(v) { l.dit(Entree::Raccourci(Raccourci::Annule)); } }
extern "C-unwind" fn refait(v: &NSView, _: Sel, _: *mut AnyObject) { if let Some(l) = lien(v) { l.dit(Entree::Raccourci(Raccourci::Refait)); } }

extern "C-unwind" fn survole(_: &NSView, _: Sel, _: &AnyObject) -> NSDragOperation { NSDragOperation::Copy }
extern "C-unwind" fn depose(v: &NSView, _: Sel, quoi: &AnyObject) -> Bool {
    let presse: Retained<NSPasteboard> = unsafe { msg_send![quoi, draggingPasteboard] };
    let chemin = presse.stringForType(unsafe { NSPasteboardTypeFileURL }).and_then(|s| NSURL::URLWithString(&s)).and_then(|u| u.filePathURL()).and_then(|u| u.path());
    let (Some(l), Some(p)) = (lien(v), chemin) else { return Bool::NO };
    l.dit(Entree::Fichier(PathBuf::from(p.to_string())));
    Bool::YES
}
/// Un MIDI glissé sur l'icône, ou « Ouvrir avec ».
extern "C-unwind" fn ouvre_fichier(v: &NSView, _: Sel, _: &AnyObject, p: &NSString) -> Bool {
    if let Some(l) = lien(v) { l.dit(Entree::Fichier(PathBuf::from(p.to_string()))); }
    Bool::YES
}
extern "C-unwind" fn quitte(_: &NSView, _: Sel, _: &AnyObject) { super::range(); }

fn classe() -> &'static AnyClass {
    static C: OnceLock<&'static AnyClass> = OnceLock::new();
    C.get_or_init(|| unsafe {
        // le nom dépend de l'endroit où le plugin est chargé : deux versions ne se mélangent pas
        let nom = CString::new(format!("PeaceMelody{:x}", classe as fn() -> &'static AnyClass as usize)).unwrap();
        let mut c = ClassBuilder::new(&nom, NSView::class()).expect("classe");
        c.add_ivar::<*mut c_void>(LIEN);
        for s in [
            sel!(mouseMoved:), sel!(mouseEntered:), sel!(mouseExited:), sel!(mouseDown:), sel!(mouseDragged:), sel!(mouseUp:), sel!(rightMouseDown:), sel!(scrollWheel:), sel!(keyDown:), sel!(keyUp:), sel!(flagsChanged:),
        ] { c.add_method(s, evenement as extern "C-unwind" fn(_, _, _)); }
        for s in [sel!(isFlipped), sel!(isOpaque)] { c.add_method(s, oui as extern "C-unwind" fn(_, _) -> _); }
        for s in [sel!(acceptsFirstMouse:), sel!(applicationShouldTerminateAfterLastWindowClosed:)] { c.add_method(s, oui_pour as extern "C-unwind" fn(_, _, _) -> _); }
        c.add_method(sel!(acceptsFirstResponder), prend_clavier as extern "C-unwind" fn(_, _) -> _);
        c.add_method(sel!(setFrameSize:), change_taille as extern "C-unwind" fn(_, _, _));
        for s in [sel!(viewDidMoveToWindow), sel!(viewDidChangeBackingProperties)] { c.add_method(s, change_ecran as extern "C-unwind" fn(_, _)); }
        c.add_method(sel!(changeEtat:), change_etat as extern "C-unwind" fn(_, _, _));
        c.add_method(sel!(ouvreMidi:), ouvre_midi as extern "C-unwind" fn(_, _, _));
        c.add_method(sel!(exporte:), exporte as extern "C-unwind" fn(_, _, _));
        c.add_method(sel!(annule:), annule as extern "C-unwind" fn(_, _, _));
        c.add_method(sel!(refait:), refait as extern "C-unwind" fn(_, _, _));
        c.add_method(sel!(draggingEntered:), survole as extern "C-unwind" fn(_, _, _) -> _);
        c.add_method(sel!(performDragOperation:), depose as extern "C-unwind" fn(_, _, _) -> _);
        c.add_method(sel!(application:openFile:), ouvre_fichier as extern "C-unwind" fn(_, _, _, _) -> _);
        c.add_method(sel!(applicationWillTerminate:), quitte as extern "C-unwind" fn(_, _, _));
        c.register()
    })
}

// ------------------------------------------------------------ la fenêtre

/// Une vraie fenêtre, au milieu, avec le bureau visible autour. `part` : ce qu'elle prend de l'écran.
fn vraie_fenetre(m: MainThreadMarker, l: f64, h: f64, part: (f32, f32)) -> Retained<NSWindow> {
    let e = NSScreen::mainScreen(m).map_or(NSSize::new(1440.0, 875.0), |e| e.visibleFrame().size);
    let k = (e.width * part.0 as f64 / l).min((e.height * part.1 as f64 - 28.0) / h).max(800.0 / l);
    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::Resizable;
    let r = NSRect::new(NSPoint::ZERO, NSSize::new((l * k).round(), (h * k).round()));
    let f = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(m), r, style, NSBackingStoreType::Buffered, false) };
    unsafe { f.setReleasedWhenClosed(false); }
    f.setTitle(ns_string!("Peace Melody"));
    // la barre de titre prend la couleur du sous-bois
    f.setTitlebarAppearsTransparent(true);
    f.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(0.047, 0.071, 0.039, 1.0)));
    f.setAppearance(NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref());
    f.setContentMinSize(NSSize::new(800.0, 450.0));
    f.setTabbingMode(NSWindowTabbingMode::Disallowed);
    f.setRestorable(false);
    f.center();
    f
}

impl Fenetre {
    /// Dans la fenêtre d'un hôte VST3.
    pub fn dans<H: Hote + Send + 'static>(parent: *mut c_void, l: i32, h: i32, hote: H, parle: Box<dyn Fn() + Send + Sync>) -> Option<Fenetre> {
        Fenetre::ouvre(Some(unsafe { (parent as *const NSView).as_ref() }?), l, h, hote, parle, |_| {}, |_| {})
    }

    /// `parent` : la vue de l'hôte, sinon une vraie fenêtre. `parle` : appelé sur le fil principal quand il y a quelque chose à dire à l'hôte.
    pub fn ouvre<H: Hote + Send + 'static>(parent: Option<&NSView>, l: i32, h: i32, hote: H, parle: Box<dyn Fn() + Send + Sync>, avant: impl FnOnce(&mut Boucle<H>) + Send + 'static, apres: impl FnOnce(Boucle<H>) + Send + 'static) -> Option<Fenetre> {
        let m = MainThreadMarker::new()?;
        let (l, h) = (l as f64, h as f64);
        let fenetre = parent.is_none().then(|| vraie_fenetre(m, l, h, H::PART));
        let cadre = fenetre.as_ref().and_then(|f| f.contentView()).map_or(NSRect::new(NSPoint::ZERO, NSSize::new(l, h)), |v| v.bounds());
        let couche = CAMetalLayer::new();
        couche.setOpaque(true);
        let (tx, rx) = channel();
        let (main, fin, cachee) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let lien = Box::into_raw(Box::new(Lien { tx, main: main.clone(), app: parent.is_none(), couche: couche.clone(), cachee: cachee.clone(), ecrit: false.into(), avant: Default::default() }));
        let vue: Retained<NSView> = unsafe {
            let v: Allocated<NSView> = msg_send![classe(), alloc];
            let v: Retained<NSView> = msg_send![v, initWithFrame: cadre];
            relie(&v, lien);
            v.setLayer(Some(&couche));
            v.setWantsLayer(true);
            let zone = NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), NSRect::ZERO, NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::MouseMoved | NSTrackingAreaOptions::ActiveInActiveApp | NSTrackingAreaOptions::InVisibleRect, Some(&v), None);
            v.addTrackingArea(&zone);
            let avis = NSNotificationCenter::defaultCenter();
            for n in [NSWindowDidChangeOcclusionStateNotification, NSWindowDidResignKeyNotification] { avis.addObserver_selector_name_object(&v, sel!(changeEtat:), Some(n), None); }
            v
        };
        match (&fenetre, parent) {
            (Some(f), _) => { f.setContentView(Some(&vue)); f.makeFirstResponder(Some(&vue)); vue.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }])); }
            (None, Some(p)) => p.addSubview(&vue),
            _ => {}
        }
        mesure(&vue);
        let taille = points(&vue, echelle(&vue));
        let (toile, f) = (Dessus { couche, cachee, parle: parle.into(), vue: Vue(vue.clone()) }, fin.clone());
        let fil = std::thread::Builder::new().name("image".into()).spawn(move || {
            let toile = toile;
            let Some(gpu) = toile.carte() else { super::sans_carte(); return };
            let mut b = Boucle::nouvelle(gpu, hote, taille);
            avant(&mut b);
            apres(tourne(&toile, rx, b, &main, &f));
        }).ok();
        Some(Fenetre { vue, fenetre, lien, fin, fil })
    }

    pub fn taille(&self, l: i32, h: i32) { self.vue.setFrameSize(NSSize::new(l as f64, h as f64)); }
    pub fn dit(&self, e: Entree) { unsafe { (*self.lien).dit(e); } }
}

fn relie(v: &NSView, l: *mut Lien) { unsafe { *classe().instance_variable(LIEN).unwrap().load_ptr::<*mut c_void>(v) = l as _; } }

impl Drop for Fenetre {
    fn drop(&mut self) {
        self.fin.store(true, Relaxed);
        if let Some(f) = self.fil.take() { let _ = f.join(); }
        relie(&self.vue, std::ptr::null_mut());
        unsafe { NSNotificationCenter::defaultCenter().removeObserver(&self.vue); }
        self.vue.removeFromSuperview();
        unsafe { drop(Box::from_raw(self.lien)); }
    }
}

/// La vue, à ne toucher que sur le fil principal.
#[derive(Clone)]
struct Vue(Retained<NSView>);
unsafe impl Send for Vue {}
impl Vue {
    /// Dans un plugin, prend le clavier ou le rend.
    fn clavier(self, oui: bool) {
        let (Some(l), Some(f)) = (lien(&self.0).filter(|l| !l.app), self.0.window()) else { return };
        l.ecrit.set(oui);
        if oui { l.avant.set(f.firstResponder()); f.makeFirstResponder(Some(&self.0)); return; }
        // la personne a pu cliquer ailleurs entre-temps : on ne reprend rien à personne
        let nous = f.firstResponder().is_some_and(|r| std::ptr::eq(&*r as *const _ as *const c_void, &*self.0 as *const _ as *const c_void));
        let avant = l.avant.take().filter(|r| r.downcast_ref::<NSView>().is_none_or(|v| v.window().is_some_and(|w| w == f)));
        if nous && !f.makeFirstResponder(avant.as_deref()) { f.makeFirstResponder(None); }
    }
}

struct Dessus { couche: Retained<CAMetalLayer>, cachee: Arc<AtomicBool>, parle: Arc<dyn Fn() + Send + Sync>, vue: Vue }
// Apple permet de dessiner dans cette couche depuis un autre fil
unsafe impl Send for Dessus {}
impl Toile for Dessus {
    fn carte(&self) -> Option<Box<dyn Gpu>> { Metal::nouveau(Some((self.couche.clone(), self.cachee.clone()))).map_err(|e| eprintln!("Metal : {e}")).ok().map(|g| Box::new(g) as _) }
    fn cachee(&self) -> bool { self.cachee.load(Relaxed) }
    fn prete(&self) {
        super::avec_fenetre(|f, m| if let Some(f) = &f.fenetre {
            f.makeKeyAndOrderFront(None);
            #[allow(deprecated)] // la remplaçante n'existe que depuis macOS 14
            NSApplication::sharedApplication(m).activateIgnoringOtherApps(true);
        });
    }
    fn parle(&self) { let p = self.parle.clone(); DispatchQueue::main().exec_async(move || p()); }
    fn clavier(&self, oui: bool) { let v = self.vue.clone(); DispatchQueue::main().exec_async(move || v.clavier(oui)); }
}
