//! A line of text drawn as a picture, with any ink that reaches past its
//! box.

use super::{line_pitch, line_spacing};
use crate::font::Font;
use crate::layout::{CellFont, Inline, Look, Pattern, TextLine, FIELD_FOOT};
use crate::modes::Align;
use crate::raster::{Bitmap, Fill, LineStyle, Rect, TextLook};
use crate::settings::Printer;

/// The row, of a 24-row cell at `1x`, that all of a drawn line's text sits
/// on.
///
/// With letters in `mono` on the line, it's the baseline of the font
/// `mono` is drawn in (`raster_font`: 21 for Chit Printer A, 19 for
/// Spleen), so `mono` keeps the place it has on a native line and the
/// outline text beside it (Hebrew, Thai, Japanese…) comes down to it.
/// Without, it's row 19, Spleen 12x24's, leaving outline descenders the
/// 5 rows under it. Box-drawing characters have no baseline, so a box's
/// border doesn't count as `mono` letters. Punctuation belongs to the text
/// around it: `mono` punctuation in Hebrew (`!`, `:`, `.`) doesn't count,
/// so a wrapped paragraph's lines sit alike; on a line with no other text
/// it does.
pub fn line_baseline(l: &TextLine, p: &Printer) -> usize {
    let (mut mono_words, mut mono_marks, mut other_text) = (false, false, false);
    for c in &l.cells {
        match c {
            Inline::Ch(ch, k) | Inline::Leader(ch, k, ..)
                if !ch.is_whitespace()
                    && !c.is_invisible()
                    && !('\u{2500}'..='\u{259F}').contains(ch) =>
            {
                let punct = !ch.is_alphanumeric();
                match (k.font == CellFont::A, punct) {
                    (true, false) => mono_words = true,
                    (true, true) => mono_marks = true,
                    (false, false) => other_text = true,
                    (false, true) => {}
                }
            }
            Inline::Shaped(_) => other_text = true,
            _ => {}
        }
    }
    if mono_words || (mono_marks && !other_text) {
        Font::raster(&p.raster_font).ascent
    } else {
        crate::outline::BASELINE_1X
    }
}

/// Where a cell of height `sh` starts down a line `h` dots tall whose
/// tallest text is `smax` (both in hundredths of a line: `2.4x` is 240).
/// By default every cell sits on one baseline; `vpos=middle` centres a
/// smaller cell on the tallest text's letters, `vpos=top` aligns their tops.
fn cell_top(h: usize, pitch: usize, base: usize, smax: usize, sh: usize, look: &Look) -> i64 {
    // Whole dots, rounded: `k` hundredths of `n` dots.
    let of = |n: usize, k: usize| ((n * k + 50) / 100) as i64;
    // Letters sit on row `base` of a 24-row cell (at `1x`, scaled with the
    // size); the line's top is the tallest cell's top.
    let top = h as i64 - of(pitch, smax);
    match look.vpos {
        crate::modes::VAlign::Bottom => top + of(base, smax) - of(base, sh),
        crate::modes::VAlign::Middle => top + ((24 * smax.saturating_sub(sh) + 100) / 200) as i64,
        crate::modes::VAlign::Top => top,
    }
}

/// A text line drawn with any ink that reaches outside its box: `bmp` has
/// `above` rows over the box, then the box itself, `h` rows (as tall as
/// the line's spacing), then the rows under it.
pub struct Inked {
    pub bmp: Bitmap,
    pub above: usize,
    pub h: usize,
    /// How far its letters' ink reaches past the box: rows above it, and
    /// below. Only an outline font's glyphs can (a Thai tone mark stacked
    /// over a vowel, an accent over a capital, a deep tail); everything
    /// else is drawn inside its cell.
    pub reach: (usize, usize),
    /// The rows the outline glyphs' ink covers, from the top of the box:
    /// the first, and one past the last.
    pub ink: Option<(i64, i64)>,
}

impl Inked {
    /// The line's own box.
    pub fn boxed(&self) -> Bitmap {
        self.bmp.crop(0, self.above, self.bmp.w, self.h)
    }
    /// The box with `up` rows over it and `down` under it.
    pub fn grown(&self, up: usize, down: usize) -> Bitmap {
        self.bmp
            .crop(0, self.above - up, self.bmp.w, up + self.h + down)
    }
    /// Draw the ink above the box over the foot of `prev`, the line drawn
    /// just above it.
    pub fn spill_up(&self, prev: &mut Bitmap) {
        if self.above > 0 {
            prev.blit(&self.bmp, 0, prev.h as i64 - self.above as i64);
        }
    }
    /// Draw the ink below the box over the head of `next`, the line drawn
    /// just below it.
    pub fn spill_down(&self, next: &mut Bitmap) {
        if self.bmp.h > self.above + self.h {
            next.blit(&self.bmp, 0, -((self.above + self.h) as i64));
        }
    }
}

/// How far a line's ink reaches above and below its box, in dots.
pub fn reach(l: &TextLine, p: &Printer) -> (usize, usize) {
    let outline = l.cells.iter().any(|c| match c {
        Inline::Ch(_, k) | Inline::Mark(_, k) | Inline::Leader(_, k, ..) => {
            matches!(k.font, CellFont::Outline(_))
        }
        Inline::Shaped(_) => true,
        _ => false,
    });
    if outline {
        draw_line(l, l.width.max(l.content_width()), p).reach
    } else {
        (0, 0)
    }
}

/// Draw a text line as an image `width` dots wide and as tall as its
/// spacing ([`line_spacing`]).
pub fn render_line(l: &TextLine, width: usize, p: &Printer) -> Bitmap {
    let d = draw_line(l, width, p);
    if d.above == 0 && d.h == d.bmp.h {
        d.bmp
    } else {
        d.boxed()
    }
}

/// Draw a text line `width` dots wide, in a box as tall as its spacing
/// ([`line_spacing`]).
///
/// The cells sit at the top of the box, as at the natural spacing, with
/// the room under them below. Spaced further apart, the box is taller
/// underneath; closer, it's shorter underneath, never cutting into a cell:
/// the spacing is at least the tallest cell, and a short cell (font B
/// sits low in a 24-dot one) loses the empty rows above it instead. So
/// every line of a size has its baseline at the same height in its box,
/// and baselines are exactly the spacing apart.
///
/// Ink that reaches past the box (a Thai tone mark stacked over a vowel,
/// an accent over a capital, a deep tail) is kept in [`Inked`], with how
/// far it reaches: the line grows to fit it, or, spaced, it's drawn over
/// the room of the line next to it.
pub fn draw_line(l: &TextLine, width: usize, p: &Printer) -> Inked {
    let b = LineBox::of(l, p);
    let cells = on_grid(&l.cells, l.align == Align::Right);
    let content: usize = cells.iter().map(Inline::width).sum();
    let free = l.width.min(width).saturating_sub(content);
    let x = match l.align {
        Align::Left | Align::Justify => 0,
        Align::Center => free / 2,
        Align::Right => free,
    } as i64;
    let mut d = LineDrawing {
        bmp: Bitmap::new(width, b.pad + b.h.max(b.skip + b.spacing) + b.pad),
        b,
        p,
        x,
        letter: (x, 0),
        ink: None,
    };
    for c in &cells {
        if !matches!(c, Inline::Mark(..)) {
            d.letter = (d.x, c.width());
        }
        d.cell(c);
    }
    d.finish()
}

/// The box a line is drawn in, in dots.
struct LineBox {
    /// The line's pitch, and how tall it is at its natural spacing.
    pitch: usize,
    h: usize,
    /// How tall the box is: the line's spacing.
    spacing: usize,
    /// The line's tallest text, in hundredths of a line.
    smax: usize,
    /// The row of a 24-row cell its letters sit on.
    base: usize,
    /// The cells' bottom, on the shared baseline, under any room a field
    /// takes over them: closer than the natural spacing, the box starts
    /// this far below the line's top.
    skip: usize,
    /// Room above and below for ink outside the box: a line's height each
    /// way is plenty.
    pad: usize,
}

impl LineBox {
    fn of(l: &TextLine, p: &Printer) -> LineBox {
        let pitch = line_pitch(l, p);
        let h = l.natural_height(pitch);
        let spacing = line_spacing(l, p);
        let smax = l.tallest();
        LineBox {
            pitch,
            h,
            spacing,
            smax,
            base: line_baseline(l, p),
            skip: (l.field_room() + (24 * smax + 50) / 100)
                .saturating_sub(spacing)
                .min(h.saturating_sub(spacing)),
            pad: h,
        }
    }
}

/// A line as it's drawn, cell by cell.
struct LineDrawing<'a> {
    bmp: Bitmap,
    b: LineBox,
    p: &'a Printer,
    /// Where the next cell goes.
    x: i64,
    /// Where the last cell that isn't a mark starts, and its width: a mark
    /// is drawn over it.
    letter: (i64, usize),
    /// The rows the outline glyphs' ink covers.
    ink: Option<(i64, i64)>,
}

impl LineDrawing<'_> {
    /// The row a cell `sh` hundredths of a line tall starts on
    /// ([`cell_top`]).
    fn top(&self, sh: usize, look: &Look) -> i64 {
        let b = &self.b;
        // Rows from the canvas top to the line's top.
        let y0 = b.pad as i64;
        y0 + cell_top(b.h, b.pitch, b.base, b.smax, sh, look)
    }

    /// [`LineDrawing::top`], moved by the printer settings'
    /// `raster_baseline_offset`: for what isn't drawn in a bitmap font.
    fn top_offset(&self, sh: usize, look: &Look) -> i64 {
        self.top(sh, look) + self.p.raster_baseline_offset as i64
    }

    /// Draw one cell and move on past it.
    fn cell(&mut self, c: &Inline) {
        match c {
            c if c.is_invisible() => {}
            Inline::Mark(ch, look) => match look.font {
                CellFont::Outline(id) => self.outline_mark(id, *ch, look),
                _ => {
                    // Centred over its letter, without the letter's lines or band.
                    let mx = self.letter.0 + (self.letter.1 as i64 - look.char_w() as i64) / 2;
                    let top = self.top(100 * look.size.1 as usize, look);
                    draw_mono(&mut self.bmp, *ch, mx, top, look, self.p, false);
                }
            },
            Inline::Ch(ch, look) | Inline::Leader(ch, look, ..) => match look.font {
                CellFont::Outline(id) => self.outline_char(id, *ch, look),
                CellFont::Kanji(id, size) => self.kanji_char(id, size, *ch, look),
                _ => {
                    let top = self.top(100 * look.size.1 as usize, look);
                    draw_mono(&mut self.bmp, *ch, self.x, top, look, self.p, true);
                    self.x += look.char_w() as i64;
                }
            },
            Inline::Pic(pic, look, _) => {
                let top = self.top(look.drawn_size().1 as usize, look);
                self.bmp.blit(pic, self.x, top);
                self.x += pic.w as i64;
            }
            Inline::Field { w, h, stroke, .. } => self.field(w.unwrap_or(0) as f64, *h, *stroke),
            Inline::Gap(n) => self.x += *n as i64,
            Inline::Shaped(s) => {
                let look = &s.look;
                let top = self.top_offset(look.fine.1 as usize, look);
                let at = self.at(s.face(), self.x, top, look);
                let found = crate::outline::draw_shaped(
                    &mut self.bmp,
                    at,
                    &s.glyphs,
                    s.width,
                    text_look(look),
                );
                self.ink = crate::outline::union(self.ink, found);
                self.x += s.width as i64;
            }
        }
    }

    /// Where a glyph in outline face `id` goes: its cell at (`x`, `top`),
    /// on the line's baseline, at `look`'s size.
    fn at(&self, id: u16, x: i64, top: i64, look: &Look) -> crate::outline::At {
        crate::outline::At {
            id,
            x,
            top,
            base_1x: self.b.base,
            size: look.fine,
        }
    }

    /// A mark in an outline font, over the last letter.
    fn outline_mark(&mut self, id: u16, ch: char, look: &Look) {
        let top = self.top_offset(look.fine.1 as usize, look);
        let at = self.at(id, self.letter.0, top, look);
        let found = crate::outline::draw_mark(
            &mut self.bmp,
            at,
            ch,
            self.letter.1,
            look.bold,
            look.inverse,
        );
        self.ink = crate::outline::union(self.ink, found);
    }

    /// A character in an outline font.
    fn outline_char(&mut self, id: u16, ch: char, look: &Look) {
        let top = self.top_offset(look.fine.1 as usize, look);
        let at = self.at(id, self.x, top, look);
        let found = crate::outline::draw(&mut self.bmp, at, ch, text_look(look));
        self.ink = crate::outline::union(self.ink, found);
        self.x += look.advance(ch) as i64;
    }

    /// The printer's double-byte character, drawn as it prints it: a cell
    /// less than 24 dots tall sits on the bottom of the line's, as the
    /// printer lines characters up.
    fn kanji_char(
        &mut self,
        id: Option<u16>,
        size: crate::codepage::double::CellSize,
        ch: char,
        look: &Look,
    ) {
        let (sw, sh) = (look.size.0 as usize, look.size.1 as usize);
        let mut cell = crate::outline::full_width_cell(
            id,
            ch,
            size,
            (sw, sh),
            look.bold,
            look.underline,
            look.inverse,
        );
        if look.strike {
            let y = (crate::outline::BASELINE_1X * sh * 3 / 5) as i64;
            cell.fill_rect(0, y, cell.w as i64, (2 * sh) as i64, !look.inverse);
        }
        if look.italic {
            cell = slant(&cell);
        }
        let drop = (24usize.saturating_sub(size.h as usize) * sh) as i64;
        let top = self.top_offset(100 * sh, look) + drop;
        self.bmp.blit(&cell, self.x, top);
        self.x += look.char_w() as i64;
    }

    /// A field: a box `fw` dots wide and `fh` tall, up from the foot of the
    /// tallest text's descenders (row 23 of its 24-row cell, scaled),
    /// whatever the field's own text size.
    fn field(&mut self, fw: f64, fh: usize, stroke: usize) {
        let b = &self.b;
        let foot = b.pad as i64
            + (b.h - crate::layout::of_dots(b.pitch, b.smax)
                + crate::layout::of_dots(FIELD_FOOT, b.smax)) as i64
            + self.p.raster_baseline_offset as i64;
        if fw > 0.0 && fh > 0 && stroke > 0 {
            let field = Rect {
                x: self.x as f64,
                y: (foot - fh as i64) as f64,
                w: fw,
                h: fh as f64,
            };
            self.bmp
                .rect(field, 0.0, LineStyle::Solid, stroke as f64, Fill::None);
        }
        self.x += fw as i64;
    }

    /// The line drawn, with where its box is in the picture and how far its
    /// ink reaches past it.
    fn finish(self) -> Inked {
        let b = &self.b;
        let (above, bottom) = ((b.pad + b.skip) as i64, (b.pad + b.skip + b.spacing) as i64);
        // Never past the room drawn for it.
        let reach = self.ink.map_or((0, 0), |(a, z): (i64, i64)| {
            (
                (above - a.max(0)).max(0) as usize,
                (z.min(self.bmp.h as i64) - bottom).max(0) as usize,
            )
        });
        Inked {
            above: above as usize,
            h: b.spacing,
            reach,
            ink: self.ink.map(|(a, z)| (a - above, z - above)),
            bmp: self.bmp,
        }
    }
}

/// A cell's look, as the outline fonts' drawing takes it.
fn text_look(look: &Look) -> TextLook {
    TextLook {
        bold: look.bold,
        underline: look.underline,
        inverse: look.inverse,
        italic: look.italic,
        strike: look.strike,
    }
}

/// A drawn line's leader characters on the grid a native line's print on:
/// every character's width (12 dots for `mono` at `1x`) from the edge the
/// line is aligned to, its start, or its end if it's aligned right (as a
/// right-to-left line is). After Hebrew or an icon, whose widths aren't a
/// whole number of characters, the fill would start off the grid, so the
/// dots in a column of leaders wouldn't line up with the native lines'
/// (nor with each other). Instead each goes in a whole cell of the grid,
/// as many as fit between the text either side. Space beside the fill (a
/// table cell's padding, or the room an aligned line leaves) takes the
/// part of a cell that reaches the grid, so the dots go up to a column's
/// edge, and what's left over is space between the fill and the text.
/// A fill already against the text after it, with the leader's leftover
/// before it, stays where it is: native, its dots reach the text, so they
/// do drawn.
fn on_grid(cells: &[Inline], from_end: bool) -> Vec<Inline> {
    let total: usize = cells.iter().map(Inline::width).sum();
    let mut out: Vec<Inline> = Vec::with_capacity(cells.len());
    // What the fill took from the space after it.
    let mut taken = 0;
    let mut pos = 0;
    let mut i = 0;
    while i < cells.len() {
        let Inline::Leader(_, look, ..) = &cells[i] else {
            let c = match (&cells[i], taken) {
                (Inline::Gap(g), t) if t > 0 => Inline::Gap(g - t),
                (c, _) => c.clone(),
            };
            taken = 0;
            pos += cells[i].width();
            out.push(c);
            i += 1;
            continue;
        };
        let p = cells[i].width();
        let run = &cells[i..i + cells[i..]
            .iter()
            .take_while(|c| matches!(c, Inline::Leader(_, k, ..) if k == look))
            .count()];
        let (lo, hi) = (pos, pos + p * run.len());
        pos = hi;
        i += run.len();
        if p == 0 {
            out.extend_from_slice(run);
            continue;
        }
        // Measured from the end, the grid is shifted by what doesn't make
        // a whole cell of the line's width.
        let shift = if from_end { (p - total % p) % p } else { 0 };
        let floor = |x: usize| ((x + shift) / p * p).saturating_sub(shift);
        let ceil = |x: usize| (x + shift).next_multiple_of(p) - shift;
        let before = match out.last() {
            Some(Inline::Gap(g)) => *g,
            _ => 0,
        };
        let after = match cells.get(i) {
            Some(Inline::Gap(g)) => *g,
            _ => 0,
        };
        // Space between the fill and the text on one side, and text right
        // against it on the other, is the leftover the leader's whole
        // characters leave (`Cx::fill`): it stays there, so the dots reach
        // the text, as they do native.
        let text = |c: Option<&Inline>| c.is_some_and(|c| !matches!(c, Inline::Gap(_)));
        let n = out.len();
        let leftover_before = before > 0 && text(n.checked_sub(2).and_then(|k| out.get(k)));
        let leftover_after = after > 0 && text(cells.get(i + 1));
        if (leftover_before && text(cells.get(i))) || (leftover_after && text(out.last())) {
            out.extend_from_slice(run);
            continue;
        }
        let first = if lo - floor(lo) <= before {
            floor(lo)
        } else {
            ceil(lo)
        };
        let last = if ceil(hi) - hi <= after {
            ceil(hi)
        } else {
            floor(hi)
        };
        if last <= first || (first == lo && last == hi) {
            out.extend_from_slice(run);
            continue;
        }
        if first < lo {
            if let Some(Inline::Gap(g)) = out.last_mut() {
                *g -= lo - first;
            }
        } else if first > lo {
            out.push(Inline::Gap(first - lo));
        }
        out.extend((0..(last - first) / p).map(|j| in_cell(run, j, (lo, first, p))));
        if last < hi {
            out.push(Inline::Gap(hi - last));
        }
        taken = last.saturating_sub(hi);
    }
    out
}

/// The leader character for the `j`th grid cell of a fill moved from `lo`
/// to `first` (cells `p` dots wide). A pattern keeps its characters in the
/// grid columns they were laid in ([`crate::layout::Pattern::Part`]); any
/// other fill repeats its characters.
fn in_cell(run: &[Inline], j: usize, (lo, first, p): (usize, usize, usize)) -> Inline {
    if let Inline::Leader(_, look, sp, Pattern::Part(pat, k)) = &run[0] {
        let n = pat.chars().count();
        if n > 1 {
            let col = |x: usize| ((x + p / 2) / p) as i64;
            let k = (*k as i64 + col(first) - col(lo) + j as i64).rem_euclid(n as i64) as usize;
            let ch = pat.chars().nth(k).unwrap_or('.');
            return Inline::Leader(ch, *look, sp.clone(), Pattern::Part(pat.clone(), k));
        }
    }
    run[j % run.len()].clone()
}

/// Draw `ch` in a bitmap font, in a cell whose top is `cell_top`: `mono`
/// in the printer settings' `raster_font`, the rest in Spleen. A whole
/// cell has its lines and inverse band; a mark (`whole` false) is only
/// ink over the cell already drawn, cut out of the band if inverse.
fn draw_mono(
    bmp: &mut Bitmap,
    ch: char,
    x: i64,
    cell_top: i64,
    look: &Look,
    p: &Printer,
    whole: bool,
) {
    let (sw, sh) = (look.size.0 as usize, look.size.1 as usize);
    let font = match look.font {
        CellFont::A => Font::raster(&p.raster_font),
        CellFont::Spleen12 | CellFont::Outline(_) | CellFont::Kanji(..) => Font::spleen_12x24(),
        CellFont::B | CellFont::Spleen8 => Font::spleen_8x16(),
        CellFont::Spleen6 => Font::spleen_6x12(),
    };
    let top = cell_top + p.raster_baseline_offset as i64 + ((24 - font.cell_h.min(24)) * sh) as i64;
    let mut tl = TextLook {
        bold: look.bold,
        underline: look.underline,
        inverse: look.inverse,
        italic: look.italic,
        strike: look.strike,
    };
    if !whole {
        (tl.underline, tl.strike) = (0, false);
    }
    if !tl.inverse && whole {
        bmp.draw_char(font, ch, x, top, (sw, sh), tl);
        return;
    }
    if tl.inverse && whole {
        // The band covers the whole cell, as the printer does.
        bmp.fill_rect(
            x,
            cell_top,
            look.char_w() as i64,
            (24 * sh) as i64 + 2,
            true,
        );
    }
    tl.inverse = false;
    let mut glyph = Bitmap::new(look.char_w() + 1, font.cell_h * sh);
    glyph.draw_char(font, ch, 0, 0, (sw, sh), tl);
    for gy in 0..glyph.h {
        for gx in 0..glyph.w.min(look.char_w()) {
            if glyph.get(gx, gy) {
                bmp.set(x + gx as i64, top + gy as i64, !look.inverse);
            }
        }
    }
}

/// A cell slanted as italic text is: a dot right for every five up.
fn slant(cell: &Bitmap) -> Bitmap {
    let mut out = Bitmap::new(cell.w + cell.h / 5, cell.h);
    for y in 0..cell.h {
        let dx = ((cell.h - y) / 5) as i64;
        for x in 0..cell.w {
            if cell.get(x, y) {
                out.ink(x as i64 + dx, y as i64);
            }
        }
    }
    out
}
