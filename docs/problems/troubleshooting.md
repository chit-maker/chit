# Troubleshooting

When the printer doesn't do what you expected. For chit's own warnings and errors, see [How problems are reported](reporting.md) and the [diagnostic codes](../reference/diagnostic-codes.md).

## Nothing prints

### `chit print` says it can't connect

Check the address. Most printers print their address on the self-test page: hold the feed button down while you switch the printer on, and let go once it starts printing. Network printers take jobs on port 9100, so the address is `host:9100`. The computer must be on the same network, and usually on the same subnet: a printer at `192.168.1.100` can't be reached from `192.168.0.x` without a route. See [Connecting to your printer](../printers/connecting.md).

### The printer is plugged in by USB. What address do I give?

Run [`chit usb`](../commands/usb.md): it lists each printer plugged in with the address to give `--to`, such as `usb:0416:5011`.

### Over USB, chit says the printer is busy

A print queue is using it at that moment. Wait for the queue to finish, or pause it, and send again.

### The job was sent, but nothing came out, or it stopped part way

If chit warned that the printer hadn't taken the end of the job, the printer stopped: it's out of paper, or the cover is open. Fix that and print again. A printer that stops on a status question in a picture's data is the reason chit waits after the last byte: see [Why chit waits after sending](../printers/connecting.md#why-chit-waits-after-sending).

## On the network

### The printer prints a "DHCP failed" sheet when it starts, and keeps its default address

Many printers ask for an address for only about 3 seconds. Some routers take longer to answer: they check the address is free first. The printer gives up and falls back to its default address (often `192.168.1.100`).

The simplest fix is to keep the printer on a fixed address. Make sure the router never hands out that address to anything else: start the router's DHCP pool above it. Some printers also turn DHCP off once they have been given an address, and keep that address from then on: the self-test page says whether DHCP is on.

## What prints

Most questions here end in a test: chit prints it with `chit printer test myprinter.toml T6 --to ADDR`, and you record its answer with `chit printer set myprinter.toml T6=B`. Each test says on the paper what to look for and what to answer. [The printer tests](../reference/printer-tests.md) lists them all.

### The preview looks right, but the paper doesn't

The preview is drawn from the bytes the printer gets, so the difference is the printer's. Give chit the printer's settings file (`--printer myprinter.toml`) so the preview follows that printer, and print its quick check (`chit printer check myprinter.toml`, see [Set up your printer](../start/printer.md)). Some printers have known faults: see [Printers that get things wrong](../reference/printers-that-get-things-wrong.md). If yours has one that isn't listed, report it, with a photo of the paper beside the preview.

### QR codes, barcodes or boxes print as pictures, and the printer could make them itself

With no settings saying otherwise, chit draws QR codes, barcodes and box and table lines, which works on every printer. The quick check, `chit printer check myprinter.toml`, has a test for each (T1 to T3): answer yes where the printer's own work, and chit uses them from then on.

### Some characters print as the wrong ones

The printer's code pages differ from the standard ones. Print test T5 for the page the character is in, `chit printer test myprinter.toml T5 cp1252`: each row of that page, printed by the printer with chit's drawing under it. `chit explain` shows which page a line used: it names the page after the line, and a line with none named used the first page the settings list. Without a page, T5 prints every page the settings list. Answer with the characters that differ, such as `T5=cp1252:A4,B5`, and chit draws those from then on. If a whole page is wrong, its number is: fix it in `[codepages]`. See [Code pages](../reference/code-pages.md).

### A barcode printed on its side won't scan

Heat along the paper's feed makes bars that run across the paper print thicker. Print test T6, `chit printer test myprinter.toml T6`, scan each of its three barcodes, and answer with the one that scans most easily (it sets `bar_shave_dots`). You'll need a barcode scanner or a scanning app.

### Drawn words sit higher or lower than the printer's own

Where a line is drawn (an outline font, an emoji, some languages), its words should sit where the printer's own would. Print test T7, `chit printer test myprinter.toml T7`, and answer with the block whose drawn line is evenly spaced between the printed ones (it sets `raster_baseline_offset`).

### Text shrunk to fit is too small to read

`overflow=fit` shrinks a long line to fit, no smaller than `smallest_text_mm`. Print test T8, `chit printer test myprinter.toml T8`, and answer with the smallest text you'd still be happy for a customer to read.

### The cut clips the last line, or leaves too much blank paper

Print test T9, `chit printer test myprinter.toml T9`: three cuts, each after a different amount of blank paper. Answer with the one that sits just clear of the letters (it sets `feed_before_cut_mm`).

### `{cut}` doesn't cut

The printer may have no cutter. The quick check's T4 asks: if the paper wasn't cut, answer `T4=no` (`chit printer set myprinter.toml T4=no`), and `{cut}` then feeds the paper up to the tear bar instead.

### Upside-down blocks print slowly, or not as crisp as the rest

Chit draws a `{turn 180}` block as one picture unless the settings say the printer can turn its own text (`native_upside_down`). Print test T10, `chit printer test myprinter.toml T10`: if the block the printer turned reads the same as the one chit drew, answer `T10=yes`, and turned blocks print as the printer's own text.

### There are gaps between the lines of a box or table

Chit draws box and table lines unless the settings say the printer's own join (`native_box_lines`, set by the quick check's T3). If you answered `T3=yes` and see gaps, answer `T3=no` (`chit printer set myprinter.toml T3=no`), and chit draws them again.

Some printers can't put lines of text closer than 27 dots or so, whatever chit asks, so their box lines never join. Measure the gap and set `min_line_dots` to the height of a character, 24 dots, plus the gap (27 for a 3-dot gap): chit then draws box and table lines whatever `native_box_lines` says. Under `raster=never` they stay text and still gap, with a warning (`box-lines-gap`, C051). See [The settings file](../printers/settings.md).

### Lines are further apart, or closer together, than I expected

One `line` is `line_pitch_dots` (30 by default), and there's no test for it: set it with `chit printer set myprinter.toml line_pitch_dots=32`. A printer never steps less than its own minimum, whatever chit asks (24 dots on Epson's, `min_line_dots`), so a value below that prints at the minimum.

### Some lines print as pictures, and I expected text

Chit prints in the printer's own font where it can, and draws a line as a picture where it can't: an outline font, a character the printer lacks, a turned block. `chit explain order.chit` says which lines are pictures and why. See [Native or image](../guide/native-or-image.md).

## On Windows

### Piped into chit in PowerShell, é and € come out wrong

Windows PowerShell 5.1 reads a UTF-8 file without a byte order mark in the system's own code page, and sends text on to a program in ASCII, so `Get-Content order.chit | chit check -` gives chit the wrong characters before it starts. Give chit the file's name instead, `chit check order.chit`, and it reads the file itself. If it must be a pipe, any of these keep the text:

- PowerShell 7, which reads and sends UTF-8.
- cmd's `type order.chit | chit check -`, which passes the bytes on as they are.
- In Windows PowerShell 5.1, first `$OutputEncoding = [Text.UTF8Encoding]::new($false)`, then `Get-Content -Raw -Encoding UTF8 order.chit | chit check -`.

### Box lines in chit's output show as other characters

Chit writes UTF-8. Printed straight to the console it shows as it should, but piped through PowerShell its output is read in the console's code page, so `─` and other box characters come out as stray letters. Set the console to UTF-8 first: `[Console]::OutputEncoding = [Text.Encoding]::UTF8` in PowerShell, or `chcp 65001` before you start it.
