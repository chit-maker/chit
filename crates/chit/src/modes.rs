//! Modes: the state that's on until changed, as in ESC/POS.
//!
//! An opening mode tag pushes a frame recording the values it changed; its
//! closing tag pops that frame, restoring the previous values (not the
//! defaults). Blocks and macro bodies are sealed: whatever they change is
//! put back when they end.

use crate::diag::did_you_mean;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum VAlign {
    #[default]
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum FontKind {
    /// The printer's Font A (12x24), or the settings' `raster_font` in raster.
    #[default]
    Mono,
    /// The printer's Font B (9x17), or Spleen 8x16 in raster.
    MonoSmall,
    /// Spleen 12x24, always raster.
    Spleen,
    /// An outline font from the printer settings (see [`crate::outline`]),
    /// always raster.
    Outline(u16),
}

/// The fonts every printer has, for `font=`.
pub const BUILTIN_FONTS: &[&str] = &["mono", "mono-small", "spleen"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Overflow {
    #[default]
    Break,
    Ellipsis,
    Clip,
    Fit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RasterMode {
    #[default]
    Auto,
    Always,
    Never,
}

/// How far apart lines are (`spacing=`), baseline to baseline.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Spacing {
    /// Each line as far from the next as its text is tall: one line pitch
    /// at `1x`.
    #[default]
    Natural,
    /// A multiple of the line's natural height: `spacing=0.75`.
    Times(f64),
    /// A fixed distance: `spacing=22dots`, `3mm`, `2ch`.
    Length(crate::layout::Length),
}

/// A spacing as written: a length in `dots`, `mm` or `ch`, or a bare
/// multiple (`1` is the natural spacing), written bare or with `x` as a
/// size is: `0.75` or `0.75x`.
pub fn parse_spacing(v: &str) -> Result<Spacing, String> {
    use crate::layout::Length;
    let bad = || {
        format!("`{v}` is not a spacing: use a length like `22dots`, `3mm` or `2ch`, or a multiple of the natural spacing like `0.75x`")
    };
    let times = v
        .strip_suffix('x')
        .filter(|n| n.parse::<f64>().is_ok())
        .unwrap_or(v);
    match crate::layout::parse_length(times).ok_or_else(bad)? {
        Length::Bare(1.0) => Ok(Spacing::Natural),
        Length::Bare(n) if n > 0.0 && n <= 8.0 => Ok(Spacing::Times(n)),
        l @ (Length::Dots(n) | Length::Mm(n) | Length::Ch(n)) if n > 0.0 => Ok(Spacing::Length(l)),
        _ => Err(bad()),
    }
}

/// A paragraph's direction (`dir=`), for the Unicode Bidirectional
/// Algorithm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Dir {
    /// From its first letter that has a direction (UAX #9 rules P2, P3).
    #[default]
    Auto,
    Rtl,
    Ltr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BlankLines {
    #[default]
    Keep,
    Collapse,
    Ignore,
}

/// Every mode, with the chit's start values as the default.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub bold: bool,
    pub underline: u8,
    pub inverse: bool,
    pub italic: bool,
    pub strike: bool,
    pub font: FontKind,
    /// (width, height) multipliers, 1-8: `fine` rounded to the nearest
    /// whole size, which is all the printer's own fonts and Spleen can print.
    pub size: (u8, u8),
    /// (width, height) as written, in hundredths (`2.4x` is `(240, 240)`).
    /// Outline fonts are drawn and measured at this size.
    pub fine: (u16, u16),
    /// Where the size in force was set, for the warning when a font can't
    /// print a fractional size.
    pub size_at: crate::diag::Span,
    pub align: Align,
    /// `align` was set (to anything, `left` too). Never set, `align` is
    /// the start of a paragraph: the right under `dir=rtl`, else the left,
    /// and a line in a right-to-left paragraph prints at the right.
    pub align_set: bool,
    /// The paragraph direction.
    pub dir: Dir,
    pub valign: VAlign,
    /// Where a run sits on a line with taller text: on the baseline
    /// (`Bottom`, the start), in the middle, or at the top.
    pub vpos: VAlign,
    pub spacing: Spacing,
    /// Where the spacing in force was set, for the warning when it's
    /// tighter than the text.
    pub spacing_at: crate::diag::Span,
    pub wrap: bool,
    pub hyphenate: bool,
    pub lang: String,
    pub blanklines: BlankLines,
    pub indent_keep: bool,
    pub spaces_collapse: bool,
    pub overflow: Overflow,
    pub raster: RasterMode,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            bold: false,
            underline: 0,
            inverse: false,
            italic: false,
            strike: false,
            font: FontKind::Mono,
            size: (1, 1),
            fine: (100, 100),
            size_at: crate::diag::Span::default(),
            align: Align::Left,
            align_set: false,
            dir: Dir::Auto,
            valign: VAlign::Top,
            vpos: VAlign::Bottom,
            spacing: Spacing::Natural,
            spacing_at: crate::diag::Span::default(),
            wrap: false,
            hyphenate: false,
            lang: "en".into(),
            blanklines: BlankLines::Keep,
            indent_keep: false,
            spaces_collapse: false,
            overflow: Overflow::Break,
            raster: RasterMode::Auto,
        }
    }
}

/// Mode names, their allowed values (empty = free text) and what a bare
/// `{name}` means.
#[cfg_attr(
    not(feature = "docs"),
    expect(
        dead_code,
        reason = "a mode's `doc` is read only by the docs generator, the `docs` feature"
    )
)]
pub struct ModeDef {
    pub name: &'static str,
    pub values: &'static [&'static str],
    /// The value a bare opening tag sets, e.g. `{bold}` = on.
    pub bare: Option<&'static str>,
    pub start: &'static str,
    pub doc: &'static str,
}

pub const MODES: &[ModeDef] = &[
    ModeDef { name: "bold", values: &["on", "off"], bare: Some("on"), start: "off", doc: "Bold text. Native." },
    ModeDef { name: "underline", values: &["single", "double", "off"], bare: Some("single"), start: "off", doc: "Underline: one solid line, 1 dot thick (`single`) or 2 (`double`). Native. It underlines spaces too, so `{underline}Card number{leader char=\" \"}{/underline}` is a thin line right under the label to the edge, taking no extra paper (see [`{leader}`](leader.md))." },
    ModeDef { name: "inverse", values: &["on", "off"], bare: Some("on"), start: "off", doc: "White text on a black band. Native." },
    ModeDef { name: "italic", values: &["on", "off"], bare: Some("on"), start: "off", doc: "Slanted text. Raster." },
    ModeDef { name: "strike", values: &["on", "off"], bare: Some("on"), start: "off", doc: "Struck-through text. Raster." },
    ModeDef { name: "font", values: &["mono", "mono-small", "spleen"], bare: None, start: "mono", doc: "`mono` is the printer's Font A, `mono-small` its Font B, `spleen` a raster font, thinner than the printer's. Any other name is an outline font from the printer settings' `[fonts]`: always raster, proportional, one line high at `1x` (see [Outline fonts](#outline-fonts))." },
    ModeDef { name: "size", values: &[], bare: None, start: "1x", doc: "`1x`–`8x`, or width×height like `2x1`. Native for native fonts. Outline fonts also take fractions, to two decimal places, from `0.5x`: `2.4x`, `1.5x2.25`, `0.8x`. The printer's own fonts and `spleen` print only whole sizes from `1x`, so a fraction is rounded to the nearest (and anything under `1x` to `1x`), with a warning." },
    ModeDef { name: "align", values: &["left", "center", "right", "justify"], bare: None, start: "left", doc: "Line alignment. `justify` only while wrapping." },
    ModeDef { name: "dir", values: &["auto", "rtl", "ltr"], bare: None, start: "auto", doc: "The direction a paragraph runs: `auto` from its first letter that has one, `rtl` right to left, `ltr` left to right. Under `rtl` the right is the start, and tables, leaders and box titles are mirrored. See [`{dir}`](dir.md)." },
    ModeDef { name: "valign", values: &["top", "middle", "bottom"], bare: None, start: "top", doc: "Placement within a tall table cell, or a drawn box. Drawn, `middle` centres the printed letters in the whole height, padding included; native, a cell moves in whole lines and a box not at all. See [`{box}`](box.md) and [`{cell}`](cell.md)." },
    ModeDef { name: "vpos", values: &["baseline", "middle", "top"], bare: None, start: "baseline", doc: "Where smaller text sits on a line with taller text: `{size=1x vpos=middle}&{/size}` centres an ampersand between big words. Anything but `baseline` makes the line raster." },
    ModeDef { name: "spacing", values: &[], bare: None, start: "1", doc: "How far apart lines are, baseline to baseline. A length (`22dots`, `3mm`, `2ch`) is that distance; a number is a multiple of each line's natural height, written like a size (`0.75x`, `1.5x`) or bare (`0.75`), so `1x` is the natural spacing. A line can't be closer to the next than its tallest characters are tall (24 dots at `1x`, 17 for `mono-small`): tighter is widened to that, with a warning. Native lines use the printer's own line spacing. A blank line is one line at this spacing; `{feed}` still counts lines of the printer's pitch. Box-drawing characters stay 24 dots apart so they join, so a box with a border, or a table with a border or column lines, whose lines are spaced otherwise is drawn instead." },
    ModeDef { name: "wrap", values: &["on", "off"], bare: Some("on"), start: "off", doc: "Off: each source line is one printed line, broken if it's too long for its width (see `overflow`). On: lines are joined and wrapped. Either way a line breaks only where a line may in its language: after spaces, between Chinese or Japanese characters, between Thai words; the Languages page has the rules." },
    ModeDef { name: "hyphenate", values: &["on", "off"], bare: Some("on"), start: "off", doc: "While wrapping, a word that doesn't fit may also break at a pattern point or after a hyphen, leaving at least 3 letters each side. A soft hyphen `{-}` is a break point even when this is off." },
    ModeDef { name: "lang", values: &[], bare: None, start: "en", doc: "The language used for hyphenation. `en` and `en-us` use US patterns; `en-gb`, `en-au`, `en-nz`, `en-ie`, `en-za` and `en-in` use British ones. Others have no patterns, with a warning." },
    ModeDef { name: "blanklines", values: &["keep", "collapse", "ignore"], bare: None, start: "keep", doc: "A blank line prints a blank line; a run prints as one; or they print nothing." },
    ModeDef { name: "indent", values: &["strip", "keep"], bare: None, start: "strip", doc: "Leading spaces are removed, or printed." },
    ModeDef { name: "spaces", values: &["keep", "collapse"], bare: None, start: "keep", doc: "Spaces inside a line are printed as typed, or runs become one." },
    ModeDef { name: "overflow", values: &["break", "ellipsis", "clip", "fit"], bare: None, start: "break", doc: "What a line too long for its width does when wrapping is off." },
    ModeDef { name: "raster", values: &["auto", "always", "never"], bare: None, start: "auto", doc: "Whether lines may, must or must not be drawn as images. `always` round a box or table (or on it) draws the whole of it as one picture, border and lines too; set inside one, it reaches only what it encloses. `never` prints the nearest native instead, with a warning: a box or table that would be drawn prints as text." },
];

#[cfg(feature = "docs")]
/// A mode with a reference page of its own, built as a tag's is. Its
/// folder, `src/modes/<name>/`, holds the page's text (its `mod.rs`), the
/// page's `examples/`, the mode's `tests/`, their `snapshots/` and, when
/// they need fonts, a `printer.toml`.
pub struct ModePage {
    pub name: &'static str,
    /// One line, for the index and the top of the page.
    pub summary: &'static str,
    /// Prose under the summary.
    pub about: &'static str,
    /// Each of the mode's values, in the order of its [`ModeDef`].
    pub values: &'static [ModeValue],
    /// Sections after the values, as (heading, text, example): each
    /// followed by its example (`examples/<example>.chit`), if it names one.
    pub sections: &'static [(&'static str, &'static str, &'static str)],
    /// The interpreter version that added it.
    pub since: &'static str,
}

#[cfg(feature = "docs")]
/// One value of a [`ModePage`]'s mode: a line for the table, and more under
/// its own heading in "Values in detail", with the example named after it.
pub struct ModeValue {
    pub value: &'static str,
    pub doc: &'static str,
    pub detail: &'static str,
}

#[cfg(feature = "docs")]
/// The modes with a page of their own.
pub const MODE_PAGES: &[&ModePage] = &[&dir::PAGE];

#[cfg(feature = "docs")]
pub mod dir;

pub fn mode_def(name: &str) -> Option<&'static ModeDef> {
    MODES.iter().find(|m| m.name == name)
}

/// A size as written: `2x`, `2x1`, `3`, or with fractions (`2.4x`,
/// `1.5x2.25`), each 0.5–8 with at most two decimal places. In hundredths.
/// Below 1x is for outline fonts only; the rest clamp to 1x ([`whole`]).
pub fn parse_size(v: &str) -> Option<(u16, u16)> {
    let v = v.trim();
    let n = |s: &str| -> Option<u16> {
        let (int, frac) = s.split_once('.').unwrap_or((s, ""));
        let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
        if int.is_empty()
            || int.len() > 1
            || !digits(int)
            || frac.len() > 2
            || !digits(frac)
            || (s.contains('.') && frac.is_empty())
        {
            return None;
        }
        let k = int.parse::<u16>().ok()? * 100 + format!("{frac:0<2}").parse::<u16>().ok()?;
        (50..=800).contains(&k).then_some(k)
    };
    if let Some((w, h)) = v.split_once('x') {
        if h.is_empty() {
            let k = n(w)?;
            return Some((k, k));
        }
        return Some((n(w)?, n(h)?));
    }
    let k = n(v)?;
    Some((k, k))
}

/// The nearest whole size to one in hundredths (halves round up), at least 1x.
pub fn whole(fine: (u16, u16)) -> (u8, u8) {
    let r = |k: u16| ((k + 50) / 100).clamp(1, 8) as u8;
    (r(fine.0), r(fine.1))
}

/// A whole size in hundredths.
pub fn hundredths(size: (u8, u8)) -> (u16, u16) {
    (size.0 as u16 * 100, size.1 as u16 * 100)
}

impl Style {
    /// Set one mode. `value` is the written value, or `None` for a bare tag.
    /// Returns an error message (with a hint) if the value is bad.
    pub fn set(&mut self, name: &str, value: Option<&str>, start: &Style) -> Result<(), String> {
        let def = mode_def(name).ok_or_else(|| format!("`{name}` is not a mode"))?;
        let v = match value {
            Some(v) => v,
            None => def.bare.ok_or_else(|| {
                format!(
                    "`{{{name}}}` needs a value, e.g. `{{{name}={}}}`",
                    def.start
                )
            })?,
        };
        if v == "default" {
            self.copy_mode(name, start);
            return Ok(());
        }
        let bad = || {
            let allowed = def.values.join(", ");
            match did_you_mean(v, def.values.iter().copied()) {
                Some(s) => format!(
                    "`{v}` is not a value for `{name}`: did you mean `{s}`? (allowed: {allowed})"
                ),
                None => format!("`{v}` is not a value for `{name}` (allowed: {allowed})"),
            }
        };
        let onoff = |v: &str| match v {
            "on" | "yes" | "true" => Ok(true),
            "off" | "no" | "false" => Ok(false),
            _ => Err(bad()),
        };
        match name {
            "bold" => self.bold = onoff(v)?,
            "inverse" => self.inverse = onoff(v)?,
            "italic" => self.italic = onoff(v)?,
            "strike" => self.strike = onoff(v)?,
            "wrap" => self.wrap = onoff(v)?,
            "hyphenate" => self.hyphenate = onoff(v)?,
            "underline" => {
                self.underline = match v {
                    "single" | "on" => 1,
                    "double" => 2,
                    "off" => 0,
                    _ => return Err(bad()),
                }
            }
            "font" => {
                self.font = match v {
                    "mono" => FontKind::Mono,
                    "mono-small" => FontKind::MonoSmall,
                    "spleen" => FontKind::Spleen,
                    _ => return Err(bad()),
                }
            }
            "size" => {
                self.fine = parse_size(v).ok_or_else(|| format!("`{v}` is not a size: use `1x`–`8x`, width×height like `2x1`, or a fraction like `2.5x` (down to `0.5x` for outline fonts)"))?;
                self.size = whole(self.fine);
            }
            "dir" => {
                self.dir = match v {
                    "auto" => Dir::Auto,
                    "rtl" => Dir::Rtl,
                    "ltr" => Dir::Ltr,
                    _ => return Err(bad()),
                };
                self.settle_align();
            }
            "align" => {
                self.align_set = true;
                self.align = match v {
                    "left" => Align::Left,
                    "center" | "centre" => Align::Center,
                    "right" => Align::Right,
                    "justify" => Align::Justify,
                    _ => return Err(bad()),
                }
            }
            "vpos" => {
                self.vpos = match v {
                    "baseline" => VAlign::Bottom,
                    "middle" => VAlign::Middle,
                    "top" => VAlign::Top,
                    _ => return Err(bad()),
                }
            }
            "valign" => {
                self.valign = match v {
                    "top" => VAlign::Top,
                    "middle" => VAlign::Middle,
                    "bottom" => VAlign::Bottom,
                    _ => return Err(bad()),
                }
            }
            "spacing" => self.spacing = parse_spacing(v)?,
            "lang" => self.lang = v.to_owned(),
            "blanklines" => {
                self.blanklines = match v {
                    "keep" => BlankLines::Keep,
                    "collapse" => BlankLines::Collapse,
                    "ignore" => BlankLines::Ignore,
                    _ => return Err(bad()),
                }
            }
            "indent" => {
                self.indent_keep = match v {
                    "keep" => true,
                    "strip" => false,
                    _ => return Err(bad()),
                }
            }
            "spaces" => {
                self.spaces_collapse = match v {
                    "collapse" => true,
                    "keep" => false,
                    _ => return Err(bad()),
                }
            }
            "overflow" => {
                self.overflow = match v {
                    "break" => Overflow::Break,
                    "ellipsis" => Overflow::Ellipsis,
                    "clip" => Overflow::Clip,
                    "fit" => Overflow::Fit,
                    _ => return Err(bad()),
                }
            }
            "raster" => {
                self.raster = match v {
                    "auto" => RasterMode::Auto,
                    "always" => RasterMode::Always,
                    "never" => RasterMode::Never,
                    _ => return Err(bad()),
                }
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    /// An alignment never set is the start of a paragraph: the right under
    /// `dir=rtl`, the left otherwise.
    fn settle_align(&mut self) {
        if !self.align_set {
            self.align = if self.dir == Dir::Rtl {
                Align::Right
            } else {
                Align::Left
            };
        }
    }

    fn copy_mode(&mut self, name: &str, from: &Style) {
        match name {
            "bold" => self.bold = from.bold,
            "underline" => self.underline = from.underline,
            "inverse" => self.inverse = from.inverse,
            "italic" => self.italic = from.italic,
            "strike" => self.strike = from.strike,
            "font" => self.font = from.font.clone(),
            "size" => {
                self.size = from.size;
                self.fine = from.fine;
                self.size_at = from.size_at.clone();
            }
            "align" => {
                self.align = from.align;
                self.align_set = from.align_set;
                self.settle_align();
            }
            "dir" => {
                self.dir = from.dir;
                self.settle_align();
            }
            "valign" => self.valign = from.valign,
            "vpos" => self.vpos = from.vpos,
            "spacing" => {
                self.spacing = from.spacing;
                self.spacing_at = from.spacing_at.clone();
            }
            "wrap" => self.wrap = from.wrap,
            "hyphenate" => self.hyphenate = from.hyphenate,
            "lang" => self.lang = from.lang.clone(),
            "blanklines" => self.blanklines = from.blanklines,
            "indent" => self.indent_keep = from.indent_keep,
            "spaces" => self.spaces_collapse = from.spaces_collapse,
            "overflow" => self.overflow = from.overflow,
            "raster" => self.raster = from.raster,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_and_defaults() {
        let start = Style::default();
        let mut s = Style::default();
        s.set("bold", None, &start).unwrap();
        s.set("size", Some("2x1"), &start).unwrap();
        s.set("align", Some("center"), &start).unwrap();
        assert!(s.bold);
        assert_eq!(s.size, (2, 1));
        s.set("align", Some("default"), &start).unwrap();
        assert_eq!(s.align, Align::Left);
        let e = s.set("align", Some("centr"), &start).unwrap_err();
        assert!(e.contains("did you mean `center`"), "{e}");
    }

    #[test]
    fn rtl_starts_at_the_right() {
        let start = Style::default();
        let mut s = Style::default();
        s.set("dir", Some("rtl"), &start).unwrap();
        assert_eq!((s.align, s.align_set), (Align::Right, false));
        s.set("align", Some("left"), &start).unwrap();
        assert_eq!(s.align, Align::Left);
        s.set("align", Some("default"), &start).unwrap();
        assert_eq!((s.align, s.align_set), (Align::Right, false));
        s.set("dir", Some("ltr"), &start).unwrap();
        assert_eq!(s.align, Align::Left);
        assert!(s
            .set("dir", Some("rlt"), &start)
            .unwrap_err()
            .contains("did you mean `rtl`"));
    }

    #[test]
    fn sizes() {
        assert_eq!(parse_size("1x2"), Some((100, 200)));
        assert_eq!(parse_size("9x"), None);
        assert_eq!(parse_size("3x"), Some((300, 300)));
        assert_eq!(parse_size("2.4x"), Some((240, 240)));
        assert_eq!(parse_size("2.5x3"), Some((250, 300)));
        assert_eq!(parse_size("1.5x2.25"), Some((150, 225)));
        assert_eq!(parse_size("8.01x"), None);
        assert_eq!(parse_size("0.5x"), Some((50, 50)));
        assert_eq!(parse_size("0.49x"), None);
        assert_eq!(whole((80, 80)), (1, 1));
        assert_eq!(parse_size("2.125x"), None);
        assert_eq!(parse_size("2.x"), None);
        assert_eq!(parse_size("12x"), None);
        assert_eq!(whole((240, 250)), (2, 3));
        assert_eq!(whole((100, 149)), (1, 1));
    }

    #[test]
    fn spacings() {
        use crate::layout::Length;
        assert_eq!(parse_spacing("1"), Ok(Spacing::Natural));
        assert_eq!(parse_spacing("0.75"), Ok(Spacing::Times(0.75)));
        assert_eq!(
            parse_spacing("22dots"),
            Ok(Spacing::Length(Length::Dots(22.0)))
        );
        assert_eq!(parse_spacing("3mm"), Ok(Spacing::Length(Length::Mm(3.0))));
        assert!(parse_spacing("2line").is_err());
        assert!(parse_spacing("50%").is_err());
        assert!(parse_spacing("0").is_err());
        assert!(parse_spacing("0dots").is_err());
        assert!(parse_spacing("tight").is_err());
    }
}
