//! Petits outils du son : du bruit, et un filtre.
pub fn bruit(h: &mut u32) -> f32 { *h ^= *h << 13; *h ^= *h >> 17; *h ^= *h << 5; *h as i32 as f32 * (1.0 / 2_147_483_648.0) }
/// Un tirage de 0 à 1.
pub fn hasard(h: &mut u32) -> f32 { bruit(h) * 0.5 + 0.5 }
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
