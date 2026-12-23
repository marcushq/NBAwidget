"""Makes the two small fonts in this folder from Inter's variable font (needs fonttools):
python fonts/build.py "Inter[opsz,wght].ttf"

Only Latin and Vietnamese letters stay, and all digits get the same width, so scores do not move as they change.
"""
import sys
from pathlib import Path
from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

RANGES = [(0x20, 0x7E), (0xA0, 0x17F), (0x1A0, 0x1B0), (0x218, 0x21B), (0x1EA0, 0x1EF9), (0x2010, 0x2026)]

for name, weight in (("Text", 400), ("Strong", 500)):
    font = instancer.instantiateVariableFont(TTFont(sys.argv[1]), {"wght": weight, "opsz": 14})
    # GDI+ knows no font features, so make the equally wide digits the normal ones.
    features = font["GSUB"].table.FeatureList.FeatureRecord
    lookups = {i for f in features if f.FeatureTag == "tnum" for i in f.Feature.LookupListIndex}
    wide = {}
    for index in lookups:
        for table in font["GSUB"].table.LookupList.Lookup[index].SubTable:
            wide.update(getattr(getattr(table, "ExtSubTable", table), "mapping", {}))
    for table in font["cmap"].tables:
        if hasattr(table, "cmap"):
            table.cmap.update({c: wide.get(g, g) for c, g in table.cmap.items() if chr(c) in "0123456789"})
    options = subset.Options(layout_features=[], hinting=False, notdef_outline=True, name_IDs=[0, 1, 2, 3, 4, 5, 6, 13, 14])
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=[c for first, last in RANGES for c in range(first, last + 1)])
    subsetter.subset(font)
    # A family of its own for each weight, as GDI+ only tells regular and bold apart.
    family = f"NBA Widget {name}"
    for id, value in ((1, family), (2, "Regular"), (3, family), (4, family), (6, family.replace(" ", ""))):
        font["name"].setName(value, id, 3, 1, 0x409)
    font["OS/2"].usWeightClass, font["OS/2"].fsSelection, font["head"].macStyle = 400, 0x40, 0
    # STAT still calls the strong one "SemiBold", and Windows would then add that to the family's name.
    for table in ("STAT", "GDEF", "GPOS", "GSUB"):
        if table in font:
            del font[table]
    font["name"].names = [record for record in font["name"].names if record.nameID < 256]
    digits = {font["hmtx"][font.getBestCmap()[ord(d)]][0] for d in "0123456789"}
    assert len(digits) == 1, digits
    font.save(Path(__file__).with_name(f"{name}.ttf"))
