//! La forêt : de vrais enregistrements (vent, ruisseau, pluie, oiseaux, grillons), fabriqués par outils/banque.py.
//! Les oiseaux et les gouttes chantent dans l'accord que tu joues. La forêt se réveille quand on joue et se rendort après.
use super::lieux::Eau;
use super::voix::{BLOC, bruit, coef, svf};
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

static FICHIER: &[u8] = include_bytes!("../../assets/foret.bin");
const SR_BANQUE: f32 = 32_000.0;
const VENT: usize = 0;
const RUISSEAU: usize = 1;
const PLUIE: usize = 2;
const MATIN: usize = 3;
const GRILLONS: usize = 4;

/// `genre` : 0 boucle, 1 oiseau de jour, 2 oiseau de nuit, 3 oiseau du lac, 4 goutte. `note` : hauteur du premier sifflement, en Hz.
struct Son { genre: u8, note: f32, c: [Vec<i16>; 2] }

const PAS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408,
    449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630,
    9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

/// Décodeur IMA ADPCM.
fn decode(d: &[u8], n: usize) -> Vec<i16> {
    let (mut p, mut k, mut o) = (0i32, 0i32, Vec::with_capacity(n));
    for i in 0..n {
        let c = (d[i / 2] >> (4 * (i % 2))) as i32 & 15;
        let q = PAS[k as usize];
        let r = (q >> 3) + if c & 4 != 0 { q } else { 0 } + if c & 2 != 0 { q >> 1 } else { 0 } + if c & 1 != 0 { q >> 2 } else { 0 };
        p = (if c & 8 != 0 { p - r } else { p + r }).clamp(-32768, 32767);
        k = (k + [-1, -1, -1, -1, 2, 4, 6, 8][(c & 7) as usize]).clamp(0, 88);
        o.push(p as i16);
    }
    o
}

fn banque() -> &'static [Son] {
    static B: OnceLock<Vec<Son>> = OnceLock::new();
    B.get_or_init(|| {
        let u = |i: usize| u32::from_le_bytes(FICHIER[i..i + 4].try_into().unwrap());
        let nb = u16::from_le_bytes([FICHIER[6], FICHIER[7]]) as usize;
        let corps = &FICHIER[8 + nb * 14..];
        (0..nb).map(|k| {
            let t = 8 + k * 14;
            let (n, o) = (u(t + 2) as usize, u(t + 10) as usize);
            let c = |i: usize| if i < FICHIER[t + 1] as usize { decode(&corps[o + i * n.div_ceil(2)..], n) } else { Vec::new() };
            Son { genre: FICHIER[t], note: f32::from_bits(u(t + 6)), c: [c(0), c(1)] }
        }).collect()
    })
}

/// Lecture cubique, `v` : canal, `p` : position. `boucle` : la fin rejoint le début.
#[inline(always)]
fn lit(v: &[i16], p: f64, boucle: bool) -> f32 {
    let i = p as usize;
    let f = (p - i as f64) as f32;
    let n = v.len();
    let g = |k: usize| if k < n { v[k] as f32 } else if boucle { v[k - n] as f32 } else { 0.0 };
    let (a, b, c, d) = (if i > 0 { g(i - 1) } else if boucle { v[n - 1] as f32 } else { 0.0 }, g(i), g(i + 1), g(i + 2));
    (b + 0.5 * f * ((c - a) + f * ((2.0 * a - 5.0 * b + 4.0 * c - d) + f * (3.0 * (b - c) + d - a)))) * (1.0 / 32768.0)
}

/// Un chant ou une goutte en cours. `son` = 0 : libre.
#[derive(Clone, Copy, Default)]
struct Chant { son: usize, p: f64, pas: f64, g: [f32; 2], loin: f32, lp: f32 }

pub struct Nature {
    sr: f32,
    h: u32,
    eveil: f32,
    depuis: f32,
    /// Force de la rafale en cours, de 0 à 1 : l'image s'en sert pour plier l'herbe en même temps.
    pub rafale: f32,
    cible: f32,
    prochaine: f32,
    pos: [f64; 7],
    f: [[f32; 2]; 6],
    eaux: [f32; 4],
    gouttes: [Chant; 10],
    prochaine_goutte: f32,
    chants: [Chant; 4],
    chant: f32,
    dernier: usize,
    /// Notes de l'accord en cours (un bit par demi-ton) et gamme de secours.
    classes: u16,
    gamme: u16,
    vague: f32,
    niv: [f32; 4],
    /// Ce que l'image doit montrer : (0 goutte, 1 oiseau ; place de gauche à droite ; force).
    pub signal: Option<(u8, f32, f32)>,
}

fn panoramique(p: f32) -> [f32; 2] { let a = (p.clamp(-1.0, 1.0) + 1.0) * PI * 0.25; [a.cos() * 1.414, a.sin() * 1.414] }

impl Nature {
    pub fn nouvelle(sr: f32) -> Nature {
        banque();
        Nature {
            sr, h: 0x5EED_1234, eveil: 0.0, depuis: 1e9, rafale: 0.2, cible: 0.5, prochaine: 1.0, pos: [0.0, 0.0, 0.0, 120_000.0, 0.0, 250_000.0, 90_000.0], f: [[0.0; 2]; 6], eaux: [0.0; 4],
            gouttes: Default::default(), prochaine_goutte: 0.8, chants: Default::default(), chant: 1.2, dernier: 0, classes: 0, gamme: 0x0FFF, vague: 0.0, niv: [0.0; 4], signal: None,
        }
    }

    fn u(&mut self) -> f32 { bruit(&mut self.h) * 0.5 + 0.5 }
    fn entre(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.u() }

    /// Une note jouée réveille la forêt et lui donne ses notes.
    pub fn note(&mut self, touche: u8, seule: bool, gamme: u16) {
        if seule { self.classes = 0; }
        self.classes |= 1 << (touche % 12);
        self.gamme = gamme;
        self.depuis = 0.0;
        if self.chant > 1.0 && self.u() < 0.08 + 0.22 * self.niv[2] { self.chant = self.entre(0.2, 0.7); }
    }
    pub fn tient(&mut self) { self.depuis = 0.0; }
    pub fn eveil(&self) -> f32 { self.eveil }
    pub fn dort(&self) -> bool { self.eveil == 0.0 && self.depuis > 3.0 }

    fn permise(&self, note: i32) -> bool {
        let c = 1u16 << note.rem_euclid(12);
            if self.classes.count_ones() >= 3 { self.classes & c != 0 } else { (self.classes | self.gamme) & c != 0 }
    }
    /// Note de l'accord la plus proche d'une fréquence, en Hz.
    fn accorde(&self, f: f32) -> f32 {
        let x = 69.0 + 12.0 * (f / 440.0).log2();
        let n = (x.floor() as i32 - 6..x.ceil() as i32 + 7).filter(|&m| self.permise(m)).min_by(|&a, &b| (a as f32 - x).abs().total_cmp(&(b as f32 - x).abs()));
        n.map_or(f, |n| 440.0 * ((n - 69) as f32 / 12.0).exp2())
    }

    fn phrase(&mut self, nuit: f32, lac: bool) {
        let b = banque();
        let Some(k) = self.chants.iter().position(|c| c.son == 0) else { return };
        let voulu = |g: u8| match g { 1 => nuit < 0.5, 2 => nuit >= 0.5, 3 => lac && nuit >= 0.25, _ => false };
        let nb = (0..b.len()).filter(|&i| voulu(b[i].genre) && i != self.dernier).count();
        if nb == 0 { return; }
        let r = (self.u() * nb as f32) as usize;
        let son = (0..b.len()).filter(|&i| voulu(b[i].genre) && i != self.dernier).nth(r.min(nb - 1)).unwrap();
        self.dernier = son;
        let loin = self.u();
        let pan = self.entre(-0.9, 0.9);
        let juste = self.accorde(b[son].note) / b[son].note;
        let g = panoramique(pan).map(|v| v * (1.0 - 0.62 * loin));
        self.chants[k] = Chant { son, p: 0.0, pas: (SR_BANQUE / self.sr * juste) as f64, g, loin, lp: 0.0 };
        self.signal = Some((1, pan, 1.0 - loin));
    }

    /// Une vraie goutte, accordée. Les 7 premières tintent longtemps, les 8 dernières sont brèves.
    fn goutte(&mut self, eau: Eau, fort: f32) {
        let b = banque();
        let Some(k) = self.gouttes.iter().position(|g| g.son == 0) else { return };
        let tinte = self.u() < match eau { Eau::Etang => 0.8, Eau::Ruisseau => 0.45, Eau::Pluie => 0.25, Eau::Riviere => 0.1 };
        let (nb, fin) = if tinte { (7, 8) } else { (8, 0) };
        let son = b.len() - fin - nb + ((self.u() * nb as f32) as usize).min(nb - 1);
        let (a, pan, loin) = (self.entre(0.25, 1.0), self.entre(-0.8, 0.8), self.u());
        let juste = self.accorde(b[son].note) / b[son].note;
        self.gouttes[k] = Chant { son, p: 0.0, pas: (SR_BANQUE / self.sr * juste) as f64, g: panoramique(pan).map(|v| v * a * fort), loin, lp: 0.0 };
        if self.signal.is_none() { self.signal = Some((0, pan, a)); }
    }

    /// Une boucle stéréo dans un filtre. Rend l'échantillon et avance.
    #[inline(always)]
    fn boucle(pos: &mut f64, s: &Son, pas: f64) -> [f32; 2] {
        let v = [lit(&s.c[0], *pos, true), lit(&s.c[1], *pos, true)];
        *pos += pas;
        if *pos >= s.c[0].len() as f64 { *pos -= s.c[0].len() as f64; }
        v
    }

    /// Ajoute `n` échantillons (16 au plus) au son direct et à l'envoi vers la salle. `niv` : vent, eau, oiseaux, nuit.
    pub fn rend(&mut self, n: usize, niv: [f32; 4], eau: Eau, sec: &mut [[f32; 2]; BLOC], envoi: &mut [[f32; 2]; BLOC]) {
        let dt = n as f32 / self.sr;
        self.depuis += dt;
        let but = if self.depuis < 3.0 { 1.0 } else { 0.0 };
        self.eveil += (but - self.eveil) * (1.0 - (-dt / if but > self.eveil { 0.7 } else { 1.8 }).exp());
        if self.eveil < 0.001 && but == 0.0 { self.eveil = 0.0; return; }
        for k in 0..4 { self.niv[k] += (niv[k] - self.niv[k]) * (1.0 - (-dt / 0.15).exp()); }
        for (k, e) in [Eau::Ruisseau, Eau::Pluie, Eau::Etang, Eau::Riviere].into_iter().enumerate() { self.eaux[k] += (if e == eau { 1.0 } else { 0.0 } - self.eaux[k]) * (1.0 - (-dt / 0.4).exp()); }
        let [vent, eaux, oiseaux, nuit] = self.niv;
        let b = banque();
        let pas = (SR_BANQUE / self.sr) as f64;
        let mut o = [[0.0f32; 2]; BLOC];
        let mut e = [[0.0f32; 2]; BLOC];

        // ---- vent : un vrai vent dans les arbres, dont les rafales suivent la même courbe que l'herbe à l'écran
        self.prochaine -= dt;
        if self.prochaine < 0.0 { self.cible = self.u().powf(1.4); self.prochaine = self.entre(1.1, 4.2); }
        self.rafale += (self.cible - self.rafale) * (1.0 - (-dt / if self.cible > self.rafale { 0.75 } else { 1.7 }).exp());
        if vent > 0.004 {
            let g = self.rafale;
            let fort = vent.powf(1.3) * (0.30 + 1.25 * g * g) * 1.15;
            let c = coef(2600.0 + 11_000.0 * g * g + 2500.0 * vent, 0.6, self.sr);
            let v = pas * (0.90 + 0.18 * g as f64);
            for i in 0..n {
                let x = Self::boucle(&mut self.pos[0], &b[VENT], v);
                for k in 0..2 { let y = svf(&mut self.f[k], x[k], c).0 * fort; o[i][k] += y; e[i][k] += y * 0.10; }
            }
        }

        // ---- eau : ruisseau, pluie, l'étang qui clapote, ou la rivière, plus large et plus grave
        if eaux > 0.004 {
            let fort = eaux.powf(1.25) * 1.2;
            self.vague = (self.vague + dt / 5.7).fract();
            let houle = 0.35 + 0.65 * (0.5 + 0.5 * (self.vague * TAU).sin()).powi(2);
            for (j, (son, vit, g)) in [(RUISSEAU, 1.0, 0.7), (PLUIE, 1.0, 0.85), (RUISSEAU, 0.75, houle * 0.8), (RUISSEAU, 0.5, 0.75)].into_iter().enumerate() {
                let g = g * fort * self.eaux[j];
                if self.eaux[j] < 0.003 { continue; }
                let c = coef(2400.0 + 7000.0 * houle, 0.6, self.sr);
                for i in 0..n {
                    let x = Self::boucle(&mut self.pos[[1, 2, 5, 6][j]], &b[son], pas * vit);
                    for k in 0..2 { let y = if j == 2 { svf(&mut self.f[2 + k], x[k], c).0 } else { x[k] } * g; o[i][k] += y; e[i][k] += y * 0.12; }
                }
            }
            // de temps en temps, une goutte juste, dans l'accord
            self.prochaine_goutte -= dt;
            if self.prochaine_goutte < 0.0 {
                self.prochaine_goutte = 0.25 - self.u().max(0.02).ln() * 1.1 / (0.25 + eaux);
                self.goutte(eau, 0.17 * (0.3 + 0.7 * fort.min(1.0)));
            }
        }

        // ---- oiseaux : le chœur du matin au loin, et des solistes accordés
        if oiseaux > 0.004 {
            let fond = oiseaux.powf(1.4) * 0.42 * (1.0 - nuit * 1.6).max(0.0);
            if fond > 0.001 {
                let c = coef(8000.0, 0.6, self.sr);
                for i in 0..n {
                    let x = Self::boucle(&mut self.pos[3], &b[MATIN], pas);
                    for k in 0..2 { let y = svf(&mut self.f[4 + k], x[k], c).0 * fond; o[i][k] += y * 0.7; e[i][k] += y * 0.5; }
                }
            }
            self.chant -= dt;
            if self.chant < 0.0 {
                self.phrase(nuit, eau == Eau::Etang);
                self.chant = 1.1 - self.u().max(0.03).ln() * if nuit > 0.5 { 5.5 } else { 2.3 } / (0.25 + oiseaux);
            }
        }
        let sifflets = 0.62 * oiseaux.powf(0.8);
        for (c, fort) in self.chants.iter_mut().map(|c| (c, sifflets)).chain(self.gouttes.iter_mut().map(|c| (c, 1.0))).filter(|c| c.0.son > 0) {
            let v = &b[c.son].c[0];
            let lisse = 1.0 - (-TAU * (11_000.0 - 7000.0 * c.loin) / self.sr).exp();
            for i in 0..n {
                c.lp += (lit(v, c.p, false) - c.lp) * lisse;
                c.p += c.pas;
                for k in 0..2 { let y = c.lp * c.g[k] * fort; o[i][k] += y * (0.9 - 0.45 * c.loin); e[i][k] += y * (0.35 + 0.5 * c.loin); }
            }
            if c.p as usize >= v.len() { c.son = 0; }
        }

        // ---- nuit : les grillons
        if nuit > 0.04 {
            let fort = 0.62 * nuit.powf(1.6);
            for i in 0..n {
                let x = Self::boucle(&mut self.pos[4], &b[GRILLONS], pas);
                for k in 0..2 { o[i][k] += x[k] * fort; e[i][k] += x[k] * fort * 0.25; }
            }
        }

        for i in 0..n { for k in 0..2 { sec[i][k] += o[i][k] * self.eveil; envoi[i][k] += e[i][k] * self.eveil; } }
    }
}
