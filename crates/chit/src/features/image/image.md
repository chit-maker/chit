<!-- The reference text for `{image}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

Placement follows the current alignment. There are no separate assets: to reuse an embedded picture, put it in a macro (`{def logo}{image data=…}{/def}`). Definitions may sit at the end of the chit, like footnotes.

## Options in detail

### src

A file is found from the chit's own folder. A URL is fetched once a run, however often it's used. The caller decides what may be read: `--no-files` and `--no-urls` turn them off, `--files DIR` keeps files to some folders (looked in after the chit's own), and URLs are kept to a size and a time. Under `--safe` neither is read unless allowed, URLs never from the local network, and a parameter's value can't choose either. A picture that can't be read is an error, and nothing prints in its place. See [Security](../security.md).

### data

Spaces and line breaks in it are ignored, so the body can hold it wrapped at 76 characters. Data that isn't base64, or isn't a picture, is a `bad-image` error.

### width

`mm`, `ch`, `dots`, or `%` of the space; a bare number is `ch`. With no `height`, the height follows, keeping the picture's shape. In an `auto` table column, a `%` width counts at the picture's own size when the column is sized, then is that part of the column. Wider than the space, it's shrunk to fit with a `does-not-fit` warning. A picture is scaled smoothly, then dithered, so it needn't be drawn at the size it prints.

### height

A length as for `width`, but a bare number is lines, and `%` is an error: a line has no height to take it from. Give it in `mm` or `dots`.

### fit

Only when both `width` and `height` are given. `contain` fits the whole picture inside them, centred, leaving white where the shapes differ. `cover` fills them and crops what's over.

### dither

A thermal printer has no grey, only dots. `floyd` (Floyd-Steinberg) spreads each dot's error to its neighbours: the smoothest for photos. `ordered` uses a regular 4x4 pattern, steadier for flat greys. `threshold` makes each dot black where the picture is darker than half grey, for line art and pictures already black and white.

## Native or raster

Always raster. A printer acts on a real-time command (`10 04`, `10 05` or `10 14`: a status request, the cash drawer, power off) wherever it comes, even inside a picture's data. So where the bytes of a picture (this one, or anything drawn) would hold one, chit clears the one dot of its `10` byte, a lone dot in a light patch, with a warning that counts them; the preview shows the dots as sent. Photos often need a few.
