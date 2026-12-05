"""Make the preview's stand-in for a printer's Font A: Iosevka Medium drawn
into 12x24 dot cells, as a BDF file the preview reads.

Printer fonts fill their cell: on a printer tested a capital is about 21
dots tall in the 12x24 cell (Spleen's is 15), so each glyph is drawn 8x over
with capitals 21 dots tall, squeezed across to fit 12 dots, its descender
squashed into the 3 rows below the baseline (an accented capital is 18
dots with its accent in the 3 above), and each dot set when at least
45% of the area it covers is ink. Box drawing and block elements (U+2500 to
U+259F) are left out: the preview takes those from Spleen, whose lines meet
the cell edges.

Usage: python3 tools/make_printer_font.py IOSEVKA-MEDIUM.TTF
  The font used (2026-11-26): Iosevka Medium 22.1.2, OFL 1.1, from
  https://cdn.jsdelivr.net/fontsource/fonts/iosevka@latest/latin-500-normal.ttf
  (despite the name, the whole font: 5706 characters).
Writes crates/chit/fonts/printer-a/chit-printer-a-12x24.bdf. Needs Pillow
and fontTools.
"""
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
from fontTools.ttLib import TTFont

CELL_W, CELL_H = 12, 24
CAP = 21          # capital height in dots
BASE = 21         # rows from the top of the cell to the baseline
SS = 8            # drawn this many times over
THRESH = 0.45     # share of a dot's area that must be ink

# What a receipt can print: the code pages' characters and a few more.
RANGES = [
    (0x0020, 0x007E), (0x00A0, 0x024F),   # ASCII, Latin-1, Latin Extended-A and B
    (0x0370, 0x03FF), (0x0400, 0x052F),   # Greek, Cyrillic
    (0x1E00, 0x1EFF),                     # Latin Extended Additional (Vietnamese)
    (0x2000, 0x206F), (0x20A0, 0x20CF),   # punctuation, currency
    (0x2100, 0x215F), (0x2190, 0x21FF),   # letterlike (™ №), arrows
    (0x2200, 0x22FF), (0x2300, 0x23FF),   # maths, technical (⌐)
    (0x25A0, 0x25FF), (0x2600, 0x26FF),   # geometric shapes, symbols (☺ ♥)
]

OUT = Path(__file__).resolve().parent.parent / "crates/chit/fonts/printer-a/chit-printer-a-12x24.bdf"


def main(path):
    chars = TTFont(path).getBestCmap() or {}
    probe = ImageFont.truetype(path, 1000)
    _, t, _, b = probe.getbbox("H", anchor="ls")
    size = CAP / ((b - t) / 1000)                       # px per em so H is CAP tall
    font = ImageFont.truetype(path, round(size * SS))
    em = size * SS
    squeeze = min(1.0, CELL_W / (font.getlength("M") / SS))
    desc = font.getbbox("p", anchor="ls")[3] / SS       # dots below the baseline
    desc_k = max(1.0, desc / (CELL_H - BASE))

    glyphs = []
    for lo, hi in RANGES:
        for code in range(lo, hi + 1):
            if code in chars and not 0x2500 <= code <= 0x259F:
                glyphs.append((code, cell(font, chr(code), squeeze, desc_k, em)))

    lines = [
        "STARTFONT 2.1",
        "COMMENT Chit Printer A 12x24: the chit preview's stand-in for a printer's Font A.",
        "COMMENT Made by tools/make_printer_font.py from Iosevka Medium,",
        "COMMENT Copyright (c) 2015-2026, Renzhi Li (aka. Belleve Invis).",
        "COMMENT Licensed under the SIL Open Font License 1.1: see OFL.txt beside this file.",
        "FONT -chit-printer a-medium-r-normal--24-240-72-72-C-120-ISO10646-1",
        "SIZE 24 72 72",
        f"FONTBOUNDINGBOX {CELL_W} {CELL_H} 0 {BASE - CELL_H}",
        "STARTPROPERTIES 3",
        'FAMILY_NAME "Chit Printer A"',
        f"FONT_ASCENT {BASE}",
        f"FONT_DESCENT {CELL_H - BASE}",
        "ENDPROPERTIES",
        f"CHARS {len(glyphs)}",
    ]
    for code, rows in glyphs:
        lines += [
            f"STARTCHAR U+{code:04X}",
            f"ENCODING {code}",
            f"SWIDTH 500 0",
            f"DWIDTH {CELL_W} 0",
            f"BBX {CELL_W} {CELL_H} 0 {BASE - CELL_H}",
            "BITMAP",
            *(f"{row << 4:04X}" for row in rows),
            "ENDCHAR",
        ]
    lines.append("ENDFONT")
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text("\n".join(lines) + "\n")
    print(f"wrote {len(glyphs)} glyphs to {OUT}")


def cell(font, ch, squeeze, desc_k, em):
    """The 12 x 24 dots of `ch`: one int per row, leftmost dot in bit 11."""
    adv = font.getlength(ch) / SS                       # advance in dots, unsqueezed
    pad = int(em)                                       # room around the glyph
    w, h = int(adv * SS) + 2 * pad, int(em * 2) + 2 * pad
    base = pad + int(em * 1.2)                          # canvas baseline
    im = Image.new("L", (w, h), 0)
    ImageDraw.Draw(im).text((pad, base), ch, font=font, fill=255, anchor="ls")
    px = im.load()
    assert px is not None
    off = (CELL_W - adv * squeeze) / 2                  # centre the advance in the cell

    # A glyph reaching above the capitals (an accented capital such as Ñ or
    # Č) keeps its letter 18 rows tall and its accent squashed into the 3
    # rows above, as printer fonts shorten such capitals.
    top = -font.getbbox(ch, anchor="ls")[1] / SS        # dots above the baseline
    tall = top > CAP + 0.5
    ACC = 3

    def src_y(y):                                       # cell row edge -> canvas y
        d = y - BASE
        if d > 0:
            return base + d * desc_k * SS
        if not tall:
            return base + d * SS
        if y >= ACC:                                    # the letter: rows ACC..BASE
            return base + d * CAP / (BASE - ACC) * SS
        return base - (CAP + (ACC - y) * (top - CAP) / ACC) * SS

    rows = []
    for cy in range(CELL_H):
        y0, y1 = round(src_y(cy)), round(src_y(cy + 1))
        row = 0
        for cx in range(CELL_W):
            x0 = round(pad + (cx - off) / squeeze * SS)
            x1 = round(pad + (cx + 1 - off) / squeeze * SS)
            ink = 0
            for y in range(max(y0, 0), min(y1, h)):
                for x in range(max(x0, 0), min(x1, w)):
                    ink += px[x, y]  # type: ignore[operator]
            total = max(1, (x1 - x0) * (y1 - y0))
            if ink / (255 * total) >= THRESH:
                row |= 1 << (CELL_W - 1 - cx)
        rows.append(row)
    return rows


if __name__ == "__main__":
    main(sys.argv[1])
