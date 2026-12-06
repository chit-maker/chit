//! Outline fonts (TrueType, OpenType) named in the printer settings'
//! `[fonts]`, drawn with `fontdue` like the emoji font.
//!
//! - **Always raster,** sized by `size=`: at `1x` the text sits in the same
//!   24-dot cell as `mono`, on the line's baseline (`plan::line_baseline`:
//!   `mono`'s when the line has `mono` letters, else [`BASELINE_1X`]), so
//!   a line mixing the two reads as one. Sizes here are in hundredths (`2.4x` is
//!   `(240, 240)`), since outline fonts draw fractional sizes exactly.
//! - **Proportional:** each character is as wide as its advance.
//! - **Black and white:** antialiased coverage is cut at 50%.
//!
//! - **Shaped where the writing needs it:** a word in Arabic, Hebrew, an
//!   Indic language, Thai and the like is shaped with `harfrust` ([`shape`]),
//!   so letters take their joined forms, marks sit where the font puts them
//!   and syllables are reordered; other text is drawn a character at a time.
//!
//! Loaded fonts are kept for the life of the process in a small table, so a
//! cell's look can name one by number (`CellFont::Outline`) and measure it
//! anywhere. A font is parsed once per file contents, however many chits use it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::RwLock;

use crate::codepage::double::CellSize;
use crate::diag::{self, Diag, Span};
use crate::raster::{Bitmap, TextLook};
use crate::settings::{FontSource, Printer};

/// The em size at `1x`, in dots: a little under the 24-dot cell, so capitals
/// come out about as tall as `mono`'s and CJK fits between the lines.
const EM_1X: f32 = 21.6;

/// Rows from the top of the 24-dot cell to the outline fonts' own baseline
/// at `1x`: Spleen 12x24's ascent, which leaves 5 rows for descenders. A
/// drawn line with `mono` letters puts them on `mono`'s baseline instead
/// (`plan::line_baseline`); a double-byte cell always uses this.
pub const BASELINE_1X: usize = 19;

/// Coverage at or above this is ink: half.
const THRESHOLD: u8 = 128;

/// One configured font: a regular face and maybe a bold one.
pub struct Face {
    pub name: String,
    regular: fontdue::Font,
    bold: Option<fontdue::Font>,
    /// The same files for shaping.
    shaper: harfrust::Font,
    shaper_bold: Option<harfrust::Font>,
    key: u64,
}

impl Face {
    /// Does the font draw `c`?
    pub fn has(&self, c: char) -> bool {
        c == ' ' || self.regular.lookup_glyph_index(c) != 0
    }

    /// Does the font have a space of its own (a cut-down font may not)?
    pub fn has_space(&self) -> bool {
        self.regular.lookup_glyph_index(' ') != 0
    }

    fn font(&self, bold: bool) -> &fontdue::Font {
        if bold {
            self.bold.as_ref().unwrap_or(&self.regular)
        } else {
            &self.regular
        }
    }

    fn shaper(&self, bold: bool) -> &harfrust::Font {
        if bold {
            self.shaper_bold.as_ref().unwrap_or(&self.shaper)
        } else {
            &self.shaper
        }
    }

    /// Bold is made by drawing twice, this far apart, when there's no bold
    /// file: a dot per line of height (`sy` in hundredths).
    fn embolden(&self, bold: bool, sy: u16) -> usize {
        if bold && self.bold.is_none() {
            dots(1, sy).max(1)
        } else {
            0
        }
    }
}

static FACES: RwLock<Vec<&'static Face>> = RwLock::new(Vec::new());

/// The face numbered `id`.
pub fn face(id: u16) -> &'static Face {
    FACES.read().unwrap()[id as usize]
}

fn hash(name: &str, regular: &[u8], bold: Option<&[u8]>) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (name, regular, bold).hash(&mut h);
    h.finish()
}

/// The number of the face made of these files, parsing them the first time.
pub fn intern(name: &str, regular: &[u8], bold: Option<&[u8]>) -> Result<u16, String> {
    let key = hash(name, regular, bold);
    if let Some(i) = FACES.read().unwrap().iter().position(|f| f.key == key) {
        return Ok(i as u16);
    }
    let parse = |b: &[u8]| {
        fontdue::Font::from_bytes(b, fontdue::FontSettings::default()).map_err(|e| e.to_string())
    };
    let shaper = |b: &[u8]| {
        harfrust::Font::new(b.to_vec(), 0).ok_or_else(|| "its tables can't be read".to_owned())
    };
    let face = Face {
        name: name.to_owned(),
        regular: parse(regular)?,
        bold: bold.map(parse).transpose()?,
        shaper: shaper(regular)?,
        shaper_bold: bold.map(shaper).transpose()?,
        key,
    };
    let mut faces = FACES.write().unwrap();
    if let Some(i) = faces.iter().position(|f| f.key == key) {
        return Ok(i as u16);
    }
    if faces.len() >= u16::MAX as usize {
        return Err("too many fonts loaded".into());
    }
    faces.push(Box::leak(Box::new(face)));
    Ok((faces.len() - 1) as u16)
}

/// The fonts a run can use: from the printer settings, loaded.
#[derive(Clone, Debug, Default)]
pub struct Fonts {
    /// Each configured name, and its face if it loaded.
    pub names: Vec<(String, Option<u16>)>,
    /// Faces to look in for characters the current font lacks, in order.
    pub fallback: Vec<u16>,
}

impl Fonts {
    /// A configured font: `None` if no font has that name, `Some(None)` if
    /// it has but didn't load.
    pub fn get(&self, name: &str) -> Option<Option<u16>> {
        self.names
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, id)| *id)
    }
}

/// Load the printer's `[fonts]`, reporting files that are missing or aren't fonts.
pub fn load(p: &Printer, diags: &mut Vec<Diag>) -> Fonts {
    let mut out = Fonts::default();
    let path = |f: &Path| -> PathBuf {
        match &p.dir {
            Some(d) if f.is_relative() => d.join(f),
            _ => f.to_path_buf(),
        }
    };
    let read = |name: &str, f: &Path, diags: &mut Vec<Diag>| -> Option<Vec<u8>> {
        match p.source.read(&path(f)) {
            Ok(b) => Some(b),
            Err(e) => {
                diags.push(
                    Diag::warning(
                        diag::BAD_FONT,
                        Span::default(),
                        format!("font `{name}`: can't read `{}`: {e}", f.display()),
                    )
                    .help("paths in `[fonts]` are relative to the printer settings file"),
                );
                None
            }
        }
    };
    for (name, src) in &p.fonts.faces {
        let (reg, bold) = match src {
            FontSource::Path(f) => (f, None),
            FontSource::Files { regular, bold } => (regular, bold.as_ref()),
        };
        let id = (|| {
            let r = read(name, reg, diags)?;
            let b = match bold {
                Some(b) => Some(read(name, b, diags)?),
                None => None,
            };
            match intern(name, &r, b.as_deref()) {
                Ok(id) => Some(id),
                Err(e) => {
                    diags.push(
                        Diag::warning(
                            diag::BAD_FONT,
                            Span::default(),
                            format!("font `{name}` isn't a font chit can read: {e}"),
                        )
                        .help("use a TrueType (.ttf) or OpenType (.otf) file"),
                    );
                    None
                }
            }
        })();
        out.names.push((name.clone(), id));
    }
    for name in &p.fonts.fallback {
        match out.get(name) {
            Some(Some(id)) => out.fallback.push(id),
            Some(None) => {}
            None => {
                let known: Vec<&str> = out.names.iter().map(|(n, _)| n.as_str()).collect();
                let mut d = Diag::warning(
                    diag::BAD_FONT,
                    Span::default(),
                    format!("`fallback` names `{name}`, which isn't in `[fonts]`"),
                );
                if let Some(s) = diag::did_you_mean(name, known.iter().copied()) {
                    d = d.help(format!("did you mean `{s}`?"));
                }
                diags.push(d);
            }
        }
    }
    out
}

/// A size in hundredths as a scale (exact for whole sizes, so they draw as
/// they always have).
fn scale(k: u16) -> f32 {
    k as f32 / 100.0
}

fn em(sy: u16) -> f32 {
    EM_1X * scale(sy)
}

/// `n` dots at `1x` scaled to `k` hundredths, rounded to whole dots.
fn dots(n: usize, k: u16) -> usize {
    (n * k as usize + 50) / 100
}

/// A character in a face, bold or not, at a size (in hundredths).
type Key = (u16, char, bool, (u16, u16));

/// A glyph to draw: a character's own, or one a shaper chose by number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum G {
    Ch(char),
    Id(u16),
}

/// A glyph in a face, bold or not, at a size (in hundredths).
type GlyphKey = (u16, G, bool, (u16, u16));

thread_local! {
    static ADVANCE: RefCell<HashMap<Key, usize>> = RefCell::new(HashMap::new());
    static GLYPHS: RefCell<HashMap<GlyphKey, Rc<Glyph>>> = RefCell::new(HashMap::new());
}

/// How wide `c` is, in dots, drawn in face `id` at `size` (in hundredths).
pub fn advance(id: u16, c: char, bold: bool, size: (u16, u16)) -> usize {
    ADVANCE.with(|a| {
        *a.borrow_mut()
            .entry((id, c, bold, size))
            .or_insert_with(|| {
                let f = face(id);
                let m = f.font(bold).metrics(c, em(size.1));
                let w = m.advance_width * scale(size.0) / scale(size.1);
                (w.round().max(0.0) as usize + f.embolden(bold, size.1)).max(1)
            })
    })
}

/// A glyph drawn in black and white, placed relative to the pen position
/// on the baseline.
struct Glyph {
    bmp: Bitmap,
    left: i64,
    /// Rows from the baseline up to the top of `bmp`.
    top: i64,
    /// The rows of `bmp` with ink: the first, and one past the last.
    rows: Option<(i64, i64)>,
}

impl Glyph {
    /// The rows its ink covers with its baseline at `base`: the first, and
    /// one past the last.
    fn ink(&self, base: i64) -> Option<(i64, i64)> {
        self.rows
            .map(|(a, b)| (base - self.top + a, base - self.top + b))
    }
}

/// The rows either covers, as one span (none if neither covers any).
pub fn union(a: Option<(i64, i64)>, b: Option<(i64, i64)>) -> Option<(i64, i64)> {
    match (a, b) {
        (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
        (a, b) => a.or(b),
    }
}

fn glyph(id: u16, c: G, bold: bool, size: (u16, u16)) -> Rc<Glyph> {
    GLYPHS.with(|g| {
        g.borrow_mut()
            .entry((id, c, bold, size))
            .or_insert_with(|| {
                let f = face(id);
                let (sx, sy) = (size.0 as usize, size.1 as usize);
                let (m, cov) = match c {
                    G::Ch(c) => f.font(bold).rasterize(c, em(size.1)),
                    G::Id(i) => f.font(bold).rasterize_indexed(i, em(size.1)),
                };
                // A size like `2x1` stretches across.
                let w = (m.width * sx).div_ceil(sy);
                let extra = f.embolden(bold, size.1);
                let mut bmp = Bitmap::new(w + extra, m.height);
                for y in 0..m.height {
                    for x in 0..w {
                        if cov[y * m.width + (x * sy / sx).min(m.width.saturating_sub(1))]
                            >= THRESHOLD
                        {
                            for k in 0..=extra {
                                bmp.ink((x + k) as i64, y as i64);
                            }
                        }
                    }
                }
                let left = (m.xmin as f32 * scale(size.0) / scale(size.1)).round() as i64;
                let rows = bmp
                    .ink_bounds()
                    .map(|(_, y, _, h)| (y as i64, (y + h) as i64));
                Rc::new(Glyph {
                    bmp,
                    left,
                    top: m.ymin as i64 + m.height as i64,
                    rows,
                })
            })
            .clone()
    })
}

/// Where a glyph is drawn: in face `id`, with its cell's top-left at
/// (`x`, `top`) and its baseline on row `base_1x` of the cell at `1x`,
/// scaled by `size` (in hundredths) and rounded.
#[derive(Clone, Copy)]
pub struct At {
    pub id: u16,
    pub x: i64,
    pub top: i64,
    pub base_1x: usize,
    pub size: (u16, u16),
}

/// Draw `c` where `at` says; the cell is `advance` wide and 24 dots tall
/// at `1x`. Returns the rows its glyph's ink covers in `dst` (none when
/// inverse: then the ink is cut out of a band over the cell, and goes no
/// further).
pub fn draw(dst: &mut Bitmap, at: At, c: char, look: TextLook) -> Option<(i64, i64)> {
    let At {
        id,
        x,
        top: cell_top,
        base_1x,
        size,
    } = at;
    // Lines (underline, strike) are a dot thick per line of height.
    let sh = dots(1, size.1).max(1) as i64;
    let adv = advance(id, c, look.bold, size) as i64;
    let cell_h = dots(24, size.1) as i64;
    let base = dots(base_1x, size.1) as i64;
    let g = glyph(id, G::Ch(c), look.bold, size);
    let ink = g.ink(cell_top + base);
    // Drawn into its own cell first, with room above and below for
    // glyphs that reach outside it, then decorated.
    let pad = cell_h;
    let mut cell = Bitmap::new(
        (adv + g.bmp.w as i64 + g.left.abs()) as usize + 8,
        (cell_h + 2 * pad) as usize,
    );
    let gy0 = pad + base - g.top;
    for gy in 0..g.bmp.h {
        let y = gy0 + gy as i64;
        let shear = if look.italic {
            (pad + cell_h - y) / 5 - 2 * sh
        } else {
            0
        };
        for gx in 0..g.bmp.w {
            if g.bmp.get(gx, gy) {
                cell.ink(g.left.max(0) + gx as i64 + shear, y);
            }
        }
    }
    let base = pad + base;
    if let Some((uy, uh)) = look.underline_band(base, sh) {
        cell.fill_rect(0, uy, adv, uh, true);
    }
    if look.strike {
        let sy = base - dots(base_1x, size.1) as i64 * 2 / 5;
        cell.fill_rect(0, sy, adv, sh.max(2), true);
    }
    let left = g.left.min(0);
    if look.inverse {
        // The band covers the cell, as for `mono`; ink inside it is cut out.
        dst.fill_rect(x, cell_top, adv, cell_h + 2, true);
        for yy in 0..cell.h {
            for xx in 0..cell.w {
                let (dx, dy) = (x + left + xx as i64, cell_top + yy as i64 - pad);
                if cell.get(xx, yy)
                    && dx >= x
                    && dx < x + adv
                    && dy >= cell_top
                    && dy < cell_top + cell_h + 2
                {
                    dst.set(dx, dy, false);
                }
            }
        }
        return None;
    }
    dst.blit(&cell, x + left, cell_top - pad);
    ink
}

/// Draw the combining mark `c` centred over the letter whose cell `at`
/// gives, `width` dots wide. Only its ink: the letter has drawn any lines
/// and band, and in an inverse band the mark is cut out of it. Returns
/// the rows its ink covers, as [`draw`].
pub fn draw_mark(
    dst: &mut Bitmap,
    at: At,
    c: char,
    width: usize,
    bold: bool,
    inverse: bool,
) -> Option<(i64, i64)> {
    let At {
        id,
        x,
        top: cell_top,
        base_1x,
        size,
    } = at;
    let g = glyph(id, G::Ch(c), bold, size);
    let x0 = x + (width as i64 - g.bmp.w as i64) / 2;
    let y0 = cell_top + dots(base_1x, size.1) as i64 - g.top;
    for gy in 0..g.bmp.h {
        for gx in 0..g.bmp.w {
            if g.bmp.get(gx, gy) {
                dst.set(x0 + gx as i64, y0 + gy as i64, !inverse);
            }
        }
    }
    g.ink(cell_top + dots(base_1x, size.1) as i64)
        .filter(|_| !inverse)
}

/// A full-width character as a printer's double-byte font prints it: a
/// cell `at_1x` dots at `1x` (the settings' `double_byte_size`, mostly 24
/// square), `size` whole times that, with the glyph
/// from face `id` centred in it, or an empty box when there's no face
/// that has it. Underlined across the whole cell, `underline` dots thick
/// (the printer's line doesn't grow with the size); inverse cuts the ink
/// out of a band over the cell.
pub fn full_width_cell(
    id: Option<u16>,
    c: char,
    at_1x: CellSize,
    size: (usize, usize),
    bold: bool,
    underline: u8,
    inverse: bool,
) -> Bitmap {
    let (sw, sh) = (size.0.max(1), size.1.max(1));
    let (w, h) = (at_1x.w as usize * sw, at_1x.h as usize * sh);
    let mut cell = Bitmap::new(w, h);
    // The outline font's 1x fills a 24-dot cell: scaled to this one.
    let k = (
        (100 * sw * at_1x.w as usize / 24) as u16,
        (100 * sh * at_1x.h as usize / 24) as u16,
    );
    match id {
        Some(id) => {
            let adv = advance(id, c, bold, k);
            let x = (w as i64 - adv as i64) / 2;
            let at = At {
                id,
                x,
                top: 0,
                base_1x: BASELINE_1X,
                size: k,
            };
            draw(
                &mut cell,
                at,
                c,
                TextLook {
                    bold,
                    ..TextLook::default()
                },
            );
        }
        None => {
            // A box a little inside the cell, as a font draws a missing glyph.
            let (m, t) = (2 * sw as i64, sh.max(1) as i64);
            let (bw, bh) = (w as i64 - 2 * m, dots(BASELINE_1X, k.1) as i64 - m);
            cell.fill_rect(m, m, bw, t, true);
            cell.fill_rect(m, m + bh - t, bw, t, true);
            cell.fill_rect(m, m, sw as i64, bh, true);
            cell.fill_rect(m + bw - sw as i64, m, sw as i64, bh, true);
        }
    }
    if underline > 0 {
        let uy = (dots(BASELINE_1X, k.1) + 2 * sh) as i64;
        cell.fill_rect(0, uy, w as i64, underline as i64, true);
    }
    if inverse {
        for y in 0..h {
            for x in 0..w {
                let v = !cell.get(x, y);
                cell.set(x as i64, y as i64, v);
            }
        }
    }
    cell
}

/// A glyph a shaper placed, in dots from the left of its cluster and up
/// from the baseline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    gid: u16,
    x: i64,
    y: i64,
}

/// What the shaper made of some characters that print as one: their glyphs,
/// left to right, and how wide they are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cluster {
    /// Where its characters start in the text shaped, counted in characters.
    pub start: usize,
    pub width: usize,
    pub glyphs: Vec<Placed>,
}

/// Shape `text` (one word, all in face `id`) as the font's rules say: Arabic
/// letters joined, ligatures made, marks placed, Indic syllables reordered.
/// `rtl` is its direction; `pre` and `post` are the letters either side of
/// it, there only so its first and last letters join to them. The clusters
/// come in the order of the text, each with its glyphs left to right, so a
/// right-to-left word reads right once its clusters are put in reverse.
pub fn shape(
    id: u16,
    text: &str,
    rtl: bool,
    bold: bool,
    size: (u16, u16),
    pre: &str,
    post: &str,
) -> Option<Vec<Cluster>> {
    let f = face(id);
    let font = harfrust::ShaperFont::new(f.shaper(bold));
    let mut buf = harfrust::Buffer::new();
    buf.push_str(text);
    buf.set_pre_context(pre);
    buf.set_post_context(post);
    buf.set_direction(if rtl {
        harfrust::Direction::RightToLeft
    } else {
        harfrust::Direction::LeftToRight
    });
    buf.guess_segment_properties();
    // A fresh buffer with a direction can't fail today, but harfrust may add
    // errors: the caller draws the run a character at a time instead.
    harfrust::shape(&font, &mut buf, harfrust::ShapeOptions::new()).ok()?;
    let ky = em(size.1) / font.units_per_em() as f32;
    let kx = ky * scale(size.0) / scale(size.1);
    let extra = f.embolden(bold, size.1) as f32;
    // Each glyph, left to right: its cluster (a byte offset), number, place
    // and the pen after it, in dots.
    let mut pen = 0.0f32;
    let mut placed: Vec<(u32, u16, f32, f32, f32, f32)> = Vec::new();
    for (info, pos) in buf.glyph_infos().iter().zip(buf.glyph_positions()) {
        let x = pen + pos.x_offset as f32 * kx;
        let y = pos.y_offset as f32 * ky;
        let start = pen;
        pen += pos.x_advance as f32 * kx;
        if pos.x_advance > 0 {
            pen += extra;
        }
        placed.push((info.cluster, info.glyph_id as u16, x, y, start, pen));
    }
    let mut clusters: Vec<(u32, Cluster)> = Vec::new();
    let mut i = 0;
    while i < placed.len() {
        let c = placed[i].0;
        let j = (i..placed.len())
            .find(|&j| placed[j].0 != c)
            .unwrap_or(placed.len());
        let (left, right) = (placed[i].4.round(), placed[j - 1].5.round());
        let glyphs = placed[i..j]
            .iter()
            .map(|g| Placed {
                gid: g.1,
                x: (g.2.round() - left) as i64,
                y: g.3.round() as i64,
            })
            .collect();
        let start = text[..c as usize].chars().count();
        clusters.push((
            c,
            Cluster {
                start,
                width: (right - left).max(0.0) as usize,
                glyphs,
            },
        ));
        i = j;
    }
    clusters.sort_by_key(|c| c.0);
    Some(clusters.into_iter().map(|c| c.1).collect())
}

/// Draw a shaped cluster, `width` dots wide, where `at` says, as [`draw`]
/// draws a character, and return the rows its glyphs' ink covers, as it
/// does.
pub fn draw_shaped(
    dst: &mut Bitmap,
    at: At,
    glyphs: &[Placed],
    width: usize,
    look: TextLook,
) -> Option<(i64, i64)> {
    let At {
        id,
        x,
        top: cell_top,
        base_1x,
        size,
    } = at;
    let sh = dots(1, size.1).max(1) as i64;
    let adv = width as i64;
    let cell_h = dots(24, size.1) as i64;
    let base = dots(base_1x, size.1) as i64;
    // Room round the cell for ink that reaches outside it.
    let pad = cell_h;
    let mut cell = Bitmap::new((adv + 2 * pad) as usize, (cell_h + 2 * pad) as usize);
    let mut ink = None;
    for p in glyphs {
        let g = glyph(id, G::Id(p.gid), look.bold, size);
        ink = union(ink, g.ink(cell_top + base - p.y));
        let gy0 = pad + base - g.top - p.y;
        for gy in 0..g.bmp.h {
            let y = gy0 + gy as i64;
            let shear = if look.italic {
                (pad + cell_h - y) / 5 - 2 * sh
            } else {
                0
            };
            for gx in 0..g.bmp.w {
                if g.bmp.get(gx, gy) {
                    cell.ink(pad + p.x + g.left + gx as i64 + shear, y);
                }
            }
        }
    }
    let base = pad + base;
    if let Some((uy, uh)) = look.underline_band(base, sh) {
        cell.fill_rect(pad, uy, adv, uh, true);
    }
    if look.strike {
        let sy = base - dots(base_1x, size.1) as i64 * 2 / 5;
        cell.fill_rect(pad, sy, adv, sh.max(2), true);
    }
    if look.inverse {
        dst.fill_rect(x, cell_top, adv, cell_h + 2, true);
        for yy in 0..cell.h {
            for xx in 0..cell.w {
                let (dx, dy) = (x - pad + xx as i64, cell_top + yy as i64 - pad);
                if cell.get(xx, yy)
                    && dx >= x
                    && dx < x + adv
                    && dy >= cell_top
                    && dy < cell_top + cell_h + 2
                {
                    dst.set(dx, dy, false);
                }
            }
        }
        return None;
    }
    dst.blit(&cell, x - pad, cell_top - pad);
    ink
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jp() -> u16 {
        let b = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fonts/NotoSansJP-Bold-subset.ttf"
        ))
        .unwrap();
        intern("jp", &b, None).unwrap()
    }

    #[test]
    fn interns_once() {
        assert_eq!(jp(), jp());
        assert!(face(jp()).has('寿') && !face(jp()).has('\u{1F600}'));
    }

    #[test]
    fn widths_scale() {
        let id = jp();
        let one = advance(id, '寿', false, (100, 100));
        assert!((20..=23).contains(&one), "{one}");
        assert!(advance(id, '寿', false, (300, 300)).abs_diff(one * 3) <= 2);
        assert!(advance(id, '寿', false, (240, 240)).abs_diff(one * 12 / 5) <= 2);
        assert!(advance(id, 'i', false, (100, 100)) < one);
    }

    #[test]
    fn shapes_arabic() {
        let b = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fonts/NotoSansArabic-Bold-subset.ttf"
        ))
        .unwrap();
        let id = intern("arabic", &b, None).unwrap();
        // Lam before alef takes the form that makes their ligature.
        let la = shape(id, "لا", true, false, (100, 100), "", "").unwrap();
        let lam = shape(id, "ل", true, false, (100, 100), "", "").unwrap();
        assert_ne!(la[0].glyphs[0].gid, lam[0].glyphs[0].gid);
        // Joined, a letter is narrower than on its own.
        let alone = shape(id, "ب", true, false, (100, 100), "", "").unwrap()[0].width;
        let joined = shape(id, "ببب", true, false, (100, 100), "", "").unwrap();
        assert_eq!(
            joined.iter().map(|c| c.start).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        assert!(joined[1].width < alone, "{} {alone}", joined[1].width);
        // Context joins a letter to its neighbours without shaping them.
        let mid = shape(id, "ب", true, false, (100, 100), "ب", "ب").unwrap();
        assert_eq!(mid[0].width, joined[1].width);
    }

    #[test]
    fn rejects_non_fonts() {
        assert!(intern("bad", b"not a font", None).is_err());
    }
}
