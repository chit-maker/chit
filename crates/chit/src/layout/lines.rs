//! Building the line: adding inline cells, ending lines and blank lines,
//! line spacing, and laying out sealed areas ([`Cx::sub`]) and measuring
//! them.

use crate::diag::{self, Diag, Span};
use crate::modes::{Align, BlankLines, Spacing};

use super::cells::{cells_width, natural_of, Inline, TextLine};
use super::cx::{Cx, OpenLine, MEASURE_WIDTH};
use super::wrap::units;
use super::{Axis, Item, Piece};

impl<'a> Cx<'a> {
    /// Add something inline (an icon, a leader, a gap).
    pub fn inline(&mut self, i: Inline) {
        self.line_start = false;
        if matches!(&i, Inline::Leader(_, l, ..) if l.rounds_size()) {
            self.warn_rounded();
        }
        if i.fills() && self.line.joined_at > 0 {
            // A line with a leader or a filling field is a line of its own, even in a
            // paragraph: end the paragraph text before this source line.
            let rest = self.line.split_off_source_line();
            self.flush();
            self.line = rest;
            self.line.align = Some(self.align_now());
            self.line.flow = Some(self.flow());
        }
        if self.line.cells.is_empty() {
            self.line.align = Some(self.align_now());
            self.line.flow = Some(self.flow());
        }
        self.line.cells.push(i);
    }

    pub fn inline_text(&mut self, s: &str) {
        let keep = self.line_start;
        self.line_start = false;
        self.text(s);
        let _ = keep;
    }

    /// `{br}`: end the line here, in a paragraph too. With nothing on the
    /// line yet, that's an empty line: written on purpose, so `blanklines`
    /// doesn't apply to it.
    pub fn line_break(&mut self) {
        let before = self.pieces.len();
        self.flush();
        if self.pieces.len() == before {
            let spacing = self.spacing_for(self.style.spacing, &self.style.spacing_at.clone(), &[]);
            self.pieces.push(Piece::Line(TextLine {
                cells: vec![],
                align: Align::Left,
                width: self.width,
                line: 0,
                spacing,
                rtl: false,
                written: None,
            }));
            self.last_blank = true;
        }
        self.line_start = true;
        self.after_br = Some(self.pieces.len());
        self.br_kept = self.pieces.len();
    }

    pub(super) fn newline(&mut self, blank: bool, tags_only: bool) {
        self.line_start = true;
        // A source line ending in `{br}`: the new line is a break of its
        // own, in a paragraph too, so `in.{br}` then a new line leaves an
        // empty line, as two new lines would.
        // (Only if nothing came after it: `{br}{rule}` ends with the rule.)
        if self.after_br.take() == Some(self.pieces.len()) && self.line.cells.is_empty() {
            self.line_break();
            self.after_br = None;
            return;
        }
        if self.style.wrap {
            if blank {
                self.flush();
                self.blank_line();
            } else if self.line.cells.iter().any(Inline::fills) {
                // A line with a leader (or a filling field) is a line of its own, even in a paragraph.
                self.flush();
            } else if !tags_only
                && !self.line.cells.is_empty()
                && !self.line.cells.last().is_some_and(Inline::is_space)
            {
                let look = self.look();
                self.line.cells.push(Inline::Ch(' ', look));
                self.line.joined_at = self.line.cells.len();
            }
            return;
        }
        if !self.line.cells.is_empty() {
            self.flush();
        } else if blank {
            self.blank_line();
        }
    }

    fn blank_line(&mut self) {
        match self.style.blanklines {
            BlankLines::Ignore => {}
            BlankLines::Collapse if self.last_blank => {}
            _ => {
                let spacing =
                    self.spacing_for(self.style.spacing, &self.style.spacing_at.clone(), &[]);
                self.pieces.push(Piece::Line(TextLine {
                    cells: vec![],
                    align: Align::Left,
                    width: self.width,
                    line: 0,
                    spacing,
                    rtl: false,
                    written: None,
                }));
                self.last_blank = true;
            }
        }
    }

    /// Finish the current line, if any.
    pub fn flush(&mut self) {
        let OpenLine {
            mut cells,
            align,
            flow,
            texts,
            from,
            ..
        } = std::mem::take(&mut self.line);
        let align = align.unwrap_or(self.align_now());
        let flow = flow.unwrap_or_else(|| self.flow());
        while cells.last().is_some_and(|c| c.is_space() || c.is_soft()) {
            cells.pop();
        }
        // Direction marks alone print nothing, not even a line.
        if cells.iter().all(Inline::is_direction_mark) {
            return;
        }
        let (spacing, at) = (flow.spacing, flow.spacing_at.clone());
        // Where each of the line's clusters was written, by unit ([`units`])
        // from its start, for a problem about a word on it.
        let mut written = Vec::new();
        if !self.measuring {
            // Each cell's first unit, for where its cluster was written.
            let mut first = Vec::with_capacity(cells.len());
            let mut u = 0;
            for c in &cells {
                first.push(u);
                u += units(std::slice::from_ref(c));
            }
            written = from
                .into_iter()
                .filter(|&(c, ..)| c < cells.len())
                .map(|(c, t, i)| {
                    let mut sp = texts[t].clone();
                    if sp.col > 0 {
                        sp.col += i;
                    }
                    (first[c], sp)
                })
                .collect();
        }
        let lines = self.finish_line(cells, align, flow, &written);
        self.last_blank = false;
        for mut l in lines {
            l.spacing = self.spacing_for(spacing, &at, &l.cells);
            self.pieces.push(Piece::Line(l));
        }
    }

    /// The spacing of a line of `cells` (`TextLine::spacing`), from a
    /// `spacing=` mode set at `at`: `None` for the natural spacing. Tighter
    /// than the tallest cell is widened to it, with a warning (once per
    /// chit).
    pub fn spacing_for(&mut self, spacing: Spacing, at: &Span, cells: &[Inline]) -> Option<usize> {
        let pitch = self.pitch();
        let natural = TextLine {
            cells: cells.to_vec(),
            align: Align::Left,
            width: 0,
            line: 0,
            spacing: None,
            rtl: false,
            written: None,
        };
        let (asked, written) = match spacing {
            Spacing::Natural => return None,
            Spacing::Times(k) => {
                let d = (natural.natural_height(pitch) as f64 * k).round() as usize;
                (d, format!("`{k}` ({d} dots)"))
            }
            Spacing::Length(l) => {
                let d = self.at_tag(at, |cx| cx.length(l, Axis::Down, 0));
                (d, format!("{d} dots"))
            }
        };
        let least = natural.min_spacing();
        if asked >= least {
            return Some(asked);
        }
        if !self.measuring && !self.env.warned_spacing.replace(true) {
            self.diags.push(
                Diag::warning(diag::INEXACT, at.clone(), format!("a spacing of {written} is closer than the text allows: its lines are set {least} dots apart"))
                    .help(format!("lines can't be closer than their tallest characters are tall ({least} dots here)")),
            );
        }
        Some(least)
    }

    /// Start a block-level thing on its own line and add it.
    pub fn push(&mut self, p: Piece) {
        self.flush();
        // What follows starts a new line, so its leading spaces go.
        self.line_start = true;
        self.last_blank = false;
        self.pieces.push(p);
    }

    /// How much of the current line is left, in dots. In a paragraph, of
    /// the line the text has reached.
    pub fn line_room(&self) -> usize {
        let used = cells_width(&self.line.cells);
        let used = if self.style.wrap && self.width > 0 {
            used % self.width
        } else {
            used
        };
        self.width.saturating_sub(used)
    }

    /// With raster=never, a picture can't print: say that `what` is left
    /// out, and `why` it would be drawn, and return true.
    pub fn left_out_never(&mut self, span: &Span, what: &str, why: &str) -> bool {
        if self.style.raster != crate::modes::RasterMode::Never {
            return false;
        }
        if !self.measuring {
            self.diag(
                Diag::warning(
                    diag::CANNOT_DRAW,
                    span.clone(),
                    format!(
                        "{what} needs drawing ({why}), and raster=never forbids it: it's left out"
                    ),
                )
                .help("allow drawing here (`raster=auto`)"),
            );
        }
        true
    }

    /// End the current line: what follows starts a new one.
    pub fn end_line(&mut self) {
        self.flush();
        self.line_start = true;
    }

    /// The width something that fills the line (a rule, a leader, a canvas
    /// without a fixed width) should fill: none while measuring.
    pub fn fill_width(&self) -> usize {
        if self.measuring {
            0
        } else {
            self.width
        }
    }

    /// Lay out `items` in a sealed area `width` dots wide, with `modes`
    /// applied first, and return the pieces.
    pub fn sub(
        &mut self,
        items: &[Item],
        width: usize,
        modes: &[(String, Option<String>)],
        span: &Span,
    ) -> Vec<Piece> {
        let env = self.env;
        let mut scratch = Vec::new();
        let measuring = self.measuring;
        let mut c = Cx {
            env,
            diags: if measuring {
                &mut scratch
            } else {
                &mut *self.diags
            },
            start: self.start.clone(),
            style: self.style.clone(),
            frames: Vec::new(),
            width,
            in_canvas: self.in_canvas,
            default_stroke: self.default_stroke,
            drawn: false,
            turned: self.turned,
            measuring,
            line_src: 0,
            call_at: Span::default(),
            text_src: Span::default(),
            pieces: Vec::new(),
            line: OpenLine::default(),
            line_start: true,
            after_br: None,
            br_kept: 0,
            last_blank: false,
        };
        c.apply_modes(modes, span);
        c.run(items);
        // The end of a block ends its last line as a new source line does,
        // so `{cell}A{br}{/cell}` is `A` and an empty line, as `A{br}` at
        // the end of a source line is.
        if c.after_br == Some(c.pieces.len()) && c.line.cells.is_empty() {
            c.line_break();
        }
        c.flush();
        // Trailing blank lines inside a block are source formatting, unless
        // a `{br}` made them.
        while c.pieces.len() > c.br_kept
            && matches!(c.pieces.last(), Some(Piece::Line(l)) if l.cells.is_empty())
        {
            c.pieces.pop();
        }
        c.pieces
    }

    /// Measure the natural width of `items` laid out without wrapping, for
    /// `auto` columns: the longest line.
    pub fn natural_width(
        &mut self,
        items: &[Item],
        modes: &[(String, Option<String>)],
        span: &Span,
    ) -> usize {
        let pieces = self.measure(items, modes, span);
        natural_of(&pieces)
    }

    /// Lay `items` out without wrapping, only to measure them.
    pub fn measure(
        &mut self,
        items: &[Item],
        modes: &[(String, Option<String>)],
        span: &Span,
    ) -> Vec<Piece> {
        let mut style_mods = modes.to_vec();
        style_mods.push(("wrap".into(), Some("off".into())));
        style_mods.push(("overflow".into(), Some("clip".into())));
        let was = std::mem::replace(&mut self.measuring, true);
        let pieces = self.sub(items, MEASURE_WIDTH, &style_mods, span);
        self.measuring = was;
        pieces
    }
}
