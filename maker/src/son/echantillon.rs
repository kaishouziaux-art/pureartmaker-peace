//! Un son posé sur l'étang : ses échantillons, et ce qu'on a compris de lui (sa note, son attaque, sa fin).
use super::fft::{C, Fft};

/// Un son plus long est coupé : tout part dans le projet.
pub const DUREE_MAX: f32 = 20.0;
/// Durée entre deux mesures de la hauteur.
const PAS: f32 = 0.01;
/// Points lus de chaque côté pour deviner entre deux échantillons.
const BORD: usize = 8;
const PHASES: usize = 512;

/// Le même son, de moins en moins fin : pour jouer plus haut sans grincer.
#[derive(Clone)]
struct Etage { g: Vec<f32>, d: Vec<f32> }

#[derive(Clone)]
pub struct Echantillon {
    pub nom: String,
    pub sr: f32,
    etages: std::sync::Arc<Vec<Etage>>,
    /// La note MIDI qu'on y entend, et à quel point on en est sûr.
    pub note: f32,
    pub accorde: f32,
    /// Ni note ni cloche : du souffle, de l'eau, du vent.
    pub souffle: bool,
    /// En échantillons : où il commence, où l'attaque est finie, où il se tait.
    pub debut: f64,
    pub attaque: f64,
    pub fin: f64,
    /// Ce que la hauteur fait autour de la note, en demi-tons.
    hauteur: Vec<f32>,
    pub gain: f32,
    /// Sa forme, pour la dessiner : 64 volumes de 0 à 1.
    pub forme: [f32; 64],
    /// Le même, prêt à ranger dans un projet.
    code: std::sync::OnceLock<Vec<u8>>,
}

fn noyau() -> &'static [[f32; 2 * BORD]; PHASES + 1] {
    static N: std::sync::OnceLock<Box<[[f32; 2 * BORD]; PHASES + 1]>> = std::sync::OnceLock::new();
    N.get_or_init(|| {
        let mut t = Box::new([[0.0; 2 * BORD]; PHASES + 1]);
        for (p, l) in t.iter_mut().enumerate() {
            let f = p as f64 / PHASES as f64;
            for (k, v) in l.iter_mut().enumerate() {
                let x = k as f64 - (BORD - 1) as f64 - f;
                let pi = std::f64::consts::PI;
                let s = if x.abs() < 1e-9 { 1.0 } else { (pi * x).sin() / (pi * x) };
                let w = (x / BORD as f64).abs().min(1.0);
                *v = (s * (0.42 + 0.5 * (pi * w).cos() + 0.08 * (2.0 * pi * w).cos())) as f32;
            }
            let s: f32 = l.iter().sum();
            for v in l.iter_mut() { *v /= s; }
        }
        t
    })
}

/// Un étage deux fois moins fin.
fn moitie(x: &[f32]) -> Vec<f32> {
    const N: i32 = 15;
    let t: Vec<f32> = (-N..=N).map(|k| {
        let (x, pi) = (k as f32 * 0.46, std::f32::consts::PI);
        (if k == 0 { 1.0 } else { (pi * x).sin() / (pi * x) }) * (0.5 + 0.5 * (pi * k as f32 / (N + 1) as f32).cos())
    }).collect();
    let s: f32 = t.iter().sum();
    (0..x.len().div_ceil(2)).map(|i| t.iter().enumerate().map(|(k, h)| h * x.get((2 * i + k).wrapping_sub(N as usize)).copied().unwrap_or(0.0)).sum::<f32>() / s).collect()
}

impl Echantillon {
    /// Écoute le son et le comprend. `d` : vide s'il est mono. `note` : celle que la personne a choisie, sinon on la cherche.
    pub fn nouveau(nom: &str, sr: f32, mut g: Vec<f32>, mut d: Vec<f32>, note: Option<f32>) -> Option<Echantillon> {
        g.truncate((sr * DUREE_MAX) as usize);
        for v in g.iter_mut().chain(&mut d) { if !v.is_finite() { *v = 0.0; } }
        if d.is_empty() { d = g.clone(); }
        d.resize(g.len(), 0.0);
        if g.len() < 64 || !(4_000.0..=768_000.0).contains(&sr) { return None; }
        // le volume, tous les deux millièmes de seconde
        let pas = ((sr * 0.002) as usize).max(1);
        let vol: Vec<f32> = (0..g.len().div_ceil(pas)).map(|k| {
            let z = k * pas..((k + 1) * pas).min(g.len());
            (g[z.clone()].iter().chain(&d[z.clone()]).map(|v| v * v).sum::<f32>() / (2 * z.len()) as f32).sqrt()
        }).collect();
        let lisse: Vec<f32> = (0..vol.len()).map(|k| { let z = k.saturating_sub(2)..(k + 3).min(vol.len()); let n = z.len() as f32; vol[z].iter().sum::<f32>() / n }).collect();
        let fort = lisse.iter().cloned().fold(0.0, f32::max);
        if fort < 1e-5 { return None; }
        let debut = vol.iter().position(|v| *v > fort * 0.01)?.saturating_sub(1);
        let fin = vol.iter().rposition(|v| *v > fort * 0.003)? + 1;
        // l'attaque est finie quand le volume arrive près de son premier sommet
        let haut = lisse.iter().position(|v| *v > fort * 0.7)?.max(debut + 1);
        // deux sons de force égale : on compare le quart de seconde le plus fort
        let n = (0.25 / 0.002) as usize;
        let rms = vol.windows(n.min(vol.len())).step_by(8).map(|w| (w.iter().map(|v| v * v).sum::<f32>() / w.len() as f32).sqrt()).fold(0.0, f32::max);
        let crete = g.iter().chain(&d).fold(0.0f32, |a, v| a.max(v.abs()));
        let gain = (0.16 / rms.max(1e-6)).min(0.9 / crete);
        let (mut f0, mut accorde, mut hauteur) = ecoute(&g, &d, sr, &vol, pas, debut);
        let (grave, souffle, trous) = regarde(&g, &d, sr, haut * pas, f0);
        // une cloche se répète aussi, mais bien plus bas que tout ce qu'on y entend : ce n'est pas une note
        if let Some(b) = grave.filter(|_| !souffle) && (accorde < 0.5 || trous) { (f0, accorde, hauteur) = (b, 0.0, vec![]); }
        let mut forme = [0.0; 64];
        for (k, f) in forme.iter_mut().enumerate() { let z = debut + (fin - debut) * k / 64..(debut + (fin - debut) * (k + 1) / 64 + 1).min(vol.len()); *f = vol[z].iter().cloned().fold(0.0, f32::max) / fort; }
        let forme = forme.map(|v| v.min(1.0));
        let mut etages = vec![Etage { g, d }];
        while etages.len() < 5 { let e = &etages[etages.len() - 1]; let e = Etage { g: moitie(&e.g), d: moitie(&e.d) }; etages.push(e); }
        let p = |k: usize| (k * pas) as f64;
        let long = etages[0].g.len() as f64;
        Some(Echantillon { nom: nom.into(), sr, debut: p(debut), attaque: p(haut).min(long), fin: p(fin).min(long).max(p(haut) + 1.0), etages: etages.into(), note: note.unwrap_or(f0), accorde, souffle, hauteur, gain, forme, code: Default::default() })
    }
    /// Le même, accordé autrement : la personne sait mieux.
    pub fn a_la_note(&self, note: f32) -> Echantillon { Echantillon { note: note.clamp(0.0, 127.0), ..self.clone() } }
    /// Le son en octets : son volume, mono ou non, puis ses points sur 16 bits.
    pub fn code(&self) -> &[u8] {
        self.code.get_or_init(|| {
            let (g, d) = (self.gauche(), self.droite());
            let crete = g.iter().chain(d).fold(1e-9f32, |a, v| a.max(v.abs()));
            let mono = g == d;
            let mut o = crete.to_le_bytes().to_vec();
            o.push(mono as u8);
            let q = |v: f32| ((v / crete * 32767.0).round() as i16).to_le_bytes();
            for (a, b) in g.iter().zip(d) { o.extend(q(*a)); if !mono { o.extend(q(*b)); } }
            o
        })
    }
    pub fn decode(nom: &str, sr: f32, note: f32, d: &[u8]) -> Option<Echantillon> {
        let (crete, mono) = (f32::from_le_bytes(d.get(..4)?.try_into().ok()?), *d.get(4)? == 1);
        let p: Vec<f32> = d[5..].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b) as f32 / 32767.0 * crete).collect();
        let (g, r) = if mono { (p, vec![]) } else { (p.iter().step_by(2).copied().collect(), p.iter().skip(1).step_by(2).copied().collect()) };
        Echantillon::nouveau(nom, sr, g, r, Some(note))
    }
    pub fn gauche(&self) -> &[f32] { &self.etages[0].g }
    pub fn droite(&self) -> &[f32] { &self.etages[0].d }
    pub fn duree(&self) -> f32 { ((self.fin - self.debut) / self.sr as f64) as f32 }

    /// L'écart de hauteur à cet endroit, en demi-tons.
    pub fn ecart(&self, p: f64) -> f32 {
        let x = (p as f32 / (self.sr * PAS)).max(0.0);
        let (k, f) = (x as usize, x.fract());
        let v = |k: usize| self.hauteur.get(k.min(self.hauteur.len().wrapping_sub(1))).copied().unwrap_or(0.0);
        v(k) + (v(k + 1) - v(k)) * f
    }
    /// Lit `o.len()` points à partir de `p`, de `r` en `r`. La gauche dans la partie réelle, la droite dans l'autre.
    pub fn lit(&self, p: f64, r: f64, o: &mut [C]) {
        let e = if r <= 1.05 { 0 } else { ((r.log2() - 0.07).ceil().max(1.0) as usize).min(self.etages.len() - 1) };
        let (t, k) = (&self.etages[e], 1.0 / (1 << e) as f64);
        let (p, r, n, noyau) = (p * k, r * k, t.g.len() as isize, noyau());
        for (i, o) in o.iter_mut().enumerate() {
            let x = p + r * i as f64;
            let b = x.floor();
            let f = ((x - b) * PHASES as f64).round() as usize;
            let b = b as isize;
            *o = C::default();
            let z = b - (BORD as isize - 1);
            if z >= n || z + 2 * (BORD as isize) <= 0 { continue; }
            if f == 0 { if b >= 0 && b < n { *o = C { re: t.g[b as usize], im: t.d[b as usize] }; } continue; }
            let c = &noyau[f];
            if z >= 0 && z + 2 * BORD as isize <= n {
                let z = z as usize;
                let (g, d) = (t.g[z..z + 2 * BORD].as_chunks::<4>().0, t.d[z..z + 2 * BORD].as_chunks::<4>().0);
                // par quatre : le processeur fait les quatre d'un coup
                let (mut a, mut b) = ([0.0f32; 4], [0.0f32; 4]);
                for ((c, g), d) in c.as_chunks::<4>().0.iter().zip(g).zip(d) { for q in 0..4 { a[q] += c[q] * g[q]; b[q] += c[q] * d[q]; } }
                *o = C { re: a.iter().sum(), im: b.iter().sum() };
            } else { for (j, c) in c.iter().enumerate() { let q = z + j as isize; if q >= 0 && q < n { o.re += c * t.g[q as usize]; o.im += c * t.d[q as usize]; } } }
        }
    }
}

/// Regarde le spectre juste après l'attaque. Rend la note de son partiel le plus grave, et si ce n'est que du souffle.
fn regarde(g: &[f32], d: &[f32], sr: f32, p: usize, f0: f32) -> (Option<f32>, bool, bool) {
    let n = ((sr * 0.17) as usize).next_power_of_two();
    let mut x: Vec<C> = (0..n).map(|k| C { re: g.get(p + k).map_or(0.0, |v| v + d[p + k]) * (0.5 - 0.5 * (std::f32::consts::TAU * k as f32 / n as f32).cos()), im: 0.0 }).collect();
    Fft::nouvelle(n).va(&mut x);
    let s: Vec<f32> = x[..n / 2].iter().map(|v| v.carre() + 1e-12).collect();
    let (hz, max) = (sr / n as f32, s.iter().cloned().fold(0.0, f32::max));
    // dans chaque tranche, du souffle est presque plat ; des partiels dépassent de beaucoup
    let (mut plat, mut poids) = (0.0, 0.0);
    for t in s[(60.0 / hz) as usize..].chunks(48) { let m = t.iter().sum::<f32>() / t.len() as f32; let w = m.sqrt(); plat += w * (t.iter().map(|v| v.ln()).sum::<f32>() / t.len() as f32 - m.ln()); poids += w; }
    let b = (((35.0 / hz) as usize).max(3)..s.len() - 3).find(|&k| s[k] > max * 0.01 && (1..=3).all(|d| s[k] >= s[k - d] && s[k] > s[k + d]));
    let note = b.map(|k| { let (a, b, c) = (s[k - 1].ln(), s[k].ln(), s[k + 1].ln()); 69.0 + 12.0 * ((k as f32 + 0.5 * (a - c) / (a - 2.0 * b + c).min(-1e-9)) * hz / 440.0).log2() });
    // une vraie note a presque tous ses multiples, à partir du premier qu'on entend
    let f = 440.0 * 2f32.powf((f0 - 69.0) / 12.0);
    let premier = (b.map_or(f, |b| b as f32 * hz) / f).round().max(1.0) as usize;
    let la = (premier..premier + 8).filter(|k| { let c = (*k as f32 * f / hz) as usize; c + 4 < s.len() && s[c.saturating_sub(3)..c + 4].iter().any(|v| *v > max * 1e-5) }).count();
    // une cloche a des partiels entre les multiples
    let (mut dedans, mut dehors) = (0.0, 0.0);
    for k in 3..s.len() - 3 { if s[k] > max * 1e-3 && (1..=3).all(|d| s[k] >= s[k - d] && s[k] > s[k + d]) { let h = k as f32 * hz / f; *(if h > 1.3 && (h - h.round()).abs() > 0.07 + 0.006 * h { &mut dehors } else { &mut dedans }) += s[k].sqrt(); } }
    (note, plat / poids.max(1e-12) > -1.2, (premier > 1 && la < 4) || dehors > 0.15 * (dedans + dehors))
}

/// Cherche la note : où le son se répète. Rend la note, la certitude, et les écarts au fil du temps.
fn ecoute(g: &[f32], d: &[f32], sr: f32, vol: &[f32], pas: usize, debut: usize) -> (f32, f32, Vec<f32>) {
    // assez long pour deux périodes et demie de la note la plus grave
    let n = ((sr * 0.06) as usize).next_power_of_two();
    let (fft, saut) = (Fft::nouvelle(2 * n), (sr * PAS) as usize);
    let (bas, haut) = ((sr / 2200.0) as usize, ((sr / 38.0) as usize).min(n * 3 / 4));
    let mut x = vec![C::default(); 2 * n];
    let mut l = Vec::new();
    let mut nsdf = vec![0.0f32; haut + 2];
    for k in 0..g.len().div_ceil(saut) {
        let m = k * saut;
        let force = vol[(m / pas).min(vol.len() - 1)];
        let z = m as isize - n as isize / 2;
        for (i, x) in x.iter_mut().enumerate() { let q = z + i as isize; *x = C { re: if i < n && q >= 0 && (q as usize) < g.len() { g[q as usize] + d[q as usize] } else { 0.0 }, im: 0.0 }; }
        let carres: Vec<f32> = x[..n].iter().map(|v| v.re * v.re).collect();
        fft.va(&mut x);
        for v in x.iter_mut() { *v = C { re: v.carre(), im: 0.0 }; }
        fft.va(&mut x);
        let mut m2 = 2.0 * carres.iter().sum::<f32>();
        for t in 0..haut + 2 {
            nsdf[t] = if m2 > 1e-9 { 2.0 * x[t].re / (2 * n) as f32 / m2 } else { 0.0 };
            m2 -= carres[t] + carres[n - 1 - t];
        }
        // le premier sommet presque aussi haut que le plus haut
        let mut t = 1;
        while t < haut && nsdf[t] > 0.0 { t += 1; }
        let sommets: Vec<usize> = (t.max(bas).max(1)..haut).filter(|&t| nsdf[t] > 0.3 && nsdf[t] >= nsdf[t - 1] && nsdf[t] > nsdf[t + 1]).collect();
        let max = sommets.iter().map(|&t| nsdf[t]).fold(0.0, f32::max);
        let Some(&t) = sommets.iter().find(|&&t| nsdf[t] > max * 0.93) else { l.push((0.0, 0.0, force)); continue };
        let (a, b, c) = (nsdf[t - 1], nsdf[t], nsdf[t + 1]);
        let t = t as f32 + 0.5 * (a - c) / (a - 2.0 * b + c).min(-1e-9);
        l.push((69.0 + 12.0 * (sr / t / 440.0).log2(), max, force));
    }
    let sur = |x: &(f32, f32, f32)| x.1 > 0.85;
    // la note du milieu, chaque instant comptant selon sa force
    let mut v: Vec<(f32, f32)> = l.iter().filter(|x| sur(x)).map(|x| (x.0, x.2)).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (total, tout) = (v.iter().map(|x| x.1).sum::<f32>(), l.iter().skip(debut * pas / saut).map(|x| x.2).sum::<f32>());
    let mut s = 0.0;
    let note = v.iter().find(|x| { s += x.1; s >= total * 0.5 }).map_or(60.0, |x| x.0);
    let bon = |x: &(f32, f32, f32)| sur(x) && (x.0 - note).abs() < 1.0;
    let accorde = l.iter().filter(|x| bon(x)).map(|x| x.2).sum::<f32>() / tout.max(1e-9);
    if accorde < 0.5 { return (60.0, accorde, vec![]); }
    // les trous gardent la dernière hauteur sûre
    let mut avant = l.iter().find(|x| bon(x)).map_or(0.0, |x| x.0 - note);
    let brut: Vec<f32> = l.iter().map(|x| { if bon(x) { avant = x.0 - note; } avant }).collect();
    (note, accorde.min(1.0), (0..brut.len()).map(|k| { let z = k.saturating_sub(1)..(k + 2).min(brut.len()); let n = z.len() as f32; brut[z].iter().sum::<f32>() / n }).collect())
}
