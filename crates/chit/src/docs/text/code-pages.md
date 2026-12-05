## Code pages

Native text prints from the printer's code pages (`ESC t n`). Which pages a printer has, and the
number for each, go in the printer settings. Without `[codepages]` it's CP437 only, as page 0.

```toml
[codepages]
cp437  = 0
cp1252 = 16
cp850  = { page = 2, changes = { 0xD5 = "€" } }    # where this printer's copy differs

[codepages.katakana]                               # a page of the printer's own
page = 1
base = "cp437"                                     # optional: the page it starts from
chars = { 0xA1 = "｡", 0xA2 = "｢", 0xB1 = "ｱ" }
```

- **A standard page** is its name and its number. Built in: cp437, cp737, cp775, cp850, cp852, cp855, cp857,
  cp858, cp860, cp861, cp863, cp865, cp866, cp869, cp1250, cp1251, cp1252, cp1253, cp1254 and cp1257.
- **`changes`** lists the bytes this printer prints differently from the standard; the rest stay standard.
- **A page of your own** has any other name, and `chars`: byte to character. Without `base`, it has ASCII and the bytes listed.
- **Bytes are written in hex,** `0xD5` (or `"0xD5"`), from `0x20` to `0xFF`; each character is exactly one.
- **A character prints natively if any listed page has it.** chit stays on a page while it has the characters, and switches
  (mid-line if need be) to the page that goes on longest; between equals, the one listed first. The sender's page is put back after the block.
  `chit explain` names the pages a line used besides the first.
- **A character no page has** makes its line raster, drawn in a font from the printer settings: see [Languages](languages.md).
- **Mistakes** (an unknown page or `base`, a page over 255, two names with one number, an unknown option) stop the settings loading, with the line.
- **A byte that prints nothing usable** on this printer is a change to `""`: `cp1252 = { page = 16, changes = { 0xA4 = "" } }`.
  That page no longer has the character, so chit prints it from another page that has it, or draws it.
- **Test T5, `chit printer test kitchen.toml T5`,** prints each row of bytes 0x80-0xFF of each listed page, by the printer
  and drawn by chit under it; `chit printer test kitchen.toml T5 cp1252` prints only that page. Answer with the characters that differ (`chit printer set kitchen.toml T5=cp1252:A4,B5`) and chit
  writes each as a change to `""`. Print it when a character comes out wrong ([The printer tests](printer-tests.md)).

### Double-byte characters

Many printers have Chinese, Japanese or Korean built in: most made in China (Xprinter, Rongta, Gprinter and their
like) and Epson's Asian models. Name the set the printer's font has, and those characters print natively in its own
font, 24x24 on most printers (two cells wide), in double-byte mode (`FS &` on, `FS .` off):

```toml
double_byte = "gbk"
double_byte_size = "24x24"    # the default; "16x16" or "20x20" on some 58 mm printers
```

| Set | Writing | Characters |
|---|---|---|
| `gb2312` | Simplified Chinese | GB 2312: both bytes 0xA1-0xFE |
| `gbk` | Chinese | GBK, GB 18030's two-byte part: GB 2312 and the traditional forms. Not GB 18030's four-byte codes, which printers' fonts don't have, so a character only those reach is drawn. `gb18030` is read as `gbk`, with a warning |
| `big5` | Traditional Chinese | Big5 |
| `shift_jis` | Japanese | JIS X 0208 in Shift-JIS, selected with `FS C 1` once a block and JIS (`FS C 0`, the default) put back after (neither sent with `lacks = ["FS C"]`) |
| `ks_c_5601` | Korean | KS C 5601 (EUC-KR): its 2,350 Hangul syllables and hanja |

- **Only full-width characters** print from the set: ideographs, kana, Hangul, CJK punctuation and full-width forms,
  in `mono` text. Narrow ones the set also has (Latin, `¥`, Greek) stay on the code pages, one cell wide.
- **A line mixing them stays native.** chit turns double-byte mode on around each run of them and off after, so
  code-page bytes from 0x80 are never read as half a character, and a space between two runs goes outside it too
  (in Epson's JIS mode a space inside prints full-width). Wrapping, alignment, leaders and table columns measure each
  at `double_byte_size`'s width: two cells at the default 24 dots. A gap spaces can't make beside a narrower cell is
  a move to the dot (`ESC $`), so the line still reaches the right edge.
- **`double_byte_size`** is the font's cell at `1x`, width x height in dots, each 8 to 48: `"24x24"` (the default),
  or `"16x16"` or `"20x20"` on printers with a smaller font. A cell less than 24 dots tall sits on the bottom of the
  line. Any other value stops the settings loading.
- **Spacing:** before a block's first double-byte character chit sends `FS S 0 0` (no space beside each), as it
  measures them, whatever an earlier job left.
- **Sizes** go to both `GS !` and the double-byte mode `FS !` (double width and height), `GS !` last, since the last of
  the two counts; underline to `FS -` as well as `ESC -`. Bold and inverse apply to every character.
- **A character the set lacks** makes its line raster, drawn from the `fallback` fonts, as a code-page miss does;
  `chit explain` says which character. `mono-small` text, outline fonts and fractional sizes are drawn too.
- **The preview** reads the bytes in the set and draws each character in a `double_byte_size` cell, with `FS S`'s
  spacing beside it, from the first `fallback`
  font that has it, or as a box with a warning. Without `double_byte` (the default) these characters are drawn, which
  works on any printer.
- **An unknown set** stops the settings loading.
