<!-- The reference text for `{logo}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

The printer settings' `[logos]` say which logos the printer holds and the file each came from (see [Stored logos](stored-logos.md)); `chit logo upload` stores one. A logo is its own line, placed by the current alignment, as wide and tall as its dots times `size`. Wider than its space, it's a `does-not-fit` warning: the printer cuts off what doesn't fit, and drawn it's shrunk to fit.

## Options in detail

### key

Two characters, each a printable ASCII one, name an NV graphic, printed with `GS ( L`: use these. A number from 1 to 255 is an old NV bit image, printed with `FS p`, for printers that only have those or already hold logos stored that way. A key the settings don't list is still sent, with an `unknown-logo` warning, and the preview draws a labelled box. A key that's neither is a `bad-value` error. On a printer whose settings say it lacks `GS ( L`, a two-character key is drawn from its file, or left out if the settings don't list it, with a `no-graphics-logo` warning: give logos numbered keys there.

### size

The printer scales the stored dots itself, so a doubled logo is blocky, dot for dot. These four are all it can do; for a smoother size, store the logo at that size with `chit logo upload --width`.

## Native or raster

Native (`GS ( L` for two-character keys, `FS p` for numbers) on its own line. Drawn from its file inside anything drawn as an image (a box, table, layer or canvas), and always when the settings say `stored = false`, or the printer lacks `GS ( L` for a two-character key.
