<!-- The reference text for `{table}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

The table sets the column widths once and every row follows them. `auto` looks across all rows, which is what lines prices up down a receipt. Leftover width is shared out; if the columns don't fit, the widest are narrowed and their text wraps (or breaks where a line may: at spaces in English). Columns are separated by one `ch` of space, or by a line with `lines=cols`; `pad` keeps content off the lines. A `blank` cell is a hole: the border and lines go round it, so a totals box can hang off the table with its columns lined up. A table running right to left (`dir=rtl`, or Hebrew or Arabic first) is mirrored: its first column is at the right. Its cells run the way the table does, so in a table running left to right a Hebrew cell starts at the left too; a cell or row sets its own `dir` to run the other way (see [`{dir}`](dir.md#tables)).

## Options in detail

### widths

One entry per column. A bare number is a share of the room the other columns leave, so `2|1` gives the first column twice the second's; a share column is never narrower than its longest word. What doesn't divide evenly goes a `ch` at a time to the share columns from the left. A length (`10ch`, `20mm`, `30%` of the room the table is in) is fixed, to the dot: one that isn't whole `ch` (`40mm` is 320 dots) makes the table drawn. `auto`, or an empty entry, is as wide as the column's longest line, across all rows. With no shares, the table is only as wide as its columns. With no widths on the table, the first row's are used (`{row 2|1}`); with none there either, every column is `auto` and the room left over is shared out equally. Widths don't include `pad` or the `1ch` between columns. A cell that spans columns widens the `auto` columns it covers, while there's room, so it fits on one line; if the whole room is too little, it wraps to them, with a warning. Fixed widths wider than the paper are squeezed, with a warning; a row with more cells than widths gets an `auto` column for each extra one, with a warning; an entry that isn't a width is an error and taken as `auto`.

### align

Each entry is `left`, `center`, `right` or `justify`. One value with no `|` sets every column; an empty entry (`align=|right`) leaves that column at the alignment round the table. A row's or cell's own alignment wins (`{cell right}`), and a cell spanning columns doesn't take a column's.

### leader

Each entry is one character, which fills the rest of the column after a space: `leader=.|` dots the first column and leaves the second alone, so a price lines up after a run of dots. One value with no `|` is every column's; a column only as wide as its text (`auto`) has no room for it. It goes after each left-aligned line of a cell, so wrapped text gets it on every line that has room, and before each right-aligned line of right-to-left text (see [`{dir}`](dir.md#tables)). For a leader in the middle of a cell's text, use [`{leader}`](leader.md).

### border

The same styles as a [`{box}`](box.md)'s. Lines inside the table take the border's style, so `border=double lines=all` is double throughout; with no border they're `single` and stop at the table's edge. `single` and `double` print as text; the others are drawn (see Native or raster).

### lines

`header` is a line under the header rows (`{row header}`), after the last of them; `rows` is a line between every two rows; `cols` a line between every two columns. Join them with `+` (`cols+header`); `all` is all three and `none` none, and neither joins with others. Where lines meet, and where they meet the border, they join (`┬ ┼ ├ ┤ ┴`). A row's or cell's own `lines=` adds or takes away lines on its edges. A word that isn't a kind of line is an error and left out.

### pad

Up to four values, as in CSS: one for every side; `top,sides`; `top,sides,bottom`; or `top,right,bottom,left`. A bare number is lines at the top and bottom and `ch` at the sides; lengths work too (`2mm`, `16dots`). The top and bottom always apply: a padded cell is taller, and its row with it. A table that's drawn keeps a length there to the dot; a native one prints whole lines, so it rounds a length to the nearest, with a warning. A length doesn't make a table drawn: it follows whichever way the table prints. At the sides a length is rounded to whole `ch`, with a warning. The sides apply beside a line (the border or a column line) and in a filled cell (`fill=`), whose fill reaches its edges as a box's does; elsewhere columns with no line between them stay `1ch` apart. `pad=0` packs the text against the lines. Per column, `pad=0,3|0` gives the first column `0,3` and the second `0`; an empty entry is the default. Column widths don't include it. A row's or cell's `pad` wins. The content sits inside the padding at the top or bottom of its cell; with `valign=middle`, a drawn table centres the printed letters in the cell's whole height, padding included, so `pad=8dots,2` round a `{size=2x}` order number gives 17 dots above the digits and 17 below in a 76-dot cell (see the order number below).

## Native or raster

Native when every cell is native text: laid out with spaces, and `single`/`double` lines use CP437 joins (`┬ ┼ ├ ┤ ┴`). No character set has a rounded corner, so a `rounded` border's corners are drawn, each in its own character cell, the same as in a drawn table. A picture, a rotated cell, a filled one or a fixed width that isn't whole characters makes the whole table raster, as `raster=always` round the table or on it does; its lines are drawn where the characters would print, 24 dots apart, so it's the same size as text. So does a line that grows to fit its ink (a Thai tone mark stacked over a vowel) in a table with lines down it, so they run unbroken past the taller row.

Under `raster=never` a table that would be drawn prints as text instead, with a warning for each change: a `single` border for one the printer has no characters for, no fill, rotation or layers, rows of whole lines, and its lines broken beside tall text. A barcode or QR code in a cell is left out.
