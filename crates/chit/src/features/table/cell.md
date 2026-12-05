<!-- The reference text for `{cell}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

A cell can carry modes (`{cell right}`, `{cell overflow=ellipsis}`), and `valign` places content in a tall cell: a native table moves it in whole lines, inside the cell's padding; a drawn one, with `valign=middle`, centres the printed letters in the cell's whole height, padding included. Cells covered by another cell's span are left out of the rows they reach into. `lines=` adds or takes away the cell's own lines: `{cell lines=none}Paid by card{/cell}` sits outside the table's lines, and `{cell span=2 lines=top}` puts a line above just that cell (see the table's `cell-lines` example).

## Options in detail

### span

The cell covers that many columns to the right and rows down. The rows it reaches into leave those places out: write only their other cells. A span doesn't add columns or rows: one that runs past the table's last column or row is cut to fit, with a warning. Its content widens the `auto` columns it covers, while there's room, so it fits on one line, the extra a `ch` at a time from the left. It doesn't take a column's `align=`, though it does take its first column's `leader=`. Anything other than a number or `WxH` is an error, and the cell spans one.

### rotate

Clockwise, as [`{turn}`](turn.md). Turned 90 or 270, the content's lines run down the column, as long as they're written, and the cell needs only the turned picture's width: in an `auto` column, one line of text turned makes a column `3ch` wide. The row (or the rows, on a span) grows to the text's length. Turned 180, the cell keeps its width. A rotated cell makes the whole table drawn. For more than a short label, put a `{turn}` in the cell.

### fill

The pattern covers the cell's padding and reaches out to the lines or border beside it, the full height of its row (or rows). A filled cell keeps its side padding even with no line beside it, so the text sits in from the fill's edges. Text on it keeps a little bare paper round it. `paper` is bare paper. The patterns are those of a [`{box}`](box.md)'s `fill`. A filled cell makes the whole table drawn.

### lines

`top`, `bottom`, `left` and `right`, joined with `+`, draw those edges and leave the rest to the row and table; `all` draws every edge and `none` leaves every one out. On a span, its outer edges. The cell's wins over its row's, which wins over the table's `lines=` and `border=`. Where two neighbours disagree about the line between them, it's drawn, with a warning.
