//! La branche : tout l'instrument sur un seul rameau. On tire une feuille, elle pousse et le son change ; on plie le bois, la note change de forme.
use super::*;
use crate::son::{enveloppe, voix::bruit};
use std::f32::consts::{PI, TAU};

/// Une feuille, un réglage. En haut ce dont le son est fait, en bas comment il bouge.
pub const FEUILLES: [usize; 16] = [CORPS, SUB, CLOCHE, SOUFFLE, FRAPPE, ONDE, ESSAIM, LARGEUR, RESONANCE, BALAYAGE, DUREE, VIBRATO, GLISSE, CHALEUR, ECHO, TEMPS_ECHO];
/// Les nœuds du bois. Leur place dessine la note.
pub const NOEUDS: [usize; 4] = [ATTAQUE, DECLIN, MAINTIEN, RELACHE];
/// Ce qu'un nœud change quand on le tire.
pub fn regles(j: usize) -> &'static [usize] { [&[ATTAQUE][..], &[DECLIN, MAINTIEN], &[MAINTIEN], &[RELACHE]][j] }

/// Hauteur du bois quand la note est au plus fort, et quand elle s'est tue.
const HAUT: f32 = 345.0;
const BAS: f32 = 535.0;
/// Longueur d'une feuille à 0 % et à 100 %.
fn tailles(i: usize) -> (f32, f32) { if i < 8 { (52.0, 150.0) } else { (48.0, 124.0) } }
/// De combien de points une valeur de 1 la fait pousser.
pub fn course(i: usize) -> f32 { let (court, long) = tailles(i); long - court }

/// La feuille qui manque à celle-ci pour s'entendre.
pub fn manque(p: usize, v: impl Fn(usize) -> f32) -> Option<usize> {
    match p {
        ESSAIM | LARGEUR if v(CORPS) < 0.01 => Some(CORPS),
        DUREE if vrai(BALAYAGE, v(BALAYAGE)).abs() < 0.05 => Some(BALAYAGE),
        TEMPS_ECHO if v(ECHO) < 0.02 => Some(ECHO),
        _ => None,
    }
}

/// Une valeur tirée à la main. Celle d'un réglage à choix tombe sur un cran.
pub fn tombe(p: usize, v: f32) -> f32 { if LISTE[p].pas > 0 { valeur(p, cran(p, v)) } else { v.clamp(0.0, 1.0) } }

/// Comment la branche tient dans la fenêtre : `k` l'étire en largeur, `dy` la descend.
#[derive(Clone, Copy)]
struct Cadre { k: f32, dy: f32 }
impl Default for Cadre { fn default() -> Cadre { Cadre { k: 1.0, dy: 0.0 } } }
impl Cadre {
    /// Où sont les nœuds, pour les quatre valeurs de l'enveloppe.
    fn noeuds(self, v: [f32; 4]) -> [[f32; 2]; 4] {
        let (a, d, y) = (175.0 + 285.0 * v[0], 115.0 + 300.0 * v[1], BAS + (HAUT - BAS) * v[2]);
        [[a, HAUT], [a + d, y], [a + d + 190.0, y], [a + d + 305.0 + 310.0 * v[3], BAS]].map(|[x, y]| [x * self.k, y + self.dy])
    }
    /// Le chemin inverse : les réglages quand le nœud `j` est tiré en (x, y).
    fn plie(self, j: usize, x: f32, y: f32, v: [f32; 4]) -> Vec<(usize, f32)> {
        let (x, a, d) = (x / self.k, 175.0 + 285.0 * v[0], 115.0 + 300.0 * v[1]);
        let tient = (BAS + self.dy - y) / (BAS - HAUT);
        regles(j).iter().map(|&p| (p, match p { ATTAQUE => (x - 175.0) / 285.0, DECLIN => (x - a - 115.0) / 300.0, MAINTIEN => tient, _ => (x - a - d - 305.0) / 310.0 }.clamp(0.0, 1.0))).collect()
    }
}

/// Du bois souple : va vers sa place, la dépasse un peu, revient.
#[derive(Clone, Copy, Default)]
struct Ressort { x: f32, v: f32 }
impl Ressort {
    /// `f` : battements par seconde. `a` : amortissement, 1 pour aucun rebond.
    fn vers(&mut self, but: f32, f: f32, a: f32, dt: f32) {
        if dt > 0.2 { *self = Ressort { x: but, v: 0.0 }; return; }
        let (w, n) = (TAU * f, (dt * 400.0).ceil().max(1.0));
        for _ in 0..n as usize { self.v += (w * w * (but - self.x) - 2.0 * a * w * self.v) * dt / n; self.x += self.v * dt / n; }
    }
}

/// Le bois : une courbe qui passe par les nœuds sans jamais les dépasser. Pour chaque point : x, y, pente.
struct Bois { p: [[f32; 3]; 6], vl: f32, t: f32, vent: f32 }
impl Bois {
    fn nouveau(n: [[f32; 2]; 4], vl: f32, t: f32, vent: f32) -> Bois {
        let q = [[-90.0, n[3][1] + 90.0], n[0], n[1], n[2], n[3], [vl + 90.0, n[3][1] - 8.0]];
        let d: [f32; 5] = std::array::from_fn(|i| (q[i + 1][1] - q[i][1]) / (q[i + 1][0] - q[i][0]).max(1.0));
        let pente = |i: usize| match i { 0 => d[0] * 1.6, 5 => d[4], _ if d[i - 1] * d[i] <= 0.0 => 0.0, _ => 2.0 * d[i - 1] * d[i] / (d[i - 1] + d[i]) };
        Bois { p: std::array::from_fn(|i| [q[i][0], q[i][1], pente(i)]), vl, t, vent }
    }
    fn y(&self, x: f32) -> f32 {
        let i = (0..5).rev().find(|&i| x >= self.p[i][0]).unwrap_or(0);
        let (a, b) = (self.p[i], self.p[i + 1]);
        let l = (b[0] - a[0]).max(1.0);
        let t = ((x - a[0]) / l).clamp(0.0, 1.0);
        let (t2, t3) = (t * t, t * t * t);
        let y = (2.0 * t3 - 3.0 * t2 + 1.0) * a[1] + (t3 - 2.0 * t2 + t) * l * a[2] + (3.0 * t2 - 2.0 * t3) * b[1] + (t3 - t2) * l * b[2];
        // le bois n'est jamais tout à fait droit, et le bout bouge plus que le pied
        y + 4.0 * (x * 0.019 + 0.6).sin() + 2.2 * (x * 0.047 + 2.0).sin() + self.vent * (self.t * 0.9 + x * 0.0035).sin() * (x / self.vl).max(0.0)
    }
    fn pente(&self, x: f32) -> f32 { (self.y(x + 3.0) - self.y(x - 3.0)) / 6.0 }
    fn rayon(&self, x: f32) -> f32 { 4.4 + 14.5 * (1.0 - x / self.vl).clamp(0.0, 1.0).powf(0.8) + self.p[1..5].iter().map(|n| 3.6 * (-((x - n[0]) / 15.0).powi(2)).exp()).sum::<f32>() }
}

/// La lumière d'une note : elle court sur le bois en suivant la vraie enveloppe.
struct Bille { touche: usize, age: f32, x: f32, e: f32 }


#[derive(Default)]
pub struct Branche {
    cadre: Cadre,
    /// 0 : rien. 1 : la branche est là tout entière.
    pousse: f32,
    bois: [Ressort; 4],
    /// Le bois tiré du mauvais côté plie un peu quand même, puis revient.
    plis: [[Ressort; 2]; 4],
    longs: [Ressort; 16],
    angles: [Ressort; 16],
    dort: [f32; 16],
    /// Le mot d'un nœud, au-dessus (-1) ou au-dessous (1), et de combien celui d'une feuille s'écarte du bois.
    cotes: [f32; 4],
    ecarts: [f32; 16],
    billes: Vec<Bille>,
    /// Le coup de vent, de 1 à 0, le temps depuis qu'il s'est levé, et le chemin que l'air a fait.
    vent: f32,
    vole: Option<f32>,
    air: f32,
    hasard: u32,
    /// Pied et direction de chaque feuille, pour la souris.
    pieds: [[f32; 2]; 16],
    axes: [[f32; 2]; 16],
}

fn enveloppe_de(commun: &Commun) -> [f32; 4] { NOEUDS.map(|p| commun.p.lit(p)) }

impl Branche {
    /// Il en reste quelque chose à l'écran.
    pub fn la(&self) -> bool { self.pousse > 0.0 }
    pub fn axe(&self, i: usize) -> [f32; 2] { self.axes[i] }
    pub fn noeud(&self, j: usize, commun: &Commun) -> [f32; 2] { self.cadre.noeuds(enveloppe_de(commun))[j] }
    pub fn tire(&self, j: usize, x: f32, y: f32, commun: &Commun) -> Vec<(usize, f32)> { self.cadre.plie(j, x, y, enveloppe_de(commun)) }


    /// Le vent essaie quelque chose. Le hasard est tenu : il reste toujours une voix, et jamais un sifflement qui fait mal.
    pub fn souffle(&mut self, commun: &Commun, temps: f32) -> Vec<(usize, f32)> {
        let (lieu, tous) = (commun.p.cran(LIEU), NOEUDS.into_iter().chain(FEUILLES));
        (self.vent, self.vole) = (1.0, Some(0.0));
        self.hasard ^= temps.to_bits() | 1;
        let h = &mut self.hasard;
        for _ in 0..8 { bruit(h); }
        for a in &mut self.angles { a.v += 5.0 + 5.0 * bruit(h); }
        let mut entre = |a: f32, b: f32| a + (b - a) * (0.5 + 0.5 * bruit(h));
        let corps = if entre(0.0, 1.0) < 0.8 { entre(0.4, 1.0) } else { entre(0.0, 0.3) };
        tous.map(|p| {
            let (o, chance, ecart) = (origine(lieu, p), entre(0.0, 1.0), entre(-0.5, 0.5) + entre(-0.5, 0.5));
            let v = match p {
                ATTAQUE => if chance < 0.7 { o } else { entre(0.0, 0.66) },
                DECLIN => (o + 0.35 * ecart).max(0.25),
                MAINTIEN => if chance < 0.5 { entre(0.3, 1.0) } else { entre(0.0, 0.2) },
                RELACHE => (o + 0.3 * ecart).clamp(0.2, 0.85),
                CORPS => corps,
                CLOCHE if corps < 0.3 => entre(0.5, 0.9),
                SUB | CLOCHE => if chance < 0.5 { entre(0.0, 0.75) } else { o },
                SOUFFLE | FRAPPE => if chance < 0.35 { entre(0.1, 0.6) } else { o },
                ONDE => 0.5 + 0.6 * ecart,
                ESSAIM | TEMPS_ECHO => entre(0.0, 1.0),
                LARGEUR => entre(0.3, 1.0),
                RESONANCE => if chance < 0.4 { entre(0.0, 0.55) } else { o },
                BALAYAGE => if chance < 0.6 { 0.5 + 0.6 * ecart } else { o },
                DUREE => entre(0.2, 0.7),
                VIBRATO | CHALEUR => if chance < 0.4 { entre(0.0, 0.5) } else { o },
                GLISSE => if chance < 0.12 { entre(0.3, 0.7) } else { o },
                _ => (o + 0.35 * ecart).min(0.8),
            };
            (p, tombe(p, v))
        }).collect()
    }
}

impl Ui {
    fn noeud_chaud(&self, j: usize) -> f32 { if matches!(self.tient, Tient::Noeud { j: i, .. } if i == j) { 1.0 } else { self.chaud(Zone::Noeud(j)) } }
    fn feuille_chaude(&self, i: usize) -> f32 { if matches!(self.tient, Tient::Feuille { i: k, .. } if k == i) { 1.0 } else { self.chaud(Zone::Feuille(i)) } }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn rameau(&mut self, p: &mut Pinceau, scene: &Scene, commun: &Commun, etat: &Etat, vl: f32, vh: f32, a: f32, dt: f32) {
        let fr = etat.fr;
        let dit = |en: &'static str, f: &'static str| if fr { f } else { en };
        let ouverte = self.panneau == Panneau::Branche;
        let mut b = std::mem::take(&mut self.branche);
        b.cadre = Cadre { k: vl / 1600.0, dy: (vh - 900.0) * 0.45 };
        let (k, t, lit) = (b.cadre.k, self.temps, |i: usize| commun.p.lit(i));
        b.pousse = if ouverte { (b.pousse + dt / 1.1).min(1.0) } else { (b.pousse - dt / 0.35).max(0.0) };
        let a = a.min(b.pousse * 3.0);
        b.vent *= (-dt / 0.7).exp();
        b.vole = b.vole.map(|v| v + dt).filter(|v| *v < 4.0);
        b.air += dt * (9.0 + 700.0 * b.vent);
        let front = (1.0 - (1.0 - b.pousse).powi(3)) * (vl + 260.0);
        let tire = matches!(self.tient, Tient::Noeud { .. });
        for (r, q) in b.bois.iter_mut().zip(NOEUDS) { r.vers(lit(q), if tire { 6.0 } else { 3.2 }, if tire { 0.6 } else { 0.34 }, dt); }
        let (mut n, places) = (b.cadre.noeuds(b.bois.map(|r| r.x)), b.cadre.noeuds(enveloppe_de(commun)));
        for (j, axes) in b.plis.iter_mut().enumerate() { for (i, r) in axes.iter_mut().enumerate() {
            let loin = match self.tient { Tient::Noeud { j: q, de } if q == j => (self.souris[i] + de[i]) / p.e - places[j][i], _ => 0.0 };
            r.vers(30.0 * (loin / 90.0).tanh(), if tire { 6.0 } else { 3.2 }, if tire { 0.6 } else { 0.24 }, dt);
            n[j][i] += r.x;
        } }
        let bouge = vent(scene, t);
        let bois = Bois::nouveau(n, vl, t, 2.5 + 10.0 * scene.u[4][1] * scene.u[3][1] + 20.0 * b.vent);
        let proche = |x: f32| (0..4).min_by(|&i, &j| (n[i][0] - x).abs().total_cmp(&(n[j][0] - x).abs())).unwrap();

        // les notes courent sur le bois
        let [attaque, declin, maintien, relache, _] = enveloppe(commun.p.cran(LIEU), lit);
        b.hasard |= 1;
        for q in 0..128 {
            if !scene.tenues[q] { continue; }
            match b.billes.iter_mut().find(|l| l.touche == q) {
                Some(l) if scene.age[q] >= l.age => l.age = scene.age[q],
                Some(l) => *l = Bille { touche: q, age: 0.0, x: 0.0, e: 0.0 },
                None => {
                    b.billes.push(Bille { touche: q, age: 0.0, x: 0.0, e: 0.0 });
                    for r in &mut b.angles { r.v += 0.55 * bruit(&mut b.hasard); }
                }
            }
        }
        for l in &mut b.billes {
            if scene.tenues[l.touche] {
                let u = l.age - attaque;
                if u < 0.0 { let f = l.age / attaque; (l.x, l.e) = (n[0][0] * f, 0.2 + 0.8 * f * f); }
                else { let d = (-u / declin).exp(); l.x = n[0][0] + (n[1][0] - n[0][0]) * (1.0 - d) + (n[2][0] - n[1][0]) * (1.0 - (-u / (declin * 3.0 + 1.5)).exp()); l.e = (maintien + (1.0 - maintien) * d).max(0.12); }
            } else { let f = (-dt / relache.max(0.06)).exp(); l.x += (n[3][0] + 60.0 * k - l.x) * (1.0 - f); l.e *= f; }
        }
        b.billes.retain(|l| l.e > 0.012);
        // les notes d'un accord font une seule lumière, à peine plus forte
        let foule = |x: f32| b.billes.iter().map(|l| (-((l.x - x) / 40.0).powi(2)).exp()).sum::<f32>().max(1.0);
        let billes: Vec<[f32; 3]> = b.billes.iter().map(|l| [l.x, bois.y(l.x), l.e * foule(l.x).powf(-0.8)]).collect();
        let c = scene.note();
        let au_sort = |j: usize, k: f32| ((j as f32 * 12.9898 + k * 78.233).sin() * 43758.547).rem_euclid(1.0);

        // du pollen dans l'air ; la nuit, il luit comme les lucioles
        let (nuit, soleil) = (scene.u[4][0], scene.u[8]);
        for j in 0..38 {
            let h = |k: f32| au_sort(j, k);
            let x = (h(1.0) * (vl + 80.0) + b.air * (0.45 + 0.9 * h(2.0))).rem_euclid(vl + 80.0) - 40.0;
            let y = 40.0 + h(3.0) * (vh - 240.0) + 20.0 * (t * (0.25 + 0.4 * h(4.0)) + j as f32).sin();
            let (r, f) = (2.4 + 8.0 * h(5.0).powi(4), 0.35 + 0.65 * (0.5 + 0.5 * (t * (0.5 + h(6.0)) + j as f32 * 1.7).sin()));
            let l: [f32; 3] = std::array::from_fn(|i| soleil[i] * (1.0 - nuit) + c[i] * nuit);
            p.forme(8.0, [x, y, r, r], 0.0, [l[0], l[1], l[2], 0.60 * f * a], [0.0; 4], [0.0; 4]);
        }
        // le coup de vent emporte des feuilles, les plus proches tout près de l'objectif
        let vole = b.vole;
        let volent = |p: &mut Pinceau, devant: bool| for j in 0..26 {
            let (Some(v), h) = (vole, |k: f32| au_sort(j + 60, k)) else { return };
            let pres = h(1.0);
            let u = (v - 1.1 * h(2.0)) * (0.42 + 0.55 * pres);
            if (pres > 0.74) != devant || !(0.0..1.0).contains(&u) { continue; }
            let x = -170.0 + (vl + 340.0) * u * (0.72 + 0.28 * u);
            let y = 70.0 + (vh - 330.0) * h(3.0) - 190.0 * h(4.0) * (u * PI).sin() + 30.0 * (u * 8.0 + TAU * h(5.0)).sin();
            let tourne = TAU * h(6.0) + u * (4.0 + 9.0 * h(7.0)) * if j % 2 == 0 { 1.0 } else { -1.0 };
            p.feuille(12.0, [x, y], 30.0 + 200.0 * pres.powi(4), tourne, 0.55 + 0.45 * (u * 11.0 + j as f32).cos().abs(), a * if devant { 0.86 } else { 1.0 }, [(j % 6) as f32, 1.0, 0.55 * (u * 13.0 + j as f32).sin(), 0.9], [0.0, 0.0, 0.0, if devant { 2.6 } else { 0.9 * (1.0 - pres) }]);
        };

        // derrière, des feuilles floues : la forêt continue
        for (j, (x, y, l, an)) in [(0.03, 300.0, 330.0, 1.9), (0.22, 700.0, 380.0, 0.5), (0.47, 260.0, 300.0, 3.6), (0.70, 720.0, 420.0, -0.5), (0.93, 330.0, 360.0, 4.2), (1.0, 720.0, 400.0, -0.9)].into_iter().enumerate() {
            let j = j as f32;
            p.feuille(12.0, [x * vl, y + b.cadre.dy], l * (0.7 + 0.3 * b.pousse), an + 0.03 * (t * 0.5 + j * 1.9).sin() + 0.1 * b.vent * (t * 5.0 + j).sin(), 1.0, 0.62 * a, [j, 1.0, 0.10, 0.10], [0.0, 0.0, 0.0, 4.2]);
        }

        volent(p, false);

        // chaque feuille : où elle pousse, où elle penche
        let mut vues = [([0.0f32; 2], 0.0f32, 0.0f32, 0.0f32); 16];
        for i in 0..16 {
            let (q, haut) = (FEUILLES[i], i < 8);
            let x = (118.0 + 186.0 * (i % 8) as f32 + if haut { 0.0 } else { 93.0 }) * k;
            let (y, r) = (bois.y(x), bois.rayon(x));
            let tenue = matches!(self.tient, Tient::Feuille { i: k, .. } if k == i);
            let (court, long) = tailles(i);
            let but = if x < front - 40.0 { court + (long - court) * lit(q) } else { 0.0 };
            b.longs[i].vers(but, if tenue { 9.0 } else { 3.2 }, if tenue { 0.75 } else { 0.40 }, dt);
            let pied = [x, y + if haut { -0.5 } else { 0.5 } * r];
            // le bois part, la feuille traîne
            if dt < 0.2 { b.angles[i].v += (pied[1] - b.pieds[i][1]).clamp(-20.0, 20.0) * 0.035; }
            b.angles[i].vers(bouge(i as f32 * 1.7) * 0.0050 + b.vent * 0.35 * (t * 11.0 + i as f32 * 1.3).sin(), 1.35, 0.13, dt);
            let v = ((i as f32 * 12.9898).sin() * 43758.547).rem_euclid(1.0);
            let angle = if haut { 0.10 + 0.22 * v + b.angles[i].x } else { PI - 0.16 - 0.22 * v - b.angles[i].x } + 0.30 * bois.pente(x).atan();
            let axe = [angle.sin(), -angle.cos()];
            (b.pieds[i], b.axes[i]) = (pied, axe);
            b.dort[i] += (manque(q, lit).is_some() as u8 as f32 - b.dort[i]) * (1.0 - (-dt / 0.25).exp());
            let l = b.longs[i].x;
            let milieu = [pied[0] + axe[0] * l * 0.5, pied[1] + axe[1] * l * 0.5];
            let lueur = billes.iter().map(|l| l[2] * (-((l[0] - milieu[0]).powi(2) + (l[1] - milieu[1]).powi(2)) / 16000.0).exp()).sum::<f32>().min(1.2);
            vues[i] = (pied, l, angle, lueur);
        }
        let feuille = |ui: &Ui, p: &mut Pinceau, i: usize| {
            let (pied, l, angle, lueur) = vues[i];
            if l < 6.0 { return; }
            let v = ui.vus[FEUILLES[i]];
            let forme = [(i * 5 % 6) as f32, if i % 3 == 1 { -1.0 } else { 1.0 }, b.angles[i].x.clamp(-0.8, 0.8) * 0.8, 0.30 + 0.70 * v];
            // celles d'en haut sont devant le bois, elles y font de l'ombre
            if i < 8 { p.feuille(13.0, [pied[0] + 7.0, pied[1] + 13.0], l, angle, 0.74 + 0.26 * v, 0.42 * a, forme, [0.0, 0.0, 0.0, 3.4]); }
            p.feuille(12.0, pied, l, angle, 0.74 + 0.26 * v, a, forme, [ui.feuille_chaude(i), b.dort[i], lueur, 0.0]);
        };
        for i in 8..16 { feuille(self, p, i); }

        // le bois, en petits morceaux qui se suivent
        let e = p.e;
        let (mut x, mut chemin) = (-24.0f32, 0.0f32);
        while x < (vl + 24.0).min(front) {
            let pente = bois.pente(x);
            // au bout qui pousse, le bois finit en pointe
            let pointe = ((front - x) / 150.0).clamp(0.0, 1.0).sqrt();
            let r = bois.rayon(x) * pointe;
            let lu = billes.iter().map(|l| l[2] * (-((l[0] - x) / 58.0).powi(2)).exp()).sum::<f32>().min(1.0);
            let j = proche(x);
            let chaud = self.noeud_chaud(j) * (-((n[j][0] - x) / 90.0).powi(2)).exp();
            p.forme(11.0, [x, bois.y(x), 6.2, r + 7.0], pente.atan(), [c[0] * lu, c[1] * lu, c[2] * lu, 1.0], [r * e, chemin, e, chaud], [(bois.rayon(x + 3.0) - bois.rayon(x - 3.0)) * pointe / 6.0 / e, 0.0, 0.0, 0.0]);
            x += 6.0 / (1.0 + pente * pente).sqrt();
            chemin += 6.0;
        }
        for i in 0..8 { feuille(self, p, i); }

        for l in &billes {
            let f = l[2] * a;
            p.forme(8.0, [l[0], l[1], 92.0, 92.0], 0.0, [c[0] * 0.34, c[1] * 0.34, c[2] * 0.34, f], [0.0; 4], [0.0; 4]);
            p.forme(8.0, [l[0], l[1], 15.0, 15.0], 0.0, [0.45 + 0.6 * c[0], 0.45 + 0.6 * c[1], 0.45 + 0.6 * c[2], (f * 1.7).min(1.0)], [0.0; 4], [0.0; 4]);
        }

        // la dernière zone gagne : le bois d'abord, puis les feuilles, puis les nœuds
        if ouverte { for x in (0..vl as i32).step_by(32) { let x = x as f32; let y = bois.y(x); self.zone(Zone::Noeud(proche(x)), [x - 16.0, y - 24.0, x + 16.0, y + 24.0]); } }
        let mut bulles: Vec<([f32; 4], f32)> = Vec::new();
        for (i, &(pied, l, angle, _)) in vues.iter().enumerate() {
            if l < 6.0 { continue; }
            let (q, haut, c) = (FEUILLES[i], i < 8, self.feuille_chaude(i));
            let (sx, sy) = (angle.sin(), -angle.cos());
            let vu = (l / 60.0).min(1.0) * a;
            let g = if haut { 0.86 } else { 0.98 } * l;
            let (gx, gy) = (pied[0] + sx * g, pied[1] + sy * g);
            p.goutte(gx, gy, (12.0 + 2.5 * c) * (l / 50.0).min(1.0), c, self.tremble[q], vu);
            let (bx, by) = (pied[0] + sx * l, pied[1] + sy * l);
            // le mot s'écarte du bois, et ne sort jamais de la fenêtre
            let (mot, ty) = (if fr { LISTE[q].fr } else { LISTE[q].en }, by + if haut { -20.0 } else { 37.0 });
            let lg = largeur(Police::Texte, 21.0 * p.e, mot) / p.e * 0.5;
            let place = |d: f32| (bx + d).clamp(lg + 14.0, vl - lg - 14.0);
            let libre = |d: &f32| (0..=6).all(|j| { let x = place(*d) + (lg + 4.0) * (j as f32 / 3.0 - 1.0); (bois.y(x) - ty + 7.0).abs() > bois.rayon(x) + 17.0 });
            let ecart = (0..20).map(|j| ((j + 1) / 2) as f32 * if j % 2 == 0 { 14.0 } else { -14.0 }).find(libre).unwrap_or(0.0);
            b.ecarts[i] += (ecart - b.ecarts[i]) * (1.0 - (-dt / 0.10).exp());
            let tx = place(b.ecarts[i]);
            // une feuille courte a un mot aussi net que les autres
            let net = (l / 44.0).min(1.0) * a;
            p.halo(tx, ty - 7.0, lg + 22.0, 25.0, 0.70 * net);
            p.texte(Police::Texte, 21.0, tx, ty, Cale::Centre, voile(CLAIR, (0.97 - 0.07 * b.dort[i]) * net), mot);
            if c > 0.02 {
                let s = texte(q, lit(q), fr);
                let lv = largeur(Police::Texte, 23.0 * p.e, &s) / p.e;
                // au bord de la fenêtre, la valeur passe de l'autre côté de la goutte
                let x = if gx + 23.0 + lv > vl - 14.0 { gx - 23.0 - lv } else { gx + 23.0 };
                p.halo(x + lv * 0.5, gy, lv * 0.5 + 30.0, 30.0, 0.66 * c * vu);
                p.texte(Police::Texte, 23.0, x, gy + 8.0, Cale::Gauche, voile(VERT, c * vu), &s);
                bulles.push(([x - 6.0, gy - 14.0, x + lv + 6.0, gy + 14.0], c));
            }
            if ouverte { self.zone(Zone::Feuille(i), [pied[0].min(bx) - 34.0, pied[1].min(by) - if haut { 38.0 } else { -8.0 }, pied[0].max(bx) + 34.0, pied[1].max(by) + if haut { -8.0 } else { 44.0 }]); }
        }
        for j in 0..4 {
            let x = n[j][0];
            let vu = ((front - x) / 120.0).clamp(0.0, 1.0) * a;
            let (y, c, q) = (bois.y(x), self.noeud_chaud(j), NOEUDS[j]);
            // le mot se met du côté où il y a le plus de place
            let loin = |d: f32| { let u = (x / k - d) / 186.0; (u - u.round()).abs() };
            b.cotes[j] += (if loin(118.0) > loin(211.0) { -1.0 } else { 1.0 } - b.cotes[j]) * (1.0 - (-dt / 0.12).exp());
            let (haut, net) = (b.cotes[j] < 0.0, b.cotes[j].abs().powi(2));
            p.goutte(x, y, 15.0 + 3.0 * c, c, self.tremble[q].max(if j == 1 { self.tremble[MAINTIEN] } else { 0.0 }), vu);
            // et il s'écarte un peu de la feuille la plus proche
            let d = if haut { 118.0 } else { 211.0 };
            let entre = ((((x / k - d) / 186.0).floor() + 0.5) * 186.0 + d) * k;
            let (tx, ty) = (x + (entre - x).clamp(-26.0, 26.0), y + if haut { -34.0 } else { 52.0 });
            let mot = if fr { LISTE[q].fr } else { LISTE[q].en };
            // et laisse la place à la valeur qu'on regarde
            let lg = largeur(Police::Texte, 21.0 * p.e, mot) / p.e * 0.5;
            let net = net * (1.0 - bulles.iter().filter(|(r, _)| r[0] < tx + lg && r[2] > tx - lg && r[1] < ty + 6.0 && r[3] > ty - 18.0).map(|b| b.1).fold(0.0, f32::max));
            p.halo(tx, ty - 7.0, 62.0, 24.0, 0.50 * net * vu);
            p.texte(Police::Texte, 21.0, tx, ty, Cale::Centre, voile(VERT, net * vu), mot);
            if c > 0.02 {
                let s = regles(j).iter().map(|&q| texte(q, lit(q), fr)).collect::<Vec<_>>().join(", ");
                let ty = ty + if haut { -27.0 } else { 27.0 };
                p.halo(tx, ty - 7.0, 86.0, 28.0, 0.66 * c * net * vu);
                p.texte(Police::Texte, 23.0, tx, ty, Cale::Centre, voile(CLAIR, c * net * vu), &s);
            }
            if ouverte { self.zone(Zone::Noeud(j), [x - 30.0, y - 30.0, x + 30.0, y + 30.0]); }
        }
        volent(p, true);

        // en haut : le lieu, et ce qu'on peut faire
        let ici = commun.p.cran(LIEU);
        let lg = p.texte(Police::Titre, 66.0, MARGE - 3.0, 92.0, Cale::Gauche, voile(CLAIR, a), &texte(LIEU, valeur(LIEU, ici), fr));
        self.branche = b;
        self.nom_du_son(p, commun, ici, 122.0, a, ouverte);
        if ouverte { self.zone(Zone::Lieu(ici), [MARGE - 12.0, 38.0, MARGE + lg + 10.0, 97.0]); }
        let mut boutons = vec![(Zone::Ferme, dit("Back to the forest", "Retour à la forêt"), 0), (Zone::Fait(Fait::Ecoute), if etat.joue { "Stop" } else { dit("Listen", "Écouter") }, 1), (Zone::Vent, dit("Gust of wind", "Coup de vent"), 0)];
        self.fin_de_barre(&mut boutons, self.son_ici(commun).1);
        self.barre(p, etat, boutons, vl, a);
    }
}

/// Attraper une feuille par le pied ne la change pas. La tirer, si.
#[test]
fn feuille_attrapee() {
    let (c, ..) = Commun::nouveau(48_000.0);
    let mut ui = Ui::nouvelle();
    c.p.ecrit(CLOCHE, 0.9);
    ui.zones.push((Zone::Feuille(2), [0.0, 0.0, 200.0, 200.0]));
    ui.branche.axes[2] = [0.0, -1.0];
    assert_eq!(ui.souris(100.0, 190.0, Souris::Appuie { double: false }, &c), [Fait::Debut(CLOCHE)]);
    assert!(matches!(ui.souris(100.0, 190.0 + course(2) * 0.5, Souris::Bouge, &c)[..], [Fait::Valeur(CLOCHE, v)] if (v - 0.4).abs() < 1e-5));
}

/// Un nœud tiré tombe bien sous la souris, et le bois ne revient jamais en arrière.
#[test]
fn plie_le_bois() {
    for c in [Cadre { k: 1.0, dy: 0.0 }, Cadre { k: 1.3, dy: 40.0 }] {
        for v in [[0.0; 4], [1.0; 4], [0.2, 0.7, 0.4, 0.9], [0.9, 0.1, 0.0, 0.3]] {
            let n = c.noeuds(v);
            assert!(n.windows(2).all(|w| w[1][0] > w[0][0]) && n[3][0] < 1600.0 * c.k);
            for (j, q) in n.iter().enumerate() {
                for (p, x) in c.plie(j, q[0], q[1], v) { assert!((x - v[p - ATTAQUE]).abs() < 1e-4, "nœud {j}, {p} : {x}"); }
            }
            let b = Bois::nouveau(n, 1600.0 * c.k, 0.0, 0.0);
            for i in 0..=1600 { let y = b.y(i as f32 * c.k) - c.dy; assert!((HAUT - 8.0..=BAS + 100.0).contains(&y), "{y}"); }
        }
    }
}
