//! A block turned 180° (`{turn 180}`), sent in the printer's upside-down
//! mode (`ESC {`) rather than as one picture: its text in the printer's own
//! characters, which the printer turns where they are.
//!
//! The printer turns each line about the middle of the paper, and doesn't
//! change their order, so the lines go last first. It turns text only:
//! pictures it prints as they come (Epson's `GS v 0` too), so chit turns
//! them; barcodes, QR codes and stored logos it may not turn, so chit
//! draws them, turned.
//!
//! Turned about the paper's middle, a line lands mirrored across it: each
//! piece is laid out where the mirror of the picture's place puts it, so
//! once turned it's exactly where the picture would have it.

use super::{code_names, place, place_x, settle, why, Band, Planning, Reason, Step};
use crate::diag::Span;
use crate::layout::{Inline, Piece, TextLine};
use crate::modes::Align;
use crate::raster::Bitmap;

impl Planning<'_> {
    /// Plan a block turned 180°, `pieces` being its content laid out
    /// `bmp.w` wide and `bmp` its picture, placed by `align`: upside down,
    /// if anything in it is text the printer prints natively. Returns
    /// whether it was; if not, nothing is planned, and the picture is
    /// simpler.
    pub(super) fn upside_down(&mut self, pieces: &[Piece], bmp: &Bitmap, align: Align) -> bool {
        let p = self.p;
        let paper = p.width_dots;
        // Where the picture's left edge would go, and so, mirrored, where
        // the content goes before the printer turns it.
        let x = place_x(bmp.w, align, paper);
        let at = Where {
            x: paper.saturating_sub(x + bmp.w),
            w: bmp.w,
            paper,
        };
        let mark = (
            self.bands.len(),
            self.steps.len(),
            self.texts.len(),
            self.diags.len(),
            self.warned_boxy,
            self.warned_gap,
        );
        let (b0, s0, t0) = (mark.0, mark.1, mark.2);
        self.after_text = false;
        for piece in pieces {
            self.unturned(piece, &at);
        }
        settle(self.below.take(), &mut self.bands, &mut self.steps);
        self.after_text = false;
        if !self.bands[b0..]
            .iter()
            .any(|b| matches!(b, Band::Native { .. }))
        {
            self.bands.truncate(b0);
            self.steps.truncate(s0);
            self.texts.truncate(t0);
            self.diags.truncate(mark.3);
            (self.warned_boxy, self.warned_gap) = (mark.4, mark.5);
            return false;
        }
        // Last first, pictures turned, between `ESC { 1` and `ESC { 0`.
        let end = self.bands.len();
        self.bands[b0..].reverse();
        for b in &mut self.bands[b0..] {
            if let Band::Raster(bmp, parts) = b {
                *parts = turned_parts(parts, bmp.h);
                *bmp = bmp.rotated(180);
            }
        }
        // Each text line's band, reversed, after `ESC { 1`.
        for t in &mut self.texts[t0..] {
            t.0 = end + b0 - t.0;
        }
        self.bands.insert(b0, Band::UpsideDown(true));
        self.bands.push(Band::UpsideDown(false));
        for s in &mut self.steps[s0..] {
            match (s.how, s.kind) {
                ("native", "text") => s.reasons.push(Reason::new(
                    why::UPSIDE_DOWN,
                    "turned by the printer (`ESC {`)",
                )),
                ("raster", "text" | "picture") => s.reasons.push(Reason::new(
                    why::TURN_FLIPPED,
                    "turned by chit: the printer doesn't turn pictures",
                )),
                _ => {}
            }
        }
        true
    }

    /// Plan one piece of a block turned 180°, laid out `at` the mirror of
    /// its place, in the order written.
    fn unturned(&mut self, piece: &Piece, at: &Where) {
        let (was_text, spill) = (std::mem::take(&mut self.after_text), self.below.take());
        match piece {
            Piece::Line(l) => return self.text_line(&at.line(l), was_text, spill),
            Piece::Pic {
                bmp,
                align,
                why,
                at: span,
                unturned,
            } => {
                // A turn of 180 in this one comes out upright: it's drawn.
                let why = match unturned {
                    Some(_) => Reason::new(why::TURN, "a turn inside a turn is drawn"),
                    None => why.clone(),
                };
                self.drawn(
                    at.picture(bmp, *align),
                    format!("picture {}x{} dots", bmp.w, bmp.h),
                    "picture",
                    why,
                    span,
                );
            }
            Piece::Native(n) => {
                let (what, kind) = code_names(n);
                let why = Reason::new(
                    why::TURN_CODE,
                    format!("drawn turned: not every printer turns its own {what} upside down"),
                );
                self.drawn(at.picture(&n.fallback, n.align), what, kind, why, &n.at);
            }
            Piece::Feed(_) => return self.piece(piece, was_text, spill),
            // Left out, as from the picture, which warned of them.
            Piece::Cut { .. } | Piece::Raw(..) => {}
        }
        settle(spill, &mut self.bands, &mut self.steps);
    }

    /// Add a picture, as wide as the paper, to be turned.
    fn drawn(&mut self, bmp: Bitmap, what: String, kind: &'static str, why: Reason, at: &Span) {
        self.steps.push(Step {
            what,
            how: "raster",
            kind,
            reasons: vec![why],
            at: at.clone(),
        });
        self.bands.push(Band::Raster(bmp, vec![(0, at.clone())]));
    }
}

/// Where a block turned 180° is laid out before the printer turns it:
/// `w` wide, `x` dots in, on paper `paper` dots wide.
struct Where {
    x: usize,
    w: usize,
    paper: usize,
}

impl Where {
    /// A line of the block as a line of the paper, at its place in the
    /// block: aligned (`ESC a`) where that puts it there, else beside the
    /// nearer edge with a gap between. A blank line goes as it is.
    fn line(&self, l: &TextLine) -> TextLine {
        let c = l.content_width();
        // Where a drawn line goes in the block, so where the picture has it.
        let u = self.x + place_x(c, l.align, self.w);
        let room = self.paper.saturating_sub(c);
        let mut cells = l.cells.clone();
        let blank = cells
            .iter()
            .all(|c| matches!(c, Inline::Gap(_)) || c.is_invisible());
        let align = match u {
            _ if blank => l.align,
            0 if l.align == Align::Justify => Align::Justify,
            0 => Align::Left,
            u if u == room => Align::Right,
            u if u == room / 2 => Align::Center,
            u if u <= room - u => {
                cells.insert(0, Inline::Gap(u));
                Align::Left
            }
            u => {
                cells.push(Inline::Gap(room - u));
                Align::Right
            }
        };
        // `chit explain` names the line as written, without the gap.
        let written = match &l.written {
            None if !l.rtl => Some(l.cells.clone()),
            w => w.clone(),
        };
        TextLine {
            cells,
            align,
            width: self.paper,
            written,
            ..l.clone()
        }
    }

    /// A picture in the block, placed by `align`, on a band as wide as the
    /// paper.
    fn picture(&self, bmp: &Bitmap, align: Align) -> Bitmap {
        let mut b = Bitmap::new(self.paper, bmp.h);
        b.blit(&place(bmp, align, self.w), self.x as i64, 0);
        b
    }
}

/// Blocks turned 180° one after another, each sent upside down, are sent
/// in one stretch of upside-down mode: each still last first, so the paper
/// is the same.
pub(super) fn join(bands: &mut Vec<Band>) {
    let mut i = 0;
    while i + 1 < bands.len() {
        if let [Band::UpsideDown(false), Band::UpsideDown(true)] = &bands[i..i + 2] {
            bands.drain(i..i + 2);
        } else {
            i += 1;
        }
    }
}

/// Where each part of a picture `h` rows high starts once it's turned
/// 180°: the parts in the other order, each starting where it ended.
fn turned_parts(parts: &[(usize, Span)], h: usize) -> Vec<(usize, Span)> {
    let ends = parts.iter().skip(1).map(|(r, _)| *r).chain([h]);
    let mut out: Vec<(usize, Span)> = parts
        .iter()
        .zip(ends)
        .map(|((_, s), end)| (h - end, s.clone()))
        .collect();
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_turn_with_their_picture() {
        let (a, b) = (Span::at(1, 1), Span::at(2, 1));
        assert_eq!(
            turned_parts(&[(0, a.clone()), (10, b.clone())], 30),
            [(0, b), (20, a)]
        );
    }
}
