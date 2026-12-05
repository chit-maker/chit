<!-- The reference text for `{cut}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

How far to feed is a printer setting (`feed_before_cut_mm`), measured on the config sheet, so you never work it out yourself. A chit doesn't have to end with `{cut}`: without one there's no cut, so a sender can join several chits and cut once.

A cut in the middle of a chit leaves a blank gap as long as the distance from the print head to the blade. On a printer without a cutter, `{cut}` feeds the last line to the tear bar.

## Options in detail

### partial

A partial cut leaves a little of the paper uncut, so the chit stays on the roll until it's torn off; a full cut (the default) drops it. `partial=yes` and `partial=no` work too. Without a cutter, both feed to the tear bar. The preview shows both as the same gap.

## Native or raster

Native: `GS V 65 n` (full) or `GS V 66 n` (partial). Without a cutter, `ESC J` feeds to the tear bar.
