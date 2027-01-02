//! Effets du bus : ensemble, écho au tempo, grande réverbération, vieux caméscope (Memory) et garde-fou de sortie.
use super::voix::{bruit, coef, svf};
use std::f32::consts::TAU;

/// Ligne à retard circulaire, longueur en puissance de deux.
struct Ligne { b: Vec<f32>, m: usize, w: usize }

impl Ligne {
    fn nouvelle(n: usize) -> Ligne { let l = (n + 8).next_power_of_two(); Ligne { b: vec![0.0; l], m: l - 1, w: 0 } }
    #[inline(always)]
    fn ecrit(&mut self, x: f32) { self.b[self.w] = x; self.w = (self.w + 1) & self.m; }
    /// Valeur écrite il y a `d` échantillons (d >= 1), interpolée.
    #[inline(always)]
    fn lit(&self, d: f32) -> f32 {
        let i = d as usize;
        let f = d - i as f32;
        let a = self.b[self.w.wrapping_sub(i) & self.m];
        a + (self.b[self.w.wrapping_sub(i + 1) & self.m] - a) * f
    }
    #[inline(always)]
    fn passe_tout(&mut self, x: f32, d: f32, g: f32) -> f32 {
        let r = self.lit(d);
        let e = x - g * r;
        self.ecrit(e);
        r + g * e
    }
    pub fn vide(&mut self) { self.b.fill(0.0); }
}

// ---------------------------------------------------------------- chaleur

/// Un vieil ampli à lampes, poussé doucement. On passe par la primitive de tanh : la saturation ne crée pas de faux aigus.
#[derive(Default)]
pub struct Chaleur { x: [f64; 2] }

impl Chaleur {
    pub fn traite(&mut self, s: &mut [[f32; 2]], dose: f32) {
        if dose < 0.002 { return; }
        // un peu de travers, comme une lampe : la note gagne aussi des harmoniques paires. Le continu s'en va à la sortie
        const PENCHE: f64 = 0.18;
        let pousse = 1.0 + 11.0 * (dose * dose) as f64;
        let (rend, repos, mix) = (pousse.powf(-0.72), PENCHE.tanh(), (dose * 6.0).min(1.0));
        // ln(cosh x), sans déborder
        let l = |x: f64| x.abs() + (-2.0 * x.abs()).exp().ln_1p();
        for x in s { for c in 0..2 {
            let e = x[c] as f64 * pousse + PENCHE;
            let d = e - self.x[c];
            let y = if d.abs() > 1e-5 { (l(e) - l(self.x[c])) / d } else { e.tanh() };
            self.x[c] = e;
            x[c] += (((y - repos) * rend) as f32 - x[c]) * mix;
        } }
    }
}

// ---------------------------------------------------------------- ensemble

pub struct Ensemble { l: [Ligne; 2], ph: [f32; 2], sr: f32 }

impl Ensemble {
    pub fn nouveau(sr: f32) -> Self { Ensemble { l: [Ligne::nouvelle((sr * 0.03) as usize), Ligne::nouvelle((sr * 0.03) as usize)], ph: [0.0; 2], sr } }
    pub fn traite(&mut self, s: &mut [[f32; 2]], dose: f32) {
        if dose < 0.001 { return; }
        let ms = self.sr * 0.001;
        for x in s {
            self.ph[0] = (self.ph[0] + 0.53 / self.sr).fract();
            self.ph[1] = (self.ph[1] + 5.1 / self.sr).fract();
            self.l[0].ecrit(x[0]);
            self.l[1].ecrit(x[1]);
            for c in 0..2 {
                let mut y = 0.0;
                for k in 0..3 {
                    let q = k as f32 / 3.0 + c as f32 * 0.17;
                    let d = 9.0 + 2.6 * ((self.ph[0] + q) * TAU).sin() + 0.22 * ((self.ph[1] + q) * TAU).sin();
                    y += self.l[if k == 1 { 1 - c } else { c }].lit(d * ms);
                }
                x[c] = x[c] * (1.0 - 0.38 * dose) + y * 0.42 * dose;
            }
        }
    }
    pub fn vide(&mut self) { for l in &mut self.l { l.vide(); } }
}

// ---------------------------------------------------------------- écho

pub struct Echo { l: [Ligne; 2], d: f32, lp: [f32; 2], hp: [f32; 2], ph: f32, sr: f32 }

impl Echo {
    pub fn nouveau(sr: f32) -> Self { Echo { l: [Ligne::nouvelle((sr * 2.6) as usize), Ligne::nouvelle((sr * 2.6) as usize)], d: 0.0, lp: [0.0; 2], hp: [0.0; 2], ph: 0.0, sr } }
    /// Les répétitions passent d'une oreille à l'autre. Remplit `envoi` avec l'écho, pour nourrir aussi la réverbération.
    pub fn traite(&mut self, s: &mut [[f32; 2]], envoi: &mut [[f32; 2]], temps: f32, dose: f32, retour: f32, derive: f32) {
        let but = (temps * self.sr).clamp(self.sr * 0.03, self.sr * 2.5);
        if self.d == 0.0 { self.d = but; }
        let (a, b) = (1.0 - (-TAU * 4200.0 / self.sr).exp(), 1.0 - (-TAU * 180.0 / self.sr).exp());
        let suit = 1.0 - (-6.0 / self.sr).exp();
        for (x, e) in s.iter_mut().zip(envoi) {
            self.d += (but - self.d) * suit;
            self.ph = (self.ph + 0.31 / self.sr).fract();
            let d = self.d + (self.ph * TAU).sin() * derive * self.sr * 0.0011;
            let r = [self.l[0].lit(d.max(2.0)), self.l[1].lit((d * 1.004).max(2.0))];
            let mut f = [0.0; 2];
            for c in 0..2 {
                self.lp[c] += (r[c] - self.lp[c]) * a;
                self.hp[c] += (self.lp[c] - self.hp[c]) * b;
                f[c] = (self.lp[c] - self.hp[c]) * retour;
            }
            self.l[0].ecrit((x[0] + x[1]) * 0.5 + f[1]);
            self.l[1].ecrit(f[0]);
            *e = [r[0] * dose, r[1] * dose];
            x[0] += e[0];
            x[1] += e[1];
        }
    }
    pub fn vide(&mut self) { for l in &mut self.l { l.vide(); } self.lp = [0.0; 2]; self.hp = [0.0; 2]; }
}

// ---------------------------------------------------------------- réverbération

const RETARDS: [f32; 8] = [41.3, 47.9, 53.7, 61.1, 68.9, 77.3, 86.1, 97.7];
const BOUCLE: [f32; 8] = [7.1, 8.3, 9.7, 11.3, 12.9, 14.3, 16.1, 18.7];
const ENTREE: [[f32; 4]; 2] = [[4.77, 3.59, 12.73, 9.31], [5.13, 3.87, 11.91, 8.59]];

pub struct Salle {
    sr: f32,
    pre: [Ligne; 2],
    entree: [[Ligne; 4]; 2],
    l: [Ligne; 8],
    ap: [Ligne; 8],
    lp: [f32; 8],
    hp: [f32; 8],
    ph: [f32; 8],
    octave: Ligne,
    tete: f32,
    lp_oct: f32,
    hp_oct: f32,
    retour_oct: f32,
}

impl Salle {
    pub fn nouvelle(sr: f32) -> Self {
        let ms = |x: f32| Ligne::nouvelle((x * sr * 0.001) as usize + 64);
        Salle {
            sr,
            pre: std::array::from_fn(|_| ms(200.0)),
            entree: std::array::from_fn(|c| std::array::from_fn(|k| ms(ENTREE[c][k]))),
            l: std::array::from_fn(|k| ms(RETARDS[k] * 1.6)),
            ap: std::array::from_fn(|k| ms(BOUCLE[k] * 1.6 + 2.0)),
            lp: [0.0; 8], hp: [0.0; 8],
            ph: std::array::from_fn(|k| k as f32 * 0.137),
            octave: ms(260.0), tete: 0.0, lp_oct: 0.0, hp_oct: 0.0, retour_oct: 0.0,
        }
    }

    /// `duree` : temps pour perdre 60 dB. `clair` : coupure des aigus dans la salle. `eclat` : octave au-dessus, réinjectée.
    pub fn traite(&mut self, entree: &[[f32; 2]], sortie: &mut [[f32; 2]], taille: f32, duree: f32, clair: f32, attente_ms: f32, eclat: f32) {
        let ms = self.sr * 0.001;
        let a = 1.0 - (-TAU * clair / self.sr).exp();
        let b = 1.0 - (-TAU * 90.0 / self.sr).exp();
        let g: [f32; 8] = std::array::from_fn(|k| (-6.9078 * (RETARDS[k] + BOUCLE[k]) * taille * 0.001 / duree).exp());
        let fenetre = 0.11 * self.sr;
        let (ao, bo) = (1.0 - (-TAU * 5200.0 / self.sr).exp(), 1.0 - (-TAU * 350.0 / self.sr).exp());
        for (x, s) in entree.iter().zip(sortie) {
            let mut e = [0.0; 2];
            for c in 0..2 {
                self.pre[c].ecrit(x[c] + self.retour_oct * eclat);
                let mut v = self.pre[c].lit((attente_ms * ms).max(1.0));
                for k in 0..4 { v = self.entree[c][k].passe_tout(v, ENTREE[c][k] * ms, if k < 2 { 0.72 } else { 0.62 }); }
                e[c] = v;
            }
            let mut o = [0.0f32; 8];
            for k in 0..8 {
                self.ph[k] = (self.ph[k] + (0.23 + 0.061 * k as f32) / self.sr).fract();
                let r = self.l[k].lit(RETARDS[k] * taille * ms + (self.ph[k] * TAU).sin() * 0.28 * ms);
                self.lp[k] += (r - self.lp[k]) * a;
                self.hp[k] += (self.lp[k] - self.hp[k]) * b;
                o[k] = (self.lp[k] - self.hp[k] * 0.35) * g[k];
            }
            // mélange de Hadamard : chaque ligne nourrit toutes les autres
            let mut m = o;
            for pas in [1usize, 2, 4] {
                for i in 0..8 { if i & pas == 0 { let (p, q) = (m[i], m[i | pas]); m[i] = p + q; m[i | pas] = p - q; } }
            }
            for k in 0..8 {
                let v = self.ap[k].passe_tout(m[k] * 0.353_553_4 + e[k & 1] * 0.5, BOUCLE[k] * taille * ms, 0.55);
                self.l[k].ecrit(v);
            }
            s[0] = (o[0] - o[2] + o[4] + o[7]) * 0.72;
            s[1] = (o[1] - o[3] + o[5] - o[6]) * 0.72;
            if eclat > 0.001 {
                self.octave.ecrit((s[0] + s[1]) * 0.5);
                self.tete = (self.tete + 1.0) % fenetre;
                let t2 = (self.tete + fenetre * 0.5) % fenetre;
                let v = self.octave.lit(fenetre - self.tete + 2.0) * (std::f32::consts::PI * self.tete / fenetre).sin().powi(2)
                    + self.octave.lit(fenetre - t2 + 2.0) * (std::f32::consts::PI * t2 / fenetre).sin().powi(2);
                self.lp_oct += (v - self.lp_oct) * ao;
                self.hp_oct += (self.lp_oct - self.hp_oct) * bo;
                self.retour_oct = self.lp_oct - self.hp_oct;
            } else { self.retour_oct = 0.0; }
        }
    }

    pub fn vide(&mut self) {
        for l in self.pre.iter_mut().chain(self.entree.iter_mut().flatten()).chain(&mut self.l).chain(&mut self.ap) { l.vide(); }
        self.octave.vide();
        (self.lp, self.hp, self.lp_oct, self.hp_oct, self.retour_oct) = ([0.0; 8], [0.0; 8], 0.0, 0.0, 0.0);
    }
}

// ---------------------------------------------------------------- Memory : le vieux caméscope

pub struct Souvenir { l: [Ligne; 2], ph: [f32; 2], alea: [f32; 2], d: f32, garde: [f32; 2], hor: f32, lp: [[f32; 2]; 2], hp: [f32; 2], h: u32, sr: f32 }

impl Souvenir {
    pub fn nouveau(sr: f32) -> Self {
        Souvenir { l: [Ligne::nouvelle((sr * 0.03) as usize), Ligne::nouvelle((sr * 0.03) as usize)], ph: [0.0; 2], alea: [0.0; 2], d: 1.0, garde: [0.0; 2], hor: 0.0, lp: [[0.0; 2]; 2], hp: [0.0; 2], h: 77, sr }
    }
    /// `m` : usure de 0 à 1. `souffle` : le bruit de bande ne s'entend que quand on joue.
    pub fn traite(&mut self, s: &mut [[f32; 2]], m: f32, souffle: f32) {
        if m < 0.004 && self.d < 1.01 { return; }
        let ms = self.sr * 0.001;
        let pleure = m * m;
        let but = 1.0 + pleure * 4.4 * ms;
        let cadence = (48_000.0 * (-4.2 * m).exp2() / self.sr).min(1.0);
        let pas = (13.0 - 7.5 * m).exp2();
        let c = coef(20_000.0 * (-1.6 * pleure).exp2(), 0.75, self.sr);
        let pousse = 1.0 + 2.2 * m;
        let b = 1.0 - (-TAU * (12.0 + 190.0 * pleure) / self.sr).exp();
        let mix = (m * 12.0).min(1.0);
        const MU: f32 = 40.0;
        let lmu = (1.0 + MU).ln();
        for x in s {
            self.ph[0] = (self.ph[0] + 0.62 / self.sr).fract();
            self.ph[1] = (self.ph[1] + 6.7 / self.sr).fract();
            if self.ph[1] * self.sr < 6.7 { self.alea[1] = bruit(&mut self.h); }
            self.alea[0] += (self.alea[1] - self.alea[0]) * 12.0 / self.sr;
            self.d += (but - self.d) * 5.0 / self.sr;
            let d = self.d * (1.0 + 0.55 * (self.ph[0] * TAU).sin() + 0.05 * (self.ph[1] * TAU).sin() + 0.3 * self.alea[0]);
            self.hor += cadence;
            let prend = self.hor >= 1.0;
            if prend { self.hor = self.hor.fract(); }
            for k in 0..2 {
                self.l[k].ecrit(x[k]);
                let v = self.l[k].lit(d.max(1.0));
                self.hp[k] += (v - self.hp[k]) * b;
                let v = v - self.hp[k];
                if prend {
                    let v = (v * pousse).tanh() / pousse.powf(0.8);
                    // peu de bits, mais répartis comme dans les vieux appareils : fins sur les sons faibles
                    let a = (v.abs().min(1.5) * MU + 1.0).ln() / lmu;
                    let a = (a * pas).round() / pas;
                    self.garde[k] = ((a * lmu).exp() - 1.0) / MU * v.signum();
                }
                let v = self.garde[k] + bruit(&mut self.h) * 0.0032 * pleure * souffle;
                let v = svf(&mut self.lp[k], v, c).0;
                x[k] += (v - x[k]) * mix;
            }
        }
    }
    pub fn vide(&mut self) { for l in &mut self.l { l.vide(); } self.garde = [0.0; 2]; self.hp = [0.0; 2]; self.lp = [[0.0; 2]; 2]; self.d = 1.0; }
}

// ---------------------------------------------------------------- sortie

pub struct Sortie { hp: [f32; 2], frein: f32, sr: f32 }

impl Sortie {
    pub fn nouvelle(sr: f32) -> Self { Sortie { hp: [0.0; 2], frein: 1.0, sr } }
    /// Retire le continu, retient les accords trop forts, puis arrondit ce qui dépasse. Ne sature jamais à plus de -0,3 dB.
    pub fn traite(&mut self, s: &mut [[f32; 2]]) {
        let b = 1.0 - (-TAU * 18.0 / self.sr).exp();
        let (vite, lent) = (1.0 - (-1.0 / (0.0015 * self.sr)).exp(), 1.0 - (-1.0 / (0.18 * self.sr)).exp());
        for x in s {
            for k in 0..2 { self.hp[k] += (x[k] - self.hp[k]) * b; x[k] -= self.hp[k]; }
            let c = x[0].abs().max(x[1].abs());
            let but = if c > 0.62 { 0.62 / c } else { 1.0 };
            self.frein += (but - self.frein) * if but < self.frein { vite } else { lent };
            for v in x {
                let y = *v * self.frein;
                let a = y.abs();
                *v = if a > 0.7 { (0.7 + 0.265 * ((a - 0.7) / 0.265).tanh()) * y.signum() } else { y };
                if !v.is_finite() { *v = 0.0; }
            }
        }
    }
}

/// Tous les effets d'un moteur, avec leurs tampons.
pub struct Effets { pub chaleur: Chaleur, pub ensemble: Ensemble, pub echo: Echo, pub salle: Salle, pub souvenir: Souvenir, pub sortie: Sortie }

impl Effets {
    pub fn nouveaux(sr: f32) -> Self {
        Effets { chaleur: Chaleur::default(), ensemble: Ensemble::nouveau(sr), echo: Echo::nouveau(sr), salle: Salle::nouvelle(sr), souvenir: Souvenir::nouveau(sr), sortie: Sortie::nouvelle(sr) }
    }
    pub fn vide(&mut self) { self.ensemble.vide(); self.echo.vide(); self.salle.vide(); self.souvenir.vide(); self.sortie.hp = [0.0; 2]; }
}
