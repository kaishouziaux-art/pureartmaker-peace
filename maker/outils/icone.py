"""Fait l'icône à partir d'une grande image de l'app (outils/apercu.sh base grand.png 6400 3600) : une feuille, sa goutte, l'eau autour.
Usage : python outils/icone.py grand.png [x y moitié, en pixels de 1600 x 900]"""
import sys
from PIL import Image, ImageDraw, ImageFilter
im = Image.open(sys.argv[1]).convert('RGB'); k = im.width / 1600
x, y, r = [float(v) * k for v in (sys.argv[2:5] or (800, 372, 96))]
c = im.crop([round(v) for v in (x - r, y - r, x + r, y + r)]).resize((1024, 1024), Image.LANCZOS)
def carre(marge, rayon):
    n = 1024; t = n - 2 * marge; m = Image.new('L', (n * 2, n * 2)); ImageDraw.Draw(m).rounded_rectangle([marge * 2, marge * 2, (n - marge) * 2 - 1, (n - marge) * 2 - 1], rayon * 2, fill=255)
    o = Image.new('RGBA', (n, n)); o.paste(c.resize((t, t), Image.LANCZOS), (marge, marge)); o.putalpha(m.resize((n, n), Image.LANCZOS)); return o
carre(0, 190).save('assets/icone.ico', sizes=[(n, n) for n in (16, 20, 24, 32, 40, 48, 64, 128, 256)])
carre(100, 185).save('assets/icone.icns')
carre(0, 190).resize((256, 256), Image.LANCZOS).save(sys.argv[1].replace('.png', '_icone.png'))
