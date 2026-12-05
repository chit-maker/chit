# Your first chit

## Write it

Save this as `hello.chit`:

```chit
{{#include hello.chit}}
```

- `{center}…{/center}` centres what's inside; `{big}` is double width and height; `{bold}` is bold.
- `{leader}` fills the rest of the line with dots, so the price ends at the right edge.
- `{icon star}` puts a small star in the line.
- `{rule}` draws a line across the paper, and `{cut}` cuts it.

## Preview it

```
chit preview hello.chit -o hello.png
```

![The preview: Hello in large bold type, Flat white with dots to 4.50, a star and Muffin of the day with dots to 5.00, and a line across](hello.png)

The preview is what the printer will print, drawn from the same bytes it gets. The blank paper at the top is the gap between the printer's blade and its print head, which every piece starts with. Give `--printer myprinter.toml` to have the preview follow your printer's behaviour.

## See how it will print

```
chit explain hello.chit
```

```text
native  Hello
native  Flat white..................................4.50
native  ▣ Muffin of the day........................5.00  (icons as defined characters)
native  ────────────────────────────────────────────────
native  cut

5 native, 0 raster.
```

Each line is printed one of two ways. **Native** lines use the printer's own font and commands: fast and sharp. **Raster** lines are drawn by chit and sent as an image, their ordinary text in a font made to look like the printer's. Here everything is native: the printer has no star, so chit sends it as a character of its own, defined for this job, and the line stays in the printer's font. A line chit has to draw, such as one in an outline font, shows as `raster`, with the reason. See [Native or image](../guide/native-or-image.md).

## Check it

```
chit check hello.chit
```

```text
0 errors, 0 warnings
```

Nothing wrong. Now make a mistake: misspell `{center}` as `{cetner}`:

```chit
{cetner}{big}{bold}Hello{/bold}{/big}{/center}
Flat white{leader}4.50
{icon star} Muffin of the day{leader}5.00
{rule}
{cut}
```

`check` says where, and what you probably meant. The typo also leaves `{/center}` with nothing to close, which is a second, smaller problem:

```text
error[C001 unknown-tag]: unknown tag `cetner`
  --> hello.chit:1:1
  |
1 | {cetner}{big}{bold}Hello{/bold}{/big}{/center}
  | ^
  help: did you mean `center`?
warning[C003 mismatched-close]: `{/center}` closes nothing
  --> hello.chit:1:38
  |
1 | {cetner}{big}{bold}Hello{/bold}{/big}{/center}
  |                                      ^
  help: there's no open `{center}` here
1 error, 1 warning
```

Every problem has a [code](../reference/diagnostic-codes.md); `--hints` shows hints too, and `--format json` gives the same as data. See [How problems are reported](../problems/reporting.md).

## Print it

On a network printer:

```
chit print hello.chit --to 192.168.1.100:9100
```

`chit print` waits a moment after sending, to read anything the printer says back: see [Connecting to your printer](../printers/connecting.md).

On a USB printer, `chit usb` lists the printers plugged in, each with its address, and you print to that:

```
chit usb
chit print hello.chit --to usb:0416:5011
```

On Linux, print to its device file instead: `--to /dev/usb/lp0`. See [By USB](../printers/connecting.md#by-usb).

## Use your printer's settings

Without settings, chit builds for an 80 mm printer that does what Epson documents. Yours may be narrower, have other code pages, or get something wrong. Copy the nearest file from the repository's `printers/` folder, point its font paths at the repository's `fonts/` (they're relative to the settings file), and give it to every command:

```
cp printers/generic-80mm.toml myprinter.toml
chit preview hello.chit --printer myprinter.toml -o hello.png
chit print hello.chit --printer myprinter.toml --to 192.168.1.100:9100
```

On a 58 mm printer (`generic-58mm.toml`), the same chit fills 32 characters instead of 48: the leaders shorten and the rule fits the narrower paper, with nothing in the chit changed. [Set up your printer](printer.md) prints a test sheet and records what your printer does.
