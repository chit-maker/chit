<!-- The reference text for `{barcode}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

A barcode is its own line, placed by the current alignment. Data its `type` can't hold is an error, checked before printing: lengths, characters and check digits. The printer takes at most 255 bytes of barcode data. A printer acts on a real-time command (`10 04`, `10 05` or `10 14`: a status request, the cash drawer, power off) wherever it comes, even inside a barcode's data, so code128 data whose control characters would send one is an error, and the barcode is left out. Digits never do: where a set C pair `16` would come before `04`, `05` or `20`, the next digit goes in set B, which scans the same.

## Options in detail

### type

`code128` takes any ASCII and suits most things. It picks its code sets itself (C for runs of digits, A for control characters, B otherwise), so it's as short as it can be. `code39` takes capitals, digits, space and `- . $ / + %`, and is wider; its text shows the `*` at each end. `ean13`, `ean8` and `upca` are product numbers of 13, 8 and 12 digits, the last a check digit: leave it off and it's added, give a wrong one and it's an error whose hint has the right one. `itf` takes an even number of digits. Anything else a type can't take is an error. `code128` data with a `{` in it is always drawn (see Native or raster).

### height

The bars only: the text adds a line above or below. 60 dots is 7.5 mm at 8 dots a mm. Outside 1-255 is a `bad-value` warning and is taken as the nearest.

### width

The thinnest bar and space; the wider ones grow with it, so the whole barcode does. Wider bars scan more surely, from further off. A barcode wider than its space is a `does-not-fit` warning: the printer may cut it off or skip it. Turned on its side at `width=2`, it's a `turned-barcode` hint to use `width=3` (see below). Outside 2-6 is a `bad-value` warning and is taken as the nearest.

## Native or raster

Native (`GS k`) when the printer has barcodes (`native_barcode`), raster otherwise. A `code128` barcode whose data holds `{` is always drawn, on every printer: the printer's own Code 128 takes `{` as the start of a command, and Epson's way of sending one (`{{`) scans wrongly on some printers. Under `raster=never` it's left out, with a `cannot-draw` warning, rather than sent to scan as something else. Turned on its side (in a `{turn 90}` or `{turn 270}`), it's drawn, and its bars lie across the paper, where heat makes them print thicker and the spaces between them thinner: each bar is drawn `bar_shave_dots` thinner (a printer setting, default 1), never losing a whole bar. If a turned barcode won't scan, print test T6, `chit printer test kitchen.toml T6`: three turned barcodes, each thinned a different amount, to scan with a barcode scanner or a scanning app (a phone's camera app may not read barcodes), and pick the one that scans best. It keeps its size; `width=3` scans more surely. The turned drawing is placed by the alignment outside the turn, as an upright barcode is.
