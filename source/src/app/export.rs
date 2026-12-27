//! Exporter : tout est rejoué à part, sans carte son ni écran, puis écrit dans un fichier.
use crate::boucle::dimensions;
use crate::midi;
use crate::params::*;
use crate::son::{Commun, Ev, Morceau, Moteur, Quoi};
use crate::sys;
use crate::vue::{Vue, scene::DECORS, ui::Format};
use std::io::{BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

pub struct Commande { pub morceau: Arc<Morceau>, /** Réglages repris à la main : le morceau n'y touche plus. */ pub mains: u64, pub reglages: String, pub format: Format, pub dossier: PathBuf, pub nom: String }

/// Pourquoi un export n'est pas allé au bout.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Echec { Annule, Dossier, Plein, Video, Autre }
impl From<String> for Echec { fn from(e: String) -> Echec { eprintln!("export : {e}"); Echec::Autre } }
impl From<std::io::Error> for Echec { fn from(_: std::io::Error) -> Echec { Echec::Autre } }
type Fini = Result<(), Echec>;

#[derive(Clone, Default)]
pub struct Suivi { progres: Arc<AtomicU32>, stop: Arc<AtomicBool>, fini: Arc<Mutex<Option<Result<PathBuf, Echec>>>> }
impl Suivi {
    pub fn progres(&self) -> f32 { f32::from_bits(self.progres.load(Relaxed)) }
    pub fn annule(&self) { self.stop.store(true, Relaxed); }
    pub fn fini(&self) -> Option<Result<PathBuf, Echec>> { self.fini.lock().ok()?.take() }
    /// Note où on en est, et s'arrête là si la personne a annulé.
    fn note(&self, p: f32) -> Fini { self.progres.store(p.min(1.0).to_bits(), Relaxed); if self.stop.load(Relaxed) { Err(Echec::Annule) } else { Ok(()) } }
}

pub const SR: usize = 48_000;
/// Échantillons par image, à 60 images par seconde.
pub const PAR_IMAGE: usize = SR / 60;
/// L'écho a le droit de finir : 9 secondes, en images.
const QUEUE: usize = 9 * 60;
/// Le fondu de la fin, en images. Il ne doit tomber que sur du silence.
const FONDU: usize = 150;
/// Une heure au plus : un fichier abîmé peut cacher une note dans trois jours.
const MAX: usize = 3600 * 60;

/// Un nom libre : on n'écrase jamais un fichier.
fn libre(dossier: &Path, nom: &str, ext: &str) -> PathBuf {
    let nom: String = nom.chars().take(100).map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let nom = nom.trim().trim_end_matches('.');
    (1..).map(|k| dossier.join(if k == 1 { format!("{nom}.{ext}") } else { format!("{nom} {k}.{ext}") })).find(|p| !p.exists()).unwrap()
}

pub fn lance(c: Commande) -> Suivi {
    let s = Suivi::default();
    let t = s.clone();
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ecrit(c, &t))).unwrap_or(Err(Echec::Autre));
        if let Ok(mut f) = t.fini.lock() { *f = Some(r); }
    });
    s
}

fn ecrit(c: Commande, s: &Suivi) -> Result<PathBuf, Echec> {
    let (suite, ext) = match c.format { Format::Paysage => (" 16x9", "mp4"), Format::Portrait => (" 9x16", "mp4"), Format::Carre => (" 1x1", "mp4"), Format::Son => ("", "wav"), Format::Notes => ("", "mid") };
    std::fs::create_dir_all(&c.dossier).map_err(|_| Echec::Dossier)?;
    let chemin = libre(&c.dossier, &format!("Peace Melody - {}{suite}", c.nom), ext);
    // on écrit à côté, et on ne donne le vrai nom qu'à un fichier complet
    let brouillon = chemin.with_extension(format!("encours.{ext}"));
    // un dossier interdit se découvre maintenant, pas au bout de cinq minutes
    std::fs::write(&brouillon, "").and_then(|_| std::fs::remove_file(&brouillon)).map_err(|_| Echec::Dossier)?;
    let r = match c.format { Format::Son => son(&c, s, &brouillon), Format::Notes => notes(&c, s, &brouillon), _ => film(&c, s, &brouillon) };
    r.and_then(|_| Ok(std::fs::rename(&brouillon, &chemin)?)).map(|_| chemin).map_err(|e| {
        // plus de place ? on le sait en essayant d'en prendre encore un peu
        let plein = e == Echec::Autre && std::fs::OpenOptions::new().append(true).open(&brouillon).and_then(|mut f| f.write_all(&vec![0; 16 << 20])).is_err_and(|e| e.kind() == ErrorKind::StorageFull);
        let _ = std::fs::remove_file(&brouillon);
        if plein { Echec::Plein } else { e }
    })
}

/// Un moteur privé qui joue le morceau une fois.
fn moteur(c: &Commande) -> (Arc<Commun>, Moteur) {
    let (commun, mut m) = Moteur::nouveau(SR as f32);
    commun.p.charge(&c.reglages);
    // le volume est pour les oreilles de la personne : un fichier sort toujours à pleine force
    commun.p.ecrit(VOLUME, LISTE[VOLUME].defaut);
    commun.mains.store(c.mains, Relaxed);
    for (_, e) in c.morceau.notes.iter().take_while(|n| n.0 <= 0.0) { if let Ev::Reglage(i, v) = *e && c.mains >> i & 1 == 0 { commun.p.ecrit(i as usize, v); } }
    m.cale();
    commun.joue(Some(c.morceau.clone()));
    (commun, m)
}

/// Images que dure le morceau, avec ses changements de tempo. Seulement pour dire où on en est.
fn prevues(c: &Commande, depart: f32) -> f32 {
    let (mut s, mut t, mut b) = (0.0, 0.0, depart as f64);
    for &(q, e) in &c.morceau.notes { if let Ev::Reglage(i, v) = e && i as usize == TEMPO && c.mains >> TEMPO & 1 == 0 { s += (q - t) / b; (t, b) = (q, bpm(v) as f64); } }
    ((s + (c.morceau.duree - t) / b) * 3600.0) as f32
}

fn tranche(m: &mut Moteur) -> ([f32; PAR_IMAGE], [f32; PAR_IMAGE]) {
    let (mut g, mut d) = ([0.0; PAR_IMAGE], [0.0; PAR_IMAGE]);
    m.rend(&mut g, &mut d, &[], None);
    (g, d)
}

/// Premier passage, sans rien écrire. Rend le nombre d'images que dure le son, écho compris, et sa crête. `part` : ce qu'il compte dans la progression. `f` : appelé à chaque tranche.
fn mesure(c: &Commande, s: &Suivi, part: f32, mut f: impl FnMut(&Commun)) -> Result<(usize, f32), Echec> {
    let (commun, mut m) = moteur(c);
    let total = (prevues(c, bpm(commun.p.lit(TEMPO))) + QUEUE as f32).min(MAX as f32);
    let (mut k, mut fin, mut crete, mut calme) = (0, MAX, 0.0f32, 0);
    while k < fin && (fin == MAX || calme < FONDU) {
        s.note(part * k as f32 / total)?;
        let (g, d) = tranche(&mut m);
        let x = g.iter().chain(&d).fold(0.0f32, |a, v| a.max(v.abs()));
        crete = crete.max(x);
        calme = if x < 0.0016 { calme + 1 } else { 0 };
        k += 1;
        if fin == MAX && commun.fini.load(Relaxed) > 0 { fin = (k + QUEUE).min(MAX); }
        f(&commun);
    }
    Ok((k, crete))
}

/// Le vrai passage : `n` tranches, assez fortes pour que la crête arrive à -1 dB. `f` reçoit chacune, avec son numéro.
fn deroule(c: &Commande, s: &Suivi, part: f32, (n, crete): (usize, f32), mut f: impl FnMut(usize, &Commun, &[f32], &[f32]) -> Fini) -> Fini {
    let (commun, mut m) = moteur(c);
    let gain = (0.84 / crete.max(1e-4)).min(2.8);
    for k in 0..n {
        s.note(part + (1.0 - part) * k as f32 / n as f32)?;
        let (mut g, mut d) = tranche(&mut m);
        // la forêt ne se tait jamais vraiment : elle s'éteint en douceur sur les 2,5 dernières secondes
        for (i, (a, b)) in g.iter_mut().zip(&mut d).enumerate() {
            let v = (((n - k) * PAR_IMAGE - i) as f32 / (FONDU * PAR_IMAGE) as f32).min(1.0);
            *a *= gain * v * v;
            *b *= gain * v * v;
        }
        f(k, &commun, &g, &d)?;
    }
    Ok(())
}

fn son(c: &Commande, s: &Suivi, p: &Path) -> Fini {
    let m = mesure(c, s, 0.5, |_| {})?;
    let octets = (m.0 * PAR_IMAGE * 6) as u32;
    let mut o = BufWriter::new(std::fs::File::create(p)?);
    o.write_all(&[&b"RIFF"[..], &(octets + 36).to_le_bytes(), b"WAVEfmt \x10\0\0\0\x01\0\x02\0", &(SR as u32).to_le_bytes(), &(SR as u32 * 6).to_le_bytes(), b"\x06\0\x18\0data", &octets.to_le_bytes()].concat())?;
    deroule(c, s, 0.5, m, |_, _, g, d| { for v in g.iter().zip(d).flat_map(|(a, b)| [*a, *b]) { o.write_all(&((v.clamp(-1.0, 1.0) * 8_388_607.0) as i32).to_le_bytes()[..3])?; } Ok(()) })?;
    Ok(o.flush()?)
}

/// Les notes telles qu'on les entend : accords, arpèges et changements de tempo compris.
fn notes(c: &Commande, s: &Suivi, p: &Path) -> Fini {
    let (mut l, mut tempos, mut avant, mut temps) = (Vec::new(), Vec::new(), 0, 0.0);
    mesure(c, s, 1.0, |commun| {
        if tempos.is_empty() { tempos.push((0.0, bpm(commun.p.lit(TEMPO)))); }
        for v in commun.vus.lock().unwrap().try_iter() {
            let b = tempos.last().unwrap().1;
            temps += (v.quand - avant) as f64 / SR as f64 * b as f64 / 60.0;
            avant = v.quand;
            match v.quoi {
                Quoi::Note(n, f) => l.push((temps, n, f.max(0.01))),
                Quoi::Fin(n) => l.push((temps, n, 0.0)),
                Quoi::Entree(Ev::Reglage(i, x)) if i as usize == TEMPO && bpm(x) != b => tempos.push((temps, bpm(x))),
                _ => {}
            }
        }
    })?;
    Ok(std::fs::write(p, midi::ecrit(&l, &tempos, &c.nom))?)
}

fn film(c: &Commande, s: &Suivi, p: &Path) -> Fini {
    let (l, h) = dimensions(c.format);
    let mut film = sys::Film::ouvre(p, l, h).map_err(|e| { eprintln!("export : {e}"); Echec::Video })?;
    let mut vue = Vue::nouvelle(sys::carte()?, &DECORS);
    let m = mesure(c, s, 0.03, |_| {})?;
    deroule(c, s, 0.03, m, |k, commun, g, d| {
        let vus: Vec<_> = commun.vus.lock().map_err(|_| Echec::Autre)?.try_iter().collect();
        if k == 0 { vue.chauffe(l, h, commun); }
        let mut image = vue.image(l, h, 1.0 / 60.0, commun, &vus);
        // la dernière seconde s'éteint avec le son
        let reste = m.0 - k;
        if reste < 60 { for o in &mut image { *o = (*o as usize * reste / 60) as u8; } }
        film.image(&image)?;
        Ok(film.son(g, d)?)
    })?;
    Ok(film.ferme()?)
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

/// Sans la forêt, le fondu de la fin attend que la dernière note soit finie.
#[test]
fn fondu_apres_la_musique() {
    let commun = Moteur::nouveau(SR as f32).0;
    for p in [NATURE, ECHO, DISTANCE, MEMOIRE, RELACHE] { commun.p.ecrit(p, 0.0); }
    let (note, fin) = (Ev::Note { touche: 60, vel: 0.8, canal: 0, id: -1 }, Ev::Fin { touche: 60, canal: 0, id: -1 });
    let c = Commande { morceau: Arc::new(Morceau { notes: vec![(0.0, note), (1.0, fin)], duree: 1.0, boucle: false, brut: true }), mains: 0, reglages: commun.p.sauve(), format: Format::Son, dossier: PathBuf::new(), nom: String::new() };
    let (s, mut derniere) = (Suivi::default(), 0);
    let m = mesure(&c, &s, 0.5, |_| {}).unwrap();
    deroule(&c, &s, 0.5, m, |k, _, g, d| { if g.iter().chain(d).any(|v| v.abs() > 0.01) { derniere = k; } Ok(()) }).unwrap();
    assert!(derniere > 20 && derniere + FONDU < m.0 + 1, "{derniere} {}", m.0);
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
