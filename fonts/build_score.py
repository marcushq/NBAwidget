"""Makes Score.ttf, the digits of the scores, from Bebas Neue (needs fonttools):
python fonts/build_score.py bebas-neue-latin-400-normal.woff

Only digits and dashes stay. All digits get the same width, so scores do not move as they change.
"""
import sys
from pathlib import Path
from fontTools import subset
from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

font = TTFont(sys.argv[1])
font.flavor = None
options = subset.Options(layout_features=[], hinting=False, notdef_outline=True, name_IDs=[0, 1, 2, 3, 4, 5, 6, 13, 14])
subsetter = subset.Subsetter(options)
subsetter.populate(text="0123456789-–— ")
subsetter.subset(font)
cmap, metrics, glyphs = font.getBestCmap(), font["hmtx"], font.getGlyphSet()
digits = [cmap[ord(d)] for d in "0123456789"]
width = max(metrics[name][0] for name in digits)
moved = {}
for name in digits:
    bounds = BoundsPen(glyphs)
    glyphs[name].draw(bounds)
    left, _, right, _ = bounds.bounds
    pen = TTGlyphPen(None)
    glyphs[name].draw(TransformPen(pen, (1, 0, 0, 1, round((width - right - left) / 2), 0)))
    moved[name] = pen.glyph()
for name, glyph in moved.items():
    font["glyf"][name] = glyph
    glyph.recalcBounds(font["glyf"])
    metrics[name] = (width, glyph.xMin)
# Lines are centered by these, so make the middle of the digits the middle of the line.
height, below = font["glyf"][digits[8]].yMax, round(font["head"].unitsPerEm * 0.1)
hhea, os2 = font["hhea"], font["OS/2"]
hhea.ascent = os2.sTypoAscender = os2.usWinAscent = height + below
hhea.descent = os2.sTypoDescender = -below
os2.usWinDescent = below
hhea.lineGap = os2.sTypoLineGap = 0
family = "NBA Widget Score"
for id, value in ((1, family), (2, "Regular"), (3, family), (4, family), (6, family.replace(" ", ""))):
    font["name"].setName(value, id, 3, 1, 0x409)
font["name"].names = [n for n in font["name"].names if n.nameID < 256 and n.platformID == 3]
os2.usWeightClass, os2.fsSelection, font["head"].macStyle = 400, 0x40, 0
for table in ("STAT", "GDEF", "GPOS", "GSUB", "kern", "DSIG"):
    if table in font:
        del font[table]
font.save(Path(__file__).with_name("Score.ttf"))
print(f"digits {width} wide, {height} high, of {font['head'].unitsPerEm}")
