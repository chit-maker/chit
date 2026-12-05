# Measuring

A receipt printer prints dots: 8 to a millimetre on most, 203 dpi. Chit measures in dots underneath, and lets you write lengths in whatever unit suits: characters across the paper, lines down it, millimetres, dots, or a share of the room.

## The paper

An 80 mm printer prints 72 mm of it: **576 dots across**. Its ordinary font is 12 dots wide, so a line holds **48 characters**. A 58 mm printer prints 384 dots, 32 characters. The printer's [settings file](../printers/settings.md) says which: `width_dots` and `dots_per_mm`.

| Text | Characters on a line, 80 mm | 58 mm |
|---|---|---|
| `mono`, at `1x` | 48 | 32 |
| `{big}` (`2x`) | 24 | 16 |
| `{huge}` (`3x`) | 16 | 10 |
| `{small}` (`mono-small`) | 64 | 42 |

Plan a receipt in characters: a name of 30, a price of 8, a leader between.

## Units

<div class="chit-example">
<div class="chit-src">

```chit
{{#include examples/measuring.chit}}
```

</div>
<div class="chit-out">

![A ruler of 48 digits; a line indented 8 characters with dots to 48 ch; a rule half the width; a box half the paper wide; a dashed rule 30 mm long; a drawing with a rectangle, a circle and a thick line](examples/measuring.png)

</div>
</div>

| Unit | Is | On an 80 mm printer | For example |
|---|---|---|---|
| `ch` | One character of `mono` across, whatever the font or size now is. | 12 dots | `{space 4ch}`, `{rule width=24ch}` |
| `line` | One line down: the printer's line pitch, `line_pitch_dots`. | 30 dots | `{feed 2line}` |
| `mm` | A millimetre, at the printer's `dots_per_mm`. | 8 dots | `{feed 5mm}`, `{canvas height=22mm}` |
| `dots` | The printer's own dots, exactly. | 1 dot | `{spacing=22dots}`, `stroke=4dots` |
| `%` | A share of what holds it: the line, box or cell for a width; the canvas, or the block a layer is on, in a drawing. | | `{rule width=50%}` |

## A number on its own

A number with no unit means what's natural where it's written:

- **Across, in the text:** `ch`. `{space 8}` is 8 characters, `{rule width=24}` is `24ch`.
- **Down, in the text:** lines. `{feed 2}` is two lines; halves work, `{feed 0.5}`.
- **In a drawing:** millimetres. Inside a [`{canvas}`](../reference/canvas.md), `{draw rect w=30 h=12}` is 30 mm by 12 mm.
- **Some options count:** `size=2` is `2x`, `spacing=1.5` is one and a half lines, table `widths=1|3` are shares, and `{qr size=6}` and a barcode's `height` are dots.

[Measuring](../language.md#measuring) in the plain-Markdown summary lists every case.

## Native text keeps to the grid

The printer places its own text a whole character at a time, so what's measured in the text stays on that grid and prints natively: a `{space 8}`, a `{rule width=24ch}`, a box `50%` wide on an 80 mm printer. A space chit can't make from whole characters (`{space 5dots}`) is a move to the dot (`ESC $`), and the line stays native; a box chit can't make (`40mm` wide) is drawn as an image. Drawings, pictures and drawn rules are placed to the dot, so a millimetre there is exact. See [Native or image](native-or-image.md).
