//! Outil d'atelier : écrit des extraits WAV de chaque lieu et de chaque son de forêt, pour les mesurer.
//! cargo run --release --example rendu -- <dossier> [filtre]
//! Avec @fichier à la place du filtre : essaie des sons sans recompiler, un par ligne, « nom|lieu|réglage=texte, réglage=texte ».
use peace_melody::params::*;
use peace_melody::son::{Ev, Moteur, lieux::LIEUX, morceau, nature::Nature};
use peace_melody::sons;
use std::sync::Arc;

const SR: usize = 48_000;

fn ecrit(chemin: &str, g: &[f32], d: &[f32]) {
    let n = (g.len() * 8) as u32;
    let mut o = Vec::with_capacity(n as usize + 44);
    o.extend(b"RIFF");
    o.extend((n + 36).to_le_bytes());
    o.extend(b"WAVEfmt \x10\0\0\0\x03\0\x02\0");
    o.extend((SR as u32).to_le_bytes());
    o.extend((SR as u32 * 8).to_le_bytes());
    o.extend(b"\x08\0\x20\0data");
    o.extend(n.to_le_bytes());
    for (a, b) in g.iter().zip(d) { o.extend(a.to_le_bytes()); o.extend(b.to_le_bytes()); }
    std::fs::write(chemin, o).unwrap();
}

/// Rend `secondes` de son. `regle` : réglages en plus de ceux du lieu.
fn rend(chemin: String, lieu: usize, regle: &[(usize, f32)], notes: &[(f32, Ev)], joue: bool, secondes: f32) {
    let (c, mut m) = Moteur::nouveau(SR as f32);
    for (i, v) in c.p.va(lieu, true, true).into_iter().chain(regle.iter().copied()) { c.p.ecrit(i, v); }
    m.cale();
    if joue { c.joue(Some(Arc::new(morceau(lieu, 2, true)))); }
    let n = (secondes * SR as f32) as usize;
    let (mut g, mut d) = (vec![0.0; n], vec![0.0; n]);
    let t = std::time::Instant::now();
    for i in (0..n).step_by(512) {
        let f = (i + 512).min(n);
        let evs: Vec<(u32, Ev)> = notes.iter().map(|(s, e)| ((s * SR as f32) as usize, *e)).filter(|(p, _)| (i..f).contains(p)).map(|(p, e)| ((p - i) as u32, e)).collect();
        m.rend(&mut g[i..f], &mut d[i..f], &evs, None);
    }
    println!("{chemin} : {:.1} % d'un cœur", t.elapsed().as_secs_f32() / secondes * 100.0);
    ecrit(&chemin, &g, &d);
}

/// La forêt toute seule, sans l'instrument.
fn foret(chemin: String, lieu: usize, niv: [f32; 4]) {
    let mut f = Nature::nouvelle(SR as f32);
    let (mut g, mut d) = (Vec::new(), Vec::new());
    for k in 0..SR * 20 / 16 {
        if k % 3000 == 0 { for (i, t) in [62, 65, 69].into_iter().enumerate() { f.note(t, i == 0, 0xFFF); } }
        let (mut sec, mut envoi) = ([[0.0; 2]; 16], [[0.0; 2]; 16]);
        f.rend(16, niv, LIEUX[lieu].eau, &mut sec, &mut envoi);
        for (a, b) in sec.iter().zip(&envoi) { g.push(a[0] + 0.3 * b[0]); d.push(a[1] + 0.3 * b[1]); }
    }
    ecrit(&chemin, &g, &d);
}

fn accords(l: &[(f32, &[u8], f32)], bpm: f32, vel: f32) -> Vec<(f32, Ev)> {
    let mut v = Vec::new();
    for &(b, t, d) in l { for &touche in t {
        v.push((0.12 + b * 60.0 / bpm, Ev::Note { touche, vel, canal: 0, id: -1 }));
        v.push((0.12 + (b + d) * 60.0 / bpm - 0.01, Ev::Fin { touche, canal: 0, id: -1 }));
    } }
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}

fn main() {
    let dossier = std::env::args().nth(1).expect("dossier");
    let filtre = std::env::args().nth(2).unwrap_or_default();
    std::fs::create_dir_all(&dossier).unwrap();
    let sec: &[(usize, f32)] = &[(VENT, 0.0), (EAU, 0.0), (OISEAUX, 0.0), (NUIT, 0.0)];
    let reference = accords(&[(0.0, &[58, 62, 65], 2.95), (3.0, &[50, 53, 57], 4.95), (8.0, &[58, 62, 65], 2.95), (11.0, &[50, 53, 57], 4.95), (16.0, &[70, 74, 77], 2.95),
        (19.0, &[50, 53, 57], 4.95), (24.0, &[45, 48, 52], 2.95), (27.0, &[58, 62, 65], 3.95), (31.0, &[57, 60, 64], 1.0)], 125.3, 0.8);
    let forets: &[(&str, usize, usize, f32)] = &[("vent", 0, VENT, 0.8), ("ruisseau", 7, EAU, 0.8), ("pluie", 4, EAU, 0.8), ("etang", 6, EAU, 0.8), ("oiseaux", 0, OISEAUX, 0.8), ("nuit", 5, NUIT, 0.9)];
    // chaque son tout prêt : trois notes, puis un accord tenu. Les basses se jouent deux octaves plus bas
    if filtre.starts_with("son_") || filtre.starts_with('@') {
        let mut l = sons::tous();
        let essai = filtre.strip_prefix('@');
        if let Some(f) = essai {
            l = std::fs::read_to_string(f).unwrap().lines().filter(|l| !l.trim().is_empty()).map(|ligne| {
                let m: Vec<&str> = ligne.trim_start_matches('\u{feff}').split('|').collect();
                let mut x = l[m[1].parse::<usize>().unwrap() * sons::PAR_LIEU].clone();
                x.en = m[0].into();
                for (cle, t) in m[2].split(',').filter_map(|r| r.trim().split_once('=')) {
                    let k = sons::TENUS.iter().position(|p| LISTE[*p].cle == cle).unwrap_or_else(|| panic!("{cle}"));
                    x.v[k] = depuis_texte(sons::TENUS[k], t).unwrap_or_else(|| panic!("{t}"));
                }
                x
            }).collect();
        } else { l.truncate(8 * sons::PAR_LIEU); }
        std::thread::scope(|s| for l in l.chunks(7) { let dossier = &dossier; let filtre = &filtre; s.spawn(move || for (k, x) in l.iter().enumerate() {
            let nom = if essai.is_some() { x.en.replace(' ', "_") } else { format!("son_{}{k}_{}", x.lieu, x.en.replace(' ', "_")) };
            if essai.is_none() && !nom.contains(filtre.as_str()) { continue; }
            let bas = if ["bass", "sub", "drum"].iter().any(|m| x.en.contains(m)) { 24 } else if x.en.contains("cellos") { 12 } else { 0 };
            let notes = accords(&[(0.0, &[62 - bas], 0.75), (1.0, &[69 - bas], 0.75), (2.0, &[65 - bas], 1.75), (4.0, &[58 - bas, 62 - bas, 65 - bas], 2.9)], 80.0, 0.8);
            let regle: Vec<(usize, f32)> = [(NATURE, 0.0), (ARPEGE, 0.0)].into_iter().chain(sons::TENUS.into_iter().zip(x.v)).collect();
            rend(format!("{dossier}/{nom}.wav"), x.lieu, &regle, &notes, false, 7.5);
        }); });
        return;
    }
    std::thread::scope(|s| {
        let lance = |nom: String, f: Box<dyn FnOnce(String) + Send>| { if nom.contains(&filtre) { let c = format!("{dossier}/{nom}.wav"); s.spawn(move || f(c)); } };
        let r = reference.clone();
        lance("reference".into(), Box::new(move |c| rend(c, 0, &[sec, &[(DISTANCE, 0.0)]].concat(), &r, false, 15.4)));
        for l in 0..8 {
            let nom = LIEUX[l].nom.0.to_lowercase();
            lance(format!("lieu_{nom}"), Box::new(move |c| rend(c, l, &[], &[], true, 24.0)));
            lance(format!("sec_{nom}"), Box::new(move |c| rend(c, l, sec, &[], true, 16.0)));
            // toute la nature à fond : elle ne doit ni saturer, ni écraser l'instrument
            lance(format!("plein_{nom}"), Box::new(move |c| rend(c, l, &[(VENT, 1.0), (EAU, 1.0), (OISEAUX, 1.0), (NUIT, 1.0)], &[], true, 16.0)));
            let gamme: Vec<(f32, Ev)> = accords(&[(0.0, &[38], 1.4), (1.5, &[50], 1.4), (3.0, &[62], 1.4), (4.5, &[74], 1.4), (6.0, &[86], 1.4)], 60.0, 0.8);
            lance(format!("note_{nom}"), Box::new(move |c| rend(c, l, &[sec, &[(DISTANCE, 0.0), (MEMOIRE, 0.0), (ARPEGE, 0.0)]].concat(), &gamme, false, 9.0)));
        }
        for &(nom, l, p, v) in forets {
            let niv = [VENT, EAU, OISEAUX, NUIT].map(|q| if q == p { v } else if q == OISEAUX && p == NUIT { 0.6 } else { 0.0 });
            lance(format!("foret_{nom}"), Box::new(move |c| foret(c, l, niv)));
        }
    });
}
