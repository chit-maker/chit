<!-- The reference text for `{raw}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

The current line is printed first, so the bytes land at the start of a line. Chit doesn't understand most bytes, so after them it sends the settings it tracks (bold, underline, alignment, size…) again: raw bytes can't change those for what follows, and anything else they change stays changed. Each gets a hint. Bytes that are only commands known to change no print settings (beep, cash drawer, status) are quiet: no hint, and nothing re-sent. A real-time command in the bytes (`DLE ENQ`, `DLE DC4`: recover, clear the buffers, open the cash drawer, power off; or any `10 04`, `10 05` or `10 14` hidden inside another command) is sent as written, with a warning that names it: the printer acts on it as soon as it arrives, wherever it is. A status request on its own (`DLE EOT n`, what `{status}` sends) is quiet. Not allowed inside a canvas. The caller can turn it off (`--no-raw`, and `--safe`, where `--raw` turns it back on), and with it `{drawer}`, `{beep}` and `{status}`, which send raw bytes; `chit serve` has it off unless asked. Under `--safe` a parameter's value can't give the bytes. See [Security](../security.md).

## Options in detail

### bytes

Pairs of hex digits, in either case. Spaces are optional, so `{raw 1b 42 02 01}` is `{raw 1b420201}`. An odd number of digits, a letter that isn't hex, or a `0x` prefix is an error, and nothing is sent. So is `{raw}` with no bytes.

## Native or raster

Always native: the bytes are sent as they are.
