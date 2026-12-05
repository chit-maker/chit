# Lines and blocks

A chit is lines of text with tags in them. Tags come in three kinds: **modes** change how text looks until they're changed back ([Text and modes](text-and-modes.md)); **items** do one thing where they stand; **blocks** hold content between an opening and a closing tag. This page is about lines, items and blocks.

## Lines

<div class="chit-example">
<div class="chit-src">

```chit
{{#include examples/lines.chit}}
```

</div>
<div class="chit-out">

![Two plain lines, the second broken onto a third; a blank line; a wrapped paragraph, a blank line and two more lines; a line ending in three dots](examples/lines.png)

</div>
</div>

- **A source line is a printed line.** Write one line per item and each prints on its own.
- **A line too long for the paper** breaks where a line may (at a space, in English) and carries on below. `overflow` changes that, for lines that should stay one line: `ellipsis` ends it in `...`, `clip` cuts it off, `fit` shrinks the text.
- **A blank line** prints a blank line. `{blanklines=collapse}` prints a run of them as one, and `{blanklines=ignore}` prints none.
- **Spaces at the start of a line** are dropped, so a chit can be indented to read well. `{indent=keep}` prints them.
- **`{br}`** breaks a line wherever it's written: in a table cell, in a macro's one-line body, or in a paragraph.

### Wrapping

`{wrap}` joins source lines into a paragraph and wraps it to fit, as a word processor does; a blank line starts the next paragraph. Use it for prose such as terms, a note or a message, written however the source is easiest to read. `{hyphenate}` lets long words break too, and `{justify}` runs the lines to both edges.

## Items

An item does one thing where it stands, and has no closing tag: `{leader}` fills a line, `{icon star}` puts a picture in it, `{now}` prints the time, `{cut}` cuts the paper.

- **Some sit in the line:** `{leader}`, `{field}`, `{space}`, `{icon}`, `{now}`, `{br}`.
- **Some take a line of their own:** `{rule}`, `{feed}`, `{qr}`, `{barcode}`, `{image}`, `{logo}`. Text before one ends its line, and text after it starts the next.
- **A few take their data as a body,** as a block does: `{qr}https://example.com{/qr}` is `{qr https://example.com}`.

Any tag can close itself with `/}`: `{leader/}` is `{leader}`. It matters for a [`{def}`](../reference/def.md), where `{def heading center big bold/}` is a style with no body.

## Blocks

A block opens and closes round what it holds: `{box}…{/box}`, `{table}…{/table}`, `{turn 90}…{/turn}`, `{canvas}…{/canvas}`. Blocks nest: a table goes in a box, a box in a table cell, anything in a turn.

<div class="chit-example">
<div class="chit-src">

```chit
{{#include examples/blocks.chit}}
```

</div>
<div class="chit-out">

![A double-bordered box titled Table 4, with 2 guests in bold, two items with prices on the right, and Paid by card at the right; then Thank you! at the left](examples/blocks.png)

</div>
</div>

- **A block is sealed.** Whatever mode changes inside it is put back at its close: `{align=right}` reaches `Paid by card` and stops at `{/box}`, so `Thank you!` is at the left.
- **Modes go on the opening tag** too, for the inside only: `{box wrap small}`.
- **Close every block,** inner ones first. A block left open is an error, `unclosed-tag` (C002), at the tag, saying where to close it. A table's rows and cells are blocks too: `{row}{cell}…{/cell}{/row}`.

## What fills a line

Some things fill the room they have: the line, or the inside of the box or cell they're in.

<div class="chit-example">
<div class="chit-src">

```chit
{{#include examples/fill.chit}}
```

</div>
<div class="chit-out">

![A dotted leader and a rule across the paper; a box 60% wide with a leader, a dashed rule and a field filling it; a two-column table with a leader in each cell](examples/fill.png)

</div>
</div>

- **`{leader}`** fills the rest of the line with dots, so what follows ends at the right edge. One per line.
- **`{rule}`** is as wide as where it is, unless given a `width`.
- **`{field}`** is a box to write in, filling the rest of the line.
- **`%` widths** are of what holds them: `width=60%` is 60% of the paper here, and of the cell inside a table. See [Measuring](measuring.md).

A leader in a box or cell fills to its edge, not the paper's. For real columns, such as prices lined up down a receipt, use a [`{table}`](../reference/table.md): it shares out the width once for every row.
