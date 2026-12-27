"""Prépare la branche : six vraies feuilles redressées, leur relief, et une écorce moussue.
python outils/feuilles.py <dossier>      (il contient LeafSet014 et Bark016, en JPG, de https://ambientcg.com, CC0)
assets/branche/feuilles.jpg : 3 x 2 feuilles, pied en bas au milieu, pointe en haut au milieu
assets/branche/relief.jpg   : même plan, rouge et vert = pente, bleu = découpe
assets/branche/ecorce.jpg   : les fibres vont de gauche à droite, l'image se répète dans ce sens"""
import os, sys
import numpy as np
from PIL import Image, ImageFilter

ici = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'assets', 'branche')
d = sys.argv[1]
L, H, K = 320, 512, 2
f = lambda n: Image.open(os.path.join(d, 'LeafSet014', f'LeafSet014_2K-JPG_{n}.jpg'))
couleur, pente, decoupe = f('Color').convert('RGB'), f('NormalDX').convert('RGB'), f('Opacity').convert('L')
masque = np.asarray(decoupe) > 127

def lisse(im, plein):
    """Les bords de la photo sont un peu blancs : on y fait déborder le vert de l'intérieur."""
    a = np.asarray(im).astype(float)
    dedans = np.asarray(Image.fromarray((plein * 255).astype('uint8')).filter(ImageFilter.MinFilter(7))) > 127
    o, reste = a * dedans[..., None], dedans.astype(float)
    # de plus en plus loin du bord, une moyenne de plus en plus large
    for r in (2, 5, 12):
        g = lambda v: np.asarray(Image.fromarray(np.clip(v, 0, 255).astype('uint8')).filter(ImageFilter.GaussianBlur(r))).astype(float)
        pf, flou = g(reste * 255), g(o)
        trou = (reste < 0.5) & (pf > 12)
        o[trou] = np.clip(flou[trou] / pf[trou][:, None] * 255, 0, 255)
        reste[trou] = 1
    o[reste < 0.5] = (140, 172, 78)
    return Image.fromarray(o.astype('uint8'))

couleur = lisse(couleur, masque)
C, N = Image.new('RGB', (L * 3, H * 2), (120, 160, 60)), Image.new('RGB', (L * 3, H * 2), (128, 128, 0))
for k, (x0, y0, x1, y1) in enumerate([(100, 40, 560, 1040), (780, 40, 1290, 1040), (1470, 40, 1940, 1040), (110, 1066, 630, 1990), (815, 1066, 1315, 1990), (1466, 1066, 1925, 1990)]):
    yy, xx = np.nonzero(masque[y0:y1, x0:x1])
    tete, pied = np.array([xx[yy < yy.min() + 6].mean(), yy.min()]), np.array([xx[yy > yy.max() - 6].mean(), yy.max()])
    axe = pied - tete
    s = np.hypot(*axe) / (H - 22) / K                       # pixels de la photo par pixel de la case
    c, si = axe[1] / np.hypot(*axe), axe[0] / np.hypot(*axe)   # vers le bas = le pied
    ox, oy = L * K / 2, 11 * K
    m = (c * s, si * s, x0 + tete[0] - (c * ox + si * oy) * s, -si * s, c * s, y0 + tete[1] - (-si * ox + c * oy) * s)
    coupe = lambda im: im.transform((L * K, H * K), Image.AFFINE, m, Image.BICUBIC).resize((L, H), Image.LANCZOS)
    seule = np.zeros_like(masque); seule[y0:y1, x0:x1] = True
    a = coupe(Image.fromarray((np.asarray(decoupe) * seule).astype('uint8')))
    n = np.asarray(coupe(pente)).astype(float) / 127.5 - 1
    n = np.stack([n[..., 0] * c - n[..., 1] * si, n[..., 0] * si + n[..., 1] * c], -1)
    o = (k % 3 * L, k // 3 * H)
    C.paste(coupe(couleur), o)
    N.paste(Image.fromarray(np.dstack([np.clip(n * 127.5 + 127.5, 0, 255), np.asarray(a)]).astype('uint8')), o)
os.makedirs(ici, exist_ok=True)
C.save(os.path.join(ici, 'feuilles.jpg'), quality=88, subsampling=0)
N.save(os.path.join(ici, 'relief.jpg'), quality=88, subsampling=0)
e = Image.open(os.path.join(d, 'Bark016', 'Bark016_1K-JPG_Color.jpg')).convert('RGB').transpose(Image.ROTATE_90)
e.crop((0, 0, 1024, 512)).save(os.path.join(ici, 'ecorce.jpg'), quality=88, subsampling=0)
for n in ('feuilles', 'relief', 'ecorce'): print(n, os.path.getsize(os.path.join(ici, n + '.jpg')) // 1024, 'Ko')
