//! La sortie du son, pareille sur Windows et sur Mac : la liste, le choix, et la musique qui avance même sans carte son.
use super::son::Carte;
use crate::son::Moteur;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Combien de fois la carte a manqué de son.
pub static RETARDS: AtomicUsize = AtomicUsize::new(0);

#[derive(Default)]
pub struct Etat { arret: AtomicBool, change: AtomicBool, /** La sortie voulue, branchée ou non. Rien : celle de l'ordinateur. */ voulue: Mutex<String>, sorties: Mutex<Vec<(String, String)>> }
impl Etat {
    /// Il faut lâcher la carte : l'app se ferme, ou la personne a choisi une autre sortie.
    pub fn lache(&self) -> bool { self.arret.load(Relaxed) || self.change.load(Relaxed) }
    /// La sortie voulue, si elle est branchée : son rang dans la liste et son identifiant.
    fn trouvee(&self) -> Option<(usize, String)> { let v = self.voulue.lock().ok()?.clone(); Some((self.sorties.lock().ok()?.iter().position(|s| !v.is_empty() && s.0 == v)?, v)) }
    /// L'identifiant de la sortie à ouvrir. Rien : celle de l'ordinateur.
    pub fn choisie(&self) -> Option<String> { self.trouvee().map(|t| t.1) }
    /// Une sortie est arrivée ou partie depuis : la liste est à refaire.
    pub fn perimee(&self, l: Option<Vec<(String, String)>>) -> bool { l.is_some_and(|l| self.sorties.lock().is_ok_and(|s| *s != l)) }
}

pub struct Son { etat: Arc<Etat>, fil: Option<std::thread::JoinHandle<()>> }

impl Son {
    /// `voulue` : la sortie choisie la dernière fois, ou rien.
    pub fn demarre(moteur: Moteur, voulue: String) -> Son {
        let etat = Arc::new(Etat { voulue: voulue.into(), ..Default::default() });
        let e = etat.clone();
        let fil = std::thread::Builder::new().name("son".into()).spawn(move || fil(moteur, &e)).ok();
        Son { etat, fil }
    }
    pub fn sorties(&self) -> Vec<String> { self.etat.sorties.lock().map(|s| s.iter().map(|s| s.1.clone()).collect()).unwrap_or_default() }
    /// 0 : celle de l'ordinateur.
    pub fn choix(&self) -> usize { self.etat.trouvee().map_or(0, |t| t.0 + 1) }
    pub fn choisit(&self, k: usize) {
        let id = self.etat.sorties.lock().ok().and_then(|s| Some(s.get(k.wrapping_sub(1))?.0.clone())).unwrap_or_default();
        if let Ok(mut v) = self.etat.voulue.lock() { *v = id; }
        self.etat.change.store(true, Relaxed);
    }
    /// Même débranchée : on la retrouvera.
    pub fn identifiant(&self) -> String { self.etat.voulue.lock().map(|v| v.clone()).unwrap_or_default() }
}

impl Drop for Son { fn drop(&mut self) { self.etat.arret.store(true, Relaxed); if let Some(f) = self.fil.take() { let _ = f.join(); } } }

fn fil(mut m: Moteur, e: &Etat) {
    let carte = Carte::nouvelle();
    while !e.arret.load(Relaxed) {
        e.change.store(false, Relaxed);
        if let Some(l) = carte.liste() && let Ok(mut s) = e.sorties.lock() { *s = l; }
        if !carte.joue(&mut m, e) { muet(&mut m, e); }
    }
}

#[test]
fn sortie_debranchee() {
    let l = |noms: &[&str]| noms.iter().map(|n| (n.to_string(), n.to_uppercase())).collect::<Vec<_>>();
    let s = Son { etat: Arc::new(Etat { voulue: "b".to_string().into(), sorties: l(&["a", "b", "c"]).into(), ..Default::default() }), fil: None };
    assert_eq!((s.choix(), s.etat.choisie().as_deref()), (2, Some("b")));
    // débranchée : celle de l'ordinateur joue, mais le choix n'est pas oublié
    *s.etat.sorties.lock().unwrap() = l(&["a", "c"]);
    assert_eq!((s.choix(), s.etat.choisie(), s.identifiant().as_str()), (0, None, "b"));
    // rebranchée, à une autre place
    *s.etat.sorties.lock().unwrap() = l(&["a", "c", "b"]);
    assert_eq!(s.choix(), 3);
    assert!(s.etat.perimee(Some(l(&["a", "c"]))) && !s.etat.perimee(Some(l(&["a", "c", "b"]))) && !s.etat.perimee(None));
    s.choisit(0);
    assert_eq!((s.choix(), s.identifiant().as_str(), s.etat.lache()), (0, "", true));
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
