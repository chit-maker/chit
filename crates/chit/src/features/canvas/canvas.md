<!-- The reference text for `{canvas}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

Inside a canvas the default unit is mm, and `%` is of the canvas. Shapes are drawn in order, so a later one goes over an earlier one. Text outside a `{draw}` is ignored, with a warning. Macros over `draw` make reusable pieces, such as the stops and legs of a route diagram.

## Options in detail

### height

A bare number is mm, as everywhere inside a canvas: `height=30` is 30 mm. `dots` and `line` work too. A canvas has nothing for a `%` height to be a share of, so give a length.

### width

A bare number is mm. `%` is of the space the canvas is in: inside a box or a table cell, the space inside it. A canvas narrower than the line follows the current alignment, so `{center}` centres it. One wider than the space is cut to fit.

## Native or raster

Always raster.
