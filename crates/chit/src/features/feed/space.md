<!-- The reference text for `{space}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

## Options in detail

### n

In `ch`, `mm`, `dots` or `%` of the line; a bare number is `ch`. A gap of whole Font A or Font B spaces prints as spaces; one they can't make (`5dots`) is a move to the dot (`ESC $`), or, on a printer that `lacks` it, makes the line raster. A space that reaches the end of the line stops there and ends the line, and what follows starts the next one, whole; if it was cut short, it warns. To push something to the right edge, use `{leader char=" "}`.

## Native or raster

Native: printed as spaces, or as a move to the dot (`ESC $`) where spaces can't make it.
