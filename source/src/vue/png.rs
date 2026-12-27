//! Écrit une image PNG sans la compresser : assez pour les captures.

fn crc(d: &[u8], mut c: u32) -> u32 {
    for &b in d { c ^= b as u32; for _ in 0..8 { c = if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 }; } }
    c
}

pub fn png(l: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut brut = Vec::with_capacity((l * h * 3 + h) as usize);
    for r in rgba.chunks_exact(l as usize * 4) { brut.push(0); for p in r.chunks_exact(4) { brut.extend(&p[..3]); } }
    let mut z = vec![0x78, 1];
    let n = brut.len().div_ceil(65535);
    for (i, b) in brut.chunks(65535).enumerate() {
        z.push((i + 1 == n) as u8);
        z.extend((b.len() as u16).to_le_bytes());
        z.extend((!(b.len() as u16)).to_le_bytes());
        z.extend(b);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for c in brut.chunks(5552) { for v in c { a += *v as u32; b += a; } a %= 65521; b %= 65521; }
    z.extend((b << 16 | a).to_be_bytes());
    let mut o = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut bloc = |nom: &[u8; 4], d: &[u8]| {
        o.extend((d.len() as u32).to_be_bytes());
        o.extend(nom);
        o.extend(d);
        o.extend((!crc(d, crc(nom, !0))).to_be_bytes());
    };
    bloc(b"IHDR", &[&l.to_be_bytes()[..], &h.to_be_bytes()[..], &[8, 2, 0, 0, 0]].concat());
    bloc(b"IDAT", &z);
    bloc(b"IEND", &[]);
    o
}
