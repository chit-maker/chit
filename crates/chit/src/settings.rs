//! Per-printer settings, read from a TOML file (e.g. `printers/kitchen.toml`).
//!
//! The language never contains printer facts. Everything that depends on the
//! printer (its width, how far the blade is from the head, the smallest text
//! that still reads) comes from here, normally written by `chit printer new`
//! and the tests `chit printer` prints.

#[cfg(feature = "setup")]
pub mod edit;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::codepage::double::{CellSize, OLD_GBK};
use crate::codepage::{CodePages, DoubleByte};
use crate::diag::{self, Diag, Span};
use crate::limits::LimitTable;
use crate::logos::Logos;
use crate::source::Source;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Printer {
    /// What the printer is called.
    pub name: String,
    /// Where the printer is, as `--to` takes it (`kitchen:9100`,
    /// `usb:0416:5011`, `/dev/usb/lp0`): commands that send use it when
    /// neither `--to` nor `CHIT_TO` says where.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Printable width in dots (576 on an 80 mm printer at 203 dpi).
    pub width_dots: usize,
    /// Dots from the left of the print area where chit output starts.
    pub left_offset_dots: usize,
    /// Dots per millimetre, which is what `mm` is: 8 at 203 dpi.
    pub dots_per_mm: f64,
    /// One `line`: the native line pitch in dots, sent as `ESC 3 n`.
    pub line_pitch_dots: usize,
    /// Rows from the top of a raster line to where the glyph cell starts,
    /// to line raster text up with native text.
    pub raster_baseline_offset: usize,
    /// Join consecutive raster lines into one image.
    pub merge_raster: bool,
    /// Blank paper left below the last line when cutting, in mm.
    pub feed_before_cut_mm: f64,
    /// Distance from the print head to the blade, in mm: a cut in the
    /// middle of a chit leaves a gap this long.
    pub blade_gap_mm: f64,
    /// Dots taken off each bar of a barcode turned on its side (bars across
    /// the paper), along the feed, where the heat makes bars print thicker
    /// and the spaces between them thinner. Never the whole bar.
    pub bar_shave_dots: usize,
    /// The printer has a cutter: without one, `{cut}` feeds the paper to
    /// the tear bar.
    pub has_cutter: bool,
    /// The printer draws QR codes itself (`GS ( k`): without it, chit
    /// draws them. Off unless the settings say so, so a printer whose own
    /// are missing or garbled still prints one.
    pub native_qr: bool,
    /// The printer draws barcodes itself (`GS k`): without it, chit draws
    /// them. Off unless the settings say so.
    pub native_barcode: bool,
    /// Lines of the printer's own box-drawing characters join, one under
    /// another: without it, chit draws box and table lines. Off unless the
    /// settings say so, as some printers leave gaps; a printer that steps
    /// more than 24 dots a line (`min_line_dots`) has them drawn anyway.
    pub native_box_lines: bool,
    /// The printer has upside-down mode (`ESC {`), turning each line of
    /// text where it is: a `{turn 180}` is then its own text. Off unless
    /// the settings say so, so a printer with none gets the picture.
    pub native_upside_down: bool,
    /// How far `overflow=fit` may shrink text, in mm of text height.
    pub smallest_text_mm: f64,
    /// The font `mono` text is drawn in when its line goes raster:
    /// `printer-a` (Chit Printer A, like the printer's Font A) or `spleen`.
    #[serde(deserialize_with = "raster_font")]
    pub raster_font: String,
    /// What this printer does that others don't, by name, such as
    /// `send_fs_dot_on_connect`.
    pub quirks: Vec<String>,
    /// The least a line of text steps down, in dots, whatever `ESC 3` or
    /// `GS P` ask: 24 (the characters' height, as on Epson printers) or
    /// more; above 24, box and table lines are drawn whatever
    /// `native_box_lines` says, since native ones would show gaps (`C051`
    /// under `raster=never`).
    #[serde(deserialize_with = "min_line_dots")]
    pub min_line_dots: usize,
    /// Commands the printer doesn't have, spelled as the preview's notes
    /// spell them (`GS ( L`, `ESC L`), or `page mode` for all of those.
    #[serde(deserialize_with = "lacks", skip_serializing_if = "Vec::is_empty")]
    pub lacks: Vec<String>,
    /// The most logo data, in bytes (width times height over 8), the
    /// printer stores at once: one `GS ( L` logo, or every numbered logo
    /// together, since `FS q` stores them in one go. `chit logo upload`
    /// refuses more. Unset: no limit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logo_max_bytes: Option<usize>,
    /// Outline fonts for `{font=name}`, and which to look in for characters
    /// the current font lacks, such as a script that's drawn: `[fonts]`
    /// with `jp = "fonts/NotoSansJP.ttf"` and `fallback = ["jp"]`.
    #[serde(skip_serializing_if = "FontTable::is_empty")]
    pub fonts: FontTable,
    /// The code pages the printer has, and the `ESC t` number for each:
    /// without `[codepages]`, CP437 only, as page 0.
    #[serde(skip_serializing_if = "CodePages::is_default")]
    pub codepages: CodePages,
    /// The double-byte set the printer's font has for Chinese, Japanese
    /// or Korean, if any: full-width characters in it print natively, two
    /// bytes and two cells each, in double-byte mode (`FS &`). Without it
    /// they're drawn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub double_byte: Option<DoubleByte>,
    /// The double-byte characters' size at `1x`, in dots: `"24x24"` (two
    /// Font A cells), or `"16x16"` or `"20x20"` on some 58 mm printers.
    /// Lines are measured and the preview drawn at it.
    #[serde(skip_serializing_if = "CellSize::is_default")]
    pub double_byte_size: CellSize,
    /// Logos the printer holds in its flash memory, by key, and the file
    /// each came from.
    #[serde(skip_serializing_if = "Logos::is_empty")]
    pub logos: Logos,
    /// What one job may use, raised from 2 m of paper (`job`), 20 cuts
    /// (`cuts`), a feed of 50 cm (`feed`) and a picture 1 m tall
    /// (`picture`): `[limits]` with `job = "5000mm"`, lengths in `mm` or
    /// `dots`.
    #[serde(skip_serializing_if = "LimitTable::is_empty")]
    pub limits: LimitTable,
    /// The folder relative font paths are read from: the settings file's,
    /// set by [`Printer::load`]. `None`: the current directory.
    #[serde(skip)]
    pub dir: Option<PathBuf>,
    /// Where the fonts and logos are read from: the disk, or files the
    /// caller supplies (paths in them then resolve against those files).
    #[serde(skip)]
    pub source: Source,
    /// Whether the preview starts the paper, and each piece after a cut,
    /// with `blade_gap_mm` of blank, as the printer does. Not a setting:
    /// the docs and tests turn it off, so their pictures start at the first
    /// line.
    #[serde(skip)]
    pub preview_lead: bool,
    /// What reading the settings found that didn't stop them loading: a
    /// file that wasn't UTF-8 or UTF-16, an old
    /// name for a value. Reported with each compile's problems, and once
    /// for a stream.
    #[serde(skip)]
    pub notes: Vec<crate::diag::Diag>,
}

/// `[fonts]`: names for font files, and the fallback order.
///
/// ```toml
/// [fonts]
/// jp = "fonts/NotoSansJP-Bold-subset.ttf"
/// display = { regular = "fonts/ChitDisplay-Regular.ttf", bold = "fonts/ChitDisplay-Bold.ttf" }
/// fallback = ["jp"]
/// ```
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct FontTable {
    /// Fonts to look in, in order, for a character the current font lacks
    /// (before the emoji font).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fallback: Vec<String>,
    /// Every other key: a font name and its file(s).
    #[serde(flatten)]
    pub faces: BTreeMap<String, FontSource>,
}

impl FontTable {
    pub fn is_empty(&self) -> bool {
        self.fallback.is_empty() && self.faces.is_empty()
    }
}

/// Where a font's files are: one path, or a regular and a bold one.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum FontSource {
    Path(PathBuf),
    Files {
        regular: PathBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bold: Option<PathBuf>,
    },
}

/// `min_line_dots`: 24 or more, since a line of text can't step less
/// than its characters are tall.
fn min_line_dots<'de, D: serde::Deserializer<'de>>(d: D) -> Result<usize, D::Error> {
    let n = usize::deserialize(d)?;
    if n < 24 {
        return Err(serde::de::Error::custom(format!("min_line_dots: {n} is less than a line of text (24 dots), which every printer steps at least")));
    }
    Ok(n)
}

/// `raster_font`: one of [`crate::font::RASTER_FONTS`].
fn raster_font<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let name = String::deserialize(d)?;
    if !crate::font::RASTER_FONTS.contains(&name.as_str()) {
        return Err(serde::de::Error::custom(format!(
            "raster_font: no raster font is called `{name}`: use `printer-a` or `spleen`"
        )));
    }
    Ok(name)
}

/// `lacks`: each a command the preview knows, spelled as its notes spell
/// it, or `page mode`.
fn lacks<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let names = Vec::<String>::deserialize(d)?;
    if let Some(bad) = names
        .iter()
        .find(|n| !crate::preview::commands::lackable(n))
    {
        let names = crate::preview::commands::lackable_names();
        // The same command spaced differently (`GS(L`) is the likeliest.
        let squash = |s: &str| s.replace(' ', "").to_ascii_uppercase();
        let spaced = names.iter().find(|n| squash(n) == squash(bad));
        let near = spaced
            .map(String::as_str)
            .or_else(|| diag::did_you_mean(bad, names.iter().map(String::as_str)));
        let hint = match near {
            Some(s) => format!("did you mean `{s}`? "),
            None => String::new(),
        };
        return Err(serde::de::Error::custom(format!(
            "lacks: unknown command `{bad}`: {hint}spell it as the preview's notes do, e.g. `GS ( L` or `ESC L`, or `page mode` (docs/reference/preview.md lists them)"
        )));
    }
    Ok(names)
}

/// A warning for each quirk chit doesn't know: it does nothing, and is
/// most likely a misspelling of one it does.
fn unknown_quirks(quirks: &[String]) -> Vec<Diag> {
    let known = crate::emit::QUIRKS;
    quirks
        .iter()
        .filter(|q| !known.contains(&q.as_str()))
        .map(|q| {
            let d = Diag::warning(
                diag::UNKNOWN_QUIRK,
                Span::default(),
                format!("printer settings: no quirk is called `{q}`: it does nothing"),
            );
            match diag::did_you_mean(q, known.iter().copied()) {
                Some(s) => d.help(format!("did you mean `{s}`?")),
                None => d.help(format!(
                    "the quirks chit knows: {}",
                    known
                        .iter()
                        .map(|k| format!("`{k}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            }
        })
        .collect()
}

impl Default for Printer {
    fn default() -> Self {
        Printer {
            name: "default".into(),
            address: None,
            width_dots: 576,
            left_offset_dots: 0,
            dots_per_mm: 8.0,
            line_pitch_dots: 30,
            raster_baseline_offset: 0,
            merge_raster: true,
            feed_before_cut_mm: 3.0,
            blade_gap_mm: 14.0,
            bar_shave_dots: 1,
            has_cutter: true,
            native_qr: false,
            native_barcode: false,
            native_box_lines: false,
            native_upside_down: false,
            smallest_text_mm: 2.1,
            raster_font: "printer-a".into(),
            quirks: Vec::new(),
            min_line_dots: 24,
            lacks: Vec::new(),
            logo_max_bytes: None,
            fonts: FontTable::default(),
            codepages: CodePages::default(),
            double_byte: None,
            double_byte_size: CellSize::default(),
            logos: Logos::default(),
            limits: LimitTable::default(),
            dir: None,
            source: Source::Disk,
            preview_lead: true,
            notes: Vec::new(),
        }
    }
}

impl Printer {
    pub fn from_toml(src: &str) -> Result<Printer, String> {
        let mut p: Printer = toml::from_str(src).map_err(|e| e.to_string())?;
        crate::limits::Limits::new(&p, &BTreeMap::new())?;
        // Read as `gbk`, which it means; said once, here, so it's said
        // wherever the settings are used.
        let old = toml::from_str::<toml::Table>(src).ok().and_then(|t| {
            t.get("double_byte")
                .and_then(|v| v.as_str().map(|s| s == OLD_GBK))
        }) == Some(true);
        if old {
            p.notes.push(
                Diag::warning(diag::SETTING_RENAMED, Span::default(), format!("printer settings: `double_byte = \"{OLD_GBK}\"` is read as `\"gbk\"`: chit sends only GB 18030's two-byte part, which is GBK"))
                    .help("write `double_byte = \"gbk\"` in the printer settings"),
            );
        }
        p.notes.extend(unknown_quirks(&p.quirks));
        Ok(p)
    }

    /// Settings from a settings file's bytes, read as chit reads its files (UTF-8 or UTF-16, else Windows-1252 with a warning, kept
    /// in `notes`). Always found from the bytes, never in the chit's
    /// `encoding`: a settings file is usually written by another tool.
    pub fn from_toml_bytes(bytes: &[u8], path: &Path) -> Result<Printer, String> {
        let text = crate::source::decode(bytes, None, Some(&path.display().to_string()));
        let mut p =
            Printer::from_toml(&text.text).map_err(|e| format!("{}: {e}", path.display()))?;
        p.notes.extend(text.notes);
        Ok(p)
    }

    /// Read a settings file. Font and logo paths in it are relative to its
    /// folder, and a logo file that can't be read stops it loading.
    pub fn load(path: &Path) -> Result<Printer, String> {
        let bytes = crate::Source::Disk
            .read(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let mut p = Printer::from_toml_bytes(&bytes, path)?;
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        p.logos
            .check_files(&dir)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        p.dir = Some(dir);
        Ok(p)
    }

    /// Width of one `ch`: the `mono` cell, 12 dots on an 80 mm printer.
    pub(crate) fn ch_dots(&self) -> usize {
        12
    }

    /// Native `mono` columns across the paper (48 at 576 dots).
    pub fn columns(&self) -> usize {
        self.width_dots / self.ch_dots()
    }

    pub(crate) fn mm(&self, mm: f64) -> f64 {
        mm * self.dots_per_mm
    }

    pub fn to_toml(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    pub(crate) fn has_quirk(&self, q: &str) -> bool {
        self.quirks.iter().any(|x| x == q)
    }

    /// Can a native line move to a dot (`ESC $`), past a gap spaces can't
    /// make? Not when the settings say it `lacks` the command.
    pub(crate) fn moves_to_dot(&self) -> bool {
        !self.lacks.iter().any(|l| l == "ESC $")
    }

    /// Can it store and print NV graphics (`GS ( L`), the logos with
    /// two-character keys? Not when the settings say it `lacks` the command.
    pub(crate) fn has_graphics(&self) -> bool {
        !self.lacks.iter().any(|l| l == "GS ( L")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_toml_with_defaults() {
        let p = Printer::from_toml("name = \"kitchen\"\nfeed_before_cut_mm = 4\n").unwrap();
        assert_eq!(p.name, "kitchen");
        assert_eq!(p.feed_before_cut_mm, 4.0);
        assert_eq!(p.width_dots, 576);
        assert_eq!(p.columns(), 48);
    }

    #[test]
    fn reads_fonts() {
        let src = "[fonts]\njp = \"a.ttf\"\ndisplay = { regular = \"r.ttf\", bold = \"b.ttf\" }\nfallback = [\"jp\"]\n";
        let p = Printer::from_toml(src).unwrap();
        assert_eq!(p.fonts.fallback, ["jp"]);
        assert_eq!(p.fonts.faces["jp"], FontSource::Path("a.ttf".into()));
        assert_eq!(
            p.fonts.faces["display"],
            FontSource::Files {
                regular: "r.ttf".into(),
                bold: Some("b.ttf".into())
            }
        );
        // Written back as given, for `chit printer set`.
        assert_eq!(Printer::from_toml(&p.to_toml()).unwrap(), p);
        assert!(!Printer::default().to_toml().contains("fonts"));
    }

    #[test]
    fn reads_codepages() {
        let p = Printer::from_toml("[codepages]\ncp437 = 0\ncp1252 = 16\n").unwrap();
        assert!(p.codepages.has('€'));
        assert!(Printer::default()
            .codepages
            .iter()
            .map(|c| (c.name.as_str(), c.page))
            .eq([("cp437", 0)]));
        // Written back as given, and not at all when it's the default.
        assert_eq!(Printer::from_toml(&p.to_toml()).unwrap(), p);
        assert!(!Printer::default().to_toml().contains("codepages"));
        // A problem names the entry, where the other settings' errors are reported.
        let e = Printer::from_toml("[codepages]\ncp437 = 0\ncp850 = 0\n").unwrap_err();
        assert!(
            e.contains("line 1") && e.contains("codepages.cp850: page 0 is already `cp437`"),
            "{e}"
        );
    }

    #[test]
    fn reads_min_line_dots() {
        assert_eq!(Printer::default().min_line_dots, 24);
        let p = Printer::from_toml("min_line_dots = 27\n").unwrap();
        assert_eq!(p.min_line_dots, 27);
        assert_eq!(Printer::from_toml(&p.to_toml()).unwrap(), p);
        // Less than a line of text is a mistake, reported with its line.
        let e = Printer::from_toml("name = \"x\"\nmin_line_dots = 20\n").unwrap_err();
        assert!(
            e.contains("line 2") && e.contains("min_line_dots: 20 is less than a line of text"),
            "{e}"
        );
    }

    #[test]
    fn reads_lacks() {
        let p = Printer::from_toml("lacks = [\"GS ( L\", \"page mode\", \"ESC SP\"]\n").unwrap();
        assert_eq!(p.lacks, ["GS ( L", "page mode", "ESC SP"]);
        assert_eq!(Printer::from_toml(&p.to_toml()).unwrap(), p);
        assert!(!Printer::default().to_toml().contains("lacks"));
        // A name the preview doesn't know stops the settings loading.
        let e = Printer::from_toml("name = \"x\"\nlacks = [\"GS ( L\", \"GS(L\"]\n").unwrap_err();
        assert!(
            e.contains("line 2") && e.contains("lacks: unknown command `GS(L`"),
            "{e}"
        );
        // A near miss names the command meant; one like none doesn't.
        assert!(e.contains("did you mean `GS ( L`?"), "{e}");
        let e = Printer::from_toml("lacks = [\"graphics\"]\n").unwrap_err();
        assert!(!e.contains("did you mean"), "{e}");
    }

    #[test]
    fn warns_of_unknown_quirks() {
        // Known quirks load quietly.
        let all = crate::emit::QUIRKS
            .iter()
            .map(|q| format!("\"{q}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let p = Printer::from_toml(&format!("quirks = [{all}]\n")).unwrap();
        assert!(p.notes.is_empty(), "{:?}", p.notes);
        // A misspelt one still loads, with a warning naming the one meant.
        let p = Printer::from_toml("quirks = [\"fs_p_ignore_align\"]\n").unwrap();
        assert_eq!(p.quirks, ["fs_p_ignore_align"]);
        assert_eq!(p.notes.len(), 1);
        let n = &p.notes[0];
        assert_eq!(n.code, diag::UNKNOWN_QUIRK);
        assert_eq!(n.level, diag::Level::Warning);
        assert!(
            n.message.contains("no quirk is called `fs_p_ignore_align`"),
            "{n:?}"
        );
        assert_eq!(
            n.help.as_deref(),
            Some("did you mean `fs_p_ignores_align`?")
        );
        // One like none of them lists them all.
        let p = Printer::from_toml("quirks = [\"wobbly\"]\n").unwrap();
        assert_eq!(p.notes.len(), 1);
        let help = p.notes[0].help.as_deref().unwrap_or_default();
        assert!(
            help.starts_with("the quirks chit knows: ")
                && help.contains("`send_fs_dot_on_connect`"),
            "{help}"
        );
    }

    #[test]
    fn reads_double_byte() {
        assert_eq!(Printer::default().double_byte, None);
        assert!(!Printer::default().to_toml().contains("double_byte"));
        let p = Printer::from_toml("double_byte = \"gbk\"\n").unwrap();
        assert_eq!(p.double_byte, Some(DoubleByte::Gbk));
        assert!(p.notes.is_empty());
        assert_eq!(Printer::from_toml(&p.to_toml()).unwrap(), p);
        // GBK's old name means the same, with a warning, and is written back as `gbk`.
        let old = Printer::from_toml("double_byte = \"gb18030\"\n").unwrap();
        assert_eq!(old.double_byte, Some(DoubleByte::Gbk));
        assert_eq!(old.notes.len(), 1);
        assert!(
            old.notes[0]
                .message
                .contains("GB 18030's two-byte part, which is GBK"),
            "{:?}",
            old.notes
        );
        assert!(old.to_toml().contains("double_byte = \"gbk\""));
        // An unknown set stops the settings loading, naming the ones there are.
        let e = Printer::from_toml("name = \"x\"\ndouble_byte = \"gb\"\n").unwrap_err();
        assert!(
            e.contains("line 2")
                && e.contains("no double-byte set is called `gb`")
                && e.contains("`shift_jis`"),
            "{e}"
        );
    }

    #[test]
    fn reads_double_byte_size() {
        assert_eq!(
            Printer::default().double_byte_size,
            CellSize { w: 24, h: 24 }
        );
        assert!(!Printer::default().to_toml().contains("double_byte_size"));
        let p =
            Printer::from_toml("double_byte = \"gb2312\"\ndouble_byte_size = \"16x16\"\n").unwrap();
        assert_eq!(p.double_byte_size, CellSize { w: 16, h: 16 });
        assert_eq!(Printer::from_toml(&p.to_toml()).unwrap(), p);
        // Anything but width x height in dots, 8 to 48 each, stops the settings loading.
        for bad in [
            "16", "16x", "x16", "0x0", "4x4", "64x64", "16 by 16", "24X24",
        ] {
            let e = Printer::from_toml(&format!("name = \"x\"\ndouble_byte_size = \"{bad}\"\n"))
                .unwrap_err();
            assert!(
                e.contains("line 2")
                    && e.contains(&format!("double_byte_size: `{bad}` isn't a size")),
                "{bad}: {e}"
            );
        }
    }

    #[test]
    fn reads_raster_font() {
        assert_eq!(Printer::default().raster_font, "printer-a");
        let p = Printer::from_toml("raster_font = \"spleen\"\n").unwrap();
        assert_eq!(p.raster_font, "spleen");
        assert_eq!(Printer::from_toml(&p.to_toml()).unwrap(), p);
        let e = Printer::from_toml("name = \"x\"\nraster_font = \"mono\"\n").unwrap_err();
        assert!(
            e.contains("line 2") && e.contains("no raster font is called `mono`"),
            "{e}"
        );
    }

    #[test]
    fn rejects_unknown_keys() {
        assert!(Printer::from_toml("widht_dots = 1\n").is_err());
    }
}
