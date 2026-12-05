<!-- The reference text for `{box}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

Like any block, a box can carry modes (`{box wrap small}`), which apply only inside it, and it's sealed: nothing it changes leaks out. A box narrower than the line follows the current alignment, so `{center}{box width=fit}…{/box}{/center}` centres it.

In a drawn box, `valign=middle` (`{box valign=middle}`, or in force round the box) centres the printed letters in the box's inner height, padding included: the padding sets how tall the box is, and the letters sit evenly in it, however much room their line keeps below them for descenders (see the order number below). A native box prints whole lines as written, so `valign` doesn't move its content.

A `{cut}` inside a box splits it: each part is a whole box, and only the first has the title.

## Options in detail

### border

`single` and `double` are built from the printer's own box-drawing characters, so a box of plain text stays native where the printer's settings say its box lines join (`native_box_lines`); without that, chit draws them. `rounded`, `thick`, `dashed` and `dotted` aren't in any code page, so those boxes are drawn. `none` keeps the box's padding, title and fill with no line round it. On a printer that steps more than 24 dots a line (`min_line_dots`), native box lines wouldn't meet, so chit draws the box whatever `native_box_lines` says; under `raster=never` it stays native, and chit warns (`box-lines-gap`).

### pad

Up to four values, as in CSS: one for every side; `top,sides`; `top,sides,bottom`; or `top,right,bottom,left`. A bare number is lines at the top and bottom and `ch` (one character, 12 dots) at the sides, so `pad=1,2` leaves a blank line above and below and two characters each side. The default, `0,1`, keeps one character between the border and the text. Lengths work too (`2mm`, `16dots`). At the top and bottom, a box that's drawn keeps a length to the dot, so `pad=8dots,2` leaves 8 dots above and below; a native box prints whole lines, so it rounds a length to the nearest (`2mm` gives one line, `8dots` none), with a warning. A length doesn't make a box drawn: it follows whichever way the box prints. At the sides a length is rounded to whole `ch`, with a warning. The title sits on the border and isn't moved by `pad`. The content sits inside the padding, its line against the top; a line keeps room below its letters, so with `valign=middle` a drawn box centres the letters themselves in its height, padding included: `pad=8dots,2` round a `{size=2x}` order number is 76 dots tall, with 17 above the digits and 17 below.

### title-ends

`bar` uses the border's own T pieces (`┤ ├`, `╡ ╞` on a double border), so the title looks set into the line. `slash`, `bracket` and `angle` are plain `/ /`, `[ ]` and `< >`. Your own pair is two single characters with a space between, in quotes: `title-ends="( )"`. Anything else, such as `"123"` or `"(( ))"`, is a `bad-value` error and the title prints with no ends. Each end has a space between it and the title.

### fill

A filled box is always drawn. Text on a fill keeps a little bare paper round it, so it stays readable. The patterns are dots, lines and greys made of dots, since a thermal printer has no grey: `grey25` is a quarter of the dots. Light ones keep text readable; the config sheet's `fills` test shows how each prints on your paper. Fills are on trial: names may change.

## Native or raster

Native when the content is native text and the border is a character the printer has (`single`, `double`): it's built from CP437 box-drawing characters. Small text stays native too: the space up to the border is made of Font A and Font B spaces. `thick`, `rounded`, `dashed` and `dotted` use characters the printer lacks, so they're raster. The whole box is drawn as a picture when it has a `fill`, a picture inside, text taller than a line (`{big}`), a line that grows to fit its ink (a Thai tone mark stacked over a vowel), or a title in an outline font (Chinese, Hebrew or Arabic from a `fallback` font too), or a `width` that isn't whole characters, or when `raster=always` is in force round it or on it.

Under `raster=never` a box that would be drawn prints as text instead, with a warning for each change: a `single` border for one the printer has no characters for, no fill or layers, square corners, and its border broken beside tall text or round a barcode or QR code.
