<!-- The reference text for `{feed}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

## Options in detail

### n

In lines, `mm` or `dots`; a bare number is lines, and halves work (`{feed 0.5}`). A line is the printer's line pitch, 30 dots unless its settings say otherwise. `{feed 0}` feeds nothing. A `%` is an error, since there's nothing to be a percentage of, and a negative feed warns; neither feeds. A feed longer than one `ESC J` can move (255 dots) is sent as several.

## Native or raster

Native: `ESC J n`.
