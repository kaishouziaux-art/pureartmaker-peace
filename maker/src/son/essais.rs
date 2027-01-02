//! Le moteur entier, mesuré.
use super::*;

fn fort(s: &[[f32; 2]]) -> f32 { (s.iter().map(|x| x[0] * x[0] + x[1] * x[1]).sum::<f32>() / (2 * s.len().max(1)) as f32).sqrt() }
fn pret(f: impl FnOnce(&mut Projet)) -> (Arc<Commun>, Moteur) { let (c, m) = Moteur::avec(48_000.0, Projet::premier()); c.change(f); c.prepare(); (c, m) }

#[test]
fn original_sans_couture() {
    // le style Original, sans rien changer, doit rendre le sample lui-même
    let (c, mut m) = pret(|_| {});
    let o = tourne(&mut m, 480_000, Some(Ev::Joue(BOUCLE)));
    let v = c.pret().morceau.clone().unwrap();
    let max = o.iter().zip(&v.son).skip(4800).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0, f32::max);
    println!("écart {max}");
    assert!(max < 0.12 && fort(&o) > 0.05);
}
#[test]
fn stop_tout_de_suite() {
    for s in 0..STYLES.len() {
        let (c, mut m) = pret(|p| { p.style = s; p.reecrit(); });
        c.p.ecrit(REFLET, 1.0);
        assert!(fort(&tourne(&mut m, 96_000, Some(Ev::Joue(BOUCLE)))) > 0.01, "{s}");
        assert!(c.sonne());
        let o = tourne(&mut m, 9_600, Some(Ev::Joue(ARRET)));
        // vingt millièmes de seconde après, plus rien
        assert!(!c.sonne() && o[1200..].iter().all(|x| x[0].abs() < 1e-4 && x[1].abs() < 1e-4), "{s} {}", fort(&o[1200..]));
        assert!(fort(&tourne(&mut m, 9_600, Some(Ev::Coupe(0)))) > 0.005);
    }
}
#[test]
fn tous_les_styles_au_tempo() {
    for s in 0..STYLES.len() { for (bpm, demi) in [(70.0, -4), (142.0, 3)] {
        let (c, m) = pret(|p| { (p.style, p.bpm, p.demi) = (s, bpm, demi); p.reecrit(); });
        drop(m);
        let o = rendu_boucle(&c, 48_000.0);
        assert_eq!(o.len(), (48_000.0 * 60.0 / bpm as f64 * 16.0).round() as usize);
        let max = o.iter().flatten().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!(o.iter().flatten().all(|v| v.is_finite()) && max < 1.0 && fort(&o) > 0.02, "{s} {max} {}", fort(&o));
        // la fin et le début se suivent
        let saut = (o[0][0] - o[o.len() - 1][0]).abs();
        assert!(saut < 0.25, "{s} {saut}");
    } }
}
#[test]
fn morceaux_au_clavier() {
    let (c, mut m) = pret(|_| {});
    let n = c.projet().coupes.len();
    assert_eq!((n, rendu_morceaux(&c, 48_000.0).len()), (16, 16));
    let note = |k: u8| Ev::Note { touche: PREMIERE + k, vel: 0.8, canal: 0, id: -1 };
    tourne(&mut m, 4800, Some(note(2)));
    assert_eq!((c.main.load(Relaxed), c.touches[PREMIERE as usize + 2].load(Relaxed)), (2, 1));
    // lâcher ne coupe pas, sauf si on le demande
    tourne(&mut m, 4800, Some(Ev::Fin { touche: PREMIERE + 2, canal: 0, id: -1 }));
    assert_eq!(c.main.load(Relaxed), 2);
    c.p.ecrit(TENIR, 1.0);
    tourne(&mut m, 4800, Some(note(3)));
    tourne(&mut m, 4800, Some(Ev::Fin { touche: PREMIERE + 3, canal: 0, id: -1 }));
    assert_eq!(c.main.load(Relaxed), 255);
    // une note sans morceau ne casse rien
    tourne(&mut m, 480, Some(note(90)));
}
#[test]
fn suit_le_logiciel_de_musique() {
    let (c, mut m) = pret(|_| {});
    let (mut g, mut d) = (vec![0.0; 512], vec![0.0; 512]);
    c.envoie(Ev::Joue(BOUCLE));
    let mut t = 5.0;
    for k in 0..200 { m.rend(&mut g, &mut d, &[], Some(Hote { joue: true, tempo: 120.0, temps: Some(t) })); if k == 0 { c.prepare(); } t += 512.0 / 24_000.0; }
    assert_eq!(c.pret().bpm, 120.0);
    assert!((c.ici() as f64 - t.rem_euclid(16.0)).abs() < 0.03, "{} {t}", c.ici());
    m.rend(&mut g, &mut d, &[], Some(Hote { joue: false, tempo: 120.0, temps: Some(t) }));
    assert!(!c.sonne());
    // le logiciel repart : la boucle aussi, sauf si on l'avait arrêtée
    m.rend(&mut g, &mut d, &[], Some(Hote { joue: true, tempo: 120.0, temps: Some(0.0) }));
    assert_eq!(c.mode.load(Relaxed), BOUCLE);
    c.envoie(Ev::Joue(ARRET));
    for joue in [true, false, true] { m.rend(&mut g, &mut d, &[], Some(Hote { joue, tempo: 120.0, temps: Some(0.0) })); }
    assert!(!c.sonne());
}
#[test]
fn vitesse() {
    let (c, mut m) = pret(|p| { (p.style, p.bpm, p.demi) = (11, 140.0, 2); p.reecrit(); });
    let t = Instant::now();
    c.change(|p| p.bpm = 150.0);
    c.prepare();
    println!("étirer 4 mesures : {:?}", t.elapsed());
    let t = Instant::now();
    tourne(&mut m, 480_000, Some(Ev::Joue(BOUCLE)));
    println!("10 s de son : {:?}", t.elapsed());
    assert!(t.elapsed().as_secs_f32() < 3.0);
}
/// Le bouton lit `sonne` : tant qu'on entend quelque chose, un clic dessus doit arrêter, jamais lancer.
#[test]
fn le_bouton_dit_vrai() {
    let (c, mut m) = pret(|p| p.bpm = 140.0);
    for k in 0..16 {
        let mut o = tourne(&mut m, 480, Some(Ev::Coupe(k)));
        while c.sonne() { assert!(o.len() < 96_000); o = tourne(&mut m, 480, None); }
        // le morceau est fini tout seul : il ne reste que la fin de son fondu
        assert!(tourne(&mut m, 960, None)[480..].iter().all(|x| x[0].abs() < 0.02), "{k}");
    }
}
