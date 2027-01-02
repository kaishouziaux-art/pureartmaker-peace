//! La transformée de Fourier rapide, et les nombres complexes dont elle a besoin.
use std::f32::consts::PI;
use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Default, Debug)]
pub struct C { pub re: f32, pub im: f32 }
impl C {
    pub fn angle(a: f32) -> C { C { re: a.cos(), im: a.sin() } }
    pub fn conj(self) -> C { C { re: self.re, im: -self.im } }
    pub fn carre(self) -> f32 { self.re * self.re + self.im * self.im }
    pub fn fois(self, k: f32) -> C { C { re: self.re * k, im: self.im * k } }
    pub fn arg(self) -> f32 { self.im.atan2(self.re) }
    /// Longueur un ; un nombre nul ne tourne rien.
    pub fn unite(self) -> C { let n = self.carre().sqrt(); if n > 1e-20 { self.fois(1.0 / n) } else { C { re: 1.0, im: 0.0 } } }
}
impl Add for C { type Output = C; fn add(self, o: C) -> C { C { re: self.re + o.re, im: self.im + o.im } } }
impl Sub for C { type Output = C; fn sub(self, o: C) -> C { C { re: self.re - o.re, im: self.im - o.im } } }
impl Mul for C { type Output = C; fn mul(self, o: C) -> C { C { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re } } }

pub struct Fft { pub n: usize, tours: Vec<C>, place: Vec<u32> }
impl Fft {
    /// `n` : une puissance de deux.
    pub fn nouvelle(n: usize) -> Fft {
        let bits = n.trailing_zeros();
        // un étage après l'autre, pour lire les tours à la suite
        let mut tours = Vec::with_capacity(n);
        let mut m = 2;
        while m <= n { for k in 0..m / 2 { tours.push(C::angle(-2.0 * PI * k as f32 / m as f32)); } m *= 2; }
        Fft { n, tours, place: (0..n as u32).map(|k| k.reverse_bits() >> (32 - bits)).collect() }
    }
    pub fn va(&self, x: &mut [C]) {
        let x = &mut x[..self.n];
        for (k, &p) in self.place.iter().enumerate() { if k < p as usize { x.swap(k, p as usize); } }
        let (mut m, mut t) = (1, 0);
        while m < self.n {
            let tours = &self.tours[t..t + m];
            for b in x.chunks_exact_mut(2 * m) {
                let (h, l) = b.split_at_mut(m);
                for ((h, l), w) in h.iter_mut().zip(l).zip(tours) { let v = *l * *w; (*h, *l) = (*h + v, *h - v); }
            }
            t += m;
            m *= 2;
        }
    }
    /// Le retour, à une échelle près : `n` fois trop grand.
    pub fn revient(&self, x: &mut [C]) { for v in x.iter_mut() { v.im = -v.im; } self.va(x); for v in x.iter_mut() { v.im = -v.im; } }
}

#[test]
fn aller_retour() {
    let f = Fft::nouvelle(1024);
    let x: Vec<C> = (0..1024).map(|k| C { re: (k as f32 * 0.37).sin(), im: (k as f32 * 1.1).cos() }).collect();
    let mut y = x.clone();
    f.va(&mut y);
    f.revient(&mut y);
    assert!(x.iter().zip(&y).all(|(a, b)| (a.re - b.re / 1024.0).abs() < 1e-5 && (a.im - b.im / 1024.0).abs() < 1e-5));
}
