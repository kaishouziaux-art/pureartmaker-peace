//! Ce qu'on voit du son : son onde en barres, et ses fréquences. Le mélange est vraiment joué, à côté, chaque fois qu'un réglage bouge.
use crate::params::{N, X};
use crate::son::banque::Banque;
use crate::son::echantillon::Echantillon;
use crate::son::fft::{C, Fft};
use crate::son::{Commun, RECENT, durees, rendu_de};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, channel};

pub const BARRES: usize = 150;
pub const BANDES: usize = 110;
/// Les fréquences montrées, en hertz.
pub const BAS: f32 = 50.0;
const HAUT: f32 = 16_000.0;
/// La touche montrée quand personne ne joue : le do du milieu.
pub const TOUCHE: u8 = 60;

/// Où va une fréquence, de 0 (grave) à 1 (aigu).
pub fn place(f: f32) -> f32 { (f / BAS).ln() / (HAUT / BAS).ln() }
pub fn hertz(note: f32) -> f32 { 440.0 * 2f32.powf((note - 69.0) / 12.0) }

/// Le plus haut de chaque tranche, de 0 à 1.
pub fn barres(n: usize, v: impl Fn(usize) -> f32) -> Vec<f32> {
    let mut o = vec![0.0f32; BARRES];
    for k in 0..n { let b = &mut o[k * BARRES / n]; *b = b.max(v(k)); }
    let m = o.iter().cloned().fold(1e-6, f32::max);
    // un peu relevé : les fins de sons se voient encore
    o.into_iter().map(|v| (v / m).powf(0.75)).collect()
}
pub fn d_un_son(s: &Echantillon) -> Vec<f32> {
    let (a, n) = (s.debut as usize, ((s.fin - s.debut) as usize).max(BARRES));
    barres(n, |k| s.gauche().get(a + k).map_or(0.0, |g| g.abs().max(s.droite()[a + k].abs())))
}

pub struct Analyse { fft: Fft, x: Vec<C>, w: Vec<f32> }
impl Default for Analyse { fn default() -> Self { Analyse { fft: Fft::nouvelle(RECENT), x: vec![C::default(); RECENT], w: (0..RECENT).map(|k| 0.5 - 0.5 * (std::f32::consts::TAU * k as f32 / RECENT as f32).cos()).collect() } } }
impl Analyse {
    /// Ajoute la force de chaque fréquence à `o`.
    fn ajoute(&mut self, son: impl Fn(usize) -> f32, o: &mut [f32]) {
        for (k, (x, w)) in self.x.iter_mut().zip(&self.w).enumerate() { *x = C { re: son(k) * w, im: 0.0 }; }
        self.fft.va(&mut self.x);
        for (o, x) in o.iter_mut().zip(&self.x) { *o += x.carre(); }
    }
    /// Range en bandes, des graves aux aigus : 0 en dessous de -60 dB, 1 pour la plus forte.
    fn bandes(s: &[f32], sr: f32) -> Vec<f32> {
        let p = |k: f32| BAS * (HAUT / BAS).powf(k / BANDES as f32) * RECENT as f32 / sr;
        let v: Vec<f32> = (0..BANDES).map(|k| {
            let (a, b) = (p(k as f32), p(k as f32 + 1.0));
            let ici = |x: f32| { let (i, f) = (x as usize, x.fract()); s.get(i).map_or(0.0, |v| v * (1.0 - f)) + s.get(i + 1).map_or(0.0, |v| v * f) };
            (a.ceil() as usize..b.floor() as usize + 1).map(|i| s.get(i).copied().unwrap_or(0.0)).fold(ici(a).max(ici(b)), f32::max)
        }).collect();
        let m = v.iter().cloned().fold(1e-9, f32::max);
        v.into_iter().map(|v| (1.0 + (v / m + 1e-9).log10() / 6.0).clamp(0.0, 1.0)).collect()
    }
    /// Ce qui sort en ce moment.
    pub fn direct(&mut self, c: &Commun) -> Vec<f32> {
        let (mut r, mut o) = ([0.0; RECENT], vec![0.0; RECENT / 2]);
        c.recent(&mut r);
        self.ajoute(|k| r[k], &mut o);
        Self::bandes(&o, f32::from_bits(c.sr.load(Relaxed)))
    }
}

/// Le mélange, tel qu'il sera enregistré.
pub struct Melange { pub barres: Vec<f32>, pub bandes: Vec<f32>, /** En secondes : tout, puis l'attaque et la suite. */ pub duree: f32, pub durees: [f32; 2] }
fn melange(e: Banque, v: [f32; N]) -> Melange {
    let d = durees(&e, v[X], TOUCHE);
    let sr = 48_000.0;
    let s = rendu_de(e, v, TOUCHE, sr, false);
    // le silence de la fin ne se montre pas
    let m = s.iter().map(|x| x[0].abs().max(x[1].abs())).fold(0.0, f32::max);
    let n = s.iter().rposition(|x| x[0].abs().max(x[1].abs()) > m * 0.01).unwrap_or(0) + 1;
    let (mut a, mut o) = (Analyse::default(), vec![0.0; RECENT / 2]);
    for z in (0..n).step_by(RECENT) { a.ajoute(|k| s.get(z + k).map_or(0.0, |x| x[0] + x[1]), &mut o); }
    Melange { barres: barres(n, |k| s[k][0].abs().max(s[k][1].abs())), bandes: Analyse::bandes(&o, sr), duree: n as f32 / sr, durees: d }
}

type Cle = (u64, [u32; N]);
/// Refait le mélange à côté, un à la fois : l'image n'attend jamais.
#[derive(Default)]
pub struct Atelier { fait: Option<Cle>, attend: Option<(Cle, Receiver<Melange>)>, pub la: Option<Arc<Melange>> }
impl Atelier {
    pub fn suit(&mut self, c: &Commun) {
        if let Some((cle, r)) = &self.attend {
            match r.try_recv() {
                Ok(m) => { (self.fait, self.la) = (Some(*cle), Some(Arc::new(m))); self.attend = None; }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.fait = Some(*cle); self.attend = None; }
                _ => return,
            }
        }
        let b = c.banque();
        let v: [f32; N] = std::array::from_fn(|i| if crate::params::garde(i) { c.p.lit(i) } else { crate::params::LISTE[i].origine });
        let cle = (b.version, v.map(f32::to_bits));
        if self.fait == Some(cle) { return; }
        if b.sons.iter().all(Option::is_none) { (self.fait, self.la) = (Some(cle), None); return; }
        let (tx, rx) = channel();
        if std::thread::Builder::new().name("onde".into()).spawn(move || { let _ = tx.send(melange((*b).clone(), v)); }).is_ok() { self.attend = Some((cle, rx)); }
    }
    /// Plus rien à calculer.
    pub fn a_jour(&self) -> bool { self.attend.is_none() }
}

#[test]
fn les_hertz_sont_vrais() {
    // une note à 440 Hz : la bande la plus forte est celle de 440 Hz, seule ou dans le mélange
    let sr = 48_000.0;
    let g: Vec<f32> = (0..48_000).map(|k| (std::f32::consts::TAU * 440.0 * k as f32 / sr).sin() * 0.3).collect();
    let s = Arc::new(Echantillon::nouveau("la", sr, g, vec![], Some(69.0)).unwrap());
    let mut e = Banque::default();
    e.sons[0] = Some(s.clone());
    e.repare();
    let t = std::time::Instant::now();
    let m = melange(e, std::array::from_fn(|i| crate::params::LISTE[i].origine));
    println!("mélange montré en {:.0} ms", t.elapsed().as_secs_f32() * 1000.0);
    let fort = (0..BANDES).max_by(|a, b| m.bandes[*a].total_cmp(&m.bandes[*b])).unwrap();
    assert!((fort as f32 + 0.5 - place(hertz(TOUCHE as f32)) * BANDES as f32).abs() <= 1.0, "{fort}");
    // joué plus grave, il dure plus longtemps, et l'onde le dit
    assert!(m.duree > 1.6 && d_un_son(&s).iter().all(|v| *v > 0.5));
}
