"""Rename a font's family, so a modified OFL font doesn't use its Reserved Font Name.

    python tools/rename_font.py IN.ttf OUT.ttf "New Family" Regular|Bold
"""
import sys
from fontTools.ttLib import TTFont

src, dst, family, style = sys.argv[1:5]
f = TTFont(src)
names = {1: family, 2: style, 4: f"{family} {style}", 6: f"{family.replace(' ', '')}-{style}", 16: family, 17: style}
name = f["name"]
for rec in list(name.names):
    if rec.nameID in (1, 2, 3, 4, 6, 16, 17):
        name.removeNames(nameID=rec.nameID)
for nid, value in names.items():
    name.setName(value, nid, 3, 1, 0x409)
    name.setName(value, nid, 1, 0, 0)
name.setName(f"{family} {style}; derived from Josefin Sans (OFL)", 3, 3, 1, 0x409)
f.save(dst)
