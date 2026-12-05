# Text and modes

Text in a chit prints as written, a source line to a printed line. Modes change how it looks: bold, size, alignment, font. This page shows them in use; [Modes](../reference/modes.md) lists every one, with its values.

## Styles and sizes

<div class="chit-example">
<div class="chit-src">

```chit
{{#include examples/styles.chit}}
```

</div>
<div class="chit-out">

![Bold, underlined and inverse text; italic and struck-through text; Big, Huge, Wide and Tall; a line in the small font](examples/styles.png)

</div>
</div>

- **Bold, underline and inverse** are the printer's own, so they print natively. **Italic and strike** the printer hasn't got: chit draws those lines as images ([Native or image](native-or-image.md)).
- **Sizes** are whole multiples of the printer's font: `{big}` is `size=2x`, `{huge}` is `3x`, `{wide}` is `2x1` (twice as wide) and `{tall}` is `1x2`. Any size up to `8x` works: `{size=4x}`, `{size=3x2}`.
- **A size takes room.** An 80 mm printer fits 48 characters of the ordinary font on a line, 24 at `{big}` and 16 at `{huge}`. `{small}`, the printer's second font, fits 64.

## On until changed

A mode stays on until it's changed. `{bold}` turns bold on, and `{/bold}` puts back what was there before, so modes nest:

<div class="chit-example">
<div class="chit-src">

```chit
{{#include examples/until-changed.chit}}
```

</div>
<div class="chit-out">

![A bold line with an underlined part; two centred lines; a line at the left; two right-aligned lines, one with a big word](examples/until-changed.png)

</div>
</div>

- **A mode reaches across lines.** `{center}` centres every line up to `{/center}`.
- **A mode with no close** stays on to the end of the chit: `{align=right}` above.
- **Written in full,** a mode is `{name=value}`: `{bold}` is `{bold=on}`, `{center}` is `{align=center}`, `{big}` is `{size=2x}`. The short ones are [built-in macros](../reference/built-in-macros.md).
- **Back to the start:** `{size=default}` puts one mode back to where a chit starts, and `{reset}` puts back all of them.

## Alignment

<div class="chit-example">
<div class="chit-src">

```chit
{{#include examples/align.chit}}
```

</div>
<div class="chit-out">

![Lines at the left, centre and right, and a justified paragraph](examples/align.png)

</div>
</div>

Each line is aligned on its own. `{justify}` only stretches lines that wrap, so it goes with `{wrap}`, which joins the source lines into a paragraph ([Lines and blocks](lines-and-blocks.md#wrapping)). A box, a picture or a code narrower than the line follows the alignment too.

## Fonts

<div class="chit-example">
<div class="chit-src">

```chit
{{#include examples/fonts.chit}}
```

</div>
<div class="chit-out">

![The same kind of line in mono, mono-small, spleen and an outline font, Corner Cafe large](examples/fonts.png)

</div>
</div>

- **`mono`** is the printer's Font A, 12 dots wide and 24 tall: where every chit starts.
- **`mono-small`** is its Font B, 9 by 17. `{small}` is the same.
- **`spleen`** is a font in chit, the size of `mono` but thinner. Chit draws it.
- **Any other name** is an outline font from the printer's settings: `display` here is a font file named in its `[fonts]`. Outline fonts are always drawn, and take sizes between the whole ones (`1.5x`, `2.4x`). See [Fonts](../reference/outline-fonts.md).

## Modes together

<div class="chit-example">
<div class="chit-src">

```chit
{{#include examples/together.chit}}
```

</div>
<div class="chit-out">

![Corner Cafe centred, big and bold; the address small; a box titled Allergens with small wrapped text; Flat white with dots to 4.50](examples/together.png)

</div>
</div>

- **Several on one tag:** `{center small}` centres and turns on the small font; its close puts both back.
- **On a block's opening tag,** modes apply inside the block only: `{box wrap small}`. A block is sealed: whatever changes inside it is put back at its close, so `Flat white` prints as before.
- **A style of your own:** `{def heading center big bold/}` names a bundle of modes, used like one: `{heading}…{/heading}`. Keep a house style in one file and [`{import}`](../reference/import.md) it.
