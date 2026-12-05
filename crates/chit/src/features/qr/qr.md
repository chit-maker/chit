<!-- The reference text for `{qr}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

A QR code is its own line, placed by the current alignment. A printer acts on a real-time command (`10 04`, `10 05` or `10 14`: a status request, the cash drawer, power off) wherever it comes, even inside a QR code's data, so data that holds one is an error, and the code is left out. Data whose length would make one (1037 or 1293 bytes) is drawn as a picture, with a warning.

## Options in detail

### data

Any text, sent as UTF-8 bytes: a link, a Wi-Fi login, a vCard. Long data reads better in the body, `{qr}…{/qr}`, which keeps its line breaks but loses the blank space at either end. More data makes a bigger code, more modules across. Too much for a QR code at the `level` asked for is a `bad-value` error.

### size

A module is one square of the code, `size` dots each way. A code too wide for its space is printed at the largest `size` that fits, with a `does-not-fit` warning; one too wide even at `size=1` is an error. A `size` outside 1-16 is a `bad-value` warning and is taken as the nearest.

### level

How much of the code can be damaged or smudged and still scan: about 7% at `L`, 15% at `M`, 25% at `Q` and 30% at `H`. The higher the level, the more modules the same data needs, so the bigger the code.

### quiet

The margin is 4 modules each side, which scanners need to find the code. Only a drawn code takes it from `quiet`: a native code gets the printer's own margin either way, and `quiet` written on one is an `unused-option` warning. `quiet=off` suits a drawn code in a box or cell that leaves room round it already.

## Native or raster

Native (`GS ( k`) when the printer has QR codes (`native_qr` in its settings), raster otherwise, and always raster inside something drawn as an image.
