//! Les claviers MIDI sur Mac : tous ouverts, tout le temps, même branchés après.
use crate::midi::{Oreille, a_ecouter, laisse_finir, messages};
use crate::son::Commun;
use objc2_core_foundation::{CFRetained, CFRunLoop, CFString, kCFRunLoopDefaultMode};
use std::ffi::c_void;
use std::ptr::{NonNull, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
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

pub struct Midi { pub oreille: Arc<Oreille>, arret: Arc<AtomicBool>, fil: Option<std::thread::JoinHandle<()>> }

/// Une liste de paquets : leur nombre, puis pour chacun l'heure (8 octets), la longueur (2) et les messages.
extern "C" fn recu(liste: *const u8, oreille: *mut c_void, k: *mut c_void) {
    unsafe {
        let o = &*(oreille as *const Oreille);
        let mut p = liste.add(4);
        for _ in 0..(liste as *const u32).read_unaligned() {
            let n = (p.add(8) as *const u16).read_unaligned() as usize;
            messages(std::slice::from_raw_parts(p.add(10), n), |m| o.recoit(k as usize, m));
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
        let (oreille, arret) = (Arc::new(Oreille::nouvelle(commun)), Arc::new(AtomicBool::new(false)));
        let (o, a) = (oreille.clone(), arret.clone());
        let fil = std::thread::Builder::new().name("midi".into()).spawn(move || unsafe {
            let titre = CFString::from_static_str("PEACE Sample Maker");
            let (mut client, mut port) = (0, 0);
            if MIDIClientCreate(&*titre, std::ptr::null(), null_mut(), &mut client) != 0 { return; }
            MIDIInputPortCreate(client, &*titre, recu, Arc::as_ptr(&o) as _, &mut port);
            let (mut ouverts, mut k) = (Vec::<(u32, usize, String)>::new(), 0usize);
            while !a.load(Relaxed) {
                let l: Vec<(u32, String)> = (0..MIDIGetNumberOfSources()).map(|k| MIDIGetSource(k)).filter(|s| *s != 0).map(|s| (s, nom(s))).collect();
                let l = a_ecouter(l, |x| x.1.as_str());
                ouverts.retain(|e| l.iter().any(|x| x.0 == e.0) || { MIDIPortDisconnectSource(port, e.0); false });
                for (s, nom) in l { if !ouverts.iter().any(|e| e.0 == s) { k += 1; if MIDIPortConnectSource(port, s, k as _) == 0 { ouverts.push((s, k, nom)); } } }
                o.montre(0, ouverts.iter().map(|e| (e.1, e.2.clone())).collect(), None);
                // c'est pendant cette attente que le Mac nous apprend qu'un clavier arrive ou s'en va
                let t = Instant::now();
                CFRunLoop::run_in_mode(kCFRunLoopDefaultMode, 0.3, false);
                std::thread::sleep(Duration::from_millis(250).saturating_sub(t.elapsed()));
            }
            MIDIClientDispose(client);
        }).ok();
        Midi { oreille, arret, fil }
    }
}
impl Drop for Midi { fn drop(&mut self) { self.arret.store(true, Relaxed); if let Some(f) = self.fil.take() { laisse_finir(f); } } }
