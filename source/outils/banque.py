"""Fabrique assets/foret.bin : de vrais sons de nature, nettoyés, bouclés, accordés et compressés (IMA ADPCM 4 bits, 32 kHz).

Usage : python banque.py <dossier_nps> <pluie_cc0.wav> <gouttes.ogg> <foret.bin> [dossier_ecoute]

Sources :
  National Park Service (domaine public) : https://www.nps.gov/romo/learn/photosmultimedia/soundlibrary.htm
                                           https://www.nps.gov/yell/learn/photosmultimedia/soundlibrary.htm
                                           https://www.nps.gov/subjects/sound/gallery.htm
  Pluie (CC0) : https://commons.wikimedia.org/wiki/File:Light_Rain_Distant_Thunder_July_5th_2016.wav
  Gouttes d'un suikinkutsu de Kyoto (domaine public) : https://commons.wikimedia.org/wiki/File:Suikinkutsu-LS100112.ogg
"""
import sys, glob, os, struct, numpy as np, soundfile as sf
from scipy.signal import butter, sosfiltfilt, resample_poly, stft, istft, spectrogram
from math import gcd

NPS, PLUIE, SUIKIN, SORTIE = sys.argv[1:5]
ECOUTE = sys.argv[5] if len(sys.argv) > 5 else None
SR = 32000

# nom, motif, passages (début, fin) par canal, coupe-bas, fondu de boucle, débruitage
BOUCLES = [
    ("vent", "*WindInTrees*", [(94, 121)], 110, 4.0, 0),
    ("ruisseau", "*StreamAmbientROMO*", [(150, 170)], 160, 2.0, 0),
    ("pluie", PLUIE, [(40, 60)], 200, 2.0, 0),
    # le chœur du matin est en mono : deux passages différents, un par oreille
    ("matin", "*YELLDawnChorus*", [(2, 27), (32, 57)], 1700, 3.0, .6),
    ("grillons", "*nri-Cricket*", [(7, 21.5)], 3000, 1.5, .8),
]
# genre 1 : jour, 2 : nuit, 3 : au bord de l'eau
PHRASES = [
    ("*HETHROMO672017Bierstadt*", 1, 1500, 10000, [(5.85, 6.77), (9.11, 10.07), (13.47, 14.69), (17.62, 18.41), (21.33, 22.31), (26.02, 27.2), (33.82, 34.94)]),
    ("subjects_hermit-thrush__nri*", 1, 1500, 10000, [(1.19, 2.75), (4.94, 6.6)]),
    ("*WCSPROMO6222015*", 1, 2200, 11000, [(2.32, 3.89), (24.89, 26.89)]),
    ("*WCSPROMO5302017*", 1, 2200, 11000, [(53.39, 55.46), (32.77, 34.68)]),
    ("*WCSPROMO5292017*", 1, 2200, 11000, [(40.91, 42.85)]),
    ("*BHGR2*", 1, 1200, 10000, [(3.24, 6.33), (22.98, 25.8), (72.12, 74.14)]),
    ("*WEME*", 1, 1300, 8000, [(2.14, 3.52), (21.16, 22.55)]),
    ("*SWTH*", 1, 1500, 9000, [(18.62, 18.94), (45.81, 46.83), (53.79, 54.9)]),
    ("*Poorwill*", 2, 900, 7000, [(1.05, 1.61), (4.16, 4.71)]),
    ("*SpottedOwl*", 2, 300, 2400, [(.35, 4.85)]),
    ("*COLO*", 3, 500, 4000, [(102.6, 104.71), (109.42, 113.45), (120.57, 123.13)]),
]

# genre 4 : gouttes d'eau qui tintent dans une jarre enterrée, une par une
GOUTTES = [(4.755, 5.33), (8.335, 9.0), (11.935, 12.7), (15.615, 16.45), (21.265, 22.05), (24.775, 25.4), (26.895, 27.6), (2.565, 2.8), (6.525, 6.72), (12.765, 13.4), (14.015, 14.4), (16.495, 17.2), (22.115, 22.7), (23.005, 23.9), (9.035, 9.9)]

def lit(motif, a, b):
    f = motif if os.path.isfile(motif) else sorted(glob.glob(os.path.join(NPS, motif)))[0]
    i = sf.info(f); x, sr = sf.read(f, start=int(a * i.samplerate), stop=int(b * i.samplerate), always_2d=True)
    g = gcd(SR, sr)
    return np.stack([resample_poly(c, SR // g, sr // g) for c in x.T])

def filtre(x, lo, hi):
    return sosfiltfilt(butter(4, [lo, min(hi, SR * .47)], "band", fs=SR, output="sos"), x)

def debruite(x, force, bruit=None):
    """Soustraction spectrale douce : le bruit de fond est le niveau des moments calmes, fréquence par fréquence."""
    if not force: return x
    n = 1024; _, _, X = stft(x, SR, nperseg=n, noverlap=n * 3 // 4)
    m = np.abs(X); b = (np.percentile(m, 20, axis=1) if bruit is None else bruit)[:, None] * 2.2
    g = np.clip(1 - (b / (m + 1e-9)) ** 2, 0, 1); k = np.ones(5) / 5
    g = np.apply_along_axis(lambda v: np.convolve(v, k, "same"), 1, g)
    return istft(X * (1 - force + force * g), SR, nperseg=n, noverlap=n * 3 // 4)[1][: len(x)]

def note(x):
    """Hauteur du premier sifflement : c'est elle qu'on accorde à l'accord joué."""
    f, t, s = spectrogram(x, SR, nperseg=1024, noverlap=896, nfft=4096)
    p, e = f[s.argmax(0)], s.max(0); ok = np.flatnonzero(e > e.max() * .02); i = j = ok[0]
    while j + 1 < len(p) and e[j + 1] > e.max() * .01 and abs(np.log2(p[j + 1] / p[j])) < .06: j += 1
    if t[j] - t[i] < .05: i, j = ok[0], ok[-1]
    return float(np.exp(np.average(np.log(p[i:j + 1]), weights=e[i:j + 1])))

PAS = [7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767]
DX = [-1, -1, -1, -1, 2, 4, 6, 8]

def adpcm(x):
    v = np.clip(np.round(x * 32767), -32768, 32767).astype(int).tolist(); p = k = 0; o = bytearray(); bas = None
    for s in v:
        d = s - p; c = 8 if d < 0 else 0; d = abs(d); q = PAS[k]; r = q >> 3
        if d >= q: c |= 4; d -= q; r += q
        if d >= q >> 1: c |= 2; d -= q >> 1; r += q >> 1
        if d >= q >> 2: c |= 1; r += q >> 2
        p = max(-32768, min(32767, p - r if c & 8 else p + r)); k = max(0, min(88, k + DX[c & 7]))
        if bas is None: bas = c
        else: o.append(bas | c << 4); bas = None
    if bas is not None: o.append(bas)
    return bytes(o)

entrees = []
for nom, motif, passages, lo, fondu, force in BOUCLES:
    c = np.concatenate([lit(motif, a, b)[:2 if len(passages) == 1 else 1] for a, b in passages])
    if len(c) == 1: c = np.repeat(c, 2, 0)
    c = np.stack([debruite(filtre(v, lo, 15000), force) for v in c])
    n = int(fondu * SR); L = c.shape[1] - n; w = np.linspace(0, 1, n)
    # la fin se fond dans le début : la boucle ne s'entend pas
    y = c[:, :L].copy(); y[:, :n] = c[:, :n] * np.sqrt(w) + c[:, L:] * np.sqrt(1 - w)
    y *= .1 / np.sqrt((y ** 2).mean()); y = np.tanh(y * 1.2) / 1.2
    entrees.append((nom, 0, 0.0, y))
for motif, genre, lo, hi, l in PHRASES:
    tout = filtre(lit(motif, 0, 200)[0], lo, hi); _, _, X = stft(tout, SR, nperseg=1024, noverlap=768); bruit = np.percentile(np.abs(X), 20, axis=1)
    for a, b in l:
        x = debruite(tout[int(a * SR):int(b * SR)], .93, bruit); n = int(.012 * SR); m = int(.05 * SR)
        x[:n] *= np.linspace(0, 1, n); x[-m:] *= np.linspace(1, 0, m) ** 2
        e = np.sqrt(np.convolve(x ** 2, np.ones(SR // 5) / (SR // 5), "same")).max(); x *= min(.22 / e, .92 / np.abs(x).max())
        entrees.append((f"{os.path.basename(motif).strip('*')[:10]}_{a:g}", genre, note(x), x[None]))
tout = filtre(lit(SUIKIN, 0, 28)[0], 600, 10000); _, _, X = stft(tout, SR, nperseg=1024, noverlap=768); bruit = np.percentile(np.abs(X), 20, axis=1)
for a, b in GOUTTES:
    x = debruite(tout[int(a * SR):int(b * SR)], .9, bruit); n = int(.001 * SR); m = len(x) // 3
    x[:n] *= np.linspace(0, 1, n); x[-m:] *= np.linspace(1, 0, m) ** 2
    s = np.abs(np.fft.rfft(x[int(.02 * SR):] * np.hanning(len(x) - int(.02 * SR)), 1 << 17)); f = np.fft.rfftfreq(1 << 17, 1 / SR); s[(f < 700) | (f > 5000)] = 0
    entrees.append((f"goutte_{a:g}", 4, float(f[s.argmax()]), .7 * x[None] / np.abs(x).max()))
tete, corps = b"", b""
for nom, genre, f0, x in entrees:
    d = b"".join(adpcm(c) for c in x)
    tete += struct.pack("<BBIfI", genre, len(x), x.shape[1], f0, len(corps)); corps += d
    print(f"{nom:20} genre {genre} {len(x)}c {x.shape[1] / SR:5.1f} s  {f0:6.0f} Hz  {len(d) / 1000:6.0f} ko")
    if ECOUTE: os.makedirs(ECOUTE, exist_ok=True); sf.write(os.path.join(ECOUTE, nom + ".wav"), x.T, SR)
open(SORTIE, "wb").write(b"FORET1" + struct.pack("<H", len(entrees)) + tete + corps)
print(f"{os.path.getsize(SORTIE) / 1e6:.2f} Mo")
