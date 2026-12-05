<!-- The reference text for `{row}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

`lines=` adds or takes away lines on every cell in the row: `{row lines=top}` puts a line above a totals row in a table with only column lines (see the table's `row-lines` example). A cell's own `lines=` wins.

## Options in detail

### widths

Written as a table's `widths` (`{row 3|1}`). On its own, a row is a one-row table with these widths. In a table with no widths of its own, the first row's widths are the table's; widths on any later row (or on the first, when the table has its own) are left out, with a warning.

### header

Its cells are bold, and the table's `lines=header` draws a line under it. Several header rows can come first; the line goes under the last of them. A table split by a `{cut}` doesn't repeat its header.

### lines

`top` is a line above the row, `bottom` one below it, `left` and `right` each cell's sides; join them with `+`. `all` draws every edge and `none` takes every one away. Edges not named follow the table. A cell's own `lines=` wins, edge by edge.
