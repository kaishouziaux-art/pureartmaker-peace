//! Les claviers MIDI sur Windows : tous ouverts, tout le temps, même branchés après.
use super::bluetooth;
use crate::midi::{Oreille, a_ecouter, laisse_finir};
use crate::son::Commun;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::{MMSYSERR_ALLOCATED, MMSYSERR_NODRIVER, MMSYSERR_NOMEM};
use windows::core::PCWSTR;

pub struct Midi { pub oreille: Arc<Oreille>, arret: Arc<AtomicBool>, fil: Option<std::thread::JoinHandle<()>> }

/// Une entrée ouverte, et de quoi la reconnaître. Windows garde son adresse pour nous rappeler : elle vit dans une boîte, qui ne bouge pas.
struct Entree { h: HMIDIIN, k: usize, cle: String, nom: String, depuis: Instant, oreille: Arc<Oreille> }
impl Entree {
    /// À peine ouverte et déjà morte : elle l'a été pendant que Windows retirait le clavier. Relancer une entrée qui marche ne lui fait rien.
    fn morte(&self) -> bool { self.depuis.elapsed().as_secs() < 5 && unsafe { midiInStart(self.h) } == MMSYSERR_NODRIVER }
}
impl Drop for Entree { fn drop(&mut self) { unsafe { midiInReset(self.h); midiInClose(self.h); } } }

unsafe extern "system" fn recu(_: HMIDIIN, quoi: u32, entree: usize, m: usize, _: usize) {
    // 0x3C3 : un message court est arrivé
    if quoi == 0x3C3 {
        let x = unsafe { &*(entree as *const Entree) };
        x.oreille.recoit(x.k, &[m as u8, (m >> 8) as u8, (m >> 16) as u8]);
    }
}

/// Les appareils débranchés depuis le dernier tour. Un clavier qui revient aussitôt retrouve sa place dans la liste, mais son ancienne ligne est morte.
static PARTIS: Mutex<Vec<String>> = Mutex::new(Vec::new());

unsafe extern "system" fn parti(_: HCMNOTIFICATION, _: *const c_void, quoi: CM_NOTIFY_ACTION, d: *const CM_NOTIFY_EVENT_DATA, _: u32) -> u32 {
    if quoi == CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL && let Ok(mut p) = PARTIS.lock() && let Ok(l) = unsafe { PCWSTR(&raw const (*d).u.DeviceInterface.SymbolicLink as *const u16).to_string() } { p.push(l.to_lowercase()); }
    0
}

impl Midi {
    pub fn demarre(commun: Arc<Commun>) -> Midi {
        let (oreille, arret) = (Arc::new(Oreille::nouvelle(commun)), Arc::new(AtomicBool::new(false)));
        let (o, a) = (oreille.clone(), arret.clone());
        bluetooth::ecoute(o.clone(), a.clone());
        let fil = std::thread::Builder::new().name("midi".into()).spawn(move || {
            let mut guet = HCMNOTIFICATION::default();
            let filtre = CM_NOTIFY_FILTER { cbSize: size_of::<CM_NOTIFY_FILTER>() as u32, Flags: CM_NOTIFY_FILTER_FLAG_ALL_INTERFACE_CLASSES, FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, ..Default::default() };
            unsafe { CM_Register_Notification(&filtre, None, Some(parti), &mut guet); }
            let (mut ouverts, mut k) = (Vec::<Box<Entree>>::new(), 0);
            while !a.load(Relaxed) {
                let partis = PARTIS.lock().map(|mut p| std::mem::take(&mut *p)).unwrap_or_default();
                let l = liste();
                ouverts.retain(|e| l.iter().any(|x| x.1 == e.cle) && !partis.iter().any(|p| e.cle.starts_with(p)) && !e.morte());
                let mut pris = None;
                for (place, cle, nom) in l {
                    if ouverts.iter().any(|e| e.cle == cle) { continue; }
                    k += 1;
                    let mut e = Box::new(Entree { h: HMIDIIN::default(), k, cle, nom, depuis: Instant::now(), oreille: o.clone() });
                    let ici = &*e as *const Entree as usize;
                    // une entrée qui refuse est retentée à chaque tour, sans déranger les autres
                    match unsafe { midiInOpen(&mut e.h, place, Some(recu as *const () as usize), Some(ici), CALLBACK_FUNCTION) } {
                        0 => if unsafe { midiInStart(e.h) } == 0 { ouverts.push(e); },
                        // selon le pilote, « déjà pris » ou « plus de mémoire » : un autre logiciel tient le clavier
                        MMSYSERR_ALLOCATED | MMSYSERR_NOMEM => pris = Some(e.nom.clone()),
                        _ => {}
                    }
                }
                o.montre(0, ouverts.iter().map(|e| (e.k, e.nom.clone())).collect(), pris);
                for _ in 0..10 { if !a.load(Relaxed) && PARTIS.lock().is_ok_and(|p| p.is_empty()) { std::thread::sleep(Duration::from_millis(100)); } }
            }
            unsafe { CM_Unregister_Notification(guet); }
        }).ok();
        Midi { oreille, arret, fil }
    }
}
impl Drop for Midi { fn drop(&mut self) { self.arret.store(true, Relaxed); if let Some(f) = self.fil.take() { laisse_finir(f); } } }

fn mots(t: &[u16]) -> String { String::from_utf16_lossy(t.split(|c| *c == 0).next().unwrap_or(t)) }

/// L'adresse de l'appareil dans Windows : la même pour toutes ses entrées, et c'est elle qui est annoncée quand on le débranche.
fn adresse(place: u32) -> String {
    unsafe {
        let (h, mut n) = (Some(HMIDIIN(place as usize as _)), 0u32);
        // DRV_QUERYDEVICEINTERFACESIZE, puis DRV_QUERYDEVICEINTERFACE
        if midiInMessage(h, 0x80D, Some(&raw mut n as usize), None) != 0 { return String::new(); }
        let mut t = vec![0u16; n as usize / 2];
        midiInMessage(h, 0x80C, Some(t.as_mut_ptr() as usize), Some(n as usize));
        mots(&t).to_lowercase()
    }
}

/// Les entrées branchées qu'on écoute : leur place, de quoi reconnaître chacune, et leur nom.
fn liste() -> Vec<(u32, String, String)> {
    let mut l: Vec<(u32, String, String)> = Vec::new();
    for place in 0..unsafe { midiInGetNumDevs() } {
        let mut c = MIDIINCAPSW::default();
        if unsafe { midiInGetDevCapsW(place as usize, &mut c, size_of::<MIDIINCAPSW>() as u32) } != 0 { continue; }
        let nom = mots(&{ c.szPname });
        let mut cle = format!("{} {nom}", adresse(place));
        // des jumeaux que leur pilote ne distingue pas
        while l.iter().any(|x| x.1 == cle) { cle.push('\''); }
        l.push((place, cle, nom));
    }
    a_ecouter(l, |x| x.2.as_str())
}

/// À lancer à la main, avec un vrai clavier : cargo test --lib claviers_de_ce_pc -- --ignored --nocapture
#[test]
#[ignore]
fn claviers_de_ce_pc() {
    for (place, cle, nom) in liste() { println!("{place} {nom}\n      {cle}"); }
    let (commun, moteur) = crate::son::Moteur::nouveau(48_000.0);
    let m = Midi::demarre(commun);
    std::thread::sleep(Duration::from_millis(600));
    println!("ouverts {:?}, pris {:?}", m.oreille.noms(), m.oreille.pris());
    drop((m, moteur));
}
