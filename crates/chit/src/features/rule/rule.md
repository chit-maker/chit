<!-- The reference text for `{rule}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

`{rule}` draws a horizontal line to separate parts of a chit: the header from the items, the items from the total, a ticket from its stub. It always takes a line of its own.

By default it runs the full width of where it sits: the paper, or the inside of the box or table cell it's in. `width=` makes it shorter, and a shorter rule follows the current alignment unless `align=` says otherwise.

A rule is a `draw line` that sits in the text flow, so it uses the same line styles as drawings and box borders. `char=` repeats a character or a short pattern in the printer's own font instead, for the classic `****` or `-=-=-=` look. `icon=` puts an icon at the start, which turns a dashed rule into a tear line.

## Options in detail

### style

`solid` and `double` print as the printer's own `─` and `═`, so they stay native. The others aren't in any code page, so they're drawn, exact to the dot. Two style names in one rule (`{rule dashed dotted}`) is an error.

### char

The characters print in the printer's own font, so the rule stays native. A pattern repeats in whole characters and is cut off at the end. Quote it if it has a space or `=` in it: `char=". "`, `char="="`. A character the printer lacks makes the rule raster, and one no font has prints as a box, with a warning. `char=` overrides `style=` and `stroke=`, and an empty `char=` warns and prints an ordinary rule.

### width

In `ch`, `%`, `mm` or `dots`; a bare number is `ch`. A `%` is of the box or cell the rule is in, not the paper. A native rule is whole characters, so it rounds down to the character; a drawn one is exact. Wider than the space, it's shortened to fit, with a warning; `width=0` warns and prints nothing.

### stroke

A rule with `stroke=` is always drawn (raster), even a solid one, so the weight is exact. Give it in `dots` or `mm`: a bare number is lines, so `stroke=4` is a bar four lines tall, and warns. Dashes and dots grow with the stroke. `thick` is at least 4 dots whatever the stroke; on `double`, it widens the gap and the two lines stay thin.

### height

In `mm`, `dots` or `line`s; a bare number is lines, as for `stroke=`. A rule takes a whole line of paper by default; a smaller height (`height=6dots`, `1mm`) gives a rule that sits tight between two lines of text, and a larger one leaves room round it. Any height but a whole line makes the rule drawn, even a solid one. A height smaller than the line itself (its stroke, or the swing of `wavy`, `zigzag` and `double`) is grown to fit it, and one smaller than an `icon=` (24 dots) to fit the icon, each with a warning. `char=` characters have their own height, so `height=` is left out with them, with a warning.

For a line right under a label with no extra paper at all, underline the label and the space after it: `{underline}Card number{leader char=" "}{/underline}`. That stays native, but it's only the printer's underline, 1 or 2 dots and solid (see [`{leader}`](leader.md)).

### icon

Any icon from [`{icon}`](icon.md), 24 dots tall, with the line starting just after it. An icon makes the rule raster. An unknown icon is an error, and the rule prints without it.

## Native or raster

| Rule | Prints | Why |
|---|---|---|
| `{rule}` | native: `─` repeated | a box-drawing character in the printer's font |
| `{rule double}` | native: `═` repeated | the same |
| `{rule char=*}` | native: `*` repeated | any character the printer has |
| `{rule char=-=}` | native: `-=-=…` | a pattern repeats, cut off at the end |
| `{rule char=→}` | raster | `→` isn't in the printer's character set |
| dashed, dotted, thick, wavy, zigzag | raster | drawn as a line, so dashes are exact |
| any rule with `icon=` | raster | icons are images |
| any rule with a `height=` but a whole line | raster | the printer's `─` takes a whole line |

A native rule is made of whole characters, so it rounds down: 80% of 48 columns is 38 characters. A raster rule is exact to the dot.
