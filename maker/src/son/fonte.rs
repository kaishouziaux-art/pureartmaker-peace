//! Le cœur : plusieurs sons deviennent un seul.
//!
//! Les sons sont d'abord mis ensemble : même note, attaques au même instant, fins au même instant. Puis, quarante fois par seconde,
//! on prend le spectre de chacun et on en fabrique un nouveau :
//! - le timbre (l'enveloppe du spectre) glisse de l'un à l'autre par transport optimal : une bosse se déplace, elle ne se dédouble pas ;
//! - le détail (harmoniques, souffle) se mélange en décibels : les harmoniques sont au même endroit, il n'y en a qu'une série ;
//! - pour des sons sans note commune (cloches, bruits), c'est tout le spectre qui est transporté ;
//! - chaque harmonique n'a qu'une phase : rien ne bat, rien ne s'annule.
//!
//! Tout au bout du curseur, cela redonne exactement le son de départ.
use super::echantillon::Echantillon;
use super::fft::{C, Fft};
use std::f32::consts::PI;
use std::sync::Arc;

/// On ne fond pas plus de sons que ça à la fois.
pub const MELES: usize = 3;
const MINI: f32 = 1e-14;

/// Ce que tous les spectres partagent pour une fréquence d'échantillonnage.
pub struct Plan { fft: Fft, pub n: usize, pub h: usize, fenetre: Vec<f32> }
impl Plan {
    pub fn nouveau(sr: f32) -> Plan {
        let n = ((sr * 0.085) as usize).next_power_of_two();
        Plan { fft: Fft::nouvelle(n), n, h: n / 4, fenetre: (0..n).map(|k| 0.5 - 0.5 * (2.0 * PI * k as f32 / n as f32).cos()).collect() }
    }
    /// La part d'un échantillon du début que les images couvrent : la première arrive un quart de pas après la note.
    pub fn couvert(&self, k: usize) -> f32 {
        let Some(k) = k.checked_sub(self.h / 4) else { return 0.0 };
        if k >= 3 * self.h { return 1.0; }
        (0..=k / self.h).map(|i| self.fenetre[k - i * self.h].powi(2)).sum::<f32>() / 1.5
    }
}

/// La place de chaque son dans le mélange : son numéro et sa part. Les parts font un.
pub type Parts = [(usize, f32); MELES];
pub fn range_parts(w: impl Iterator<Item = f32>) -> Parts {
    let mut p: Parts = [(usize::MAX, 0.0); MELES];
    for (k, w) in w.enumerate() {
        if w > p[MELES - 1].1 { p[MELES - 1] = (k, w); p.sort_by(|a, b| b.1.total_cmp(&a.1)); }
    }
    // ce qui ne s'entend pas ne se calcule pas, et s'efface sans marche
    let t: f32 = p.iter().map(|x| x.1).sum();
    for x in &mut p { x.1 = (x.1 / t.max(1e-9) - 0.004).max(0.0); }
    let t: f32 = p.iter().map(|x| x.1).sum();
    for x in &mut p { x.1 /= t.max(1e-9); if x.1 == 0.0 { x.0 = usize::MAX; } }
    p
}

/// Ce qu'on sait d'un son pour une image.
struct Source { son: Option<Arc<Echantillon>>, w: f32, p: f64, r: f64, a: Vec<C>, b: Vec<C>, puissance: Vec<f32>, env: Vec<f32>, avance: Vec<C>, cumul: Vec<f64>, pente: Vec<f32> }
impl Source {
    fn nouvelle(n: usize) -> Source { let m = n / 2 + 1; Source { son: None, w: 0.0, p: 0.0, r: 1.0, a: vec![C::default(); n], b: vec![C::default(); n], puissance: vec![0.0; m], env: vec![0.0; m], avance: vec![C::default(); m], cumul: vec![0.0; m + 1], pente: vec![0.0; m] } }
}

/// Une image du mélange, fabriquée petit à petit pour que le processeur ne sursaute pas.
pub struct Fonte {
    s: [Source; MELES],
    etape: usize,
    /// L'image d'avant, telle qu'elle est sortie : la suivante continue ses phases.
    avant: [Vec<C>; 2],
    neuve: bool,
    fondamentale: f32,
    log: Vec<f32>,
    pris: Vec<f32>,
    place: [Vec<f32>; MELES],
    bords: Vec<(usize, usize, usize)>,
    sortie: Vec<C>,
    pub seul: bool,
}

/// Ce qu'il faut pour une image : les sons, leurs parts, où les lire (en échantillons) et à quel pas.
pub struct Demande<'a> { pub sons: &'a [Option<Arc<Echantillon>>], pub parts: Parts, pub p: [f64; MELES], pub r: [f64; MELES], /** En hertz. */ pub note: f32 }

impl Fonte {
    pub const ETAPES: usize = MELES * 2 + 2;
    pub fn nouvelle(plan: &Plan) -> Fonte {
        let m = plan.n / 2 + 1;
        Fonte { s: std::array::from_fn(|_| Source::nouvelle(plan.n)), etape: Self::ETAPES, avant: [vec![C::default(); m], vec![C::default(); m]], neuve: true, fondamentale: 0.0, log: vec![0.0; m], pris: vec![0.0; m], place: std::array::from_fn(|_| vec![0.0; m]), bords: Vec::with_capacity(m), sortie: vec![C::default(); plan.n], seul: false }
    }
    pub fn vide(&mut self) { self.neuve = true; self.etape = Self::ETAPES; for s in &mut self.s { s.son = None; } }

    /// Commence une image. `sr` : celle de la sortie.
    pub fn commence(&mut self, d: &Demande, sr: f32) {
        for (k, s) in self.s.iter_mut().enumerate() {
            s.son = d.sons.get(d.parts[k].0).cloned().flatten().filter(|_| d.parts[k].1 > 0.0);
            (s.w, s.p, s.r) = (d.parts[k].1, d.p[k], d.r[k]);
        }
        let t: f32 = self.s.iter().filter(|s| s.son.is_some()).map(|s| s.w).sum();
        for s in &mut self.s { s.w = if s.son.is_some() { s.w / t } else { 0.0 }; }
        // chaque son vibre à sa façon : on met tout le monde d'accord sur la moyenne
        let ecarts = std::array::from_fn::<f32, MELES, _>(|k| self.s[k].son.as_ref().map_or(0.0, |e| e.ecart(self.s[k].p)));
        let commun: f32 = self.s.iter().zip(&ecarts).map(|(s, e)| s.w * e).sum();
        for (s, e) in self.s.iter_mut().zip(ecarts) { s.r *= 2f64.powf((commun - e) as f64 / 12.0); }
        self.fondamentale = d.note / sr;
        self.etape = 0;
    }
    /// Avance jusqu'à l'étape voulue.
    pub fn avance(&mut self, plan: &Plan, jusque: usize) {
        while self.etape < jusque.min(Self::ETAPES) {
            let (k, n) = (self.etape, plan.n);
            match k {
                _ if k < MELES * 2 => {
                    let s = &mut self.s[k / 2];
                    if let Some(e) = &s.son {
                        // l'image, et la même juste avant : ce qui a tourné entre les deux donne la vraie fréquence
                        let (x, recul) = if k % 2 == 0 { (&mut s.a, 0) } else { (&mut s.b, plan.h) };
                        e.lit(s.p - s.r * (n / 2 + recul) as f64, s.r, x);
                        for (x, w) in x.iter_mut().zip(&plan.fenetre) { *x = x.fois(w * e.gain); }
                        plan.fft.va(x);
                        separe(x, n);
                        if k % 2 == 1 { for i in 0..n / 2 + 1 {
                            let ((l, r), (la, ra)) = (deux(&s.a, i, n), deux(&s.b, i, n));
                            s.puissance[i] = l.carre() + r.carre();
                            s.avance[i] = (l * la.conj() + r * ra.conj()).unite();
                        } }
                    }
                }
                _ if k == MELES * 2 => self.fond(plan),
                _ => { plan.fft.revient(&mut self.sortie); }
            }
            self.etape += 1;
        }
    }
    /// L'image finie : la gauche dans la partie réelle, la droite dans l'autre, à ajouter sous sa fenêtre.
    pub fn image<'a>(&'a self, plan: &'a Plan) -> impl Iterator<Item = C> + 'a {
        // quatre fenêtres de Hann au carré qui se recouvrent font un et demi
        let k = 1.0 / (1.5 * plan.n as f32);
        self.sortie.iter().zip(&plan.fenetre).map(move |(x, w)| x.fois(w * k))
    }

    fn fond(&mut self, plan: &Plan) {
        let (n, m) = (plan.n, plan.n / 2 + 1);
        let actifs: Vec<usize> = (0..MELES).filter(|&k| self.s[k].son.is_some()).collect();
        self.sortie.fill(C::default());
        self.seul = actifs.len() == 1;
        if actifs.is_empty() { self.neuve = true; return; }
        // un son qui a une note, avec un autre ou avec du bruit : les harmoniques se rangent toutes seules. Sinon, on transporte tout
        let notes = actifs.iter().all(|&k| self.s[k].son.as_ref().is_some_and(|e| e.accorde > 0.5 || e.souffle));
        let tout = !self.seul && !notes;
        if self.seul { self.log[..m].copy_from_slice(&self.s[actifs[0]].puissance); }
        else {
            // l'enveloppe : la puissance moyenne sur une harmonique et demie, deux fois
            let large = ((self.fondamentale * n as f32 * 0.75) as usize).clamp(3, 80);
            for &k in &actifs {
                let s = &mut self.s[k];
                s.env.copy_from_slice(&s.puissance);
                if !tout { for _ in 0..2 { lisse(&mut s.env, &mut s.cumul, large); } }
                // en amplitude plutôt qu'en puissance : les aigus, si faibles, comptent aussi
                for e in &mut s.env { *e = (*e + MINI).sqrt(); }
            }
            self.transporte(&actifs, m, tout);
        }
        // le nouveau spectre est fait de bosses : chacune reste entière, avec les phases du son qui y domine
        let (mut debut, l) = (0, &self.log);
        let mut bords = std::mem::take(&mut self.bords);
        bords.clear();
        for i in 1..=m { if i == m || (i < m - 1 && l[i] < l[i - 1] && l[i] <= l[i + 1]) {
            let s = (debut..i).max_by(|a, b| l[*a].total_cmp(&l[*b])).unwrap_or(debut);
            bords.push((debut, i, s));
            debut = i;
        } }
        for &(a, b, s) in &bords { self.bosse(a, b, s, plan, tout, &actifs); }
        self.bords = bords;
        self.neuve = false;
    }

    /// Fabrique les volumes du mélange dans `log` (en puissance), et d'où vient chaque case de chaque son dans `place`.
    fn transporte(&mut self, actifs: &[usize], m: usize, tout: bool) {
        // la courbe de chacun, qui monte de 0 à 1, sa pente, et le détail de tous
        let mut masse = 0.0f64;
        self.log[..m].fill(0.0);
        for &k in actifs {
            let s = &mut self.s[k];
            let mut c = 0.0;
            for i in 0..m { s.cumul[i] = c; c += s.env[i] as f64; }
            s.cumul[m] = c;
            masse += s.w as f64 * c.ln();
            let un = 1.0 / c;
            for c in &mut s.cumul { *c *= un; }
            let w = s.w * c as f32;
            if !tout { for i in 0..m { let e = 1.0 / s.env[i]; self.log[i] += s.w * ln(((s.puissance[i] + MINI) * e * e).max(1e-5)); s.pente[i] = w * e; } }
            else { for i in 0..m { s.pente[i] = w / s.env[i]; } }
        }
        let masse = masse.exp();
        // on monte dans toutes les courbes à la fois : à la même hauteur `u`, la même part de chaque son. `x` : leur place moyenne
        let (mut ou, mut u, mut x) = ([0usize; MELES], 0.0f64, 0.0f64);
        let suite = |s: &[Source; MELES], ou: &[usize; MELES]| { let (mut p, mut b) = (0.0f32, 1.0f64); for &k in actifs { p += s[k].pente[ou[k]]; b = b.min(s[k].cumul[ou[k] + 1]); } (p as f64, b) };
        let (mut pente, mut bord) = suite(&self.s, &ou);
        for i in 0..m {
            let avant = u;
            for (quart, but) in [(0, i as f64 + 0.5), (1, i as f64 + 1.0)] {
                loop {
                    let y = x + (bord - u).max(0.0) * pente;
                    if y >= but || actifs.iter().all(|&k| ou[k] == m - 1) { u = (u + (but - x).max(0.0) / pente).min(1.0); x = but; break; }
                    (u, x) = (u.max(bord), y);
                    for &k in actifs { if ou[k] < m - 1 && self.s[k].cumul[ou[k] + 1] <= bord { ou[k] += 1; } }
                    (pente, bord) = suite(&self.s, &ou);
                }
                if quart == 0 && tout { for &k in actifs {
                    let s = &self.s[k];
                    self.place[k][i] = ((ou[k] as f64 - 0.5) as f32 + (u - s.cumul[ou[k]]) as f32 * s.pente[ou[k]] / s.w).clamp(0.0, (m - 1) as f32);
                } }
            }
            self.pris[i] = (masse * (u - avant)) as f32;
        }
        for (l, e) in self.log[..m].iter_mut().zip(&self.pris) { *l = e * e * if tout { 1.0 } else { exp(*l) }; }
        // en décibels, le mélange perd un peu de force : on la lui rend
        let voulu: f32 = actifs.iter().map(|&k| self.s[k].w * (self.s[k].puissance.iter().sum::<f32>() + MINI).ln()).sum::<f32>().exp();
        let eu: f32 = self.log[..m].iter().sum::<f32>() + MINI;
        let g = (voulu / eu).min(1e6);
        for v in &mut self.log[..m] { *v *= g; }
    }

    fn bosse(&mut self, debut: usize, fin: usize, sommet: usize, plan: &Plan, tout: bool, actifs: &[usize]) {
        let (n, m) = (plan.n, plan.n / 2 + 1);
        let ou = |k: usize, s: &Self| if tout { (s.place[k][sommet].round() as usize).min(m - 1) } else { sommet };
        let tour = 2.0 * PI * plan.h as f32 / n as f32;
        // le son qui domine ici
        let mut chef = (actifs[0], -1.0);
        let (mut freq, mut poids) = (0.0, 0.0);
        for &k in actifs {
            let (s, j) = (&self.s[k], ou(k, self));
            let f = s.w * if tout { 1.0 } else { s.puissance[j] + MINI };
            let c = s.w * (s.puissance[j] + MINI).sqrt();
            if c > chef.1 { chef = (k, c); }
            // la vraie fréquence, en tours par image autour du centre de la case
            let reste = s.avance[j].arg() - (tour * (j % n) as f32) % (2.0 * PI);
            let reste = reste - (reste / (2.0 * PI)).round() * 2.0 * PI;
            freq += f * (reste + tour * (j as f32 - sommet as f32));
            poids += f;
        }
        let avance = C::angle((tour * sommet as f32) % (2.0 * PI) + freq / poids);
        let s = &self.s[chef.0];
        let decale = ou(chef.0, self) as isize - sommet as isize;
        // de combien tourner la bosse pour qu'elle continue celle d'avant
        let source = |i: isize| -> (C, C, f32) {
            if i < 0 || i >= m as isize { return (C::default(), C::default(), MINI); }
            let (l, r) = deux(&s.a, i as usize, n);
            (l, r, s.puissance[i as usize])
        };
        let tourne = if self.neuve { C { re: 1.0, im: 0.0 } } else {
            let (l, r, _) = source(sommet as isize + decale);
            let z = l.conj() * self.avant[0][sommet] + r.conj() * self.avant[1][sommet];
            if z.carre() < 1e-24 { C { re: 1.0, im: 0.0 } } else { (z * avance).unite() }
        };
        for i in debut..fin {
            let (l, r, p) = source(i as isize + decale);
            let k = (self.log[i] / (p + MINI)).sqrt().min(1e4);
            let (l, r) = ((l * tourne).fois(k), (r * tourne).fois(k));
            (self.avant[0][i], self.avant[1][i]) = (l, r);
            // gauche + i × droite, et son reflet
            self.sortie[i] = self.sortie[i] + C { re: l.re - r.im, im: l.im + r.re };
            if i > 0 && i < n / 2 { self.sortie[n - i] = C { re: l.re + r.im, im: r.re - l.im }; }
        }
    }
}

/// Logarithme et exponentielle, à un millième près : assez pour des volumes, et le processeur en fait plusieurs à la fois.
#[inline(always)]
fn ln(x: f32) -> f32 { let b = x.to_bits(); let m = f32::from_bits((b & 0x7F_FFFF) | 0x3F80_0000); ((b >> 23) as i32 as f32 - 127.0 + (-2.153_620_7 + m * (3.047_884 + m * (-1.051_875_8 + m * 0.158_248_7)))) * std::f32::consts::LN_2 }
#[inline(always)]
fn exp(x: f32) -> f32 { let y = (x * std::f32::consts::LOG2_E).clamp(-120.0, 120.0); let i = y.floor(); let f = y - i; f32::from_bits(((i as i32 + 127) << 23) as u32) * (1.0 + f * (0.695_556_86 + f * (0.226_173_2 + f * 0.078_024_52))) }

/// La gauche et la droite d'une case, après `separe`.
fn deux(x: &[C], i: usize, n: usize) -> (C, C) { if i == 0 || i == n / 2 { (C { re: x[i].re, im: 0.0 }, C { re: x[i].im, im: 0.0 }) } else { (x[i], x[n - i]) } }

/// Le spectre de gauche + i × droite devient deux spectres : la gauche au début, la droite rangée à l'envers à la fin.
fn separe(x: &mut [C], n: usize) {
    for k in 1..n / 2 {
        let (a, b) = (x[k], x[n - k].conj());
        let (s, d) = ((a + b).fois(0.5), (a - b).fois(0.5));
        x[k] = s;
        x[n - k] = C { re: d.im, im: -d.re };
    }
}

/// Moyenne sur `large` cases.
fn lisse(x: &mut [f32], cumul: &mut [f64], large: usize) {
    let (m, d) = (x.len(), large / 2);
    let mut c = 0.0f64;
    for i in 0..m { cumul[i] = c; c += x[i] as f64; }
    cumul[m] = c;
    for (i, x) in x.iter_mut().enumerate() { let (a, b) = (i.saturating_sub(d), (i + d + 1).min(m)); *x = ((cumul[b] - cumul[a]) / (b - a) as f64).max(0.0) as f32; }
}
