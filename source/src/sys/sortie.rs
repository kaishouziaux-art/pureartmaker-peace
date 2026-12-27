//! La sortie du son, pareille sur Windows et sur Mac : la liste, le choix, et la musique qui avance même sans carte son.
use super::son::Carte;
use crate::son::Moteur;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Combien de fois la carte a manqué de son.
pub static RETARDS: AtomicUsize = AtomicUsize::new(0);

#[derive(Default)]
pub struct Etat { arret: AtomicBool, change: AtomicBool, choix: AtomicUsize, sorties: Mutex<Vec<(String, String)>> }
impl Etat {
    /// Il faut lâcher la carte : l'app se ferme, ou la personne a choisi une autre sortie.
    pub fn lache(&self) -> bool { self.arret.load(Relaxed) || self.change.load(Relaxed) }
    /// L'identifiant de la sortie choisie. Rien : celle de l'ordinateur.
    pub fn choisie(&self) -> Option<String> { let k = self.choix.load(Relaxed); self.sorties.lock().ok()?.get(k.wrapping_sub(1)).map(|s| s.0.clone()) }
}

pub struct Son { etat: Arc<Etat>, fil: Option<std::thread::JoinHandle<()>> }

impl Son {
    /// `identifiant` : la sortie choisie la dernière fois, ou rien.
    pub fn demarre(moteur: Moteur, identifiant: String) -> Son {
        let etat = Arc::new(Etat::default());
        let e = etat.clone();
        let fil = std::thread::Builder::new().name("son".into()).spawn(move || fil(moteur, &e, identifiant)).ok();
        Son { etat, fil }
    }
    pub fn sorties(&self) -> Vec<String> { self.etat.sorties.lock().map(|s| s.iter().map(|s| s.1.clone()).collect()).unwrap_or_default() }
    /// 0 : celle de l'ordinateur.
    pub fn choix(&self) -> usize { self.etat.choix.load(Relaxed) }
    pub fn choisit(&self, k: usize) { self.etat.choix.store(k, Relaxed); self.etat.change.store(true, Relaxed); }
    pub fn identifiant(&self) -> String { self.etat.choisie().unwrap_or_default() }
}

impl Drop for Son { fn drop(&mut self) { self.etat.arret.store(true, Relaxed); if let Some(f) = self.fil.take() { let _ = f.join(); } } }

fn fil(mut m: Moteur, e: &Etat, identifiant: String) {
    let carte = Carte::nouvelle();
    let mut premiere = Some(identifiant);
    while !e.arret.load(Relaxed) {
        if let Some(l) = carte.liste() {
            // une sortie débranchée puis rebranchée garde sa place dans le choix
            let voulue = premiere.take().or_else(|| e.choisie()).unwrap_or_default();
            if let Ok(mut s) = e.sorties.lock() {
                *s = l;
                if !e.change.swap(false, Relaxed) { e.choix.store(s.iter().position(|s| s.0 == voulue).map_or(0, |k| k + 1), Relaxed); }
            }
        }
        if !carte.joue(&mut m, e) { muet(&mut m, e); }
    }
}

/// Aucune carte son : la musique avance quand même, l'image et l'enregistrement marchent.
fn muet(m: &mut Moteur, e: &Etat) {
    let debut = Instant::now();
    for k in 1..=40u32 {
        if e.lache() { return; }
        let n = (m.sr / 50.0) as usize;
        let (mut g, mut d) = (vec![0.0; n], vec![0.0; n]);
        m.rend(&mut g, &mut d, &[], None);
        std::thread::sleep((Duration::from_millis(20) * k).saturating_sub(debut.elapsed()));
    }
}
