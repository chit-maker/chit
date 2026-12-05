# The settings file

A printer's settings are a TOML file: what the printer is, what it has and what it gets wrong. The chit you write never holds a printer fact; this file does, and chit builds for it. Give it to any command with `--printer`, or set `CHIT_PRINTER` to it once ([Where chit sends](connecting.md#where-chit-sends)):

```
chit preview order.chit --printer kitchen.toml -o order.png
```

Every setting is optional: one left out takes its default, and with no file at all chit assumes an 80 mm printer that does what Epson documents, but for three things it keeps safe until the settings say otherwise: it draws QR codes, barcodes and box lines itself (`native_qr`, `native_barcode` and `native_box_lines` are `false`), which works on every printer. A key chit doesn't know, or a value it can't read, stops the file loading, with the line.

[`chit printer new`](../commands/printer.md) writes a settings file, and the tests `chit printer` prints find most values: the quick check (T1 to T4) when setting a printer up, and the troubleshooting tests (T5 to T10) when something prints wrong. `chit printer set` writes their answers, or any setting, into the file, changing only those values ([Set up your printer](../start/printer.md), [The printer tests](../reference/printer-tests.md)).

## Start from an example

The repository's `printers/` folder has settings files to copy and edit, each commented on what its settings mean:

| File | For |
|---|---|
| `generic-80mm.toml` | An 80 mm printer (576 dots). Every setting, as Epson documents its printers: chit's defaults, but with the printer's own QR codes, barcodes and box lines. |
| `generic-58mm.toml` | A 58 mm printer (384 dots). |
| `generic-chinese-80mm.toml` | An 80 mm printer with Chinese built in (`double_byte = "gbk"`), and a fallback font for what the set lacks. |
| `generic-japanese-80mm.toml` | An 80 mm printer with Japanese built in (`double_byte = "shift_jis"`), and a fallback font. |

Copy the nearest one next to your chits, change `name`, and fix the font paths: they're relative to the settings file, and point at the repository's `fonts/`. Then print the quick check (`chit printer check`) and record what your printer does.

## The paper

| Setting | Default | |
|---|---|---|
| `name` | `"default"` | What the printer is called. |
| `address` | none | Where the printer is, as `--to` takes it: `address = "192.168.1.100:9100"`, `"usb:0416:5011"` or `"/dev/usb/lp0"`. Everything that sends with this file, `chit print`, `chit printer check` and `test`, `chit logo` and `chit serve`, sends there when neither `--to` nor `CHIT_TO` says where. `chit printer new --to` writes it. See [Connecting to your printer](connecting.md#where-chit-sends). |
| `width_dots` | `576` | The printable width in dots: 576 on an 80 mm printer at 203 dpi, 384 on a 58 mm one. Every width in a chit is measured against it. |
| `left_offset_dots` | `0` | Dots from the left of the print area where chit's output starts. |
| `dots_per_mm` | `8.0` | Dots per millimetre: 8 at 203 dpi. This is what `mm` means in a chit. |

## Text

| Setting | Default | |
|---|---|---|
| `line_pitch_dots` | `30` | One `line`: the line pitch of native text, in dots, sent as `ESC 3 n`. No test sets it. A printer never steps less than its own minimum (`min_line_dots`), so a value below that prints at the minimum. |
| `min_line_dots` | `24` | The least a line of text steps down, in dots, whatever chit asks: 24, the characters' height, on Epson printers. Some printers step more; above 24, native box and table lines wouldn't join, so chit draws them whatever `native_box_lines` says (under `raster=never` they stay native, and chit warns: `box-lines-gap`, C051). At least 24. |
| `native_box_lines` | `false` | The printer's own box-drawing lines join, one row under the next, so boxes and tables of plain text print as its characters. `false`: chit draws box and table lines, which always join. Test T3. |
| `raster_font` | `"printer-a"` | What `mono` text is drawn in when its line is an image: `printer-a` (Chit Printer A, made to look like the printer's Font A) or `spleen`. |
| `raster_baseline_offset` | `0` | Rows to move drawn text down, so it lines up with the printer's own on the same receipt. Test T7. |
| `merge_raster` | `true` | Join drawn lines that follow each other into one image. |
| `smallest_text_mm` | `2.1` | How small `overflow=fit` may shrink text, in mm of its height. Test T8. |
| `native_upside_down` | `false` | The printer has upside-down mode (`ESC {`), and turns its own text with it: a `{turn 180}` is then sent as text, its lines last first, with pictures and codes in it drawn turned by chit. `false`: the turned block is one picture. Off unless set, as not every printer has it. Test T10. |

## Characters

| Setting | Default | |
|---|---|---|
| `[codepages]` | CP437 only, as page 0 | The code pages the printer has, and the `ESC t` number that selects each: `cp1252 = 16`. Chit chooses among them as it goes, the one listed first winning a tie. A page that differs from the standard on this printer lists its `changes` (`""` for a byte that prints nothing usable, which test T5 writes); a page of the printer's own gives its `chars`. See [Code pages](../reference/code-pages.md). |
| `double_byte` | unset | The double-byte set the printer's font has for Chinese, Japanese or Korean: `gb2312`, `gbk`, `big5`, `shift_jis` or `ks_c_5601`. Characters in it print natively, in double-byte mode (`FS &`); without it they're drawn. `gb18030` is read as `gbk`, with a warning (`setting-renamed`, C053). See [Languages](../reference/languages.md#chinese-japanese-and-korean). |
| `double_byte_size` | `"24x24"` | The double-byte characters' size at `1x`, in dots, width by height: `"24x24"` (two Font A cells), or `"16x16"` or `"20x20"` on some 58 mm printers. Each from 8 to 48. |

## Codes

| Setting | Default | |
|---|---|---|
| `native_qr` | `false` | The printer makes QR codes itself (`GS ( k`). `false`: chit draws them, which works on every printer. Test T1. |
| `native_barcode` | `false` | The printer makes barcodes itself (`GS k`). `false`: chit draws them, which works on every printer. Test T2. |
| `bar_shave_dots` | `1` | Dots taken off each bar of a barcode turned on its side, where heat along the feed makes bars print thicker. Test T6. |

## Cutting

| Setting | Default | |
|---|---|---|
| `has_cutter` | `true` | The printer has a cutter. `false`: `{cut}` feeds the paper to the tear bar instead. Test T4. |
| `feed_before_cut_mm` | `3.0` | Blank paper left below the last line at a cut, in mm. Test T9. |
| `blade_gap_mm` | `14.0` | From the print head to the blade, in mm: the blank at the top of each piece, and the gap a cut in the middle of a chit leaves. |

## What the printer gets wrong

| Setting | Default | |
|---|---|---|
| `quirks` | `[]` | What this printer does that others don't, by name. Chit works round each, and the preview draws it as the printer prints. A name chit doesn't know does nothing, with a warning that suggests the nearest it knows (`unknown-quirk`, C077). |
| `lacks` | `[]` | Commands the printer doesn't have, spelt as the preview's notes spell them (`"GS ( L"`, `"ESC L"`), or `"page mode"` for all of those. Chit works without them where it can: on a printer that lacks `ESC &`, icons are drawn as pictures; on one that lacks `GS ( L`, chit never sends it, so give logos numbered keys (`FS q` / `FS p`): a two-character key is drawn from its file, with a warning (`no-graphics-logo`, C078), and `chit logo upload` refuses one. The preview doesn't draw them (`preview-printer-lacks`, C050). [The preview](../reference/preview.md) lists the names. |

The quirks:

| Quirk | The printer |
|---|---|
| `fs_p_ignores_align` | Prints numbered logos (`FS p`) at the left whatever the alignment: chit places them with the left margin (`GS L`) instead. Print a numbered logo centred to see (`chit logo upload` says how). |
| `esc_v_sizes_garbled` | Garbles turned characters (`ESC V`) with a size. |
| `barcode_text_turns_alone` | Upside down (`ESC {`), turns a barcode's text to the other side of the paper, while its bars stay. |
| `esc_at_keeps_defined_chars` | Keeps defined characters (`ESC &`) after a reset (`ESC @`), though switched off. |
| `codes_lost_after_picture` | Loses a barcode or QR code sent straight after a picture (`GS v 0`): the barcode prints its data as text, the QR code nothing. Chit sends `ESC J 0` (a feed of no dots) between them, and before a stored logo after a picture too, though only barcodes and QR codes were tested. |
| `send_fs_dot_on_connect` | Needs `FS .` (Kanji mode off) at the start of each chit block. |

[Printers that get things wrong](../reference/printers-that-get-things-wrong.md) says how chit and the preview treat them.

## Fonts

`[fonts]` names outline fonts, for `{font=name}`, and the fonts to look in for characters the printer can't print, such as a script chit draws:

```toml
[fonts]
display = { regular = "fonts/ChitDisplay-Regular.ttf", bold = "fonts/ChitDisplay-Bold.ttf" }
jp = "fonts/NotoSansJP-Bold-subset.ttf"
fallback = ["jp"]
```

| Key | Default | |
|---|---|---|
| any name | none | A font: one file, or `{ regular = …, bold = … }`. Without a `bold` file, bold is the regular one drawn heavier. |
| `fallback` | `[]` | The fonts to look in, in order, for a character the current font lacks, before the emoji font chit carries. |

Paths are relative to the settings file. A file that's missing or isn't a font is a `bad-font` warning. See [Fonts](../reference/outline-fonts.md).

## Logos

`[logos]` lists the logos the printer holds in its flash memory, by key, and the file each came from. [`chit logo upload`](../commands/logo.md) stores one and writes its entry:

```toml
[logos]
A1 = "logos/shop.png"
B2 = { file = "logos/stamp.png", dither = "floyd", width = "40mm" }
```

| Key | Default | |
|---|---|---|
| `file` | | The picture, relative to the settings file. A plain string is just this. |
| `stored` | `true` | The printer holds it. `false`: chit always draws the file instead. |
| `dither` | `"threshold"` | How grey becomes black and white: `threshold`, `floyd` or `ordered`. |
| `width` | the picture's own | Its width: `mm`, `dots` or `%` of the paper. |
| `inverse` | `false` | Swap black and white. |

A key is two characters (`A1`, NV graphics) or a number from 1 to 255 (older NV bit images). See [Stored logos](../reference/stored-logos.md).

| Setting | Default | |
|---|---|---|
| `logo_max_bytes` | unset | The most logo data, in bytes (width times height over 8), the printer stores at once: one NV graphics logo, or all the numbered logos together, since `FS q` stores them in one go. `chit logo upload` refuses more before writing anything, and says a `--width` that fits. Unset: no limit. |

## Limits

`[limits]` raises how much paper one job may use, for this printer. A job over a limit isn't printed at all ([Limits](../security.md#limits) says how the paper is measured):

| Key | Default | |
|---|---|---|
| `job` | `"2000mm"` | The paper the whole job uses. |
| `cuts` | `20` | How many times it cuts: a whole number. |
| `feed` | `"500mm"` | One `{feed}`. |
| `picture` | `"1000mm"` | One picture's height. |

Lengths are in quotes, in `mm` or `dots`. Raise them for a printer that prints long jobs:

```toml
[limits]
job = "5000mm"
cuts = 40
```

`--limit job=5000mm` raises one for a single run instead, over what the settings say. A chit can never raise its own.
