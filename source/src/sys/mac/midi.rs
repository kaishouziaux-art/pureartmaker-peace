//! Les claviers MIDI sur Mac : tous ouverts, tout le temps, même branchés après.
use crate::midi::messages;
use crate::son::{Commun, Ev};
use objc2_core_foundation::{CFRetained, CFRunLoop, CFString, kCFRunLoopDefaultMode};
use std::ffi::c_void;
use std::ptr::{NonNull, null_mut};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[link(name = "CoreMIDI", kind = "framework")]
unsafe extern "C" {
    static kMIDIPropertyDisplayName: *const CFString;
    fn MIDIClientCreate(nom: *const CFString, change: *const c_void, r: *mut c_void, client: *mut u32) -> i32;
    fn MIDIClientDispose(client: u32) -> i32;
    fn MIDIInputPortCreate(client: u32, nom: *const CFString, recu: extern "C" fn(*const u8, *mut c_void, *mut c_void), r: *mut c_void, port: *mut u32) -> i32;
    fn MIDIGetNumberOfSources() -> usize;
    fn MIDIGetSource(k: usize) -> u32;
    fn MIDIPortConnectSource(port: u32, source: u32, r: *mut c_void) -> i32;
    fn MIDIPortDisconnectSource(port: u32, source: u32) -> i32;
    fn MIDIObjectGetStringProperty(objet: u32, quoi: *const CFString, s: *mut *mut CFString) -> i32;
}

pub struct Midi { arret: Arc<AtomicBool>, noms: Arc<Mutex<Vec<String>>>, dernier: Arc<AtomicUsize>, fil: Option<std::thread::JoinHandle<()>> }

struct Oreille { commun: Arc<Commun>, dernier: Arc<AtomicUsize> }

/// Une liste de paquets : leur nombre, puis pour chacun l'heure (8 octets), la longueur (2) et les messages.
extern "C" fn recu(liste: *const u8, oreille: *mut c_void, k: *mut c_void) {
    unsafe {
        let o = &*(oreille as *const Oreille);
        let mut p = liste.add(4);
        for _ in 0..(liste as *const u32).read_unaligned() {
            let n = (p.add(8) as *const u16).read_unaligned() as usize;
            messages(std::slice::from_raw_parts(p.add(10), n), |e| { if matches!(e, Ev::Note { .. }) { o.dernier.store(k as usize, Relaxed); } o.commun.envoie(e); });
            p = p.add(10 + n);
            // sur les puces Apple, chaque paquet commence à une adresse multiple de quatre
            if cfg!(target_arch = "aarch64") { p = p.add(p.align_offset(4)); }
        }
    }
}

fn nom(source: u32) -> String {
    let mut s = null_mut();
    unsafe { MIDIObjectGetStringProperty(source, kMIDIPropertyDisplayName, &mut s); }
    NonNull::new(s).map(|s| unsafe { CFRetained::from_raw(s) }.to_string()).unwrap_or_else(|| "MIDI".into())
}

impl Midi {
    pub fn demarre(commun: Arc<Commun>) -> Midi {
        let (arret, noms, dernier) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicUsize::new(usize::MAX)));
        let (a, n, d) = (arret.clone(), noms.clone(), dernier.clone());
        let fil = std::thread::Builder::new().name("midi".into()).spawn(move || unsafe {
            let o = Oreille { commun, dernier: d };
            let titre = CFString::from_static_str("Peace Melody");
            let (mut client, mut port) = (0, 0);
            if MIDIClientCreate(&*titre, std::ptr::null(), null_mut(), &mut client) != 0 { return; }
            MIDIInputPortCreate(client, &*titre, recu, &o as *const Oreille as _, &mut port);
            let mut vus: Vec<u32> = Vec::new();
            while !a.load(Relaxed) {
                let l: Vec<u32> = (0..MIDIGetNumberOfSources()).map(|k| MIDIGetSource(k)).filter(|s| *s != 0).collect();
                if l != vus {
                    for s in &vus { MIDIPortDisconnectSource(port, *s); }
                    o.dernier.store(usize::MAX, Relaxed);
                    if !vus.is_empty() { o.commun.envoie(Ev::Silence); }
                    for (k, s) in l.iter().enumerate() { MIDIPortConnectSource(port, *s, k as _); }
                    if let Ok(mut n) = n.lock() { *n = l.iter().map(|s| nom(*s)).collect(); }
                    vus = l;
                }
                // c'est pendant cette attente que le Mac nous apprend qu'un clavier arrive ou s'en va
                let t = Instant::now();
                CFRunLoop::run_in_mode(kCFRunLoopDefaultMode, 0.3, false);
                std::thread::sleep(Duration::from_millis(250).saturating_sub(t.elapsed()));
            }
            MIDIClientDispose(client);
        }).ok();
        Midi { arret, noms, dernier, fil }
    }
    /// Celui qui vient de jouer.
    pub fn clavier(&self) -> Option<String> { self.noms.lock().ok()?.get(self.dernier.load(Relaxed)).cloned() }
    pub fn noms(&self) -> Vec<String> { self.noms.lock().map(|n| n.clone()).unwrap_or_default() }
}
impl Drop for Midi { fn drop(&mut self) { self.arret.store(true, Relaxed); if let Some(f) = self.fil.take() { let _ = f.join(); } } }
