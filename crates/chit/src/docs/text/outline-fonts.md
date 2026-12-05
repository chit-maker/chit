## Outline fonts

Any TrueType or OpenType font can be named in the printer settings and picked with `{font=name}`,
like the built-in `mono`, `mono-small` and `spleen`. Paths are relative to the settings file.

```toml
[fonts]
jp = "fonts/NotoSansJP-Bold-subset.ttf"
display = { regular = "fonts/ChitDisplay-Regular.ttf", bold = "fonts/ChitDisplay-Bold.ttf" }
fallback = ["jp"]
```

- **Always raster,** at the size `size=` gives: `1x` is one line high (24 dots), and `{big}` and `{huge}` scale it.
  Fractional sizes print exactly, from `0.5x` to `8x`: `{size=2.4x}` is 2.4 times as wide and 2.4 lines tall.
  Outline text shares a baseline with `mono` words on the same line; `mono` punctuation in outline text (`!`, `:`)
  sits on the text's own baseline, so a wrapped paragraph's lines stay evenly spaced.
- **Proportional:** each character takes its own width, so wrapping, alignment, leaders and table columns measure the real text.
- **Bold** uses the font's `bold` file, or the regular one drawn heavier.
- **Fallback:** a character the current font lacks (built-in fonts too) comes from the `fallback` fonts, in order,
  then the emoji font. With a Japanese font there, `{huge}寿司{/huge}` just works.
- **A character no font has** prints as a box, with a `missing-glyph` warning naming it.
- **Hebrew, Arabic, Hindi, Thai** and other writing that runs right to left or whose letters join is shaped and ordered
  as it should be: see [Languages](languages.md).
- **A font file that's missing or isn't a font** is a `bad-font` warning; using that font is an error, and its text prints in `mono`.
