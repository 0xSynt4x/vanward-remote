"""Measure how tall the glyphs actually are in each font, as a fraction of
the em. Explains why the same `font-size` looks different between fonts."""
import sys
from fontTools.ttLib import TTFont, TTCollection
from fontTools.pens.boundsPen import BoundsPen


def info(path, label, chars, index=0):
    if path.lower().endswith(".ttc"):
        f = TTCollection(path).fonts[index]
    else:
        f = TTFont(path)
    upm = f["head"].unitsPerEm
    os2 = f["OS/2"]
    gs = f.getGlyphSet()
    cmap = f.getBestCmap()
    cap = getattr(os2, "sCapHeight", None)
    xh = getattr(os2, "sxHeight", None)
    print(f"== {label}  upm={upm}  capHeight={cap}  xHeight={xh}")
    for ch in chars:
        gname = cmap.get(ord(ch))
        if not gname:
            print(f"   {ch!r}: (missing)")
            continue
        bp = BoundsPen(gs)
        gs[gname].draw(bp)
        if bp.bounds:
            x0, y0, x1, y1 = bp.bounds
            print(f"   {ch!r}: height={y1 - y0} ({(y1 - y0) / upm:.3f} em)  width={x1 - x0} ({(x1 - x0) / upm:.3f} em)")
        else:
            print(f"   {ch!r}: no outline")


root = sys.argv[1]
info(root + r"\assets\num-light.ttf", "Inter Light (ours, numerals)", "0123456789")
info(root + r"\assets\cjk.ttf", "Noto Sans SC (ours, Chinese)", "普通瀑布洗速热")
info(r"C:\Windows\Fonts\msyh.ttc", "Microsoft YaHei UI (design, Chinese)", "普通瀑布洗速热")
info(r"C:\Windows\Fonts\msyh.ttc", "Microsoft YaHei UI (design, numerals)", "0123456789")
# DIN Alternate is not on this machine; Bahnschrift is the closest Windows
# relative (both are DIN derivatives) for a sense of the scale.
info(r"C:\Windows\Fonts\bahnschrift.ttf", "Bahnschrift (DIN family, reference)", "0123456789")
