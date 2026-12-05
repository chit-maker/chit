<!-- The reference text for `{br}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

For a line break where a new source line can't go, or wouldn't break: inside a table cell, in a macro's one-line body, in a wrapped paragraph (`{wrap}` joins source lines into one), or mid-line to keep the source short. What's on the line before it prints as it would at the end of a source line; the modes and alignment carry on to the next line.

- **`{br}` is always one line break, added to the source's own.** `in.{br}See` breaks the line once. `in.{br}` at the end of a source line is that break plus the source's new line, so an empty line follows, in a paragraph (`{wrap}`) too. `a{br}{br}b` is `a`, an empty line, then `b`. Empty lines made with `{br}` are written on purpose, so `blanklines` doesn't drop or merge them.
- **At the end of a cell or a box it keeps its empty lines too:** the end ends the line as a new source line does, so `{cell}Signed{br}{br}{/cell}` is `Signed` and two empty lines, room to write in, and the row is as tall as that. Only blank source lines before the end are dropped there.
- **For a plain break, keep going on the same line:** `Thanks for coming in.{br}See you tomorrow!`.
- **A line break in a value** (`--param`, `Options.params`, the proxy's `FS $` JSON, a macro's parameter) breaks the line in the same way when the value is used as `{$name}` in text. In an option's value (`{box title=$addr}`) there's no line to break: it's a space there, with a warning.
- **In a data body** (`{qr}…{/qr}`) it's a line end in the data, as a new source line is.

## Native or raster

Native: the line ends as any other does, with `LF`. It never makes a line raster.
