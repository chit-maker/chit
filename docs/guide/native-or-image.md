# Native or image

A thermal printer can print two ways. **Native:** chit sends text, and the printer prints it in its own font, with its own bold, sizes, box characters, barcodes and QR codes. **Image** (raster): chit draws the line itself and sends the dots. Chit prints natively where it can, and draws only what the printer can't do: you write what the paper should look like, and chit chooses.

The printer's own characters are the most reliable and the crispest, so chit uses them where they'll do. Images are fine: on the one printer timed so far they print nearly as fast, 9% longer for a short receipt and 14% for a 100-line one, and a long, picture-heavy job can outrun the printer's buffer and pause briefly while data arrives.

## What's drawn

<div class="chit-example">
<div class="chit-src">

```chit
{{#include examples/native-or-image.chit}}
```

</div>
<div class="chit-out">

![Corner Cafe in a large outline font; a phone icon and a number; two items with dotted leaders, the second in italic; a dashed rule; TOTAL 11.00 big and bold; a QR code](examples/native-or-image.png)

</div>
</div>

[`chit explain`](../commands/explain.md) lists each line, how it prints, and why:

```
chit explain native-or-image.chit --printer printer.toml
```

```text
raster  Corner Cafe  (font display is an outline font)
native  ▣ 8981 0000  (icons as defined characters)
native  Flat white..................................4.50
raster  Banana bread................................6.50  (italic)
raster  picture 576x30 dots  (dashed rule is drawn)
native  TOTAL..............11.00
native  QR code

4 native, 3 raster. Raster prints nearly as fast as native text but a little less crisp, and a long raster job can pause while data arrives.
```

- **The outline font** isn't in the printer, so its line is drawn.
- **The icon** stays native: chit teaches the printer a character of its own for this job, so the line stays in the printer's font.
- **Italic** the printer hasn't got, so that line is drawn, leader and price included. One drawn piece makes its whole line an image.
- **A dashed rule** is drawn, so the dashes are even; a solid one is the printer's own `─`.
- **Bold and big** are the printer's, and so is the QR code.

Roughly: the printer's own text, styles, sizes, code pages, box characters, barcodes and QR codes print natively. Outline fonts, italic and strike, characters no code page has (emoji, most scripts), pictures, drawings, blocks turned on their side and dashed or patterned lines are drawn. [Native or raster](../language.md#native-or-raster) has the full table. Each tag's reference page says how it prints, and the printer's settings decide some: `native_qr`, `native_barcode`, `native_box_lines`, `native_upside_down` (a `{turn 180}` as the printer's own text), `[codepages]` and `double_byte` say what this printer has. The first three are off until a printer's settings say otherwise, so chit draws QR codes, barcodes and box lines until the quick check ([Set up your printer](../start/printer.md)) shows the printer's own work: this page's printer has them on.

## Blocks go together

A box or table with anything drawn in it is drawn whole, border and all, so its lines meet. A box round native text, with a `single` or `double` border, stays native on a printer whose box lines join (`native_box_lines` in its settings): its border is the printer's box-drawing characters. Without that, or on a printer that steps more than 24 dots a line (`min_line_dots`), where those characters wouldn't meet, chit draws box and table lines instead.

## Choosing yourself

`raster` is a mode, so it goes round lines or on a block:

- **`{raster=always}`** draws everything it covers. `{box raster=always}` draws the box as one picture.
- **`{raster=never}`** prints the nearest native thing instead of drawing, and warns at each line it changes: italic prints upright, a dashed rule as `-` characters, a rounded or filled box as a plain one, and box lines on a printer whose lines don't meet with gaps (`box-lines-gap`, C051).
- **`{raster=auto}`** is where a chit starts: native where it can be.

For example, `plain.chit`:

```chit
{raster=never}
{italic}Banana bread{/italic}
{rule dashed}
{/raster}
```

`chit check` says so:

```text
warning[C076 cannot-draw]: line "Banana bread" needs drawing (italic), and raster=never forbids it: printed as near as native allows
  --> plain.chit:2:1
  |
2 | {italic}Banana bread{/italic}
  | ^
  help: allow drawing here (`raster=auto`), or write it with what the printer has
warning[C076 cannot-draw]: this rule needs drawing (the printer has no dashed line), and raster=never forbids it: printed as `-` characters
  --> plain.chit:3:1
  |
3 | {rule dashed}
  | ^
  help: allow drawing here (`raster=auto`), or use a rule the printer has: `{rule}` or `{rule double}`
0 errors, 2 warnings
```

Prefer `auto`: chit picks the printer's own where it looks the same, and a drawing where it doesn't.

## Your printer decides some

The same chit can print differently on two printers. A printer without QR codes in its firmware has `native_qr = false` in its settings, and chit draws its codes. One with Chinese built in (`double_byte = "gbk"`) prints Chinese natively, where another draws it. Give `--printer` to `chit explain` and `chit preview` to see what your printer will do: see [The settings file](../printers/settings.md) and [Languages](../reference/languages.md).
