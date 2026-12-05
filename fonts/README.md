# Fonts for examples and tests

Outline fonts that chit's examples and tests name in their printer settings
(`[fonts]`, see `crates/chit/tests/fonts/printer.toml`). They aren't built into
the interpreter: a printer uses whatever fonts its own settings file names.

All are from [Google Fonts](https://github.com/google/fonts), under the
SIL Open Font License 1.1 (the licence text is next to each font). They were
cut down with [fonttools](https://github.com/fonttools/fonttools) by
`tools/make_fonts.sh`, which can be re-run (a font whose download isn't
there is skipped):

```sh
mkdir /tmp/fontsrc && cd /tmp/fontsrc
curl -LO 'https://github.com/google/fonts/raw/main/ofl/notosansjp/NotoSansJP%5Bwght%5D.ttf'
curl -LO 'https://github.com/google/fonts/raw/main/ofl/josefinsans/JosefinSans%5Bwght%5D.ttf'
curl -LO 'https://github.com/google/fonts/raw/main/ofl/notosanshebrew/NotoSansHebrew%5Bwdth,wght%5D.ttf'
curl -LO 'https://github.com/google/fonts/raw/main/ofl/notosansarabic/NotoSansArabic%5Bwdth,wght%5D.ttf'
curl -LO 'https://github.com/google/fonts/raw/main/ofl/notosansthai/NotoSansThai%5Bwdth,wght%5D.ttf'
curl -LO 'https://github.com/google/fonts/raw/main/ofl/notosansdevanagari/NotoSansDevanagari%5Bwdth,wght%5D.ttf'
curl -LO 'https://github.com/google/fonts/raw/main/ofl/notosanssc/NotoSansSC%5Bwght%5D.ttf'
# rename them to NotoSansJP[wght].ttf, JosefinSans[wght].ttf,
# NotoSansHebrew[wdth,wght].ttf, NotoSansArabic[wdth,wght].ttf,
# NotoSansThai[wdth,wght].ttf and NotoSansDevanagari[wdth,wght].ttf, then:
tools/make_fonts.sh /tmp/fontsrc
```

| File | From | Licence | Made by |
|---|---|---|---|
| `NotoSansJP-Bold-subset.ttf` | `ofl/notosansjp/NotoSansJP[wght].ttf` | OFL 1.1, `OFL-NotoSansJP.txt` (Reserved Font Name "Source") | Static instance at weight 700 (`varLib.instancer wght=700`), then `pyftsubset` to ASCII, `¥ × …`, CJK punctuation (U+3000–303F), hiragana, katakana, full-width forms (U+FF01–FF60, U+FFE5) and about 110 common kanji, including every kanji the examples and tests use. Hinting dropped. |
| `ChitDisplay-Regular.ttf` | `ofl/josefinsans/JosefinSans[wght].ttf` | OFL 1.1, `OFL-JosefinSans.txt` (Reserved Font Name "Josefin Sans") | Static instance at weight 400, subset to Latin: ASCII, Latin-1 (U+00A0–00FF), `ı Œ œ – — ‘ ’ ‚ “ ” „ • … €`, and Vietnamese (its letters, U+1EA0–1EF9, and the combining marks it uses). Hinting dropped. Renamed "Chit Display" (`tools/rename_font.py`). |
| `ChitDisplay-Bold.ttf` | the same | the same | The same at weight 700. |
| `NotoSansHebrew-Bold-subset.ttf` | `ofl/notosanshebrew/NotoSansHebrew[wdth,wght].ttf` | OFL 1.1, `OFL-NotoSansHebrew.txt` (no Reserved Font Name) | Static instance at weight 700, width 100, then `pyftsubset` to ASCII, Hebrew with its points and cantillation marks (U+0591–05F4), the presentation forms (U+FB1D–FB4F), `₪`, the joiners and direction marks, general punctuation and the dotted circle. Every layout feature kept, so marks are placed. Hinting dropped. 29 KB. |
| `NotoSansArabic-Bold-subset.ttf` | `ofl/notosansarabic/NotoSansArabic[wdth,wght].ttf` | OFL 1.1, `OFL-NotoSansArabic.txt` (no Reserved Font Name) | Static instance at weight 700, width 100, then `pyftsubset` to ASCII, Arabic with Persian and Urdu letters and Arabic-Indic digits (U+0600–06FF, U+0750–077F, U+08A0–08FF), the presentation forms (U+FB50–FDFF, U+FE70–FEFF), the joiners and direction marks, general punctuation and the dotted circle. Every layout feature kept, so letters join. Hinting dropped. 139 KB. |
| `NotoSansThai-Bold-subset.ttf` | `ofl/notosansthai/NotoSansThai[wdth,wght].ttf` | OFL 1.1, `OFL-NotoSansThai.txt` (no Reserved Font Name) | Static instance at weight 700, width 100, then `pyftsubset` to ASCII, the Thai block (letters, vowels, tone marks, digits, `฿`; U+0E01–0E5B), the joiners and direction marks, general punctuation and the dotted circle. Every layout feature kept, so marks stack and move clear of tall letters. Hinting dropped. 31 KB. |
| `NotoSansDevanagari-Bold-subset.ttf` | `ofl/notosansdevanagari/NotoSansDevanagari[wdth,wght].ttf` | OFL 1.1, `OFL-NotoSansDevanagari.txt` (no Reserved Font Name) | Static instance at weight 700, width 100, then `pyftsubset` to ASCII, Devanagari (U+0900–097F), Devanagari Extended (U+A8E0–A8FF), the Vedic extensions (U+1CD0–1CFF), `₹`, the joiners and direction marks, general punctuation and the dotted circle. Every layout feature kept, so conjuncts form and vowel signs are placed. Hinting dropped. 184 KB. |
| `NotoSansSC-Bold-subset.ttf` | `ofl/notosanssc/NotoSansSC[wght].ttf` | OFL 1.1, `OFL-NotoSansSC.txt` (Reserved Font Name "Source", which the name Noto Sans SC doesn't use) | Static instance at weight 700, then `pyftsubset` to ASCII, CJK punctuation, kana, full-width forms, `¥` and `￥`, and a set of common hanzi for receipts and menus plus every hanzi the docs and tests use (`HANZI` in `tools/make_fonts.sh`). For the docs and previews; real Chinese text needs the full font. 114 KB. |

These are modified versions under the OFL: they stay under the OFL and may
not be sold on their own. A modified version mustn't use a Reserved Font
Name, so the Josefin Sans subsets are renamed **Chit Display** inside the
file. Noto Sans JP's reserved name is `Source`, which it doesn't use, so it
keeps its name. Noto Sans Hebrew, Arabic, Thai and Devanagari have no
Reserved Font Name, so they keep theirs too.

**Adding characters:** an example or test that uses a kanji not yet in the
subset prints a box and a `missing-glyph` warning. Add it to `KANJI` in
`tools/make_fonts.sh` and re-run it.
