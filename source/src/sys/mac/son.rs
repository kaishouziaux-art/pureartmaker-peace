//! Le son sur Mac : Core Audio, 256 échantillons à la fois. Suit la sortie de l'ordinateur quand elle change.
use crate::son::Moteur;
use crate::sys::sortie::{Etat, RETARDS};
use objc2_core_audio_types::AudioStreamBasicDescription;
use objc2_core_foundation::{CFRetained, CFString};
use std::ffi::c_void;
use std::mem::MaybeUninit;
use std::ptr::{NonNull, null, null_mut};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// Core Audio nomme tout avec quatre lettres.
const fn nom(c: &[u8; 4]) -> u32 { u32::from_be_bytes(*c) }

#[repr(C)]
struct Adresse { quoi: u32, ou: u32, element: u32 }
#[repr(C)]
struct Tampon { canaux: u32, octets: u32, donnees: *mut f32 }
#[repr(C)]
struct Tampons { n: u32, t: [Tampon; 2] }
#[repr(C)]
struct Rappel { f: extern "C" fn(*mut c_void, *mut u32, *const c_void, u32, u32, *mut Tampons) -> i32, r: *mut c_void }

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyDataSize(objet: u32, a: *const Adresse, nq: u32, q: *const c_void, n: *mut u32) -> i32;
    fn AudioObjectGetPropertyData(objet: u32, a: *const Adresse, nq: u32, q: *const c_void, n: *mut u32, d: *mut c_void) -> i32;
}
#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioComponentFindNext(apres: *mut c_void, genre: *const [u32; 5]) -> *mut c_void;
    fn AudioComponentInstanceNew(c: *mut c_void, u: *mut *mut c_void) -> i32;
    fn AudioComponentInstanceDispose(u: *mut c_void) -> i32;
    fn AudioUnitInitialize(u: *mut c_void) -> i32;
    fn AudioUnitUninitialize(u: *mut c_void) -> i32;
    fn AudioUnitSetProperty(u: *mut c_void, quoi: u32, ou: u32, element: u32, d: *const c_void, n: u32) -> i32;
    fn AudioUnitGetProperty(u: *mut c_void, quoi: u32, ou: u32, element: u32, d: *mut c_void, n: *mut u32) -> i32;
    fn AudioOutputUnitStart(u: *mut c_void) -> i32;
    fn AudioOutputUnitStop(u: *mut c_void) -> i32;
}

/// Le système lui-même, à qui on demande la liste des cartes.
const SYSTEME: u32 = 1;

fn lit<T>(objet: u32, quoi: &[u8; 4]) -> Option<T> {
    let (mut v, mut n) = (MaybeUninit::<T>::uninit(), size_of::<T>() as u32);
    let e = unsafe { AudioObjectGetPropertyData(objet, &Adresse { quoi: nom(quoi), ou: nom(b"glob"), element: 0 }, 0, null(), &mut n, v.as_mut_ptr() as _) };
    (e == 0 && n as usize == size_of::<T>()).then(|| unsafe { v.assume_init() })
}
fn texte(objet: u32, quoi: &[u8; 4]) -> String {
    lit::<*mut CFString>(objet, quoi).and_then(NonNull::new).map(|s| unsafe { CFRetained::from_raw(s) }.to_string()).unwrap_or_default()
}
/// Les cartes qui savent jouer un son.
fn cartes() -> Vec<u32> {
    unsafe {
        let (a, mut n) = (Adresse { quoi: nom(b"dev#"), ou: nom(b"glob"), element: 0 }, 0u32);
        if AudioObjectGetPropertyDataSize(SYSTEME, &a, 0, null(), &mut n) != 0 { return Vec::new(); }
        let mut l = vec![0u32; n as usize / 4];
        if AudioObjectGetPropertyData(SYSTEME, &a, 0, null(), &mut n, l.as_mut_ptr() as _) != 0 { return Vec::new(); }
        l.truncate(n as usize / 4);
        l.retain(|c| { let mut n = 0; AudioObjectGetPropertyDataSize(*c, &Adresse { quoi: nom(b"stm#"), ou: nom(b"outp"), element: 0 }, 0, null(), &mut n) == 0 && n > 0 });
        l
    }
}
/// Celle que la personne a choisie dans les réglages du Mac.
fn habituelle() -> Option<u32> { lit(SYSTEME, b"dOut").filter(|c| *c != 0) }

struct Unite(*mut c_void);
impl Drop for Unite { fn drop(&mut self) { unsafe { AudioOutputUnitStop(self.0); AudioUnitUninitialize(self.0); AudioComponentInstanceDispose(self.0); } } }
impl Unite {
    fn regle<T>(&self, quoi: u32, ou: u32, v: &T) -> bool { unsafe { AudioUnitSetProperty(self.0, quoi, ou, 0, v as *const T as _, size_of::<T>() as u32) == 0 } }
    fn ouvre(carte: u32, sr: f64, r: *mut Rendu) -> Option<Unite> {
        unsafe {
            let c = AudioComponentFindNext(null_mut(), &[nom(b"auou"), nom(b"ahal"), nom(b"appl"), 0, 0]);
            let mut u = null_mut();
            if c.is_null() || AudioComponentInstanceNew(c, &mut u) != 0 { return None; }
            let u = Unite(u);
            // nombres à virgule, un tampon par oreille
            let f = AudioStreamBasicDescription { mSampleRate: sr, mFormatID: nom(b"lpcm"), mFormatFlags: 1 | 8 | 32, mBytesPerPacket: 4, mFramesPerPacket: 1, mBytesPerFrame: 4, mChannelsPerFrame: 2, mBitsPerChannel: 32, mReserved: 0 };
            // les numéros sont ceux d'AudioUnitProperties.h ; 0 : toute l'unité, 1 : son entrée, 2 : sa sortie, la carte elle-même
            let pret = u.regle(2000, 0, &carte) && u.regle(8, 1, &f) && u.regle(23, 1, &Rappel { f: rend, r: r as _ });
            let (mut h, mut n) = (f, size_of::<AudioStreamBasicDescription>() as u32);
            (*r).mono = AudioUnitGetProperty(u.0, 8, 2, 0, (&raw mut h).cast(), &mut n) == 0 && h.mChannelsPerFrame == 1;
            u.regle(nom(b"fsiz"), 0, &256u32);
            u.regle(14, 0, &4096u32);
            (pret && AudioUnitInitialize(u.0) == 0 && AudioOutputUnitStart(u.0) == 0).then_some(u)
        }
    }
}

struct Rendu<'a> { m: &'a mut Moteur, tours: AtomicUsize, mono: bool }

extern "C" fn rend(r: *mut c_void, _: *mut u32, _: *const c_void, _: u32, n: u32, io: *mut Tampons) -> i32 {
    let debut = Instant::now();
    unsafe {
        let (r, io, n) = (&mut *(r as *mut Rendu), &mut *io, n as usize);
        if io.n < 2 || io.t.iter().any(|t| t.donnees.is_null() || (t.octets as usize) < n * 4) { return 0; }
        let (g, d) = (std::slice::from_raw_parts_mut(io.t[0].donnees, n), std::slice::from_raw_parts_mut(io.t[1].donnees, n));
        r.m.rend(g, d, &[], None);
        // une carte à une voie (AirPods pendant un appel) ne prend que la première : on y met les deux oreilles
        if r.mono { for (g, d) in g.iter_mut().zip(d) { *g = (*g + *d) * 0.5; } }
        r.tours.fetch_add(1, Relaxed);
        if debut.elapsed().as_secs_f32() > n as f32 / r.m.sr { RETARDS.fetch_add(1, Relaxed); }
    }
    0
}

pub struct Carte;
impl Carte {
    pub fn nouvelle() -> Carte { Carte }
    /// Les sorties branchées : identifiant et nom.
    pub fn liste(&self) -> Option<Vec<(String, String)>> { Some(cartes().into_iter().map(|c| (texte(c, b"uid "), texte(c, b"lnam"))).collect()) }
    /// Joue jusqu'à ce que la sortie change ou disparaisse. Faux : rien ne marche.
    pub fn joue(&self, m: &mut Moteur, e: &Etat) -> bool {
        let voulue = e.choisie();
        let Some(carte) = (match &voulue { Some(id) => cartes().into_iter().find(|c| texte(*c, b"uid ") == *id), None => habituelle() }) else { return false };
        let sr = lit::<f64>(carte, b"nsrt").filter(|s| (8_000.0..=768_000.0).contains(s)).unwrap_or(48_000.0);
        m.frequence(sr as f32);
        let mut r = Rendu { m, tours: AtomicUsize::new(0), mono: false };
        let r: *mut Rendu = &mut r;
        // la carte se tait et oublie notre adresse avant que le moteur ne nous revienne
        let Some(_unite) = Unite::ouvre(carte, sr, r) else { return false };
        let (mut vus, mut calme) = (0, 0);
        while !e.lache() {
            std::thread::sleep(Duration::from_millis(100));
            let t = unsafe { (*r).tours.load(Relaxed) };
            calme = if t == vus { calme + 1 } else { 0 };
            vus = t;
            // la liste suit ce qu'on branche, sans couper le son : un écran qui s'endort retire et remet la sienne sans arrêt
            e.branchees(self.liste());
            // on ne rouvre que si la carte à jouer change : casque branché, carte retirée ou revenue, autre fréquence, réveil du Mac
            let autre = match &voulue { Some(id) => texte(carte, b"uid ") != *id, None => habituelle().is_some_and(|c| c != carte) };
            if calme > 15 || autre || e.choisie() != voulue || lit::<u32>(carte, b"livn") == Some(0) || lit::<f64>(carte, b"nsrt").is_some_and(|s| s != sr) { return calme <= 15; }
        }
        true
    }
}
