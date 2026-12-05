//! Raster fonts, parsed from BDF files.
//!
//! Chit Printer A 12x24 (OFL, from Iosevka Medium) stands in for the
//! printer's Font A: the preview draws native `mono` with it, and drawn
//! lines draw `mono` with it too (the `raster_font` setting's default), so
//! drawn text looks like the native lines around it. Its letters fill the
//! cell as a printer's do (capitals 21 dots, Spleen's 15). Made by
//! `tools/make_printer_font.py`; what it lacks, such as box drawing, comes
//! from Spleen 12x24.
//!
//! And Spleen (BSD-2-Clause):
//! - 12x24, the `spleen` font, and `mono` drawn with `raster_font = "spleen"`.
//! - 8x16 stands in for Font B (`mono-small`), in the preview and when a
//!   small line goes raster.
//! - 6x12 is the smallest, used when `overflow=fit` shrinks text.

use std::collections::HashMap;

/// The values `raster_font` takes: Chit Printer A (the default) or Spleen.
pub const RASTER_FONTS: &[&str] = &["printer-a", "spleen"];
use std::sync::OnceLock;

const SPLEEN_12X24: &str = include_str!("../fonts/spleen/spleen-12x24.bdf");
const SPLEEN_8X16: &str = include_str!("../fonts/spleen/spleen-8x16.bdf");
const SPLEEN_6X12: &str = include_str!("../fonts/spleen/spleen-6x12.bdf");
const PRINTER_A: &str = include_str!("../fonts/printer-a/chit-printer-a-12x24.bdf");

pub struct Font {
    pub cell_w: usize,
    pub cell_h: usize,
    /// Rows from the top of the cell to the baseline.
    pub ascent: usize,
    /// One entry per glyph: `cell_h` rows, leftmost dot in bit 15.
    glyphs: HashMap<char, Vec<u16>>,
    missing: Vec<u16>,
}

impl Font {
    pub fn spleen_12x24() -> &'static Font {
        static F: OnceLock<Font> = OnceLock::new();
        F.get_or_init(|| Font::from_bdf(SPLEEN_12X24))
    }
    pub fn spleen_8x16() -> &'static Font {
        static F: OnceLock<Font> = OnceLock::new();
        F.get_or_init(|| Font::from_bdf(SPLEEN_8X16))
    }
    pub fn spleen_6x12() -> &'static Font {
        static F: OnceLock<Font> = OnceLock::new();
        F.get_or_init(|| Font::from_bdf(SPLEEN_6X12))
    }
    /// The preview's Font A: Chit Printer A, with Spleen 12x24's glyphs
    /// for the characters it doesn't have.
    pub fn printer_a() -> &'static Font {
        static F: OnceLock<Font> = OnceLock::new();
        F.get_or_init(|| {
            let mut f = Font::from_bdf(PRINTER_A);
            for (c, g) in &Font::spleen_12x24().glyphs {
                f.glyphs.entry(*c).or_insert_with(|| g.clone());
            }
            f
        })
    }

    /// The font drawn lines draw `mono` in: the printer settings'
    /// `raster_font` (see [`RASTER_FONTS`]).
    pub fn raster(name: &str) -> &'static Font {
        match name {
            "spleen" => Font::spleen_12x24(),
            _ => Font::printer_a(),
        }
    }

    pub fn has(&self, c: char) -> bool {
        self.glyphs.contains_key(&c)
    }

    /// The glyph rows for `c`, or a hollow box if the font lacks it.
    pub fn glyph(&self, c: char) -> &[u16] {
        self.glyphs
            .get(&c)
            .map(Vec::as_slice)
            .unwrap_or(&self.missing)
    }

    /// Is dot (x, y) of `c`'s cell inked?
    pub fn dot(&self, c: char, x: usize, y: usize) -> bool {
        let g = self.glyph(c);
        x < 16 && y < g.len() && g[y] & (0x8000 >> x) != 0
    }

    /// Parse the subset of BDF that Spleen uses. Not a general BDF reader:
    /// it trusts the file and skips glyphs wider than 16 dots.
    pub fn from_bdf(src: &str) -> Font {
        let mut glyphs = HashMap::new();
        let (mut cell_w, mut cell_h, mut ascent) = (0usize, 0usize, 0i32);
        let mut code: Option<u32> = None;
        let mut bbx = (0i32, 0i32, 0i32, 0i32);
        let mut rows: Option<Vec<u16>> = None;
        for line in src.lines() {
            let mut parts = line.split_whitespace();
            let key = parts.next().unwrap_or("");
            let nums: Vec<i32> = parts.filter_map(|p| p.parse().ok()).collect();
            if let Some(r) = rows.as_mut() {
                if key == "ENDCHAR" {
                    let (w, h, xoff, yoff) = bbx;
                    if let (Some(ch), true) = (code.and_then(char::from_u32), w <= 16) {
                        let mut g = vec![0u16; cell_h];
                        let top = ascent - (yoff + h);
                        for (k, bits) in r.iter().enumerate() {
                            let y = top + k as i32;
                            if (0..cell_h as i32).contains(&y) {
                                g[y as usize] = bits.checked_shr(xoff.max(0) as u32).unwrap_or(0);
                            }
                        }
                        glyphs.insert(ch, g);
                    }
                    rows = None;
                } else if let Ok(v) = u32::from_str_radix(key, 16) {
                    let bits = key.len() * 4;
                    r.push(if bits >= 16 {
                        (v >> (bits - 16)) as u16
                    } else {
                        (v << (16 - bits)) as u16
                    });
                }
                continue;
            }
            match key {
                "FONTBOUNDINGBOX" if nums.len() >= 2 => {
                    cell_w = nums[0] as usize;
                    cell_h = nums[1] as usize;
                }
                "FONT_ASCENT" if !nums.is_empty() => ascent = nums[0],
                "ENCODING" => code = nums.first().map(|&n| n as u32),
                "BBX" if nums.len() == 4 => bbx = (nums[0], nums[1], nums[2], nums[3]),
                "BITMAP" => rows = Some(Vec::new()),
                _ => {}
            }
        }
        let missing = missing_box(cell_w, cell_h);
        Font {
            cell_w,
            cell_h,
            ascent: ascent.max(0) as usize,
            glyphs,
            missing,
        }
    }
}

/// Drawn for characters the font lacks: a hollow box inside the cell.
fn missing_box(w: usize, h: usize) -> Vec<u16> {
    let mut g = vec![0u16; h];
    if w < 4 || h < 6 {
        return g;
    }
    let (x0, x1) = (1, w - 2);
    let (y0, y1) = (h / 8, h - h / 5);
    for (y, row) in g.iter_mut().enumerate() {
        if y == y0 || y == y1 {
            for x in x0..=x1 {
                *row |= 0x8000 >> x;
            }
        } else if y > y0 && y < y1 {
            *row |= (0x8000 >> x0) | (0x8000 >> x1);
        }
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_load() {
        for (f, w, h) in [
            (Font::spleen_12x24(), 12, 24),
            (Font::spleen_8x16(), 8, 16),
            (Font::spleen_6x12(), 6, 12),
        ] {
            assert_eq!((f.cell_w, f.cell_h), (w, h));
            assert!(f.has('A') && f.has('ü') && f.has('─'));
            assert!(f.glyph('A').iter().any(|&r| r != 0));
            assert!(f.glyph(' ').iter().all(|&r| r == 0));
            assert!(!f.has('東'));
        }
    }

    #[test]
    fn printer_a_fills_the_cell() {
        let f = Font::printer_a();
        assert_eq!((f.cell_w, f.cell_h, f.ascent), (12, 24, 21));
        // Capitals 21 dots tall, as on a printer tested (Spleen's are 15).
        let rows = |c| f.glyph(c).iter().filter(|&&r| r != 0).count();
        assert_eq!(rows('H'), 21);
        assert_eq!(rows('E'), 21);
        assert!(f.has('€') && f.has('Ж') && f.has('Ω') && f.has('ł'));
        // Box drawing comes from Spleen, whose lines reach the cell's edges.
        assert_eq!(f.glyph('│'), Font::spleen_12x24().glyph('│'));
    }
}
