//! Une voix : une onde grave, une nappe d'ondes désaccordées, des lames frappées, deux paires FM et un souffle,
//! le tout dans un filtre et une enveloppe. Chaque lieu n'allume que ce dont il a besoin.
use super::tables::{Onde, Tables, lit, pas};

/// Les réglages avancent par petits blocs de 16 échantillons (0,33 ms à 48 kHz).
pub const BLOC: usize = 16;
const UNISSON: usize = 7;
const LAMES: usize = 10;

/// Le son d'un lieu au départ. Ses nombres sont aussi les valeurs que la branche montre.
pub struct Timbre {
    /// Onde, force, octave.
    pub grave: (Onde, f32, i8),
    /// Un sinus qui fait partie du son : force, octave. Aucun réglage n'y touche.
    pub fixe: (f32, i8),
    /// Onde de départ, onde d'arrivée, mélange des deux, force.
    pub nappe: (Onde, Onde, f32, f32),
    /// L'onde vers laquelle le réglage Onde emmène la nappe quand on le monte.
    pub riche: Onde,
    pub unisson: usize,
    /// Désaccord en cents, largeur stéréo.
    pub desaccord: f32,
    pub largeur: f32,
    /// Force des lames et des paires FM. À 0, le lieu n'en a pas au départ : celles qu'on ajoute passent après le filtre, pour rester claires.
    pub cloche: f32,
    /// Lames frappées : rapport à la note, force, durée en secondes pour un do médium.
    pub lames: &'static [(f32, f32, f32)],
    /// Bruit du coup : force, fréquence, durée.
    pub choc: (f32, f32, f32),
    /// Paires FM : porteuse, modulante, profondeur, durée de la profondeur, force, durée du son.
    pub fm: &'static [(f32, f32, f32, f32, f32, f32)],
    /// Souffle : force, attaque.
    pub souffle: (f32, f32),
    /// Extinction, maintien, relâche. Les durées sont des constantes de temps. L'attaque vient d'Éclosion.
    pub enveloppe: (f32, f32, f32),
    /// Coupure en Hz, résonance, balayage en octaves (négatif : s'ouvre au lieu de se fermer), durée du balayage.
    pub filtre: (f32, f32, f32, f32),
    pub raide: bool,
    pub choeur_humain: bool,
    /// Vibrato : Hz, cents, retard.
    pub vibrato: (f32, f32, f32),
    /// Balancement gauche-droite : Hz, force.
    pub balance: (f32, f32),
    /// Une seule note à la fois, avec cette glissade en secondes. 0 : autant de notes qu'on veut.
    pub glisse: f32,
    pub gain: f32,
}

impl Timbre {
    // les lieux n'ont pas tous la même force de voix : ce qu'on ajoute doit s'entendre pareil partout
    pub fn souffle_max(&self) -> f32 { 0.4 / self.gain }
    pub fn choc_max(&self) -> f32 { 3.5 / self.gain }
    pub fn cloche_pleine(&self) -> f32 { if self.cloche > 0.0 { 1.0 / self.cloche } else { 0.53 / self.gain } }
    /// Ce que les voyelles du chœur ajoutent à la nappe : le sub doit suivre.
    pub fn voyelles(&self) -> f32 { if self.choeur_humain { 4.0 } else { 1.0 } }
    /// Puissance des lames et des paires FM.
    pub fn eclat(&self) -> f32 { self.lames.iter().map(|l| l.1 * l.1).chain(self.fm.iter().map(|f| f.4 * f.4)).sum::<f32>() * 0.5 }
}

/// Réglages communs à toutes les voix d'un lieu, recalculés à chaque bloc à partir des manettes.
#[derive(Clone, Copy, Default)]
pub struct Reglages {
    pub sr: f32,
    pub attaque: f32,
    pub extinction: f32,
    pub maintien: f32,
    pub relache: f32,
    pub coupure: f32,
    pub resonance: f32,
    pub balayage: f32,
    pub duree_balayage: f32,
    pub lumiere: f32,
    pub desaccord: f32,
    pub derive: f32,
    pub vibrato: f32,
    /// Allongement des lames et du FM.
    pub duree: f32,
    pub corps: f32,
    pub sub: f32,
    pub cloche: f32,
    pub souffle: f32,
    pub choc: f32,
    /// 0 : sinus. 0,5 : l'onde du lieu. 1 : son onde riche.
    pub onde: f32,
    pub unisson: f32,
    pub largeur: f32,
    pub glisse: f32,
    pub gain: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Etape { Libre, Attaque, Tient, Relache, Meurt }

pub struct Voix {
    pub etape: Etape,
    pub lieu: u8,
    pub touche: u8,
    pub age: u64,
    pub env: f32,
    pub pression: f32,
    note: f32,
    hauteur: f32,
    vel: f32,
    t: f32,
    monte: f32,
    env_filtre: f32,
    hasard: u32,
    derive: [f32; 2],
    lfo: f32,
    lfo_balance: f32,
    /// Nombre d'ondes de la nappe : il change en douceur.
    unisson: f32,
    ph_grave: u32,
    ph_fixe: u32,
    ph_nappe: [u32; UNISSON],
    lames: [[f32; 2]; LAMES],
    ph_fm: [[u32; 2]; 2],
    env_fm: [[f32; 2]; 2],
    choc: f32,
    bruit_choc: [f32; 2],
    bruit: [[f32; 2]; 2],
    voyelles: [[[f32; 2]; 2]; 4],
    svf: [[[f32; 2]; 2]; 2],
    gains: [f32; 2],
}

impl Default for Voix {
    fn default() -> Voix {
        Voix {
            etape: Etape::Libre, lieu: 0, touche: 0, age: 0, env: 0.0, pression: 0.0, note: 60.0, hauteur: 60.0, vel: 0.0,
            t: 0.0, monte: 0.0, env_filtre: 0.0, hasard: 1, derive: [0.0; 2], lfo: 0.0, lfo_balance: 0.0, unisson: 1.0, ph_grave: 0, ph_fixe: 0, ph_nappe: [0; UNISSON],
            lames: [[0.0; 2]; LAMES], ph_fm: [[0; 2]; 2], env_fm: [[0.0; 2]; 2], choc: 0.0, bruit_choc: [0.0; 2], bruit: [[0.0; 2]; 2],
            voyelles: [[[0.0; 2]; 2]; 4], svf: [[[0.0; 2]; 2]; 2], gains: [0.0; 2],
        }
    }
}

/// Bruit blanc entre -1 et 1.
#[inline(always)]
pub fn bruit(h: &mut u32) -> f32 {
    *h ^= *h << 13;
    *h ^= *h >> 17;
    *h ^= *h << 5;
    *h as i32 as f32 * (1.0 / 2_147_483_648.0)
}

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

/// Coefficients du filtre ci-dessus.
#[inline]
pub fn coef(f: f32, q: f32, sr: f32) -> (f32, f32, f32) {
    let g = (std::f32::consts::PI * (f / sr).clamp(0.0002, 0.47)).tan();
    let a1 = 1.0 / (1.0 + g * (g + 1.0 / q));
    (a1, g * a1, g * g * a1)
}

/// Voyelles d'un chœur, de « ou » à « a » : fréquences et forces.
const VOYELLES: [[(f32, f32); 4]; 3] = [
    [(330.0, 1.0), (720.0, 0.22), (2500.0, 0.035), (3400.0, 0.02)],
    [(470.0, 1.0), (880.0, 0.42), (2750.0, 0.09), (3500.0, 0.07)],
    [(780.0, 1.0), (1180.0, 0.60), (2900.0, 0.18), (3900.0, 0.12)],
];

impl Voix {
    pub fn libre(&self) -> bool { self.etape == Etape::Libre }
    pub fn tenue(&self) -> bool { matches!(self.etape, Etape::Attaque | Etape::Tient) }

    pub fn attaque(&mut self, t: &Timbre, r: &Reglages, lieu: u8, touche: u8, vel: f32, age: u64) {
        let h = (age as u32).wrapping_mul(2_654_435_769) | 1;
        *self = Voix { hasard: h, lieu, touche, age, note: touche as f32, hauteur: touche as f32, vel, etape: Etape::Attaque, choc: 1.0, unisson: r.unisson, ..Voix::default() };
        for p in &mut self.ph_nappe { bruit(&mut self.hasard); *p = self.hasard; }
        self.lfo = 0.5 + 0.5 * bruit(&mut self.hasard);
        self.env_filtre = 1.0;
        self.derive = [0.0, bruit(&mut self.hasard)];
        // un coup doux fait chanter surtout la première lame, un coup fort les réveille toutes
        for (l, &(r, a, _)) in self.lames.iter_mut().zip(t.lames) { l[0] = a * vel.powf(0.35 * (r - 1.0).max(0.0).min(3.0)); }
        for e in &mut self.env_fm { *e = [1.0, 1.0]; }
        let pan = bruit(&mut self.hasard) * 0.22 * r.largeur + (touche as f32 - 62.0) * 0.006 * r.largeur;
        let a = (pan.clamp(-0.6, 0.6) + 1.0) * std::f32::consts::FRAC_PI_4;
        self.gains = [a.cos() * std::f32::consts::SQRT_2, a.sin() * std::f32::consts::SQRT_2];
    }

    /// Change de note sans rejouer l'attaque (lieux à une seule voix).
    pub fn glisse_vers(&mut self, touche: u8) { (self.touche, self.note) = (touche, touche as f32); }

    pub fn relache(&mut self) { if self.tenue() { self.etape = Etape::Relache; } }
    pub fn coupe(&mut self) { if !self.libre() { self.etape = Etape::Meurt; } }

    /// Ajoute `n` échantillons (16 au plus). `inflexion` : molette de hauteur, en demi-tons. `molette` : modulation.
    pub fn rend(&mut self, t: &Timbre, r: &Reglages, tables: &Tables, inflexion: f32, molette: f32, pression: f32, sortie: &mut [[f32; BLOC]; 2], n: usize) {
        let dt = n as f32 / r.sr;
        let pression = pression.max(self.pression);
        let fondu = |tau: f32| (-dt / tau.max(0.0005)).exp();

        // enveloppe
        let avant = self.env;
        match self.etape {
            Etape::Libre => return,
            Etape::Attaque => {
                self.monte += dt / r.attaque;
                let x = self.monte.min(1.0);
                self.env = if r.attaque > 0.03 { x * x * (3.0 - 2.0 * x) } else { x };
                if x >= 1.0 { self.etape = Etape::Tient; }
            }
            Etape::Tient => self.env = r.maintien + (self.env - r.maintien) * fondu(r.extinction),
            Etape::Relache => self.env *= fondu(r.relache),
            Etape::Meurt => self.env *= fondu(0.004),
        }
        if self.env < 0.00004 && self.etape != Etape::Attaque { self.etape = Etape::Libre; }
        self.t += dt;

        // hauteur : glissade, vibrato, dérive lente comme un vieil instrument
        if r.glisse > 0.0 { self.hauteur += (self.note - self.hauteur) * (1.0 - fondu(r.glisse)) } else { self.hauteur = self.note }
        self.lfo = (self.lfo + t.vibrato.0 * dt).fract();
        let arrive = ((self.t - t.vibrato.2) * 2.5).clamp(0.0, 1.0);
        let vib = (self.lfo * std::f32::consts::TAU).sin() * (r.vibrato * arrive + molette * 45.0 + pression * 25.0);
        if (self.t * 1.7).fract() < 1.7 * dt { self.derive[1] = bruit(&mut self.hasard); }
        self.derive[0] += (self.derive[1] - self.derive[0]) * (1.0 - fondu(0.35));
        let elan = if t.souffle.1 > 0.0 { -0.45 * (-self.t / 0.035).exp() } else { 0.0 };
        let p = self.hauteur + inflexion + elan + (vib + self.derive[0] * r.derive) * 0.01;
        let inc = 440.0 / r.sr * ((p - 69.0) * (1.0 / 12.0)).exp2();
        let f = inc * r.sr;

        let mut g = [0.0f32; BLOC];
        let mut d = [0.0f32; BLOC];

        if r.corps > 0.0 {
            self.unisson += (r.unisson - self.unisson) * (1.0 - fondu(0.03));
            if (r.unisson - self.unisson).abs() < 0.001 { self.unisson = r.unisson; }
            let u = self.unisson.clamp(1.0, UNISSON as f32);
            let force = r.corps / u.sqrt();
            let onde = r.onde * 2.0 - 1.0;
            let (ta, tb, tc) = (tables.table(t.nappe.0, inc * 1.01), tables.table(t.nappe.1, inc * 1.01), tables.table(if onde < 0.0 { Onde::Sinus } else { t.riche }, inc * 1.01));
            let (m, w) = (t.nappe.2, onde.abs());
            for (k, ph) in self.ph_nappe[..u.ceil() as usize].iter_mut().enumerate() {
                let x = if u > 1.0 { (k as f32 / (u - 1.0)).min(1.0) * 2.0 - 1.0 } else { 0.0 };
                let pi = pas(inc * (x * (0.55 + 0.45 * x.abs()) * r.desaccord * (1.0 / 1200.0)).exp2());
                let cote = if k % 2 == 0 { x } else { -x } * r.largeur;
                // la dernière onde arrive ou s'en va petit à petit
                let force = force * (u - k as f32).min(1.0);
                let (gg, gd) = (force * (1.0 - cote).min(1.0), force * (1.0 + cote).min(1.0));
                for i in 0..n {
                    let mut v = lit(ta, *ph);
                    if m > 0.0 { v += (lit(tb, *ph) - v) * m; }
                    if w > 0.0 { v += (lit(tc, *ph) - v) * w; }
                    g[i] += v * gg;
                    d[i] += v * gd;
                    *ph = ph.wrapping_add(pi);
                }
            }
        }

        if t.choeur_humain {
            // Light fait glisser la voyelle de « ou » vers « a »
            let x = (r.lumiere * 2.7).clamp(0.0, 1.999);
            let (a, b, m) = (&VOYELLES[x as usize], &VOYELLES[x as usize + 1], x.fract());
            let mut s = [[0.0f32; BLOC]; 2];
            // un peu d'air dans la gorge
            for i in 0..n { let b = bruit(&mut self.hasard) * 0.10; g[i] += b; d[i] += b; }
            for k in 0..4 {
                let (fr, fo) = (a[k].0 + (b[k].0 - a[k].0) * m, a[k].1 + (b[k].1 - a[k].1) * m);
                let q = 7.0 + k as f32 * 4.0;
                let c = coef(fr * (1.0 + 0.03 * self.derive[0]), q, r.sr);
                for i in 0..n {
                    s[0][i] += svf(&mut self.voyelles[k][0], g[i], c).1 * fo;
                    s[1][i] += svf(&mut self.voyelles[k][1], d[i], c).1 * fo;
                }
            }
            // une onde plus riche laisse passer la gorge elle-même
            let gorge = 0.03 + 0.5 * (r.onde - 0.5).max(0.0);
            for i in 0..n { g[i] = g[i] * gorge + s[0][i] * 1.7; d[i] = d[i] * gorge + s[1][i] * 1.7; }
        }

        let mut mono = [0.0f32; BLOC];
        for (onde, force, octave, ph) in [(t.grave.0, r.sub, t.grave.2, &mut self.ph_grave), (Onde::Sinus, t.fixe.0, t.fixe.1, &mut self.ph_fixe)] {
            if force <= 0.0 { continue; }
            let i2 = inc * (octave as f32).exp2();
            let (tb, pi) = (tables.table(onde, i2), pas(i2));
            for v in &mut mono[..n] { *v += lit(tb, *ph) * force; *ph = ph.wrapping_add(pi); }
        }

        // la cloche d'un lieu qui n'en a pas au départ passe après le filtre
        let mut clair = [0.0f32; BLOC];
        let sonne = if t.cloche > 0.0 { &mut mono } else { &mut clair };
        let (lames, fm) = if r.cloche > 0.0 { (t.lames, t.fm) } else { (&t.lames[..0], &t.fm[..0]) };
        // une onde plus riche fait aussi briller les lames et le FM
        let brille = ((r.onde - 0.5) * 3.0).exp2();
        // les lames aiguës s'éteignent plus vite que les graves
        let court = (262.0 / f).sqrt().clamp(0.25, 2.2) * r.duree;
        for (l, &(ra, _, du)) in self.lames.iter_mut().zip(lames) {
            let w = inc * ra;
            // Light éclaire les lames du haut
            let fo = r.cloche * if ra > 1.5 { ((r.lumiere - 0.5) * 3.2).exp2() * brille } else { 1.0 };
            if w > 0.46 || l[0].abs() + l[1].abs() < 1e-6 { continue; }
            let k = (-1.0 / (du * court * r.sr)).exp();
            let (s, c) = (w * std::f32::consts::TAU).sin_cos();
            let (s, c) = (s * k, c * k);
            for v in &mut sonne[..n] {
                let [a, b] = *l;
                *l = [a * c - b * s, a * s + b * c];
                *v += l[1] * fo;
            }
        }

        let sinus = tables.table(Onde::Sinus, 0.4);
        for (k, &(pc, pm, prof, dp, fo, du)) in fm.iter().enumerate() {
            let (ic, im) = (pas(inc * pc), pas((inc * pm).min(0.45)));
            let e = &mut self.env_fm[k];
            e[0] *= fondu(dp * r.duree);
            e[1] *= fondu(du * court);
            // deux tables de sinus à la même force (0,707 crête) : on revient à 1
            let prof = prof * e[0] * (0.35 + 0.65 * self.vel) * (0.4 + 1.2 * r.lumiere) * brille * std::f32::consts::SQRT_2 / std::f32::consts::TAU * 4_294_967_296.0;
            let fo = fo * e[1] * r.cloche;
            let q = &mut self.ph_fm[k];
            for v in &mut sonne[..n] {
                let m = (lit(sinus, q[1]) * prof) as i64 as u32;
                *v += lit(sinus, q[0].wrapping_add(m)) * fo;
                q[0] = q[0].wrapping_add(ic);
                q[1] = q[1].wrapping_add(im);
            }
        }

        if r.souffle > 0.0 {
            let (c1, c2) = (coef(f, 3.5, r.sr), coef(f * 2.0, 3.0, r.sr));
            let fo = r.souffle * (1.0 + t.souffle.1 * (-self.t / 0.045).exp());
            for v in &mut mono[..n] {
                let b = bruit(&mut self.hasard);
                *v += (svf(&mut self.bruit[0], b, c1).1 + svf(&mut self.bruit[1], b, c2).1 * 0.6 + b * 0.06) * fo;
            }
        }

        if r.choc > 0.0 && self.choc > 0.001 {
            let c = coef(t.choc.1, 1.6, r.sr);
            let k = (-1.0 / (t.choc.2 * r.sr)).exp();
            let fo = r.choc * (0.25 + 0.75 * self.vel * self.vel);
            for v in &mut mono[..n] { *v += svf(&mut self.bruit_choc, bruit(&mut self.hasard) * self.choc, c).1 * fo; self.choc *= k; }
        }

        // filtre, enveloppe et place dans l'image stéréo
        self.env_filtre *= fondu(r.duree_balayage);
        let ef = if r.balayage < 0.0 { 1.0 - self.env_filtre } else { self.env_filtre };
        let fc = r.coupure * (r.balayage.abs() * ef + 0.42 * (p - 60.0) / 12.0 + 1.4 * (self.vel - 0.7) + pression).exp2();
        let c1 = coef(fc, if t.raide { r.resonance * 0.7 } else { r.resonance }, r.sr);
        let c2 = coef(fc, 1.05, r.sr);
        self.lfo_balance = (self.lfo_balance + t.balance.0 * dt).fract();
        let bal = (self.lfo_balance * std::f32::consts::TAU).sin() * t.balance.1;
        let vol = r.gain * (0.18 + 0.82 * self.vel.powf(1.3));
        let (gg, gd) = (vol * self.gains[0] * (1.0 - bal), vol * self.gains[1] * (1.0 + bal));
        let pente = (self.env - avant) / n as f32;
        for i in 0..n {
            let e = avant + pente * (i + 1) as f32;
            let (mut a, mut b) = (svf(&mut self.svf[0][0], g[i] + mono[i], c1).0, svf(&mut self.svf[0][1], d[i] + mono[i], c1).0);
            if t.raide { a = svf(&mut self.svf[1][0], a, c2).0; b = svf(&mut self.svf[1][1], b, c2).0; }
            sortie[0][i] += (a + clair[i]) * e * gg;
            sortie[1][i] += (b + clair[i]) * e * gd;
        }
    }
}
