<!-- The reference text for `{field}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

For forms: `Name: {field}`. The box is 5.25 mm tall (42 dots at 203 dpi), room to write in by hand, with a 2-dot line, whatever the size of the text around it.

- **The label is ordinary text** before it, at whatever size the text is; a normal-size label reads well beside the box.
- **`height=`** makes it taller or shorter (`height=12mm` for a signature), and **`stroke=`** changes its line.
- **The line is as tall as the field needs.** The box's foot is at the foot of the text's descenders, and it reaches up from there: a line of `1x` text with a field takes 51 dots of paper where one without takes 30. At `{big}` the text's own line has room for it. In a table, the label's cell is shorter than the field's, so give the table `valign=bottom` to put them on one line.
- **It fills the rest of the line** (or of the box or cell it's in), as a `{leader}` does. Several fields on a line share what's left equally, and so does a leader with them.
- **`width=`** gives it a fixed width instead, and it then wraps like a word.
- **It's never narrower than 8 `ch`.** If the text before it leaves less, that text wraps, and the field (with anything after it) goes on its last line, or on a line of its own.
- **A line with a field that fills is a line of its own,** even when `wrap` joins a paragraph.

## Options in detail

### width

In `ch`, `%`, `mm` or `dots`; a bare number is `ch`, and `%` is of the line, box or cell the field is in. A field with a width doesn't fill, so text can follow it and it wraps like a word. `ch` stays the mono cell, so `width=6ch` is the same width at `{big}`. Wider than the space, it's shortened to fit, with a warning; `width=0` warns and prints nothing.

### height

In `mm`, `dots` or `line`s; a bare number is lines. The default was found by writing in fields on paper: about 5 mm takes ordinary handwriting. A signature wants more, `height=12mm`. The line is as tall as the field needs, so a taller field takes more paper. `height=0` warns and prints nothing.

### stroke

As a `{rule}`'s: in `dots` or `mm`; a bare number is lines, and warns. `stroke=0` warns, and the field is blank space to write in.

## Native or raster

Always raster: the printer's own characters can't draw a box around blank space, so a line with a field becomes a raster band. With `raster=never` it prints as a line of `_` instead.
