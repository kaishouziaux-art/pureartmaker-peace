//! Une note : les sons mis ensemble, fondus image par image, puis son volume.
use super::echantillon::Echantillon;
use super::fft::C;
use super::fonte::{Demande, Fonte, MELES, Parts, Plan};
use std::sync::Arc;

pub fn bruit(h: &mut u32) -> f32 { *h ^= *h << 13; *h ^= *h >> 17; *h ^= *h << 5; *h as i32 as f32 * (1.0 / 2_147_483_648.0) }
/// Filtre à variables d'état. Rend (passe-bas, passe-bande).
#[inline(always)]
pub fn svf(e: &mut [f32; 2], x: f32, a: (f32, f32, f32)) -> (f32, f32) {
    let v3 = x - e[1];
    let v1 = a.0 * e[0] + a.1 * v3;
    let v2 = e[1] + a.1 * e[0] + a.2 * v3;
    e[0] = 2.0 * v1 - e[0];
    e[1] = 2.0 * v2 - e[1];
    (v2, v1)
}
pub fn coef(f: f32, q: f32, sr: f32) -> (f32, f32, f32) {
    let g = (std::f32::consts::PI * (f / sr).clamp(0.0002, 0.47)).tan();
    let a1 = 1.0 / (1.0 + g * (g + 1.0 / q));
    (a1, g * a1, g * g * a1)
}

/// La partie d'un son qu'une note tenue parcourt sans fin, en parts de ce qui suit l'attaque.
const TENUE: (f64, f64) = (0.25, 0.60);

pub type Sons = [Option<Arc<Echantillon>>];

pub struct Voix {
    fonte: Fonte,
    /// Ce qui est prêt à sortir, et où on en est dedans.
    file: Vec<C>,
    /// Échantillons jusqu'à la prochaine image.
    reste: usize,
    /// Échantillons sortis depuis le début.
    pub age: u64,
    /// Ce que les images couvrent déjà du début de la note : le reste, c'est le son lui-même, sans calcul.
    images: u32,
    /// Où on est : 0 le début, 1 l'attaque finie, 2 la fin.
    s: f64,
    pub touche: u8,
    pub vel: f32,
    pub id: i32,
    pub canal: u8,
    pub active: bool,
    pub tenue: bool,
    pub pedale: bool,
    /// 0 : le mélange. 1 ou 2 : A ou B tout seul.
    pub seul: u8,
    vol: f32,
    pub coupe: bool,
    direct: Vec<C>,
}

/// Ce qui change au fil du jeu.
pub struct Jeu<'a> { pub sons: &'a Sons, pub parts: Parts, /** Inflexion, en demi-tons. */ pub plie: f32, pub tient: bool, /** Durées de l'attaque et de la relâche, en secondes. */ pub attaque: f32, pub relache: f32 }

impl Voix {
    pub fn nouvelle(plan: &Plan) -> Voix {
        Voix { fonte: Fonte::nouvelle(plan), file: vec![C::default(); plan.n], reste: 0, age: 0, images: 0, s: 0.0, touche: 0, vel: 0.0, id: -1, canal: 0, active: false, tenue: false, pedale: false, seul: 0, vol: 0.0, coupe: false, direct: vec![C::default(); plan.h] }
    }
    pub fn demarre(&mut self, plan: &Plan, touche: u8, vel: f32, canal: u8, id: i32) {
        self.fonte.vide();
        self.file.fill(C::default());
        (self.reste, self.age, self.images, self.s, self.touche, self.vel, self.canal, self.id) = (plan.h / 4, 0, 0, 0.0, touche, vel, canal, id);
        (self.active, self.tenue, self.pedale, self.seul, self.vol, self.coupe) = (true, true, false, 0, 0.0, false);
    }
    pub fn volume(&self) -> f32 { self.vol * self.vel }
    /// Où elle en est : 0 le début, 1 l'attaque finie, 2 la fin.
    pub fn ou_en_est(&self, tient: bool) -> f32 { Self::place(self.s, tient).min(2.0) as f32 }
    pub fn force(&self) -> bool { self.tenue || self.pedale }

    /// À quelle vitesse chaque son est lu, et combien durent ensemble l'attaque et la suite, en échantillons de la sortie.
    fn allure(&self, j: &Jeu, sr: f32) -> ([f64; MELES], f64, f64) {
        let (mut r, mut a, mut f) = ([1.0; MELES], 0.0, 0.0);
        for (k, (i, w)) in j.parts.iter().enumerate() { if let Some(Some(e)) = j.sons.get(*i) {
            r[k] = e.sr as f64 / sr as f64 * 2f64.powf((self.touche as f32 + j.plie - e.note) as f64 / 12.0);
            a += *w as f64 * (e.attaque - e.debut) / r[k];
            f += *w as f64 * (e.fin - e.attaque) / r[k];
        } }
        (r, a.max(1.0), f.max(1.0))
    }
    fn ou(s: f64, e: &Echantillon, r: f64, a: f64) -> f64 {
        if s < 0.0 { e.debut + s * a * r } else if s < 1.0 { e.debut + s * (e.attaque - e.debut) } else { e.attaque + (s - 1.0) * (e.fin - e.attaque) }
    }
    /// Avance de `n` échantillons. Une note tenue va et vient au milieu du son au lieu de finir.
    fn pas(s: f64, n: f64, a: f64, f: f64) -> f64 {
        if s < 1.0 { let t = s + n / a; if t <= 1.0 { t } else { 1.0 + (t - 1.0) * a / f } } else { s + n / f }
    }
    fn place(s: f64, tient: bool) -> f64 {
        let (x, (a, b)) = (s - 1.0, TENUE);
        if !tient || x < b { return s; }
        let t = (x - b) % (2.0 * (b - a));
        1.0 + if t < b - a { b - t } else { a + t - (b - a) }
    }

    /// Ajoute la voix à `o`.
    pub fn rend(&mut self, plan: &Plan, sr: f32, j: &Jeu, o: &mut [[f32; 2]]) {
        let (r, a, f) = self.allure(j, sr);
        let (monte, baisse) = (1.0 / (j.attaque * sr).max(1.0), (-5.0 / (if self.coupe { 0.006 } else { j.relache.max(0.005) } * sr)).exp());
        let force = self.force();
        let (mut i, tient, h) = (0, j.tient && self.force(), plan.h);
        // on lâche : la suite repart d'où on est
        if !tient { self.s = Self::place(self.s, j.tient); }
        while i < o.len() {
            if self.reste == 0 {
                // l'image commencée au tour d'avant est prête : elle s'ajoute, et la suivante se prépare
                self.fonte.avance(plan, Fonte::ETAPES);
                for (q, x) in self.file.iter_mut().zip(self.fonte.image(plan)) { *q = *q + x; }
                self.images += 1;
                self.reste = h;
            }
            let n = (o.len() - i).min(self.reste);
            let attente = if self.images == 0 { h / 4 } else { h };
            if self.reste == attente {
                let milieu = Self::pas(self.s, (self.reste + plan.n / 2) as f64, a, f);
                let m = Self::place(milieu, tient);
                let p = std::array::from_fn(|k| j.sons.get(j.parts[k].0).and_then(|e| e.as_ref()).map_or(0.0, |e| Self::ou(m, e, r[k], a)));
                self.fonte.commence(&Demande { sons: j.sons, parts: j.parts, p, r, note: 440.0 * 2f32.powf((self.touche as f32 + j.plie - 69.0) / 12.0) }, sr);
            }
            self.fonte.avance(plan, (Fonte::ETAPES * (attente - self.reste + n)).div_ceil(attente));
            // le tout début, que les images ne couvrent pas encore : les sons eux-mêmes, attaques ensemble
            let d = &mut self.direct[..n];
            d.fill(C::default());
            let ici = self.age as usize;
            let bout = h / 4 + 3 * h;
            if ici < bout {
                let mut t = [C::default(); 256];
                for (k, (q, w)) in j.parts.iter().enumerate() { if let Some(Some(e)) = j.sons.get(*q) {
                    for (b, d) in d.chunks_mut(256).enumerate() {
                        let p = Self::ou(Self::place(Self::pas(self.s, (b * 256) as f64, a, f), tient), e, r[k], a);
                        e.lit(p, r[k], &mut t[..d.len()]);
                        for (d, t) in d.iter_mut().zip(&t) { *d = *d + t.fois(w * e.gain); }
                    }
                } }
                for (k, d) in d.iter_mut().enumerate() { *d = d.fois(1.0 - plan.couvert(ici + k)); }
            }
            let fait = attente - self.reste;
            let debut = if self.images == 0 { usize::MAX } else { fait };
            for k in 0..n {
                let mut x = d[k];
                if debut != usize::MAX { x = x + self.file[debut + k]; }
                if force && !self.coupe { self.vol += (1.0 - self.vol).min(monte); } else { self.vol *= baisse; }
                let v = self.vol * self.vel;
                o[i + k][0] += x.re * v;
                o[i + k][1] += x.im * v;
            }
            self.s = Self::pas(self.s, n as f64, a, f);
            self.age += n as u64;
            self.reste -= n;
            i += n;
            if self.reste == 0 && self.images > 0 { self.file.copy_within(h.., 0); let l = self.file.len(); self.file[l - h..].fill(C::default()); }
        }
        if (!self.force() || self.coupe) && self.vol < 3e-4 || (self.s > 2.0 && !tient && self.s > 2.0 + plan.n as f64 / f) { self.active = false; }
    }
}
