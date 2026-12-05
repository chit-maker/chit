<!-- The reference text for `{draw}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

Shape names only mean something after `draw`, so they never clash with other tags. A bare `{draw …}` in the ordinary flow makes the canvas it needs: full width, as tall as the shape. Its height counts only lengths, so give positions down in mm rather than `%`.

## Options in detail

### shape

Each shape reads only the options it needs; any other written on it warns that it does nothing there.

- `line`: from `x1,y1` to `x2,y2`. Takes `arrow`.
- `path`: an open line through `points` (at least two). `curve` smooths it; takes `arrow`.
- `rect`: top-left corner at `x,y`, `w` by `h`. Without `w` or `h` it runs to the canvas's right or bottom edge. `corner` rounds it.
- `circle`: centre at `x,y`, radius `r`, which it needs.
- `ellipse`: centre at `x,y`, `w` by `h`, which it needs.
- `polygon`: corners in `points` (at least three), the last joined back to the first.
- `arc`: part of a circle, centre at `x,y`, radius `r` (which it needs), from `from` to `to`.
- `brace`: a curly brace from `x1,y1` to `x2,y2`, its point `depth` out on the `side` given.
- `text`: words from `text` or the body; see `text`.
- `image`: a picture from `src` or `data`, its top-left corner at `x,y`; see `src`.

Only `rect`, `circle`, `ellipse` and `polygon` take a `fill`.

### x

Positions are measured from the top-left corner of the canvas, or of the block in a layer: `x` across, `y` down. A bare number is mm; `mm`, `dots`, `ch` and `line` work too. `%` is of the canvas's width for `x`, `x1`, `x2`, `w`, `r`, `corner`, `stroke` and `depth`, and of its height for `y`, `y1`, `y2` and `h`. A negative value counts as 0. Anything outside the canvas is cut off.

What `x,y` marks depends on the shape: the centre of a circle, ellipse or arc; the top-left corner of a rect or image; for one line of text, the middle of the line at its left, centre or right, as `align` says; for a text block (`w`), its left edge and middle.

### style

`dashed` and `dotted` space their dashes and dots by the stroke. `double` is two thin lines, one each side of where a single line would run. `thick` is at least 4 dots, whatever the `stroke`. `wavy` and `zigzag` swing 3 dots each side of the line. Every shape drawn with a line takes every style: lines, paths, rects, circles, ellipses, polygons, arcs and braces.

### stroke

A bare number is mm here, so `stroke=1` is a line 8 dots thick on a 203 dpi printer, and warns: give thin lines in dots. The default, `2dots`, is about the least that reads on thermal paper. `stroke=0` draws a filled rect, circle, ellipse or polygon without its edge, just the fill; on a shape with no fill, or one that is only a line, it warns and nothing is drawn.

### fill

The same patterns as a box's `fill`: dots, lines and greys made of dots, since a thermal printer has no grey. The fill goes up to the shape's edge and the outline is drawn over it. `paper` clears what's under the shape, so it covers the shapes drawn before it: the [ribbon](canvas.md#ribbon) example puts its band over its tails this way.

### points

Pairs `x,y` with spaces between, in quotes: `points="10%,80% 50%,20% 90%,80%"`. Each value is a length, as for `x` and `y`. A pair that isn't two lengths is skipped. A path needs at least two points and is left open; a polygon joins its last point back to the first.

### arrow

A head is a filled triangle with its tip on the end point, 7 strokes or 3 mm long, whichever is more, but never longer than the line (or half of it, with two heads). The line stops where the head starts.

### from

Degrees run clockwise from east (3 o'clock): 90 is straight down, 180 west, 270 up. The arc runs clockwise from `from` to `to`; when `to` is less than `from` it carries on round through 0, so `from=300 to=60` is the right-hand side. Whole numbers only.

### text

With `text=` a text shape is an item: `{draw text x=50% y=50% text=Total/}`. Without it, it's a block, `{draw text …}Total{/draw}`, and the body can hold modes such as `{bold}`.

Without `w`, it's one line, which doesn't wrap; a body of several lines draws only the first. `y` is the middle of the letters, and `align` puts their left, centre or right at `x`. With `w`, it's a block that wide, laid out like any text: it wraps and keeps the lines as written, `x` is its left edge, `y` its middle, and `align` sets the lines inside it. `{raw}` can't go in drawn text.

### src

`src` is a file or a URL and `data` the picture itself in base64, as for `{image}`. Give `w` or `h` and the other follows the picture's shape; give both and it fits inside them, keeping its shape, centred; give neither and it's its own size, shrunk to the canvas's width if wider. Its top-left corner is at `x,y`.

## Native or raster

Always raster.
