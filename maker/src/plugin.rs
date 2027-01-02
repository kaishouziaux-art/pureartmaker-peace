//! Le plugin VST3. Un seul objet : le son, les réglages et la fenêtre partagent la même mémoire.
#![allow(non_snake_case)]
use crate::app::Ecoute;
use crate::atelier::{Atelier, langue, retient_langue};
use crate::boucle::{Hote, joue};
use crate::params::*;
use crate::son::echantillon::Echantillon;
use crate::son::banque::Banque;
use crate::son::{self, Commun, Ev, Moteur};
use crate::sys;
use crate::vue::ui::{Etat, Fait};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::{CStr, c_char, c_void};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use vst3::Steinberg::Vst::*;
use vst3::Steinberg::*;
use vst3::{Class, ComPtr, ComRef, ComWrapper, uid};

const NOM: &str = "PEACE Sample Maker";
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Ne doit jamais changer : les projets retrouvent le plugin grâce à lui.
const ID: TUID = uid(0x5041_4D50, 0x4541_4345, 0x4D41_4B45, 0x5200_0001);
const TAILLE: (i32, i32) = (1200, 720);
const MINI: (i32, i32) = (800, 480);

fn court(s: &str, d: &mut [c_char]) { d.fill(0); let n = d.len() - 1; for (b, a) in d[..n].iter_mut().zip(s.bytes()) { *b = a as c_char; } }
fn long(s: &str, d: &mut [char16]) { d.fill(0); let n = d.len() - 1; for (b, a) in d[..n].iter_mut().zip(s.encode_utf16()) { *b = a as char16; } }

// ------------------------------------------------------------ ce que tout le monde partage

struct Partage { commun: Arc<Commun>, a_dire: Mutex<VecDeque<Fait>>, hote: Mutex<Option<ComPtr<IComponentHandler>>>, taille: Mutex<(i32, i32)>, fr: AtomicBool }
// l'hôte n'est appelé que depuis le fil de sa fenêtre
unsafe impl Send for Partage {}
unsafe impl Sync for Partage {}

impl Partage {
    /// Raconte à l'hôte ce que la souris a changé : c'est ce qui permet d'enregistrer l'automatisation.
    fn parle(&self) {
        let h = self.hote.lock().ok().and_then(|h| h.clone());
        let l = self.a_dire.lock().map(|mut a| std::mem::take(&mut *a)).unwrap_or_default();
        let Some(h) = h else { return };
        for f in l { unsafe { match f { Fait::Debut(p) => h.beginEdit(p as u32), Fait::Valeur(p, v) => h.performEdit(p as u32, v as f64), Fait::Fin(p) => h.endEdit(p as u32), Fait::Langue(_) => h.restartComponent((RestartFlags_::kParamTitlesChanged | RestartFlags_::kParamValuesChanged) as i32), Fait::Change => h.cast::<IComponentHandler2>().map_or(0, |h| h.setDirty(1)), _ => 0 }; } }
    }
}

/// L'interface parle au plugin.
struct Pont { p: Arc<Partage>, a: Atelier, ecoute: Ecoute, hote: bool, /** Le dernier clic sur le piano. */ appui: Option<Instant> }

impl Hote for Pont {
    fn commun(&self) -> Arc<Commun> { self.p.commun.clone() }
    fn fichier(&mut self, p: PathBuf) { self.a.fichier(p); }
    fn arrives(&mut self) -> Vec<Arc<Echantillon>> { self.a.arrives() }
    fn plein(&mut self) { self.a.plein(); }
    fn cherche(&mut self) -> bool { self.a.cherche() }
    fn occupe(&self) -> bool { self.a.occupe() }
    fn fait(&mut self, f: Fait) {
        if self.a.fait(&f) { return; }
        let c = self.p.commun.clone();
        match f {
            Fait::Debut(_) | Fait::Valeur(..) | Fait::Fin(_) | Fait::Change => {
                if let Fait::Valeur(p, v) = f { c.regle(p, v); }
                if let Ok(mut a) = self.p.a_dire.lock() { a.push_back(f); }
            }
            Fait::Ecoute => self.ecoute.change(&c),
            Fait::Langue(fr) => { self.a.etat.fr = fr; self.p.fr.store(fr, Relaxed); retient_langue(fr); if let Ok(mut a) = self.p.a_dire.lock() { a.push_back(f); } }
            f => { if let Fait::Appuie(..) | Fait::Seul(..) = f { self.appui = Some(Instant::now()); } joue(&c, f) }
        }
    }
    fn a_dire(&self) -> bool { self.p.a_dire.lock().is_ok_and(|a| !a.is_empty()) }
    fn etat(&mut self, dt: f32) -> &Etat {
        let (c, hote) = (&self.p.commun, self.p.commun.hote_joue());
        // la musique du projet démarre : l'écoute s'efface
        if hote && !self.hote { self.ecoute.finit(c); }
        self.hote = hote;
        self.a.avance(dt);
        self.a.etat.joue = self.ecoute.avance(dt, c);
        // on attend un son, mais le plugin n'en fait que si l'hôte l'appelle
        if c.dort() && (self.a.etat.joue || self.appui.is_some_and(|a| a.elapsed().as_secs() < 4)) { self.a.dit("Your software put the plugin to sleep: play a note to wake it up", "Ton logiciel a endormi le plugin : joue une note pour le réveiller"); }
        &self.a.etat
    }
}
impl Drop for Pont { fn drop(&mut self) { self.ecoute.finit(&self.p.commun); } }

// ------------------------------------------------------------ le plugin

struct Plugin { p: Arc<Partage>, moteur: Mutex<(Moteur, Vec<(u32, Ev)>)> }

impl Class for Plugin { type Interfaces = (IComponent, IAudioProcessor, IEditController, IMidiMapping, IProcessContextRequirements); }

/// Un réglage ou une commande MIDI, tel que l'hôte l'envoie.
fn commande(id: usize, v: f32) -> Option<Ev> {
    Some(match id {
        0..INFLEXION => Ev::Reglage(id as u8, v),
        INFLEXION => Ev::Inflexion(v * 2.0 - 1.0),
        MOLETTE => Ev::Molette(v),
        PEDALE => Ev::Pedale(v >= 0.5),
        EXPRESSION => Ev::Expression(v),
        // la norme MIDI envoie « tout éteindre » avec la valeur zéro
        SILENCE => Ev::Silence,
        LEVE => Ev::Leve,
        _ => return None,
    })
}

/// Range un événement à sa place, sans rien allouer. Les réglages passent avant les notes du même instant.
fn ajoute(evs: &mut Vec<(u32, Ev)>, quand: i32, n: usize, e: Ev) {
    if evs.len() == evs.capacity() { return; }
    let quand = (quand.max(0) as usize).min(n.saturating_sub(1)) as u32;
    let k = evs.iter().rposition(|x| x.0 <= quand).map_or(0, |k| k + 1);
    evs.insert(k, (quand, e));
}

unsafe fn lit_flux(s: *mut IBStream) -> Option<Vec<u8>> {
    let s = unsafe { ComRef::from_raw(s) }?;
    let (mut o, mut t) = (Vec::new(), [0u8; 1 << 16]);
    while o.len() < 1 << 30 {
        let mut n = 0;
        unsafe { s.read(t.as_mut_ptr() as _, t.len() as i32, &mut n) };
        if n <= 0 { break; }
        o.extend(&t[..(n as usize).min(t.len())]);
    }
    Some(o)
}

impl IPluginBaseTrait for Plugin {
    unsafe fn initialize(&self, _: *mut FUnknown) -> tresult { kResultOk }
    unsafe fn terminate(&self) -> tresult { if let Ok(mut h) = self.p.hote.lock() { *h = None; } kResultOk }
}

impl IComponentTrait for Plugin {
    /// Pas de contrôleur à part : c'est le même objet.
    unsafe fn getControllerClassId(&self, _: *mut TUID) -> tresult { kResultFalse }
    unsafe fn setIoMode(&self, _: IoMode) -> tresult { kNotImplemented }
    unsafe fn getBusCount(&self, genre: MediaType, sens: BusDirection) -> i32 {
        let (audio, entree) = (genre as u32 == MediaTypes_::kAudio as u32, sens as u32 == BusDirections_::kInput as u32);
        (audio != entree) as i32
    }
    unsafe fn getBusInfo(&self, genre: MediaType, sens: BusDirection, index: i32, bus: *mut BusInfo) -> tresult {
        if index != 0 || bus.is_null() || unsafe { self.getBusCount(genre, sens) } == 0 { return kInvalidArgument; }
        let (b, audio) = (unsafe { &mut *bus }, genre as u32 == MediaTypes_::kAudio as u32);
        b.mediaType = genre;
        b.direction = sens;
        b.channelCount = if audio { 2 } else { 16 };
        long(if audio { "Stereo Out" } else { "MIDI In" }, &mut b.name);
        b.busType = BusTypes_::kMain as BusType;
        b.flags = BusInfo_::BusFlags_::kDefaultActive as u32;
        kResultOk
    }
    unsafe fn getRoutingInfo(&self, _: *mut RoutingInfo, _: *mut RoutingInfo) -> tresult { kNotImplemented }
    unsafe fn activateBus(&self, genre: MediaType, sens: BusDirection, index: i32, _: TBool) -> tresult { if index == 0 && unsafe { self.getBusCount(genre, sens) } == 1 { kResultOk } else { kInvalidArgument } }
    unsafe fn setActive(&self, _: TBool) -> tresult { if let Ok(mut m) = self.moteur.lock() { m.0.repart(); } kResultOk }
    unsafe fn setState(&self, flux: *mut IBStream) -> tresult {
        let Some(s) = (unsafe { lit_flux(flux) }) else { return kResultFalse };
        let Some((e, t)) = Banque::relit(&s, &self.p.commun.p) else { return kResultFalse };
        self.p.commun.change(|x| *x = e);
        if let (Some((l, h)), Ok(mut t)) = (t, self.p.taille.lock()) { *t = (l.clamp(MINI.0, 7680), h.clamp(MINI.1, 4320)); }
        kResultOk
    }
    unsafe fn getState(&self, flux: *mut IBStream) -> tresult {
        let Some(f) = (unsafe { ComRef::from_raw(flux) }) else { return kInvalidArgument };
        let t = self.p.taille.lock().map_or(TAILLE, |t| *t);
        let s = self.p.commun.banque().range(&self.p.commun.p, t);
        for m in s.chunks(1 << 16) {
            let (mut reste, mut n) = (m, 0);
            while !reste.is_empty() {
                if unsafe { f.write(reste.as_ptr() as *mut c_void, reste.len() as i32, &mut n) } != kResultOk || n <= 0 { return kResultFalse; }
                reste = &reste[(n as usize).min(reste.len())..];
            }
        }
        kResultOk
    }
}

impl IAudioProcessorTrait for Plugin {
    unsafe fn setBusArrangements(&self, _: *mut SpeakerArrangement, entrees: i32, sorties: *mut SpeakerArrangement, n: i32) -> tresult {
        if entrees == 0 && n == 1 && !sorties.is_null() && unsafe { *sorties } == SpeakerArr::kStereo { kResultTrue } else { kResultFalse }
    }
    unsafe fn getBusArrangement(&self, sens: BusDirection, index: i32, arr: *mut SpeakerArrangement) -> tresult {
        if sens as u32 != BusDirections_::kOutput as u32 || index != 0 || arr.is_null() { return kInvalidArgument; }
        unsafe { *arr = SpeakerArr::kStereo; }
        kResultOk
    }
    unsafe fn canProcessSampleSize(&self, t: i32) -> tresult { if t as u32 == SymbolicSampleSizes_::kSample32 as u32 { kResultTrue } else { kResultFalse } }
    unsafe fn getLatencySamples(&self) -> u32 { 0 }
    unsafe fn setupProcessing(&self, s: *mut ProcessSetup) -> tresult {
        if s.is_null() || unsafe { (*s).symbolicSampleSize } as u32 != SymbolicSampleSizes_::kSample32 as u32 { return kResultFalse; }
        let sr = unsafe { (*s).sampleRate } as f32;
        if !(8_000.0..=768_000.0).contains(&sr) { return kResultFalse; }
        if let Ok(mut m) = self.moteur.lock() { m.0.frequence(sr); }
        kResultOk
    }
    unsafe fn setProcessing(&self, _: TBool) -> tresult { kResultOk }
    unsafe fn process(&self, data: *mut ProcessData) -> tresult {
        if data.is_null() { return kInvalidArgument; }
        let (d, n) = unsafe { (&*data, (*data).numSamples.max(0) as usize) };
        let mut bus = if d.numOutputs > 0 { unsafe { d.outputs.as_mut() } } else { None };
        let canaux: &[*mut f32] = match &bus { Some(b) if n > 0 && b.numChannels > 0 => unsafe { let c = b.__field0.channelBuffers32; if c.is_null() { &[] } else { std::slice::from_raw_parts(c, b.numChannels as usize) } }, _ => &[] };
        let eteint = |canaux: &[*mut f32]| for c in canaux { if !c.is_null() { unsafe { std::slice::from_raw_parts_mut(*c, n).fill(0.0); } } };
        let muets = (1u64 << canaux.len().min(63)) - 1;
        let Ok(mut m) = self.moteur.try_lock() else {
            // le moteur est occupé ailleurs : du silence, et pas ce que l'hôte avait laissé là
            eteint(canaux);
            if let Some(b) = &mut bus { b.silenceFlags = muets; }
            return kResultOk;
        };
        let (m, evs) = &mut *m;
        evs.clear();
        unsafe {
            if let Some(l) = ComRef::from_raw(d.inputEvents) {
                for i in 0..l.getEventCount() {
                    let mut e: Event = std::mem::zeroed();
                    if l.getEvent(i, &mut e) != kResultOk { continue; }
                    let q = match e.r#type as u32 {
                        x if x == Event_::EventTypes_::kNoteOnEvent as u32 => { let o = e.__field0.noteOn; Ev::Note { touche: o.pitch.clamp(0, 127) as u8, vel: o.velocity, canal: o.channel as u8, id: o.noteId } }
                        x if x == Event_::EventTypes_::kNoteOffEvent as u32 => { let o = e.__field0.noteOff; Ev::Fin { touche: o.pitch.clamp(0, 127) as u8, canal: o.channel as u8, id: o.noteId } }
                        x if x == Event_::EventTypes_::kPolyPressureEvent as u32 => { let o = e.__field0.polyPressure; Ev::PressionTouche(o.pitch.clamp(0, 127) as u8, o.pressure) }
                        _ => continue,
                    };
                    ajoute(evs, e.sampleOffset, n, q);
                }
            }
            if let Some(l) = ComRef::from_raw(d.inputParameterChanges) {
                for i in 0..l.getParameterCount() {
                    let Some(q) = ComRef::from_raw(l.getParameterData(i)) else { continue };
                    let id = q.getParameterId() as usize;
                    for k in 0..q.getPointCount() {
                        let (mut quand, mut v) = (0, 0.0);
                        if q.getPoint(k, &mut quand, &mut v) != kResultOk { continue; }
                        // juste avant les notes du même instant
                        if let Some(e) = commande(id, v as f32) && evs.len() < evs.capacity() {
                            let quand = (quand.max(0) as usize).min(n.saturating_sub(1)) as u32;
                            let k = evs.iter().position(|x| x.0 > quand || (x.0 == quand && matches!(x.1, Ev::Note { .. } | Ev::Fin { .. }))).unwrap_or(evs.len());
                            evs.insert(k, (quand, e));
                        }
                    }
                }
            }
            let hote = d.processContext.as_ref().map(|c| son::Hote { joue: c.state & ProcessContext_::StatesAndFlags_::kPlaying as u32 != 0 });
            if canaux.len() < 2 || canaux[..2].iter().any(|c| c.is_null()) { m.rend(&mut [], &mut [], evs, hote); return kResultOk; }
            let (g, r) = (std::slice::from_raw_parts_mut(canaux[0], n), std::slice::from_raw_parts_mut(canaux[1], n));
            m.rend(g, r, evs, hote);
            eteint(&canaux[2..]);
            if let Some(b) = bus { b.silenceFlags = if g.iter().chain(r.iter()).all(|x| *x == 0.0) { muets } else { 0 }; }
        }
        kResultOk
    }
    /// Le plugin joue aussi sans qu'on lui envoie de note : Écouter, un doigt sur l'eau. L'hôte ne doit pas l'endormir.
    unsafe fn getTailSamples(&self) -> u32 { kInfiniteTail }
}

impl IProcessContextRequirementsTrait for Plugin {
    unsafe fn getProcessContextRequirements(&self) -> u32 { use IProcessContextRequirements_::Flags_::*; kNeedTransportState as u32 }
}

impl IMidiMappingTrait for Plugin {
    unsafe fn getMidiControllerAssignment(&self, bus: i32, _: i16, cc: CtrlNumber, id: *mut ParamID) -> tresult {
        let p = match cc { 1 => MOLETTE, 11 => EXPRESSION, 64 => PEDALE, 120 => SILENCE, 123 => LEVE, 129 => INFLEXION, 0..=127 => match son::BOUTONS[cc as usize] { 255 => return kResultFalse, p => p as usize }, _ => return kResultFalse };
        if bus != 0 || id.is_null() { return kResultFalse; }
        unsafe { *id = p as u32; }
        kResultTrue
    }
}

impl IEditControllerTrait for Plugin {
    /// Même objet : les réglages sont déjà là.
    unsafe fn setComponentState(&self, _: *mut IBStream) -> tresult { kResultOk }
    unsafe fn setState(&self, _: *mut IBStream) -> tresult { kResultOk }
    unsafe fn getState(&self, _: *mut IBStream) -> tresult { kResultOk }
    unsafe fn getParameterCount(&self) -> i32 { N as i32 }
    unsafe fn getParameterInfo(&self, i: i32, info: *mut ParameterInfo) -> tresult {
        if info.is_null() { return kInvalidArgument; }
        let o = unsafe { &mut *info };
        let Some(p) = LISTE.get(i as usize) else { return kInvalidArgument };
        let nom = if self.p.fr.load(Relaxed) { p.fr } else { p.en };
        o.id = i as u32;
        long(nom, &mut o.title);
        long(nom, &mut o.shortTitle);
        long("", &mut o.units);
        o.stepCount = p.pas;
        o.defaultNormalizedValue = p.origine as f64;
        o.unitId = 0;
        use ParameterInfo_::ParameterFlags_::*;
        o.flags = (if p.cache { kIsHidden } else if p.pas > 0 { kCanAutomate | kIsList } else { kCanAutomate }) as i32;
        kResultOk
    }
    unsafe fn getParamStringByValue(&self, id: ParamID, v: ParamValue, s: *mut String128) -> tresult {
        if id as usize >= N || s.is_null() { return kInvalidArgument; }
        long(&texte(id as usize, v as f32, self.p.fr.load(Relaxed)), unsafe { &mut *s });
        kResultOk
    }
    unsafe fn getParamValueByString(&self, id: ParamID, s: *mut TChar, v: *mut ParamValue) -> tresult {
        if id as usize >= N || s.is_null() || v.is_null() { return kInvalidArgument; }
        let t: Vec<u16> = (0..128).map(|k| unsafe { *s.add(k) } as u16).take_while(|c| *c != 0).collect();
        let Some(x) = depuis_texte(id as usize, &String::from_utf16_lossy(&t)) else { return kResultFalse };
        unsafe { *v = x as f64; }
        kResultOk
    }
    unsafe fn normalizedParamToPlain(&self, id: ParamID, v: ParamValue) -> ParamValue { LISTE.get(id as usize).map_or(v, |p| if p.pas > 0 { (v * p.pas as f64).round() } else { v }) }
    unsafe fn plainParamToNormalized(&self, id: ParamID, v: ParamValue) -> ParamValue { LISTE.get(id as usize).map_or(v, |p| if p.pas > 0 { v / p.pas as f64 } else { v }) }
    unsafe fn getParamNormalized(&self, id: ParamID) -> ParamValue { if (id as usize) < N { self.p.commun.p.lit(id as usize) as f64 } else { 0.0 } }
    unsafe fn setParamNormalized(&self, id: ParamID, v: ParamValue) -> tresult {
        let (id, v, c) = (id as usize, v as f32, &self.p.commun);
        if id >= N { return kInvalidArgument; }
        // pendant la lecture, l'hôte rafraîchit ainsi son affichage, un peu en retard : les vraies valeurs passent par `process`
        if !c.hote_joue() { c.p.ecrit(id, v); }
        kResultOk
    }
    unsafe fn setComponentHandler(&self, h: *mut IComponentHandler) -> tresult {
        if let Ok(mut g) = self.p.hote.lock() { *g = unsafe { ComRef::from_raw(h) }.map(|h| h.to_com_ptr()); }
        kResultOk
    }
    unsafe fn createView(&self, nom: FIDString) -> *mut IPlugView {
        if nom.is_null() || unsafe { CStr::from_ptr(nom) } != c"editor" { return std::ptr::null_mut(); }
        ComWrapper::new(Vitre { p: self.p.clone(), f: RefCell::new(None), taille: Cell::new(None), echelle: Cell::new(1.0) }).to_com_ptr::<IPlugView>().map_or(std::ptr::null_mut(), |v| v.into_raw())
    }
}

// ------------------------------------------------------------ la fenêtre

struct Vitre { p: Arc<Partage>, f: RefCell<Option<sys::Fenetre>>, taille: Cell<Option<(i32, i32)>>, echelle: Cell<f32> }
impl Class for Vitre { type Interfaces = (IPlugView, IPlugViewContentScaleSupport); }

impl Vitre {
    fn taille(&self) -> (i32, i32) {
        self.taille.get().unwrap_or_else(|| { let (t, e) = (self.p.taille.lock().map_or(TAILLE, |t| *t), self.echelle.get()); ((t.0 as f32 * e) as i32, (t.1 as f32 * e) as i32) })
    }
}

impl IPlugViewTrait for Vitre {
    unsafe fn isPlatformTypeSupported(&self, t: FIDString) -> tresult { if !t.is_null() && unsafe { CStr::from_ptr(t) } == sys::GENRE_FENETRE { kResultTrue } else { kResultFalse } }
    unsafe fn attached(&self, parent: *mut c_void, t: FIDString) -> tresult {
        if parent.is_null() || unsafe { self.isPlatformTypeSupported(t) } != kResultTrue { return kResultFalse; }
        // la langue a pu changer dans l'app ou dans un autre exemplaire : les noms des réglages suivent
        let (p, fr) = (self.p.clone(), langue());
        if p.fr.swap(fr, Relaxed) != fr && let Ok(mut a) = p.a_dire.lock() { a.push_back(Fait::Langue(fr)); }
        let pont = Pont { a: Atelier::nouveau(p.commun.clone()), p: p.clone(), ecoute: Ecoute::default(), hote: true, appui: None };
        let (l, h) = self.taille();
        *self.f.borrow_mut() = sys::Fenetre::dans(parent, l, h, pont, Box::new(move || p.parle()));
        if self.f.borrow().is_some() { kResultOk } else { kResultFalse }
    }
    unsafe fn removed(&self) -> tresult { let f = self.f.borrow_mut().take(); drop(f); self.p.parle(); kResultOk }
    unsafe fn onWheel(&self, _: f32) -> tresult { kResultFalse }
    unsafe fn onKeyDown(&self, _: char16, _: i16, _: i16) -> tresult { kResultFalse }
    unsafe fn onKeyUp(&self, _: char16, _: i16, _: i16) -> tresult { kResultFalse }
    unsafe fn getSize(&self, r: *mut ViewRect) -> tresult {
        if r.is_null() { return kInvalidArgument; }
        let (l, h) = self.taille();
        unsafe { *r = ViewRect { left: 0, top: 0, right: l, bottom: h }; }
        kResultOk
    }
    unsafe fn onSize(&self, r: *mut ViewRect) -> tresult {
        let Some(r) = (unsafe { r.as_ref() }) else { return kInvalidArgument };
        let (l, h) = ((r.right - r.left).max(1), (r.bottom - r.top).max(1));
        self.taille.set(Some((l, h)));
        let e = self.echelle.get();
        if let Ok(mut t) = self.p.taille.lock() { *t = ((l as f32 / e).round() as i32, (h as f32 / e).round() as i32); }
        if let Some(f) = &*self.f.borrow() { f.taille(l, h); }
        kResultOk
    }
    unsafe fn onFocus(&self, _: TBool) -> tresult { kResultOk }
    unsafe fn setFrame(&self, _: *mut IPlugFrame) -> tresult { kResultOk }
    unsafe fn canResize(&self) -> tresult { kResultTrue }
    unsafe fn checkSizeConstraint(&self, r: *mut ViewRect) -> tresult {
        let Some(r) = (unsafe { r.as_mut() }) else { return kInvalidArgument };
        let e = self.echelle.get();
        r.right = r.right.max(r.left + (MINI.0 as f32 * e) as i32);
        r.bottom = r.bottom.max(r.top + (MINI.1 as f32 * e) as i32);
        kResultTrue
    }
}
impl IPlugViewContentScaleSupportTrait for Vitre {
    /// Le Mac compte déjà en points : l'hôte n'a rien à agrandir.
    unsafe fn setContentScaleFactor(&self, e: f32) -> tresult { if cfg!(windows) && e.is_finite() && (0.5..=8.0).contains(&e) { self.echelle.set(e); kResultOk } else { kInvalidArgument } }
}

// ------------------------------------------------------------ l'entrée

struct Fabrique;
impl Class for Fabrique { type Interfaces = (IPluginFactory3,); }

const MARQUE: &str = "Pure Art Maker";
const GENRE: &str = "Audio Module Class";
const FAMILLE: &str = "Instrument|Sampler";
const SDK: &str = "VST 3.7.12";

impl IPluginFactoryTrait for Fabrique {
    unsafe fn getFactoryInfo(&self, i: *mut PFactoryInfo) -> tresult {
        let Some(i) = (unsafe { i.as_mut() }) else { return kInvalidArgument };
        court(MARQUE, &mut i.vendor);
        court("https://pureartmaker.com", &mut i.url);
        court("", &mut i.email);
        i.flags = PFactoryInfo_::FactoryFlags_::kUnicode as i32;
        kResultOk
    }
    unsafe fn countClasses(&self) -> i32 { 1 }
    unsafe fn getClassInfo(&self, k: i32, i: *mut PClassInfo) -> tresult {
        let (0, Some(i)) = (k, unsafe { i.as_mut() }) else { return kInvalidArgument };
        i.cid = ID;
        i.cardinality = PClassInfo_::ClassCardinality_::kManyInstances as i32;
        court(GENRE, &mut i.category);
        court(NOM, &mut i.name);
        kResultOk
    }
    unsafe fn createInstance(&self, cid: FIDString, iid: FIDString, obj: *mut *mut c_void) -> tresult {
        if cid.is_null() || iid.is_null() || obj.is_null() || unsafe { *(cid as *const TUID) } != ID { return kInvalidArgument; }
        let r = std::panic::catch_unwind(|| {
            let (commun, moteur) = Moteur::nouveau(44_100.0);
            let p = Arc::new(Partage { commun, a_dire: Mutex::default(), hote: Mutex::new(None), taille: Mutex::new(TAILLE), fr: langue().into() });
            ComWrapper::new(Plugin { p, moteur: Mutex::new((moteur, Vec::with_capacity(8192))) }).to_com_ptr::<FUnknown>().unwrap()
        });
        let Ok(o) = r else { return kInternalError };
        let p = o.as_ptr();
        unsafe { ((*(*p).vtbl).queryInterface)(p, iid as *mut TUID, obj) }
    }
}
impl IPluginFactory2Trait for Fabrique {
    unsafe fn getClassInfo2(&self, k: i32, i: *mut PClassInfo2) -> tresult {
        let (0, Some(i)) = (k, unsafe { i.as_mut() }) else { return kInvalidArgument };
        i.cid = ID;
        i.cardinality = PClassInfo_::ClassCardinality_::kManyInstances as i32;
        court(GENRE, &mut i.category);
        court(NOM, &mut i.name);
        i.classFlags = 0;
        court(FAMILLE, &mut i.subCategories);
        court(MARQUE, &mut i.vendor);
        court(VERSION, &mut i.version);
        court(SDK, &mut i.sdkVersion);
        kResultOk
    }
}
impl IPluginFactory3Trait for Fabrique {
    unsafe fn getClassInfoUnicode(&self, k: i32, i: *mut PClassInfoW) -> tresult {
        let (0, Some(i)) = (k, unsafe { i.as_mut() }) else { return kInvalidArgument };
        i.cid = ID;
        i.cardinality = PClassInfo_::ClassCardinality_::kManyInstances as i32;
        court(GENRE, &mut i.category);
        long(NOM, &mut i.name);
        i.classFlags = 0;
        court(FAMILLE, &mut i.subCategories);
        long(MARQUE, &mut i.vendor);
        long(VERSION, &mut i.version);
        long(SDK, &mut i.sdkVersion);
        kResultOk
    }
    unsafe fn setHostContext(&self, _: *mut FUnknown) -> tresult { kResultOk }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
extern "system" fn InitDll() -> bool { true }
#[cfg(windows)]
#[unsafe(no_mangle)]
extern "system" fn ExitDll() -> bool { sys::fenetre::oublie_classe(); true }

#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
extern "C" fn bundleEntry(_: *mut c_void) -> bool {
    unsafe extern "C" {
        fn dladdr(ici: *const c_void, info: *mut [*const c_void; 4]) -> i32;
        fn dlopen(chemin: *const c_void, mode: i32) -> *mut c_void;
    }
    // la classe de notre vue vit dans ce fichier : si l'hôte le décharge, elle ne doit pas pointer dans le vide
    let mut info = [std::ptr::null(); 4];
    unsafe { if dladdr(bundleEntry as *const c_void, &mut info) != 0 { dlopen(info[0], 0x02 | 0x10 | 0x80); } } // RTLD_NOW | RTLD_NOLOAD | RTLD_NODELETE
    true
}
#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
extern "C" fn bundleExit() -> bool { true }

#[unsafe(no_mangle)]
extern "system" fn GetPluginFactory() -> *mut IPluginFactory { ComWrapper::new(Fabrique).to_com_ptr::<IPluginFactory>().map_or(std::ptr::null_mut(), |f| f.into_raw()) }

#[cfg(test)]
mod essais {
    use super::*;

    #[test]
    fn evenements_a_leur_place() {
        let mut l = Vec::with_capacity(4);
        for (q, v) in [(5, 0.1), (2, 0.2), (5, 0.3), (900, 0.4), (1, 0.5)] { ajoute(&mut l, q, 64, Ev::Molette(v)); }
        assert_eq!(l, [(2, Ev::Molette(0.2)), (5, Ev::Molette(0.1)), (5, Ev::Molette(0.3)), (63, Ev::Molette(0.4))]);
        assert_eq!((commande(SILENCE, 0.0), commande(LEVE, 0.0), commande(N, 0.0)), (Some(Ev::Silence), Some(Ev::Leve), None));
    }
}
