# Set up your printer

Receipt printers differ in width, in the characters they have, in what they draw themselves and in what they get wrong. A settings file tells chit about yours, so what you write prints the same on each. Setting one up takes a few minutes: make the file, print a short check, record what you see.

## 1. Make a settings file

```
chit printer new kitchen.toml --to 192.168.1.100:9100
```

```text
Looking for the printer at 192.168.1.100:9100... found it.
Chit can't ask a printer its paper width, so:
  Paper width?  1) 80 mm   2) 58 mm   3) other
  > 1
Wrote kitchen.toml: an 80 mm printer at 192.168.1.100:9100, with safe settings.
Chit draws QR codes, barcodes and box lines itself until the quick check
shows your printer does them well.
Next, if you like (4 tests, about 50 cm of paper):
  chit printer check kitchen.toml
```

`--to` checks the printer answers there, and writes it in the file as `address`: from then on, everything that sends to the printer with this file goes there, unless a `--to` says otherwise. See [Connecting to your printer](../printers/connecting.md) for the address. `--width 80mm` (or `58mm`, or the printable width in dots) answers the width question, and is needed where there's no terminal to ask on, as when a program runs chit. The file is commented: the quick check's four settings at their safe values, and the troubleshooting tests' settings commented out at their defaults, each with its test's code.

Then, if you need them:

- **`[codepages]`:** the pages your printer has, and the number for each, from its self-test page. Without it chit uses CP437 alone. Most receipt printers print the self-test page if you hold the feed button down while you switch them on, and let go once it starts printing; the printer's manual says if yours differs. [Code pages](../reference/code-pages.md) says how to write them, and `generic-80mm.toml` in the repository's `printers/` folder has Epson's.
- **`double_byte`,** if the printer has Chinese, Japanese or Korean built in: see `generic-chinese-80mm.toml` or `generic-japanese-80mm.toml` there.
- **`[fonts]`,** for outline fonts and scripts chit draws: paths are relative to the settings file.

[The settings file](../printers/settings.md) has every setting and its default; [Start from an example](../printers/settings.md#start-from-an-example) lists the example files, to copy instead if you'd rather.

## 2. Print the quick check

```
chit printer check kitchen.toml
```

Four tests of what your printer can do itself, about 50 cm of paper. Each has a code, printed large at the start of its heading, says why it's there and what to look for, and ends with its answers as you type them: `T1=yes` or `T1=no`. Each sample is made with the setting its answer would write, so it shows on paper what that answer means. `-o check.bin` writes the bytes instead of sending them, to look at first with `chit preview check.bin`.

| Code | Test | Asks | If yes |
|---|---|---|---|
| T1 | QR codes | Is there a square code? | The printer makes QR codes itself (`native_qr`). |
| T2 | Barcodes | Are there bars? | The printer makes barcodes itself (`native_barcode`). |
| T3 | Box borders | Are the box's sides unbroken? | The printer's own box lines join (`native_box_lines`). |
| T4 | Cutter | Was the paper cut? | There's a cutter (`has_cutter`); without one, `{cut}` feeds the paper to tear off. |

Skip any you're not sure of: its setting stays as it is, which on a new file is the safe one.

## 3. Record what you saw

The foot of the check has the command, with your settings file's name. Type it with the answers you saw, and chit writes the values into the file, changing only those: its comments and everything else stay as they are.

```
chit printer set kitchen.toml T1=yes T2=yes T3=no T4=yes
```

```text
set T1: native_qr = true
set T2: native_barcode = true
set T3: native_box_lines = false
set T4: has_cutter = true
wrote kitchen.toml
```

`chit printer set` sets any other setting the same way (`chit printer set kitchen.toml feed_before_cut_mm=4`): one the file has commented out is set on its own line, uncommented. `chit printer show kitchen.toml` lists the settings in effect, and which the file gives and which are chit's defaults.

When something prints wrong later, a troubleshooting test may find why: `chit printer test kitchen.toml` lists them, with when you'd want each, and `chit printer test kitchen.toml T6` prints one. [The printer tests](../reference/printer-tests.md) and [Troubleshooting](../problems/troubleshooting.md) have them all.

## 4. Use it

Give the settings file to every command with `--printer`. The preview then follows your printer: its width, its code pages, its faults. To try it, save this small receipt as `order.chit`. It ends with `{cut}`, so the printer cuts the paper when it's done; without one, the paper stops where the last line printed and you tear it off.

```chit
{{#include order.chit}}
```

![The preview: Corner Cafe in large bold type, Flat white with dots to 4.50, Banana bread with dots to 5.00, a line across, and Total with dots to 9.50 in bold](order.png)

Then preview it, check how it'll print, and print it:

```
chit preview order.chit --printer kitchen.toml -o order.png
chit explain order.chit --printer kitchen.toml
chit print order.chit --printer kitchen.toml
```

If the printer gets something wrong that no test finds, look for it in [Printers that get things wrong](../reference/printers-that-get-things-wrong.md), and record it in `quirks` or `lacks`.

## 5. Store your logos

A printer can keep logos in its own memory and print them fast and sharp with [`{logo}`](../reference/logo.md). **Storing a logo writes the printer's flash memory, which wears with writes: store each one once, when setting the printer up, never on every print.**

```
chit logo upload shop.png --key A1 --printer kitchen.toml
```

This stores the picture under the key `A1` and writes its entry in the settings' `[logos]`, so the preview can draw it. It checks the printer has room, and waits until the printer has finished writing: don't switch it off before then. `--width 40mm` sets its size, and `--dither` how grey becomes dots. It prints nothing; once it's stored, it says how to see it print:

```text
To see it print: echo '{center}{logo A1}{/center}' | chit print - --printer kitchen.toml
or put {logo A1} in a chit of your own.
If it doesn't print, or prints wrong, set `stored = false` on logos.A1 in kitchen.toml: chit then draws it from its file.
```

Then, in any chit:

```chit
{center}{logo A1}{/center}
```

`chit logo list` shows what the printer holds next to what the settings say, and `chit logo delete A1` removes one; both take `--printer` too. Deleting writes the flash as well. See [Stored logos](../reference/stored-logos.md) and [`chit logo`](../commands/logo.md).

**Keys like `A1` need the newer logo commands (`GS ( L`), which many printers, cheaper ones especially, don't have.** To tell, run `chit logo list --printer kitchen.toml` before storing anything: if the printer gets no reply, it hasn't got them. Such a printer stores logos the older way (`FS q`), and takes a number as the key, from 1:

```
chit logo upload shop.png --key 1 --width 12mm --printer kitchen.toml
```

Then `{logo 1}` prints it. Numbered logos are one list, 1, 2, 3 with no gaps, because `FS q` replaces all of a printer's numbered logos at once: storing one makes chit send every numbered logo in the settings again, so each upload writes them all. The printer can't list them: print one to check it, as the upload says. If a numbered logo prints at the left though centred, the printer's `FS p` ignores the alignment: add `"fs_p_ignores_align"` to `quirks` in the settings, and chit places it with the margin instead.

A logo you'd rather not store can stay a file: [`{image}`](../reference/image.md) draws it with each job, and costs the printer's flash nothing.
