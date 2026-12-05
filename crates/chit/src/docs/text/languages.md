## Languages

Chit prints any language a font has. How it prints depends on the writing.

Every language chit has fonts for, by its English name, its own name, and "thank you", printed on a printer with
Chinese built in (`double_byte = "gbk"`, as most printers made in China have). The first six and the last two
print in the printer's own characters, from its code pages and its Chinese set; the rest are drawn from the fonts
in chit's `fonts/` folder.

{{all-languages}}

**In the printer's own characters.** Text in the printer's code pages prints natively, fast and sharp: English and the
other languages written in Latin letters, Greek, Russian and the other languages written in Cyrillic, Turkish, and the
symbols and box-drawing characters of CP437. Which of these a printer has depends on the pages in its settings (see
[Code pages](code-pages.md)). A line is native while every character on it is on a page.

List each page the printer has with its `ESC t` number. Without `[codepages]` it's CP437 only:

```toml
[codepages]
cp437  = 0     # English, box drawing
cp1252 = 16    # Western Europe: French, German, Spanish…, and €
cp866  = 17    # Russian and the other languages written in Cyrillic
cp1253 = 47    # Greek
```

The numbers are the printer's own and differ between makers (these are Epson's; one printer tested has Greek at
90). Its self-test page lists them, and test T5 (`chit printer test kitchen.toml T5`) prints each page to check.

**Chinese, Japanese and Korean** print natively too on a printer that has them built in, as most printers made in
China do (and Epson's Asian models): say which set it has, and chit uses it, falling back to drawing any character
the set lacks.

```toml
double_byte = "gbk"    # Chinese; or gb2312, big5, shift_jis, ks_c_5601 (see below)
```

**Drawn.** Anything else is drawn as an image, and so is the line it's on:

- Chinese, Japanese and Korean, unless the printer has them built in and its settings say so: then they print
  natively (see [Chinese, Japanese and Korean](#chinese-japanese-and-korean) below). Drawn, they need a font with the
  characters used: the Japanese font in chit's `fonts/` is cut down to kana and a few kanji, so for any text use a
  full one, such as Noto Sans SC, TC, JP or KR.
- Writing that runs right to left: Hebrew, and Arabic, Persian, Urdu and the other languages written in Arabic letters.
- Writing whose letters join or combine: Arabic again; Hindi, Marathi, Nepali and the other languages written in
  Devanagari; Thai. The other writing of India (Bengali, Tamil and the rest) is shaped the same way, but isn't tested yet.
- Emoji, from the emoji font chit carries.

All but emoji need a font that has them in the printer settings, listed in `fallback`. Then they can be written straight
into any text, in any font: a character the current font lacks comes from the first `fallback` font that has it.

```toml
[fonts]
jp     = "fonts/NotoSansJP-Bold-subset.ttf"
hebrew = "fonts/NotoSansHebrew-Bold-subset.ttf"
arabic = "fonts/NotoSansArabic-Bold-subset.ttf"
thai   = "fonts/NotoSansThai-Bold-subset.ttf"
hindi  = "fonts/NotoSansDevanagari-Bold-subset.ttf"
fallback = ["jp", "hebrew", "arabic", "thai", "hindi"]
```

These five are in chit's `fonts/` folder: Google's Noto fonts, cut down (SIL Open Font License). Any TrueType or
OpenType font works (see [Fonts](outline-fonts.md)). Without one, a character prints as a box, with a `missing-glyph`
warning naming it.

**On a drawn line,** `mono` text is drawn in Chit Printer A, made to look like a printer's own font, so it matches the
native lines around it (`raster_font = "spleen"` in the printer settings draws it in the thinner Spleen instead). A
space between two words of the drawn writing is its font's own, so Hebrew, Arabic, Hindi or Thai words are spaced as
their font spaces them; a space next to `mono` text keeps its 12 dots, so English and columns don't move.

{{example}}
### Joined writing

A word in Arabic, Hebrew, the languages of India, Thai or similar writing is shaped as a whole, the way its font says:
Arabic letters take their joined forms (and `لا` its ligature), vowel marks and points sit where they belong, and Hindi
syllables are put together and reordered. A zero-width non-joiner (U+200C) keeps two letters apart, as Persian needs
in `می‌خواهم`, and a word split by a tag (`ق{bold}هو{/bold}ة`) still joins.

Hindi conjuncts are formed (`क्ष`, `ज्ञ`, `श्र`), the vowel sign `ि` is drawn before its letter, and a reph goes above the
letter after it (`धर्म`). Thai vowels and tone marks sit above and below their letter, moved clear of a tall one.

Two things to know:

- **A line grows to fit its ink.** A Thai tone mark stacked over a vowel (`ที่`, `น้ำ`) reaches above the usual line,
  a deep tail (`ฎุ`, `ฤ`) or Devanagari's `ु` can reach below it, and so can a Vietnamese capital with two accents (`Ẩ`)
  in an outline font. A drawn line with such ink is that much taller, and the paper feeds that much more, so nothing
  is cut; a line whose ink fits is its usual height. A box or a table with lines down it is then drawn, so its border
  fits round the line. With lines spaced apart (`{spacing=32dots}`), the ink goes over the room next to the line
  instead, when the line there is drawn too, so the lines stay evenly spaced.
- **Thai has no spaces between words,** so chit finds them in a dictionary and breaks a line between two (see
  [Where lines break](#where-lines-break) below).

### Where lines break

Wherever a line breaks, wrapped (`{wrap}`) or too long for its width, it breaks where the Unicode line breaking rules
(UAX #14, from the Unicode Consortium's ICU4X) say a line may, in any language:

- **After spaces,** in English and every other language that has them. Korean words stay whole.
- **Between Chinese and Japanese characters,** except that a line never starts with closing punctuation (`。`, `、`,
  `」`, `）`, `！`), a small kana (`ょ`, `ッ`) or `ー`, and never ends with an opening bracket (`「`, `（`).
- **Between words in Thai, Lao, Khmer and Burmese,** which are written without spaces: ICU4X's dictionaries find them.
- **At a dash** (`9am–5pm—daily`), but never inside a number (`1,234.56`, `2026-12-24`, `1/2`).
- **After a slash,** except between two letters: `and/or`, `N/A` and `km/h` stay whole. In a URL (text with `://` in it,
  or starting `www.`) a line may break after any slash: `www.example.com/|menu/|today`.
- **Never between a number and its currency or unit sign:** `$12.50`, `12.50€`, `¥1,200`, `1,200円`, `120元`,
  `1,200원`, `100%`, `5kg`, `5㎏`. Nor inside a number written with multipliers (`千`, `万`, `億`, `兆`): `1万円`,
  `3億5千万円`, nor inside one in fullwidth digits: `１２万元`, `１，２００円`.
- **After a hyphen** only with `hyphenate` on, and with three letters either side: `e-mail` and `well-known` stay whole.

A zero-width space (U+200B) adds a place to break, for a word the dictionary doesn't know, and prints as nothing; a word
joiner (U+2060) takes one away. Of the places that fit, a line breaks at the last. Only a word longer than the line,
with nowhere to break, is broken between letters, with a hint: in Thai, Lao, Khmer, Burmese, Chinese or Japanese it
suggests a zero-width space where the line may break; in writing with spaces, `hyphenate`.

### Right-to-left lines

Write right-to-left text in the order it's read, as you would type it; chit puts each printed line in the order it
prints, by the Unicode Bidirectional Algorithm. A menu written item then price prints the item at the right:

{{menu-right-to-left}}

- **Hebrew and Arabic read right to left;** numbers, prices and English words in them keep their own left-to-right
  order. `מחיר 12.50` prints with the price at the left.
- **Hebrew or Arabic in an English line** turns in its place, and the line still runs left to right.
- **Brackets are mirrored,** so `(גדול)` still encloses.
- **Wrapping** breaks a paragraph in the order it was written, between the same words as any other, then puts each
  line in order.
- **Everything that's text** (`{draw text}`, parameter values, table cells) follows the same rules. A `{field}` is set
  in the line as a picture is, by the same rules.

**Which way a line runs** is the [`{dir}`](dir.md) mode's to say. By default a line that starts with Hebrew or Arabic
runs right to left and prints at the right; `{dir=rtl}` makes any line run that way, as the menu's English total does.
The [`{dir}`](dir.md) page has the rest: where things sit, how tables, leaders and box titles are mirrored, and the
direction marks (RLM, LRM and the isolates) that steer the algorithm and print nothing.

### Chinese, Japanese and Korean

**Natively, when the printer has them.** Most printers made in China (Xprinter, Rongta, Gprinter and their like) and
Epson's Asian models have a Chinese, Japanese or Korean font built in. Name its set in the printer settings and those
characters print in the printer's own font, fast and sharp, each 24 dots square at `1x` on most printers: two `mono`
cells wide.

```toml
double_byte = "gbk"            # or gb2312, big5, shift_jis, ks_c_5601
double_byte_size = "16x16"     # only if its font isn't 24x24, as on some 58 mm printers
```

chit sends them in the printer's double-byte ("Kanji") mode: `FS &` before a run of them, the run two bytes a character,
`FS .` after, so a line mixing them with Latin text and prices stays native. A space between two runs is sent outside
double-byte mode, since in Epson's JIS mode a space inside it prints full-width. Wrapping, alignment, leaders and
table columns count each as two cells (or `double_byte_size`'s width), so `牛肉定食{leader}12.50` ends its price in
the same column as an English line. Before the first of them chit sends `FS S 0 0`, no space beside each, whatever an
earlier job left.
Without `double_byte` (the default) they're drawn, which works on any printer. [Code pages](code-pages.md#double-byte-characters)
has the setting in full.

**Two bytes only.** A printer's set is the two-byte part of its encoding. A printer tested, whose self-test says
"GB18030", reads GB 2312 and GBK, but not GB 18030's four-byte codes: sent `¥` (U+00A5) as GB 18030's `81 30 84 36`,
it printed `.:`. So chit never sends four bytes: a character only they reach is drawn. That's why the set is called
`gbk`; settings that say `gb18030` are read as `gbk`, with a warning. The half-width `¥` isn't a
double-byte character anyway: it prints from a code page (CP437 has it); the full-width `￥` (U+FFE5) prints from the
printer's set.

**Which characters.** Only full-width ones: Chinese characters, kana, Hangul, CJK punctuation (`。、「」`) and the
full-width forms (`１２３`, `（）`, `￥`), in `mono` text. Latin letters, digits, Greek and box drawing that a set
also has stay on the code pages, one cell wide as written. A character the printer's set lacks is drawn from the
`fallback` fonts, with its line, as a code-page miss is; `chit explain` names it. So are these characters in
`mono-small`, in an outline font, at a fractional size, or in italic or struck through.

- **Simplified Chinese:** `gb2312` (GB 2312, about 6,800 characters, on nearly every Chinese printer) or `gbk` (GB
  18030's two-byte part: GB 2312 and some 14,000 more, traditional forms among them). `饭` is in both; `飯` only in GBK.
- **Traditional Chinese:** `big5`. Simplified forms that Big5 lacks (`会`, `号`) are drawn.
- **Japanese:** `shift_jis`, the kanji, kana and symbols of JIS X 0208. Epson's Japanese models start in JIS codes, so
  chit selects Shift-JIS with `FS C 1` once a block, and puts JIS back (`FS C 0`) at its end, so a later job reads as
  it would have; on a printer that lacks it, write `lacks = ["FS C"]` and neither is sent. Half-width kana (`ｱｲｳ`) are one byte in Shift-JIS, not double-byte: they print from a katakana code page if
  the settings list one, else they're drawn.
- **Korean:** `ks_c_5601` (KS X 1001, EUC-KR): its 2,350 Hangul syllables and its hanja. The other 8,822 syllables
  (`똠`, `햏`) aren't in it, and are drawn.

**Sizes and styles.** `{big}` and the other whole sizes go to `GS !`, which sizes every character, and to the
double-byte mode's own `FS !` (double width, double height), for printers that size these characters only that way.
Of the two, the printer uses whichever came last, so chit sends `GS !` after. Bold and inverse apply as to any text;
underline is sent with `FS -` as well as `ESC -`.

**In the preview.** The preview reads the bytes as the printer would, in the set the settings name, and draws each
character in its cell (`double_byte_size`), with any `FS S` spacing beside it. It has no Chinese, Japanese or Korean font of its own: it uses the first `fallback`
font that has the character, and draws a box, with a warning, where none has. Name a CJK font in `[fonts]` and
`fallback` (the repo's `NotoSansJP-Bold-subset.ttf` is cut down to kana and about 110 kanji, enough for the
examples; use a whole font for real text). The glyphs are the font's, not the printer's; the cells and the bytes match.

**Without native support** (no `double_byte`, or a character outside the set), the characters are drawn from the
`fallback` fonts, at the font's own width, and their line goes as an image. Without such a font they print as boxes,
with a `missing-glyph` warning.
