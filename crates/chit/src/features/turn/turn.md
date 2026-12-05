<!-- The reference text for `{turn}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

Anything that goes in a chit goes inside, even another turn. Turned 90 or 270, the room across the paper (or the cell, box or canvas it's in) is the most the block's height can be: content taller than that is cut off at its bottom, with a warning saying by how much; it's never shrunk. The block's length is the content's: each line as long as it's written, and things that fill the width (a rule, a leader, a box, a `%` width, centred or right-aligned text) fill the longest line. A table's share and `%` columns keep their proportions, each wide enough for its longest line. `length=` fixes the length instead. Turned 180, the block is as wide as its content, wrapping at the room as it would upright.

The turned block is placed like a picture, or an upright barcode: the alignment outside the turn (`{left}`, `{center}`, `{right}`) puts it at the left, middle or right of the paper, box or cell, and with none it goes at the start, the left (the right under `dir=rtl`). Several turned lines are one block, placed together. Alignment inside the turn runs along the turned line. In a canvas or layer, `x=` and `y=` place its top-left corner, and its room is the canvas to the right of `x`.

A long turn goes to the printer in sections of at most 1024 rows (Epson's printers take up to 2303 in one image), which print with no gap between them.

## Options in detail

### angle

Clockwise, as you look at the receipt. `90` puts the block's top at the paper's right edge, so it reads with the receipt turned a quarter to the left; `270` puts its top at the left edge; `180` turns it upside down. Any other angle, or none, is an error, and the content is laid out unturned, so nothing written is lost. Turns inside turns add up, and two that make a full turn warn.

### length

Without it, each line is as long as it's written and nothing wraps: `wrap` warns. With it, the block is laid out that long and wraps to it as anywhere else: use it for pre-printed stock or an exact stub. A bare number is `ch`, as across the paper (`length=40` is 40 characters); `mm`, `dots` and `lines` work too, and `%` is of the room across. In a canvas or layer, a bare number is mm, like the canvas's other lengths. On a turn of 180 it's ignored, with a warning.

## Native or raster

Turned 90 or 270: raster, the turned block drawn as one image. Turned 180: native, in the printer's upside-down mode (`ESC {`), which turns each line of text where it is: chit sends the lines last first, so they read in order with the receipt turned round, and aligns each so it lands where the image would put it. What the printer doesn't turn, chit turns: a line that's drawn anyway (an outline font, italic) and a picture are drawn upside down, and a barcode, QR code or stored logo is drawn turned, as not every printer turns its own. A turn of 180 is one image instead on a printer whose settings don't say `native_upside_down = true`, when there's no text in it the printer could print, under `raster=always`, or inside a box, table or canvas, or another turn. `chit explain` says which, and why.
