# Prépare les polices Grenze et Grenze Gotisch (licence OFL 1.1, modification permise) :
# garde le latin, dessine le dièse et le bémol qui manquent, et recopie le crénage GPOS dans la vieille table « kern » que lit fontdue.
# python polices.py <dossier des ttf d'origine> <dossier de sortie>
import sys
from fontTools import subset
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont, newTable
from fontTools.ttLib.tables._k_e_r_n import KernTable_format_0

LATIN = [c for c in range(0x20, 0x17F) if c not in range(0x7F, 0xA0)] + [ord(c) for c in "’‘“”–—…•‹›·"]


def paires(f):
    """Toutes les paires de crénage GPOS entre les glyphes gardés."""
    g, ordre, o = f["GPOS"].table, f.getGlyphOrder(), {}
    for l in g.LookupList.Lookup:
        for t in l.SubTable:
            if t.LookupType == 9:
                t = t.ExtSubTable
            if t.LookupType != 2:
                continue
            for i, a in enumerate(t.Coverage.glyphs):
                if t.Format == 1:
                    for r in t.PairSet[i].PairValueRecord:
                        if r.Value1 and getattr(r.Value1, "XAdvance", 0):
                            o.setdefault((a, r.SecondGlyph), r.Value1.XAdvance)
                else:
                    c = t.Class1Record[t.ClassDef1.classDefs.get(a, 0)].Class2Record
                    for b in ordre:
                        v = c[t.ClassDef2.classDefs.get(b, 0)].Value1
                        if v and getattr(v, "XAdvance", 0):
                            o.setdefault((a, b), v.XAdvance)
    return o


def ajoute(f, nom, code, avance, dessin):
    p = TTGlyphPen(None)
    dessin(p)
    f["glyf"][nom] = p.glyph()
    f["hmtx"][nom] = (avance, 0)
    f.setGlyphOrder(f.getGlyphOrder() + ([nom] if nom not in f.getGlyphOrder() else []))
    for t in f["cmap"].tables:
        if t.isUnicode():
            t.cmap[code] = nom


def poly(p, pts):
    p.moveTo(pts[0])
    for q in pts[1:]:
        p.lineTo(q)
    p.closePath()


def diese(p):
    poly(p, [(118, -70), (118, 560), (164, 590), (164, -40)])
    poly(p, [(246, -30), (246, 600), (292, 630), (292, 0)])
    poly(p, [(40, 120), (40, 205), (370, 305), (370, 220)])
    poly(p, [(40, 330), (40, 415), (370, 515), (370, 430)])


def bemol(p):
    # une hampe, et un ventre en pointe comme une feuille
    p.moveTo((62, -10)); p.lineTo((62, 700)); p.lineTo((112, 730)); p.lineTo((112, 330))
    p.qCurveTo((180, 420), (250, 420)); p.qCurveTo((345, 415), (345, 300)); p.qCurveTo((330, 130), (62, -10)); p.closePath()
    p.moveTo((112, 90)); p.qCurveTo((235, 190), (240, 290)); p.qCurveTo((235, 345), (195, 340)); p.qCurveTo((150, 335), (112, 270)); p.closePath()


for nom in ["Grenze-400", "Grenze-500", "GrenzeGotisch-500"]:
    f = TTFont(f"{sys.argv[1]}/{nom}.ttf")
    o = subset.Options()
    o.layout_features = ["kern"]
    o.hinting = False
    o.name_IDs = ["*"]
    s = subset.Subsetter(o)
    s.populate(unicodes=LATIN)
    s.subset(f)
    k = KernTable_format_0(apple=False)
    k.version, k.coverage, k.format, k.tupleIndex = 0, 1, 0, None
    k.kernTable = paires(f)
    f["kern"] = newTable("kern")
    f["kern"].version, f["kern"].kernTables = 0, [k]
    ajoute(f, "musicsharp", 0x266F, 410, diese)
    ajoute(f, "musicflat", 0x266D, 380, bemol)
    for t in ["GPOS", "GSUB", "GDEF"]:
        if t in f:
            del f[t]
    f.save(f"{sys.argv[2]}/{nom}.ttf")
    print(nom, len(k.kernTable), "paires, majuscules", f["OS/2"].sCapHeight, "minuscules", f["OS/2"].sxHeight)
