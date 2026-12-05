//! Ending a line: breaking its cells into the lines that print, with
//! leaders, filling, wrapping and fitting what overflows.

use std::rc::Rc;

use crate::diag::{self, Diag, Span};
use crate::modes::{Align, Dir, Overflow};

use super::cells::{cells_width, phase_patterns, CellFont, Inline, Pattern, TextLine};
use super::cx::{Cx, Flow};
use super::wrap::{break_cells, ellipsize, font_spaces, justify, take_width, wrap_words};
use super::Hyph;

impl<'a> Cx<'a> {
    /// Break a line's cells into the lines that print. Writing that needs
    /// it is shaped first, and each line of a paragraph that needs it (one
    /// with right-to-left letters, or `dir=rtl`) is put in the order it
    /// prints ([`crate::writing`]), then its direction marks come off. Such
    /// a paragraph whose direction is right to left prints at the right,
    /// unless an alignment was set.
    pub(super) fn finish_line(
        &mut self,
        cells: Vec<Inline>,
        (align, auto, dir): (Align, bool, Dir),
        flow: Flow,
        written: &[(usize, Span)],
    ) -> Vec<TextLine> {
        let base = crate::writing::direction(&cells, dir);
        let cells = crate::writing::shape(font_spaces(cells), base);
        let rtl = base.is_some_and(|d| d.is_rtl());
        let start = if rtl { Align::Right } else { Align::Left };
        let align = if auto && rtl && align == Align::Left {
            Align::Right
        } else {
            align
        };
        let mut lines = self.finish_logical(cells, align, start, flow, base, written);
        if let Some(d) = base {
            let open: Vec<&[Inline]> = lines.iter().map(|l| &l.cells[..]).collect();
            let open = crate::writing::carried(&open);
            let look = self.look();
            for (l, open) in lines.iter_mut().zip(open) {
                l.written = Some(l.cells.clone());
                // Marks opened on a line before go first, and come off below.
                if !open.is_empty() {
                    let rest = std::mem::take(&mut l.cells);
                    l.cells = open.into_iter().map(|c| Inline::Ch(c, look)).collect();
                    l.cells.extend(rest);
                }
                crate::writing::reorder(&mut l.cells, d);
                l.rtl = rtl;
            }
        }
        for l in &mut lines {
            l.cells.retain(|c| !c.is_direction_mark());
            phase_patterns(l);
        }
        lines
    }

    /// Break a line's cells, in the order written, into the lines that
    /// print. `start` is where a line that isn't aligned otherwise sits: the
    /// last of a justified paragraph, or one broken before a leader. `base`
    /// is the paragraph's direction, if it's put in order.
    fn finish_logical(
        &mut self,
        mut cells: Vec<Inline>,
        align: Align,
        start: Align,
        Flow {
            wrap,
            overflow,
            hyph,
            ..
        }: Flow,
        base: Option<unicode_bidi::Level>,
        written: &[(usize, Span)],
    ) -> Vec<TextLine> {
        let w = self.width;
        // Soft hyphens only matter to word wrap. A line that isn't wrapped
        // breaks at spaces, and by character only inside a long word.
        if !wrap || cells.iter().any(Inline::fills) {
            cells.retain(|c| !c.is_soft());
        }
        self.one_leader(&mut cells);
        if cells.iter().any(Inline::fills) {
            return self.filled_line(cells, start);
        }
        if wrap {
            return self.wrapped_lines(cells, align, start, hyph, written);
        }
        let align = if align == Align::Justify {
            start
        } else {
            align
        };
        if cells_width(&cells) <= w {
            return vec![self.text_line(cells, align)];
        }
        match overflow {
            Overflow::Break => break_cells(cells, w)
                .into_iter()
                .map(|l| self.text_line(l, align))
                .collect(),
            Overflow::Clip => vec![self.text_line(take_width(cells, w), align)],
            Overflow::Ellipsis => vec![self.text_line(ellipsize(cells, w), align)],
            Overflow::Fit => vec![self.text_line(self.fit(cells, w, base), align)],
        }
    }

    /// A line that prints `cells`, as wide as the room here, from the
    /// source line the current line started on.
    fn text_line(&self, cells: Vec<Inline>, align: Align) -> TextLine {
        TextLine {
            cells,
            align,
            width: self.width,
            line: self.line_src,
            spacing: None,
            rtl: false,
            written: None,
        }
    }

    /// A line has one leader: any more are reported and left out.
    fn one_leader(&mut self, cells: &mut Vec<Inline>) {
        let leaders: Vec<usize> = cells
            .iter()
            .enumerate()
            .filter(|(_, c)| matches!(c, Inline::Leader(..)))
            .map(|(i, _)| i)
            .collect();
        if leaders.len() <= 1 {
            return;
        }
        for &i in &leaders[1..] {
            if let Inline::Leader(_, _, sp, _) = &cells[i] {
                self.diags.push(
                    Diag::error(
                        diag::LEADER_TWICE,
                        sp.clone(),
                        "only one `{leader}` per line",
                    )
                    .help("use a table with `leader=` for more than one column"),
                );
            }
        }
        for &i in leaders[1..].iter().rev() {
            cells.remove(i);
        }
    }

    /// The lines of a line with things that fill the rest of it: a leader
    /// and fields without a width, which share what's left. What's before
    /// the first of them is broken into lines if it's too long, and the
    /// last of those is filled. A line that isn't the filled one sits at
    /// `start`, as the filled one does.
    fn filled_line(&self, mut cells: Vec<Inline>, start: Align) -> Vec<TextLine> {
        let w = self.width;
        let Some(fi) = cells.iter().position(Inline::fills) else {
            return vec![self.text_line(cells, start)];
        };
        let right: Vec<Inline> = cells.split_off(fi);
        let left = cells;
        // The least the right part takes: a leader one character, a
        // field its minimum width.
        // Never more than the whole width: a field in a narrow box
        // shrinks to it rather than leaving the line empty.
        let rw: usize = right.iter().map(Inline::least).sum::<usize>().min(w);
        let mut left_lines = if cells_width(&left) + rw > w {
            break_cells(left, w)
        } else {
            vec![left]
        };
        let mut last = left_lines.pop().unwrap_or_default();
        if cells_width(&last) + rw > w && !last.is_empty() {
            left_lines.push(last);
            last = Vec::new();
        }
        let mut out: Vec<TextLine> = left_lines
            .into_iter()
            .map(|l| self.text_line(l, start))
            .collect();
        let fits = self.measuring || cells_width(&last) + rw <= w;
        out.push(self.text_line(self.fill(last, right, fits), start));
        out
    }

    /// Fill a line: `line` is what's before the first thing that fills,
    /// and `right` is the rest, whose leader and open fields share the room
    /// left. `fits`: there's room for the least they take.
    fn fill(&self, mut line: Vec<Inline>, right: Vec<Inline>, fits: bool) -> Vec<Inline> {
        let fixed = cells_width(&line)
            + right
                .iter()
                .filter(|c| !c.fills())
                .map(Inline::width)
                .sum::<usize>();
        let mut spare = self.fill_width().saturating_sub(fixed);
        let mut left_to_fill = right.iter().filter(|c| c.fills()).count();
        for c in right {
            match c {
                Inline::Leader(ch, look, sp, Pattern::Open(pat)) => {
                    let cw = look.advance(ch).max(1);
                    // At least one leader character, unless that would overflow.
                    let n = if fits {
                        (spare / left_to_fill / cw).max(1)
                    } else {
                        0
                    };
                    spare = spare.saturating_sub(n * cw);
                    left_to_fill -= 1;
                    // The pattern repeats, cut off at the end, as a rule's does.
                    // Each stays a leader: in a line to be put in order, so
                    // it separates what's either side
                    // ([`crate::writing::reorder`]); drawn, so it's put on
                    // the native grid ([`crate::plan::draw_line`]).
                    // Which of its characters goes where is settled once the
                    // line is in order ([`phase_patterns`]).
                    let rc: Rc<str> = Rc::from(pat.as_str());
                    line.extend(pat.chars().enumerate().cycle().take(n).map(|(k, c)| {
                        Inline::Leader(c, look, sp.clone(), Pattern::Part(rc.clone(), k))
                    }));
                }
                Inline::Field {
                    look,
                    w: None,
                    min,
                    h,
                    stroke,
                } => {
                    // The last one takes what rounding leaves.
                    let share = spare / left_to_fill;
                    let fw = if self.measuring { min } else { share };
                    spare = spare.saturating_sub(fw);
                    left_to_fill -= 1;
                    line.push(Inline::Field {
                        look,
                        w: Some(fw),
                        min,
                        h,
                        stroke,
                    });
                }
                other => line.push(other),
            }
        }
        // What the leader's whole characters leave over goes beside the
        // leader, so the text reaches both edges: drawn, or on a native
        // line as spaces or a move to the dot (`ESC $`). On a printer that
        // lacks the move, a line that may print native leaves it at its
        // end, as the printer would.
        let beside = self.printer().moves_to_dot() || line.iter().any(Inline::drawn);
        if fits && spare > 0 && beside {
            if let Some(k) = line.iter().position(|c| matches!(c, Inline::Leader(..))) {
                line.insert(k, Inline::Gap(spare));
            }
        }
        line
    }

    /// The lines of a wrapped line. A word too long for a line is broken
    /// between letters, with a hint. Justified, every line but the last is
    /// spread to the width, and the last sits at `start`.
    fn wrapped_lines(
        &mut self,
        cells: Vec<Inline>,
        align: Align,
        start: Align,
        hyph: Hyph,
        written: &[(usize, Span)],
    ) -> Vec<TextLine> {
        let w = self.width;
        let (lines, broken) = wrap_words(cells, w, hyph);
        if !self.measuring {
            for (word, unit) in broken {
                let at = self.written_at(written, unit);
                let help = if crate::text::unspaced_writing(&word) {
                    "add a zero-width space (U+200B) where the line may break, widen the line, or use a smaller font"
                } else if hyph.on {
                    "the line is too narrow to hyphenate it: widen it, or use a smaller font"
                } else {
                    "widen the line, use a smaller font, or turn on `hyphenate`"
                };
                self.diags.push(
                    Diag::hint(
                        diag::DOES_NOT_FIT,
                        at,
                        format!("`{word}` doesn't fit the line, so it's broken between letters"),
                    )
                    .help(help),
                );
            }
        }
        let n = lines.len();
        lines
            .into_iter()
            .enumerate()
            .map(|(i, l)| {
                if align == Align::Justify && i + 1 < n {
                    self.text_line(justify(l, w), Align::Left)
                } else {
                    self.text_line(
                        l,
                        if align == Align::Justify {
                            start
                        } else {
                            align
                        },
                    )
                }
            })
            .collect()
    }

    /// Where the cluster at `unit` ([`units`](super::wrap::units)) of the line being finished
    /// was written. `written` is where each cluster that text put there
    /// was, by unit: it's the one at or before `unit`, or where the last
    /// text was written if there's none.
    fn written_at(&self, written: &[(usize, Span)], unit: usize) -> Span {
        let k = written.partition_point(|(u, _)| *u <= unit);
        match k.checked_sub(1) {
            Some(k) => written[k].1.clone(),
            None => self.text_src.clone(),
        }
    }

    /// Shrink a line until it fits, no smaller than the printer's smallest
    /// readable text, then fall back to an ellipsis.
    fn fit(&self, cells: Vec<Inline>, w: usize, base: Option<unicode_bidi::Level>) -> Vec<Inline> {
        // Shaped words are shaped again at the size they shrink to.
        let cells = crate::writing::unshape(cells);
        let min_mm = self.env.printer.smallest_text_mm;
        let dpm = self.env.printer.dots_per_mm;
        // Size 1 first, then smaller fonts.
        let candidates = [
            CellFont::A,
            CellFont::B,
            CellFont::Spleen8,
            CellFont::Spleen6,
        ];
        let mut best = cells.clone();
        for (k, f) in candidates.iter().enumerate() {
            let allowed = k <= 1 || (f.cell_h() as f64 / dpm) + 1e-9 >= min_mm;
            if !allowed {
                break;
            }
            let shrunk: Vec<Inline> = cells
                .iter()
                .map(|c| match c {
                    Inline::Ch(ch, l) | Inline::Mark(ch, l) => {
                        let mut l = *l;
                        l.set_size((1, 1));
                        // An outline font only shrinks to 1x: the small
                        // fonts don't have its characters.
                        // Nor the printer's double-byte font: it has one size.
                        if !matches!(l.font, CellFont::Outline(_) | CellFont::Kanji(..))
                            && (k > 0 || l.font == CellFont::A)
                        {
                            l.font = *f;
                        }
                        if matches!(c, Inline::Mark(..)) {
                            Inline::Mark(*ch, l)
                        } else {
                            Inline::Ch(*ch, l)
                        }
                    }
                    other => other.clone(),
                })
                .collect();
            let shrunk = crate::writing::shape(shrunk, base);
            if cells_width(&shrunk) <= w {
                return shrunk;
            }
            best = shrunk;
        }
        ellipsize(best, w)
    }
}
