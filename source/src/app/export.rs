//! Exporter : tout est rejoué à part, sans carte son ni écran, puis écrit dans un fichier.
use crate::boucle::dimensions;
use crate::midi;
use crate::params::*;
use crate::son::{Ev, Morceau, Moteur, Quoi};
use crate::sys;
use crate::vue::{Vue, ui::Format};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

pub struct Commande { pub morceau: Morceau, pub reglages: String, pub format: Format, pub dossier: PathBuf, pub nom: String }

/// Vide : annulé par la personne.
type Resultat = Result<PathBuf, String>;

pub struct Suivi { progres: Arc<AtomicU32>, stop: Arc<AtomicBool>, fini: Arc<Mutex<Option<Resultat>>> }
impl Suivi {
    pub fn progres(&self) -> f32 { f32::from_bits(self.progres.load(Relaxed)) }
    pub fn annule(&self) { self.stop.store(true, Relaxed); }
    pub fn fini(&self) -> Option<Resultat> { self.fini.lock().ok()?.take() }
}

pub const SR: usize = 48_000;
/// Échantillons par image, à 60 images par seconde.
pub const PAR_IMAGE: usize = SR / 60;
/// L'écho a le droit de finir.
const QUEUE: f64 = 9.0;

/// Un nom libre : on n'écrase jamais un fichier.
fn libre(dossier: &Path, nom: &str, ext: &str) -> PathBuf {
    let nom: String = nom.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let nom = nom.trim().trim_end_matches('.');
    (1..).map(|k| dossier.join(if k == 1 { format!("{nom}.{ext}") } else { format!("{nom} {k}.{ext}") })).find(|p| !p.exists()).unwrap()
}

pub fn lance(c: Commande) -> Suivi {
    let s = Suivi { progres: Default::default(), stop: Default::default(), fini: Default::default() };
    let (progres, stop, fini) = (s.progres.clone(), s.stop.clone(), s.fini.clone());
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ecrit(c, &progres, &stop))).unwrap_or_else(|_| Err("?".into()));
        if let Ok(mut f) = fini.lock() { *f = Some(r); }
    });
    s
}

fn ecrit(c: Commande, progres: &AtomicU32, stop: &AtomicBool) -> Resultat {
    std::fs::create_dir_all(&c.dossier).map_err(|e| e.to_string())?;
    let (suite, ext) = match c.format { Format::Paysage => (" 16x9", "mp4"), Format::Portrait => (" 9x16", "mp4"), Format::Carre => (" 1x1", "mp4"), Format::Son => ("", "wav"), Format::Notes => ("", "mid") };
    let chemin = libre(&c.dossier, &format!("Peace Melody - {}{suite}", c.nom), ext);
    // on écrit à côté, et on ne donne le vrai nom qu'à un fichier complet
    let brouillon = chemin.with_extension(format!("encours.{ext}"));
    let r = match c.format { Format::Son => son(&c, &brouillon, progres, stop), Format::Notes => notes(&c, &brouillon), _ => film(&c, &brouillon, progres, stop) };
    match r {
        Ok(()) => { std::fs::rename(&brouillon, &chemin).map_err(|e| e.to_string())?; Ok(chemin) }
        Err(e) => { let _ = std::fs::remove_file(&brouillon); Err(e) }
    }
}

/// Prépare un moteur privé qui joue le morceau une fois.
fn moteur(c: &Commande) -> (Arc<crate::son::Commun>, Moteur, f64) {
    let (commun, mut m) = Moteur::nouveau(SR as f32);
    commun.p.charge(&c.reglages);
    for (_, e) in c.morceau.notes.iter().take_while(|n| n.0 <= 0.0) { if let Ev::Reglage(i, v) = e { commun.p.ecrit(*i as usize, *v); } }
    m.cale();
    let duree = if c.morceau.secondes { c.morceau.duree } else { c.morceau.duree * 60.0 / bpm(commun.p.lit(TEMPO)) as f64 };
    commun.joue(Some(Arc::new(Morceau { notes: c.morceau.notes.clone(), ..c.morceau })));
    (commun, m, duree)
}

/// Rend le son image par image, jusqu'à ce que l'écho s'éteigne. `f` reçoit chaque tranche.
fn deroule(c: &Commande, progres: &AtomicU32, stop: &AtomicBool, mut f: impl FnMut(&crate::son::Commun, &[f32], &[f32]) -> Result<(), String>) -> Result<(), String> {
    let (commun, mut m, duree) = moteur(c);
    let (n, max) = ((duree * 60.0) as usize, ((duree + QUEUE) * 60.0) as usize);
    let mut calme = 0;
    for k in 0..max {
        if stop.load(Relaxed) { return Err(String::new()); }
        let (mut g, mut d) = ([0.0; PAR_IMAGE], [0.0; PAR_IMAGE]);
        m.rend(&mut g, &mut d, &[], None);
        let crete = g.iter().chain(&d).fold(0.0f32, |a, v| a.max(v.abs()));
        calme = if crete < 0.0016 { calme + 1 } else { 0 };
        // la forêt ne se tait jamais vraiment : on l'éteint en douceur à la fin
        let reste = (max - k) as f32 / 150.0;
        if reste < 1.0 { for (i, (a, b)) in g.iter_mut().zip(&mut d).enumerate() { let v = (reste - i as f32 / (PAR_IMAGE as f32 * 150.0)).clamp(0.0, 1.0); *a *= v * v; *b *= v * v; } }
        f(&commun, &g, &d)?;
        progres.store((k as f32 / max as f32).to_bits(), Relaxed);
        if k > n && calme > 20 { break; }
    }
    Ok(())
}

pub fn wav(chemin: &Path, g: &[f32], d: &[f32]) -> std::io::Result<()> {
    let n = (g.len() * 6) as u32;
    let mut o = Vec::with_capacity(n as usize + 44);
    o.extend(b"RIFF");
    o.extend((n + 36).to_le_bytes());
    o.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    o.extend((SR as u32).to_le_bytes());
    o.extend((SR as u32 * 6).to_le_bytes());
    o.extend(b"\x06\0\x18\0data");
    o.extend(n.to_le_bytes());
    for (a, b) in g.iter().zip(d) { for v in [a, b] { o.extend(&((v.clamp(-1.0, 1.0) * 8_388_607.0) as i32).to_le_bytes()[..3]); } }
    std::fs::write(chemin, o)
}

fn son(c: &Commande, p: &Path, progres: &AtomicU32, stop: &AtomicBool) -> Result<(), String> {
    let (mut l, mut r) = (Vec::new(), Vec::new());
    deroule(c, progres, stop, |_, g, d| { l.extend(g); r.extend(d); Ok(()) })?;
    wav(p, &l, &r).map_err(|e| e.to_string())
}

/// Les notes telles qu'on les entend : accords et arpèges compris.
fn notes(c: &Commande, p: &Path) -> Result<(), String> {
    let (commun, mut m, duree) = moteur(c);
    let bpm = bpm(commun.p.lit(TEMPO));
    let mut l = Vec::new();
    for _ in 0..((duree + 1.0) * 60.0) as usize {
        let (mut g, mut d) = ([0.0; PAR_IMAGE], [0.0; PAR_IMAGE]);
        m.rend(&mut g, &mut d, &[], None);
        for v in commun.vus.lock().unwrap().try_iter() {
            let t = v.quand as f64 / SR as f64;
            match v.quoi { Quoi::Note(n, f) => l.push((t, n, f.max(0.01))), Quoi::Fin(n) => l.push((t, n, 0.0)), _ => {} }
        }
    }
    std::fs::write(p, midi::ecrit(&l, bpm, &c.nom)).map_err(|e| e.to_string())
}

fn film(c: &Commande, p: &Path, progres: &AtomicU32, stop: &AtomicBool) -> Result<(), String> {
    let (l, h) = dimensions(c.format);
    let mut vue = Vue::nouvelle(sys::carte()?);
    let mut film = sys::Film::ouvre(p, l, h)?;
    deroule(c, progres, stop, |commun, g, d| {
        let vus: Vec<_> = commun.vus.lock().map_err(|e| e.to_string())?.try_iter().collect();
        film.image(&vue.image(l, h, 1.0 / 60.0, commun, &vus))?;
        film.son(g, d)
    })?;
    film.ferme()
}

/// RVB vers NV12, BT.709, en quatre fils.
pub fn nv12(rgba: &[u8], l: usize, h: usize, o: &mut [u8]) {
    let (y, uv) = o.split_at_mut(l * h);
    let bande = (h / 2).div_ceil(4);
    std::thread::scope(|s| {
        for ((src, y), uv) in rgba.chunks(bande * 2 * l * 4).zip(y.chunks_mut(bande * 2 * l)).zip(uv.chunks_mut(bande * l)) {
            s.spawn(move || {
                for (p, o) in src.chunks_exact(4).zip(y.iter_mut()) { *o = ((p[0] as i32 * 11966 + p[1] as i32 * 40254 + p[2] as i32 * 4064 + (16 << 16) + 32768) >> 16) as u8; }
                for (r, ligne) in uv.chunks_exact_mut(l).enumerate() {
                    let (a, b) = (&src[r * 2 * l * 4..][..l * 4], &src[(r * 2 + 1) * l * 4..][..l * 4]);
                    for (x, c) in ligne.chunks_exact_mut(2).enumerate() {
                        let v = |k: usize| a[x * 8 + k] as i32 + a[x * 8 + 4 + k] as i32 + b[x * 8 + k] as i32 + b[x * 8 + 4 + k] as i32;
                        let (r, g, b) = (v(0), v(1), v(2));
                        c[0] = ((-6596 * r - 22189 * g + 28784 * b + (128 << 18) + 131072) >> 18) as u8;
                        c[1] = ((28784 * r - 26145 * g - 2639 * b + (128 << 18) + 131072) >> 18) as u8;
                    }
                }
            });
        }
    });
}

#[test]
fn couleurs_du_film() {
    let blanc = [255u8, 255, 255, 255].repeat(16);
    let mut o = [0u8; 24];
    nv12(&blanc, 4, 4, &mut o);
    assert_eq!((o[0], o[16], o[17]), (235, 128, 128));
    nv12(&[255u8, 0, 0, 255].repeat(16), 4, 4, &mut o);
    assert_eq!((o[0], o[16], o[17]), (63, 102, 240));
}
