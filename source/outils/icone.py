"""Dessine l'icône : une goutte de rosée sur un brin d'herbe, avec la clairière à l'envers dedans.

Usage : python outils/icone.py [dossier d'aperçu]
Écrit assets/icone.ico (Windows, fond transparent) et assets/icone.icns (Mac, carré arrondi).
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter
from scipy.ndimage import map_coordinates
from scipy.spatial import cKDTree

A = Path(__file__).resolve().parent.parent / 'assets'
N = 1536
PHOTO = Image.open(A / 'lieux/clearing.jpg').convert('RGB').resize((1200, 900), Image.LANCZOS)
FORET = (np.asarray(PHOTO) / 255.0) ** 2.2
Y, X = (np.mgrid[0:N, 0:N] + 0.5) / N


def pente(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def foret(u, v):
    """Lit la photo, adoucie entre les pixels."""
    h, l = FORET.shape[:2]
    x, y = np.clip(u, 0, 1) * (l - 1.001), np.clip(v, 0, 1) * (h - 1.001)
    i, j = x.astype(int), y.astype(int)
    fx, fy = (x - i)[..., None], (y - j)[..., None]
    return (FORET[j, i] * (1 - fx) + FORET[j, i + 1] * fx) * (1 - fy) + (FORET[j + 1, i] * (1 - fx) + FORET[j + 1, i + 1] * fx) * fy


def brin(im, points, large, gouttes, pied):
    """Un brin d'herbe le long d'une courbe, avec l'ombre et l'éclat des gouttes posées dessus. pied : longueur de la pointe du bas."""
    t = np.linspace(0, 1, 900)[:, None]
    p0, p1, p2 = map(np.array, points)
    c = (1 - t) ** 2 * p0 + 2 * t * (1 - t) * p1 + t ** 2 * p2
    d = 2 * (1 - t) * (p1 - p0) + 2 * t * (p2 - p1)
    n = np.stack([-d[:, 1], d[:, 0]], 1) / np.linalg.norm(d, axis=1, keepdims=True)
    q = np.stack([X.ravel(), Y.ravel()], 1)
    dist, k = cKDTree(c).query(q, workers=-1)
    s = k / (len(t) - 1)
    w = large * (1 - s ** 2.6) * np.sin(np.clip(s / pied, 0, 1) * np.pi / 2) ** 0.75 + 0.0008 if pied else large * (1 - s ** 2.6) + 0.0008
    e = np.einsum('ij,ij->i', q - c[k], n[k]) / w
    a = np.clip((1 - np.abs(e)) * w * N + 0.5, 0, 1) * (np.abs(dist / w) < 1.4)
    jour = 0.45 + 0.75 * s
    col = np.array([0.030, 0.150, 0.012]) + np.array([0.33, 0.62, 0.035]) * (jour * (0.62 - 0.38 * e))[:, None]
    col *= (1 + 0.10 * np.sin(e * 27) - 0.42 * np.exp(-(e / 0.075) ** 2) + 0.35 * np.exp(-((e + 0.17) / 0.09) ** 2))[:, None]
    for (cx, cy), r in gouttes:
        g = np.hypot(q[:, 0] - cx - 0.05 * r, q[:, 1] - cy - 0.16 * r) / r
        col *= (1 - 0.72 * (1 - pente(0.85, 1.35, g)))[:, None]
        k2 = np.exp(-(((q[:, 0] - cx - 0.62 * r) ** 2 + (q[:, 1] - cy - 0.98 * r) ** 2) / (0.30 * r) ** 2))
        col += np.array([0.75, 0.95, 0.25]) * (k2 * 0.9)[:, None]
    col, a = col.reshape(N, N, 3), a.reshape(N, N, 1)
    im[..., :3] = im[..., :3] * (1 - a) + col * a
    im[..., 3:] = im[..., 3:] * (1 - a) + a


def goutte(im, centre, r):
    """Une vraie boule d'eau : chaque rayon se plie en entrant puis en sortant (indice 1,33)."""
    a, b = (X - centre[0]) / r, (Y - centre[1]) / r
    b = b * (1 + 0.07 * b)
    l = np.hypot(a, b)
    z = np.sqrt(np.clip(1 - l * l, 0, 1))
    n = np.stack([a, b, z], -1)
    sin1 = np.clip(l, 0, 1) / 1.333
    dev = 2 * (np.arcsin(np.clip(l, 0, 1)) - np.arcsin(sin1))
    dx, dy = -a / np.maximum(l, 1e-6) * dev, -b / np.maximum(l, 1e-6) * dev
    c = foret(0.55 + dx * 0.40, 0.44 + dy * 0.52)
    clair = pente(0.35, 1.0, c.mean(-1))[..., None]
    c = c * (np.array([0.95, 1.25, 0.42]) * (1 - clair) + np.array([0.98, 0.90, 0.34]) * clair) * 1.05
    c += np.array([1.0, 0.86, 0.30]) * (np.exp(-((a - 0.06) ** 2 + (b - 0.12) ** 2) * 9) * 0.8)[..., None]
    c *= (1 - 0.80 * pente(0.70, 1.0, l) * (0.62 - 0.38 * b))[..., None]
    croissant = np.exp(-((l - 0.80) / 0.10) ** 2) * pente(0.05, 0.95, (a * 0.45 + b * 0.89))
    c += np.array([0.95, 1.0, 0.45]) * (croissant * 0.85)[..., None]
    fresnel = 0.02 + 0.98 * (1 - z) ** 5
    ciel = pente(-0.3, 0.9, -2 * z * n[..., 1]) + 0.15
    c += np.array([0.80, 0.95, 1.0]) * (fresnel * ciel * 0.9)[..., None]
    for ex, ey, tx, ty, f in ((-0.36, -0.47, 0.25, 0.135, 1.0), (-0.62, -0.10, 0.045, 0.085, 0.55)):
        u, v = (a - ex) * 0.80 + (b - ey) * -0.60, (a - ex) * 0.60 + (b - ey) * 0.80
        c += ((1 - pente(0.55, 1.0, np.hypot(u / tx, v / ty))) * f * 1.5)[..., None]
    al = np.clip((1 - l) * r * N + 0.5, 0, 1)[..., None]
    im[..., :3] = im[..., :3] * (1 - al) + c * al
    im[..., 3:] = im[..., 3:] * (1 - al) + al


def fini(im):
    c = im[..., :3] / np.maximum(im[..., 3:], 1e-6)
    c = (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14)
    return Image.fromarray((np.dstack([np.clip(c, 0, 1) ** (1 / 2.2), im[..., 3]]) * 255 + 0.5).astype(np.uint8), 'RGBA')


def dessine(genre):
    """grand : le cadrage normal. petit : la goutte prend presque tout, pour les toutes petites tailles. mac : le brin traverse le carré."""
    im = np.zeros((N, N, 4))
    g = [((0.475, 0.530), 0.330), ((0.822, 0.190), 0.070)]
    if genre == 'grand':
        brin(im, ((0.035, 0.985), (0.34, 0.42), (0.995, 0.03)), 0.105, g, 0.34)
    elif genre == 'petit':
        g = [((0.49, 0.515), 0.420)]
        brin(im, ((0.0, 0.99), (0.36, 0.40), (1.0, 0.0)), 0.125, g, 0.24)
    else:
        brin(im, ((0.02, 1.10), (0.36, 0.40), (1.06, 0.0)), 0.105, g, 0)
    for c, r in g:
        goutte(im, c, r)
    return im


def fond_mac(im):
    """Le carré arrondi du Mac : 824 sur 1024, la forêt floue derrière."""
    p = PHOTO.crop((330, 60, 1070, 800)).resize((N, N), Image.LANCZOS).filter(ImageFilter.GaussianBlur(N / 26))
    f = (np.asarray(p) / 255.0) ** 2.2 * np.array([0.62, 0.80, 0.42])
    f *= (0.34 + 0.75 * np.exp(-((X - 0.62) ** 2 + (Y - 0.30) ** 2) * 5.0))[..., None]
    x = np.maximum(np.abs(X - 0.5) - 0.4023 + 0.181, 0) ** 2.4 + np.maximum(np.abs(Y - 0.5) - 0.4023 + 0.181, 0) ** 2.4
    bord = np.clip((0.181 - x ** (1 / 2.4)) * N + 0.5, 0, 1)[..., None]
    k = 824 / 1024
    d = np.dstack([map_coordinates(im[..., i], [((Y - 0.5) / k + 0.5) * N - 0.5, ((X - 0.5) / k + 0.5) * N - 0.5], order=1) for i in range(4)])
    c = f * (1 - d[..., 3:]) + d[..., :3]
    return np.dstack([c * bord, bord])


if __name__ == '__main__':
    G, P, M = fini(dessine('grand')), fini(dessine('petit')), fini(fond_mac(dessine('mac')))

    def taille(im, t):
        r = im.resize((t, t), Image.LANCZOS)
        return r.filter(ImageFilter.UnsharpMask(0.6, 70, 0)) if t <= 48 else r

    tailles = [256, 128, 64, 48, 40, 32, 24, 20, 16]
    ims = [taille(G if t > 40 else P, t) for t in tailles]
    ims[0].save(A / 'icone.ico', sizes=[(t, t) for t in tailles], append_images=ims[1:])
    M.resize((1024, 1024), Image.LANCZOS).save(A / 'icone.icns', append_images=[taille(M, t) for t in (512, 256, 128, 64, 32, 16)])
    if len(sys.argv) > 1:
        o = Image.new('RGB', (1720, 860), (243, 243, 243))
        o.paste((32, 32, 32), (860, 0, 1720, 860))
        for x0 in (0, 860):
            o.paste(G.resize((512, 512), Image.LANCZOS), (x0 + 10, 10), G.resize((512, 512), Image.LANCZOS))
            m = M.resize((320, 320), Image.LANCZOS); o.paste(m, (x0 + 530, 20), m)
            x = x0 + 20
            for i in ims[1:]:
                o.paste(i, (x, 560), i); x += i.width + 18
            x = x0 + 20
            for i in ims[3:]:
                j = i.resize((i.width * 4, i.height * 4), Image.NEAREST); o.paste(j, (x, 700), j); x += j.width + 8
        o.save(Path(sys.argv[1]) / 'icone.png')
