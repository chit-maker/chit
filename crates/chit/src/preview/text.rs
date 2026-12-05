//! Text: the line being built up, character by character, and printing it.

use super::page::{Ink, Page};
use crate::font::Font;
use crate::raster::{Bitmap, TextLook};

/// How the next character looks: what `ESC !`, `GS !`, `ESC E`, `ESC V`
/// and friends set.
#[derive(Clone, Copy, Debug, Default)]
pub struct Look {
    pub bold: bool,
    /// `ESC G`: double-strike, which prints as bold.
    pub double: bool,
    pub underline: u8,
    pub inverse: bool,
    pub font_b: bool,
    /// Width and height multipliers.
    pub size: (usize, usize),
    /// `ESC V`: turned 90° clockwise.
    pub rotated: bool,
    /// Mirrored top to bottom, by a printer that garbles turned sizes.
    pub flipped: bool,
    pub ink: Ink,
}

impl Look {
    /// How a printer with `esc_v_sizes_garbled` prints a turned character
    /// with a size: with double height not turned, double both ways; with
    /// double width alone upside down (mirrored top to bottom).
    pub fn garbled(self) -> Look {
        let (w, h) = self.size;
        if h > 1 {
            Look {
                rotated: false,
                size: (w.max(h), h),
                ..self
            }
        } else {
            Look {
                rotated: false,
                flipped: true,
                underline: 0,
                ..self
            }
        }
    }

    /// A character cell's width: Font A is 12 dots, Font B 9.
    pub fn cell_w(&self) -> usize {
        (if self.font_b { 9 } else { 12 }) * self.size.0
    }

    /// A character cell's height. Font B is drawn low in a Font A cell.
    fn cell_h(&self) -> usize {
        24 * self.size.1
    }

    /// The least the paper must feed after a line with this character:
    /// Font B is 17 dots tall, though it's drawn low in a 24-dot cell.
    fn feed(&self) -> usize {
        (if self.font_b { 17 } else { 24 }) * self.size.1
    }
}

/// How far something put on the line moves the print position across
/// (`w`, without any spacing after it), and the paper feed it needs.
#[derive(Clone, Copy)]
struct Advance {
    w: usize,
    feed: usize,
}

/// Something placed on the line: a character or a bit image.
struct Item {
    /// Dots from the start of the print area.
    x: usize,
    /// How far it moves the print position (without any spacing after it).
    w: usize,
    bmp: Bitmap,
    /// The paper feed it needs.
    feed: usize,
    ink: Ink,
}

/// The line being built: what's on it and where the next character goes.
#[derive(Default)]
pub struct Line {
    items: Vec<Item>,
    /// The print position, in dots from the start of the print area.
    pub x: usize,
}

/// Where and how a line prints: what `GS L`, `GS W`, `ESC a`, `ESC {` and
/// the line spacing say when it's printed.
pub struct Place {
    pub margin: usize,
    pub area: usize,
    pub align: u8,
    pub upside_down: bool,
    pub spacing: usize,
    /// The printer settings' `min_line_dots`: the least a line of 24-dot
    /// characters steps, whatever the line spacing says.
    pub min_step: usize,
}

impl Line {
    /// Put character `ch` at the print position, then move on by its width
    /// and `gap` dots. Wraps first if it doesn't fit in the print area.
    pub fn char(&mut self, ch: char, look: Look, gap: usize, page: &mut Page, place: &Place) {
        if look.rotated {
            // Turned (`ESC V`): sized in the glyph, then turned, as Epson
            // documents ("double width and height are reversed"), and no
            // underline, as printers tested print it.
            let cell = glyph(
                ch,
                Look {
                    underline: 0,
                    ..look
                },
            )
            .rotated(90);
            let by = Advance {
                w: cell.w,
                feed: look.feed(),
            };
            self.put(cell, by, look.ink, gap, page, place);
            return;
        }
        let mut cell = glyph(ch, look);
        if look.flipped {
            // Mirrored top to bottom: on paper A reads ∀ and B still B.
            let mut f = Bitmap::new(cell.w, cell.h);
            for y in 0..cell.h {
                for x in 0..cell.w {
                    if cell.get(x, cell.h - 1 - y) {
                        f.set(x as i64, y as i64, true);
                    }
                }
            }
            cell = f;
        }
        let by = Advance {
            w: look.cell_w(),
            feed: look.feed(),
        };
        self.put(cell, by, look.ink, gap, page, place);
    }

    /// Put a double-byte character's cell (already drawn at its size) on
    /// the line, with `FS S`'s spacing `left` and `right` of it. Turned
    /// (`ESC V`), it turns as the font's own characters do.
    pub fn wide_char(
        &mut self,
        cell: Bitmap,
        look: Look,
        left: usize,
        right: usize,
        page: &mut Page,
        place: &Place,
    ) {
        let cell = if look.rotated { cell.rotated(90) } else { cell };
        let mut bmp = Bitmap::new(left + cell.w + right, cell.h);
        bmp.blit(&cell, left as i64, 0);
        let by = Advance {
            w: bmp.w,
            feed: cell.h,
        };
        self.put(bmp, by, look.ink, 0, page, place);
    }

    /// Put a user-defined character's dots (already scaled) on the line.
    /// Turned (`ESC V`), they turn as the font's own characters do: sized,
    /// then turned.
    pub fn user_char(
        &mut self,
        bmp: Bitmap,
        look: Look,
        gap: usize,
        page: &mut Page,
        place: &Place,
    ) {
        let bmp = if look.rotated { bmp.rotated(90) } else { bmp };
        let by = Advance {
            w: bmp.w,
            feed: bmp.h,
        };
        self.put(bmp, by, look.ink, gap, page, place);
    }

    /// Put a bit image (`ESC *`) on the line.
    pub fn image(&mut self, bmp: Bitmap, ink: Ink, page: &mut Page, place: &Place) {
        let by = Advance {
            w: bmp.w,
            feed: bmp.h,
        };
        self.put(bmp, by, ink, 0, page, place);
    }

    /// Put `bmp` on the line, moving the print position `by.w` dots (and
    /// `gap` more) and needing `by.feed` dots of paper feed.
    fn put(
        &mut self,
        bmp: Bitmap,
        by: Advance,
        ink: Ink,
        gap: usize,
        page: &mut Page,
        place: &Place,
    ) {
        let Advance { w, feed } = by;
        if self.x + w > place.area && !self.items.is_empty() {
            self.print(page, place, true);
        }
        self.items.push(Item {
            x: self.x,
            w,
            bmp,
            feed,
            ink,
        });
        self.x += w + gap;
    }

    /// Print the line and feed. An empty line feeds one line only if
    /// `force` (a line feed does; a command that just prints what's
    /// pending doesn't).
    pub fn print(&mut self, page: &mut Page, place: &Place, force: bool) {
        if self.items.is_empty() {
            if force {
                page.y += place.spacing;
            }
            self.x = 0;
            return;
        }
        let max_h = self.items.iter().map(|i| i.bmp.h).max().unwrap_or(24);
        // Line up by the cells, not the spill of bold dots.
        let extent = self.items.iter().map(|i| i.x + i.w).max().unwrap_or(0);
        let shift = align_shift(place.align, place.area.saturating_sub(extent));
        for ink in [Ink::Black, Ink::Red] {
            let mut b = Bitmap::new(place.area, max_h + 4);
            let mut any = false;
            for it in self.items.iter().filter(|i| i.ink == ink) {
                b.blit(&it.bmp, (shift + it.x) as i64, (max_h - it.bmp.h) as i64);
                any = true;
            }
            if any {
                if place.upside_down {
                    b = b.rotated(180);
                }
                page.blit(&b, place.margin as i64, page.y, ink);
            }
        }
        // The printer steps at least the tallest character; one whose least
        // step is more than 24 dots leaves that many more below it.
        let tallest = self.items.iter().map(|i| i.feed).max().unwrap_or(24);
        page.y += place
            .spacing
            .max(tallest + place.min_step.saturating_sub(24));
        self.items.clear();
        self.x = 0;
    }
}

/// How far `ESC a` moves something across, given the `free` dots beside it.
pub fn align_shift(align: u8, free: usize) -> usize {
    match align {
        1 => free / 2,
        2 => free,
        _ => 0,
    }
}

/// One character's cell, its glyph drawn as the printer would (bold,
/// underline, inverse), one dot wider for the spill of bold.
fn glyph(ch: char, look: Look) -> Bitmap {
    let (sw, sh) = look.size;
    let font = if look.font_b {
        Font::spleen_8x16()
    } else {
        Font::printer_a()
    };
    let (cw, chh) = (look.cell_w(), look.cell_h());
    let top = if look.font_b { (7 * sh) as i64 } else { 0 };
    let text_look = TextLook {
        bold: look.bold || look.double,
        underline: look.underline,
        inverse: false,
        italic: false,
        strike: false,
    };
    let mut g = Bitmap::new((font.cell_w * sw + 1).max(cw), chh);
    g.draw_char(font, ch, 0, top, (sw, sh), text_look);
    if !look.inverse {
        return g;
    }
    let mut cell = Bitmap::new(cw, chh);
    cell.fill_rect(0, 0, cw as i64, chh as i64, true);
    for y in 0..chh {
        for x in 0..cw {
            if g.get(x, y) {
                cell.set(x as i64, y as i64, false);
            }
        }
    }
    cell
}

/// `ESC R n`: the international character set, which swaps twelve ASCII
/// characters for national ones. `None` for a set this table doesn't know.
pub fn international(set: u8, b: u8) -> Option<Option<char>> {
    const AT: [u8; 12] = [
        0x23, 0x24, 0x40, 0x5B, 0x5C, 0x5D, 0x5E, 0x60, 0x7B, 0x7C, 0x7D, 0x7E,
    ];
    const SETS: [&str; 18] = [
        "#$@[\\]^`{|}~", // 0 USA
        "#$à°ç§^`éùè¨",  // 1 France
        "#$§ÄÖÜ^`äöüß",  // 2 Germany
        "£$@[\\]^`{|}~", // 3 UK
        "#$@ÆØÅ^`æøå~",  // 4 Denmark I
        "#¤ÉÄÖÅÜéäöåü",  // 5 Sweden
        "#$@°\\é^ùàòèì", // 6 Italy
        "₧$@¡Ñ¿^`¨ñ}~",  // 7 Spain I
        "#$@[¥]^`{|}~",  // 8 Japan
        "#¤ÉÆØÅÜéæøåü",  // 9 Norway
        "#$ÉÆØÅÜéæøåü",  // 10 Denmark II
        "#$á¡Ñ¿é`íñóú",  // 11 Spain II
        "#$á¡Ñ¿éüíñóú",  // 12 Latin America
        "#$@[₩]^`{|}~",  // 13 Korea
        "#$ŽŠĐĆČžšđćč",  // 14 Slovenia / Croatia
        "#¥@[\\]^`{|}~", // 15 China
        "#₫@[\\]^`{|}~", // 16 Vietnam
        "#$@[\\]^`{|}~", // 17 Arabia
    ];
    let set = SETS.get(set as usize)?;
    Some(
        AT.iter()
            .position(|&a| a == b)
            .and_then(|k| set.chars().nth(k)),
    )
}
