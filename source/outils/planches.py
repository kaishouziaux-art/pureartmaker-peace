"""Fabrique les 8 décors de Peace Melody à partir des panoramas CC0 de Poly Haven.

    python planches.py <dossier_hdr> <modele_profondeur.onnx> <dossier_sortie> [lieu ...]

Pour chaque lieu : <lieu>.jpg   2400 x 1800, lumière codée en logarithme (voir LOG_K et LOG_M, repris dans scene.glsl)
                   <lieu>_m.jpg 1200 x 900, rouge = proximité, vert = souplesse au vent, bleu = eau
                   <lieu>_c.jpg 1200 x 900, blanc = ciel, à la feuille près
"""
import sys, os, numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageOps
from scipy import ndimage as nd, sparse
from scipy.sparse.linalg import splu

W, H = 2400, 1800
LOG_K, LOG_M = 16.0, 24.0

# panorama, direction, hauteur du regard, champ horizontal, exposition, eau : polygones en fractions de l'image (genre : 1 dormante, .5 courante)
LIEUX = {
    'clearing':  ('sunny_vondelpark', 209, 7, 92, 1.0, []),
    'dawn':      ('spruit_sunrise', 200, 5, 90, -0.6, []),
    'spring':    ('blue_grotto', 126, 4, 90, 4.6, [(1, [(0, .874), (.022, .856), (.032, .835), (.034, .80), (.05, .775), (.08, .750), (.12, .734), (.16, .722), (.20, .700), (.24, .672), (.28, .651), (.31, .640), (.36, .632), (.44, .629), (.50, .632), (.54, .634),
                                                        (.58, .629), (.62, .630), (.66, .640), (.70, .642), (.80, .649), (.86, .655), (.90, .664), (.94, .669), (1, .679), (1, 1), (0, 1)]),
                                                   (.5, [(.5075, .396), (.5315, .396), (.5275, .467), (.5245, .500), (.5240, .533), (.5260, .558), (.5355, .578), (.5420, .600), (.5540, .621), (.4855, .621), (.4960, .600), (.4990, .556), (.5020, .517), (.5050, .489), (.5067, .444)])]),
    'mist':      ('misty_pines', 155, 6, 90, -0.7, []),
    'rain':      ('river_walk_1', 200, 6, 90, 0.4, []),
    'fireflies': ('mossy_forest', 350, 5, 92, 2.6, []),
    'mirror':    ('arboretum', 222, 0, 92, -0.4, [(1, [(0, .535), (.10, .522), (.20, .512), (.45, .508), (.65, .510), (.72, .525), (.745, .55), (.758, .70), (.755, .775), (.70, .84), (.64, .91), (.60, 1), (0, 1)])]),
    'river':     ('lauter_waterfall', 262, 4, 92, 1.2, [(.5, [(0, .628), (.08, .618), (.15, .612), (.22, .608), (.27, .612), (.30, .630), (.33, .648), (.36, .655), (.40, .660), (.435, .675), (.48, .685), (.53, .692), (.56, .705), (.58, .712), (.62, .713), (.66, .725),
                                                        (.70, .745), (.74, .758), (.765, .775), (.775, .790), (.80, .795), (.90, .800), (1, .795), (1, 1), (0, 1)])]),
}


def lit_hdr(p):
    c = p[:-4] + '.npy'
    if os.path.exists(c): return np.load(c, mmap_mode='r')
    d = open(p, 'rb').read(); i = d.index(b'\n\n') + 2; j = d.index(b'\n', i); t = d[i:j].split(); h, w = int(t[1]), int(t[3])
    a = np.frombuffer(d, np.uint8, offset=j + 1); out = np.empty((h, w, 4), np.uint8); q = 0
    for y in range(h):
        q += 4
        for c4 in range(4):
            x = 0; l = out[y, :, c4]
            while x < w:
                n = int(a[q]); q += 1
                if n > 128: n -= 128; l[x:x + n] = a[q]; q += 1
                else: l[x:x + n] = a[q:q + n]; q += n
                x += n
    v = (out[..., :3].astype(np.float32) * np.ldexp(1.0, out[..., 3].astype(int) - 136).astype(np.float32)[..., None]).astype(np.float32)
    np.save(c, v); return np.load(c, mmap_mode='r')


def cadre(im, yaw, pitch, fov, w, h):
    """Vue en perspective, quatre prélèvements par pixel."""
    ih, iw = im.shape[:2]; f = .5 * w / np.tan(np.radians(fov) / 2); cp, sp = np.cos(np.radians(pitch)), np.sin(np.radians(pitch)); s = np.zeros((h, w, 3), np.float32)
    for dx, dy in ((-.25, -.25), (.25, -.25), (-.25, .25), (.25, .25)):
        x, y = np.meshgrid(np.arange(w) - w / 2 + .5 + dx, np.arange(h) - h / 2 + .5 + dy); Y, Z = -y * cp + f * sp, f * cp + y * sp
        u = ((np.arctan2(x, Z) + np.radians(yaw)) / (2 * np.pi) % 1) * iw - .5; v = np.clip((.5 - np.arctan2(Y, np.hypot(x, Z)) / np.pi) * ih - .5, 0, ih - 1.001)
        u0, v0 = np.floor(u).astype(int), np.floor(v).astype(int); a, b = (u - u0)[..., None].astype(np.float32), (v - v0)[..., None].astype(np.float32); u1 = (u0 + 1) % iw; u0 %= iw
        s += (im[v0, u0] * (1 - a) + im[v0, u1] * a) * (1 - b) + (im[v0 + 1, u0] * (1 - a) + im[v0 + 1, u1] * a) * b
    return s / 4


def ton(v): v = np.clip(v, 0, None); v = v * (1 + v / 16) / (1 + v); return np.clip(v, 0, 1) ** (1 / 2.2)


def sans_cables(v):
    """Aube : retire les câbles électriques, c'est-à-dire tout trait sombre du ciel plus mince que 9 pixels."""
    m = Image.new('L', v.shape[1::-1]); ImageDraw.Draw(m).polygon([(1150, 0), (2400, 0), (2400, 960), (1400, 960), (1385, 905), (1320, 852), (1275, 830), (1240, 785), (1190, 700), (1150, 500)], fill=255)
    m = np.asarray(m.filter(ImageFilter.GaussianBlur(8)), np.float32)[..., None] / 255; l = np.log(v + 1e-4)
    return np.exp(l * (1 - m) + np.stack([nd.grey_closing(l[..., c], (9, 1)) for c in range(3)], 2) * m)

# Aube : trois pylônes, un buisson coupé par l'un d'eux, une passerelle et un mât
TRACES = [[(1349, 862), (1408, 862), (1408, 940), (1394, 940), (1389, 925), (1377, 912), (1365, 902), (1349, 892)], [(1383, 962), (1395, 962), (1396, 1011), (1383, 1011)],
          [(1468, 882), (1520, 882), (1520, 945), (1512, 950), (1518, 995), (1518, 1040), (1455, 1040), (1455, 995), (1478, 990), (1484, 950), (1468, 945)],
          [(1594, 882), (1643, 882), (1643, 925), (1633, 940), (1630, 1016), (1607, 1016), (1609, 940), (1594, 925)],
          [(1455, 1050), (1500, 1048), (1592, 1061), (1616, 1068), (1614, 1096), (1550, 1095), (1455, 1082)], [(328, 680), (339, 680), (335, 785), (323, 785)]]


def efface(v, formes):
    """Rebouche des formes avec la lumière de leurs bords (équation de Laplace)."""
    m = Image.new('L', v.shape[1::-1]); d = ImageDraw.Draw(m)
    for f in formes: d.polygon(f, fill=255)
    m = np.asarray(m) > 0; l = np.log(v + 1e-4); n = np.full(m.shape, -1); n[m] = np.arange(m.sum()); y, x = np.nonzero(m); i = n[m]; bord = np.zeros((len(i), 3)); A = [sparse.identity(len(i)) * 4]
    for dy, dx in ((0, 1), (0, -1), (1, 0), (-1, 0)):
        j = n[y + dy, x + dx]; k = j >= 0; A.append(sparse.coo_matrix((-np.ones(k.sum()), (i[k], j[k])), (len(i),) * 2)); bord[~k] += l[y + dy, x + dx][~k]
    l[m] = splu(sum(A).tocsc()).solve(bord); return np.exp(l)


def sans_maison(i):
    """Aube : la haie d'à côté, recopiée en miroir devant la maison de gauche."""
    haie = ImageOps.mirror(i.crop((375, 868, 725, 1112))).point(lambda x: x * .94)
    m = Image.new('L', haie.size); ImageDraw.Draw(m).rectangle((-60, 26, 318, 214), fill=255)
    i.paste(haie, (0, 868), m.filter(ImageFilter.GaussianBlur(11))); return i


def profondeur(session, rgb):
    a = np.asarray(Image.fromarray((rgb * 255).astype(np.uint8)).resize((1036, 770), Image.BICUBIC), np.float32) / 255
    a = ((a - (.485, .456, .406)) / (.229, .224, .225)).transpose(2, 0, 1)[None].astype(np.float32); d = session.run(None, {'pixel_values': a})[0][0]
    d = nd.zoom(d, (H // 2 / d.shape[0], W // 2 / d.shape[1]), order=1); lo, hi = np.percentile(d, (.5, 99.5)); return np.clip((d - lo) / (hi - lo), 0, 1)


def guide(I, p, r, eps):
    """Filtre guidé : recale les bords de p sur ceux de l'image."""
    b = lambda x: nd.uniform_filter(x, r); mI, mp = b(I), b(p); a = (b(I * p) - mI * mp) / (b(I * I) - mI * mI + eps); return b(a) * I + b(mp - a * mI)


def calme(l, vert, d):
    """Autour d'une branche nue ou d'un tronc devant le lointain, le vent retombe en douceur : sinon le bois se déchire."""
    fond = nd.zoom(nd.percentile_filter(d[::3, ::3], 30, 13), 3, order=1)[:d.shape[0], :d.shape[1]]
    bois = np.clip((d - fond) * 14 - .35, 0, 1) * np.clip((nd.gaussian_filter(l, 12) - l) * 7, 0, 1) * (1 - .8 * vert)
    morceaux, _ = nd.label(bois > .22, np.ones((3, 3))); long = np.zeros(morceaux.max() + 1)
    for i, (y, x) in enumerate(nd.find_objects(morceaux)): long[i + 1] = max(y.stop - y.start, x.stop - x.start) > 45  # une feuille est plus courte
    return np.clip(nd.gaussian_filter(nd.maximum_filter(bois * long[morceaux], 9), 8) * 2.2, 0, 1)


def ciel(v, d):
    """La proximité dit où chercher le ciel, la lumière dit où il est : presque aussi clair que le ciel d'à côté."""
    l = np.log2(np.maximum(v.mean(2).reshape(H // 2, 2, W // 2, 2).mean((1, 3)), 1e-5)); g = nd.gaussian_filter
    c = np.clip((d - .006) / .014, 0, 1); loin = 1 - c * c * (3 - 2 * c)
    p = loin * np.clip(l - nd.percentile_filter(l[::4, ::4], 75, 25).repeat(4, 0).repeat(4, 1) + 1.2, 0, 1) + 1e-6; clair = g(l * p, 14) / g(p, 14)
    a = np.clip((l - clair + 2.0) / 1.6, 0, 1); a = a * a * (3 - 2 * a) * np.clip(g(loin, 9) * 6, 0, 1)
    return a * np.clip((l - np.median(l[loin > .9]) + 2.6) / .6, 0, 1)  # une colline au loin est bien plus sombre que le ciel


if __name__ == '__main__':
    import onnxruntime as ort
    hdr, onnx, sortie = sys.argv[1:4]; os.makedirs(sortie, exist_ok=True); s = ort.InferenceSession(onnx)
    for nom in sys.argv[4:] or LIEUX:
        pano, yaw, pitch, fov, ev, eau = LIEUX[nom]; v = cadre(lit_hdr(f'{hdr}/{pano}_8k.hdr'), yaw, pitch, fov, W, H) * 2 ** ev
        if nom == 'dawn': v = efface(sans_cables(v), TRACES)
        c = np.log2(1 + LOG_K * np.clip(v, 0, LOG_M)) / np.log2(1 + LOG_K * LOG_M)
        photo = Image.fromarray((c * 255 + .5).astype(np.uint8))
        (sans_maison(photo) if nom == 'dawn' else photo).save(f'{sortie}/{nom}.jpg', quality=84, subsampling=2, optimize=True)
        rgb = ton(v); demi = np.asarray(Image.fromarray((rgb * 255).astype(np.uint8)).resize((W // 2, H // 2), Image.LANCZOS), np.float32) / 255
        l = demi.mean(2); d = np.clip(guide(l, profondeur(s, rgb), 9, 1e-3), 0, 1)
        c = ciel(v, d) * (np.clip((.535 - np.arange(H // 2) / (H // 2)) * 14, 0, 1)[:, None] if nom == 'dawn' else 1)  # sous l'horizon de l'aube, la brume n'est pas le ciel
        Image.fromarray((c * 255 + .5).astype(np.uint8)).save(f'{sortie}/{nom}_c.jpg', quality=85, optimize=True)
        vert = np.clip((demi[..., 1] - np.maximum(demi[..., 2], demi[..., 0] * .82)) * 9, 0, 1); fin = np.sqrt(np.maximum(nd.uniform_filter((l - nd.gaussian_filter(l, 4)) ** 2, 13), 0)); flex = np.clip(vert * .75 + np.clip(fin * 9 - .25, 0, 1) * .55, 0, 1)
        flex = nd.gaussian_filter(flex, 5) * np.clip(d * 6, 0, 1) * (1 - calme(l, vert, d)); m = Image.new('L', (W // 2, H // 2)); dr = ImageDraw.Draw(m)
        for g, poly in eau: dr.polygon([(int(a * W / 2), int(b * H / 2)) for a, b in poly], fill=int(255 * g))
        m = np.asarray(m.filter(ImageFilter.GaussianBlur(3)), np.float32) / 255; flex *= 1 - np.clip(m * 2, 0, 1)
        Image.fromarray((np.stack([d, flex, m], 2) * 255 + .5).astype(np.uint8)).save(f'{sortie}/{nom}_m.jpg', quality=88, subsampling=0, optimize=True)
        Image.fromarray(np.vstack([(demi * 255).astype(np.uint8), (np.stack([d, flex, m], 2) * 255).astype(np.uint8)])).resize((600, 900)).save(f'{sortie}/_apercu_{nom}.jpg', quality=88)
        print(nom, *(f'{os.path.getsize(f"{sortie}/{nom}{x}.jpg") / 1e6:.2f} Mo' for x in ('', '_m')), flush=True)
