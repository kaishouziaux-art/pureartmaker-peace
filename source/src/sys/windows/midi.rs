//! Les claviers MIDI sur Windows : tous ouverts, tout le temps, même branchés après.
use crate::midi::message;
use crate::son::{Commun, Ev};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Media::Audio::*;

pub struct Midi { arret: Arc<AtomicBool>, noms: Arc<Mutex<Vec<String>>>, dernier: Arc<AtomicUsize>, fil: Option<std::thread::JoinHandle<()>> }

/// Une entrée ouverte. Windows garde son adresse pour nous rappeler : elle vit dans une boîte, qui ne bouge pas.
struct Entree { h: HMIDIIN, k: usize, commun: Arc<Commun>, dernier: Arc<AtomicUsize> }

unsafe extern "system" fn recu(_: HMIDIIN, quoi: u32, entree: usize, m: usize, _: usize) {
    // 0x3C3 : un message court est arrivé
    if quoi == 0x3C3 && let Some(e) = message(&[m as u8, (m >> 8) as u8, (m >> 16) as u8]) {
        let x = unsafe { &*(entree as *const Entree) };
        if matches!(e, Ev::Note { .. }) { x.dernier.store(x.k, Relaxed); }
        x.commun.envoie(e);
    }
}

impl Midi {
    pub fn demarre(commun: Arc<Commun>) -> Midi {
        let (arret, noms) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(Vec::new())));
        let dernier = Arc::new(AtomicUsize::new(usize::MAX));
        let (a, n, d) = (arret.clone(), noms.clone(), dernier.clone());
        let fil = std::thread::Builder::new().name("midi".into()).spawn(move || {
            let mut ouverts: Vec<Box<Entree>> = Vec::new();
            let mut vus: Vec<String> = Vec::new();
            while !a.load(Relaxed) {
                let l = liste();
                if l != vus {
                    ferme(&mut ouverts);
                    d.store(usize::MAX, Relaxed);
                    if !vus.is_empty() { commun.envoie(Ev::Silence); }
                    let mut noms = Vec::new();
                    for (k, nom) in l.iter().enumerate() {
                        let mut e = Box::new(Entree { h: HMIDIIN::default(), k: noms.len(), commun: commun.clone(), dernier: d.clone() });
                        let ici = &*e as *const Entree as usize;
                        let ok = unsafe { midiInOpen(&mut e.h, k as u32, Some(recu as *const () as usize), Some(ici), CALLBACK_FUNCTION) == 0 && midiInStart(e.h) == 0 };
                        if ok { ouverts.push(e); noms.push(nom.clone()); }
                    }
                    // un clavier tout juste branché, ou pris par un autre logiciel : on réessaie au prochain tour
                    vus = if noms.len() == l.len() { l } else { noms.clone() };
                    if let Ok(mut n) = n.lock() { *n = noms; }
                }
                for _ in 0..10 { if !a.load(Relaxed) { std::thread::sleep(Duration::from_millis(100)); } }
            }
            ferme(&mut ouverts);
        }).ok();
        Midi { arret, noms, dernier, fil }
    }
    /// Celui qui vient de jouer.
    pub fn clavier(&self) -> Option<String> { self.noms.lock().ok()?.get(self.dernier.load(Relaxed)).cloned() }
    pub fn noms(&self) -> Vec<String> { self.noms.lock().map(|n| n.clone()).unwrap_or_default() }
}
impl Drop for Midi { fn drop(&mut self) { self.arret.store(true, Relaxed); if let Some(f) = self.fil.take() { let _ = f.join(); } } }

fn ferme(l: &mut Vec<Box<Entree>>) { for e in l.drain(..) { unsafe { midiInStop(e.h); midiInReset(e.h); midiInClose(e.h); } } }

fn liste() -> Vec<String> {
    unsafe {
        (0..midiInGetNumDevs()).filter_map(|k| {
            let mut c = MIDIINCAPSW::default();
            (midiInGetDevCapsW(k as usize, &mut c, size_of::<MIDIINCAPSW>() as u32) == 0).then(|| { let n = c.szPname; let f = n.iter().position(|x| *x == 0).unwrap_or(n.len()); String::from_utf16_lossy(&n[..f]) })
        }).collect()
    }
}
