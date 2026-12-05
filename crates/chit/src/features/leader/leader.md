<!-- The reference text for `{leader}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

For a simple two-column list, such as a menu or price list. Each line is laid out on its own: things line up only because they share the right edge. For real columns, use a table with `leader=`.

A line that's drawn (Hebrew, Thai, an icon the printer can't define) has the same fill as a native one: the printer's characters, each in a whole character's place across the line, so the dots of a run of lines are in the same columns, and the text reaches both edges, however each line prints.

One leader per line. If the text doesn't fit, the left part wraps, and the leader and the right part go on its last line.

**A line to write on.** The printer underlines spaces too, so `{underline}Card number{leader char=" "}{/underline}` underlines the label and the rest of the line: a thin line right under the text, to the edge of the paper, box or cell, native and taking no extra paper. It's only the printer's underline, solid and 1 dot thick (2 with `underline=double`); for another style or weight, a `{rule height=…}` under the label is drawn and takes a few dots more (see [`{rule}`](rule.md)).

## Options in detail

### char

Any character the printer has keeps the line native; one it lacks (`→`) makes the line raster, and one no font has prints as boxes, with a warning. A pattern (`char=-=`, `char=". "`) is laid on a grid of whole characters from the left edge of the paper, box or cell (the right edge in a right-to-left line, where it starts), so its characters fall in the same columns on every line. `char=" "` fills with spaces: plain left and right on one line. An empty `char=` warns and prints dots.

## Native or raster

Native: the gap is filled with repeated characters.
