//! The layout context, [`Cx`]: what's in force while items are laid out,
//! running them, calling features, applying modes and choosing fonts.

use crate::diag::{self, Diag, Span};
use crate::features::{Call, Feature};
use crate::modes::{Align, Dir, FontKind, Overflow, Spacing, Style};
use crate::settings::Printer;

use super::cells::{CellFont, Inline, Look};
use super::wrap::offset;
use super::{parse_length, Axis, Env, Hyph, Item, Length, Piece};

/// What a line wraps, overflows and is spaced with: what was in force when
/// it started.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Flow {
    pub(super) wrap: bool,
    pub(super) overflow: Overflow,
    pub(super) hyph: Hyph,
    pub(super) spacing: Spacing,
    /// Where the spacing was set, for the warning when it's too tight.
    pub(super) spacing_at: Span,
}

/// A line as it's built, cell by cell, until it's ended and broken into the
/// lines that print.
#[derive(Default)]
pub(super) struct OpenLine {
    pub(super) cells: Vec<Inline>,
    /// The alignment and direction the line prints with: what was in force
    /// when it started, or set explicitly during it (`Total{right}`).
    /// Closing a mode mid-line doesn't change it, so `{center}Hi{/center}`
    /// centres.
    pub(super) align: Option<(Align, bool, Dir)>,
    /// Likewise for `wrap`, `overflow`, `hyphenate`, `lang` and `spacing`.
    pub(super) flow: Option<Flow>,
    /// Where the text on the line was written: each text item's place, and
    /// for each cell a cluster started, (cell, text item, character in it).
    /// A problem about a word on the line points at it with these.
    pub(super) texts: Vec<Span>,
    pub(super) from: Vec<(usize, usize, usize)>,
    /// In a paragraph, where in `cells` the current source line starts
    /// (0: the line started on it).
    pub(super) joined_at: usize,
}

impl OpenLine {
    /// Take off the line what a paragraph's current source line has put on
    /// it (the cells from `joined_at`), as a line of its own, with where
    /// its text was written.
    pub(super) fn split_off_source_line(&mut self) -> OpenLine {
        let at = self.joined_at;
        let cells = self.cells.split_off(at);
        let k = self.from.partition_point(|&(c, ..)| c < at);
        let from = self
            .from
            .split_off(k)
            .into_iter()
            .map(|(c, t, i)| (c - at, t, i))
            .collect();
        OpenLine {
            cells,
            from,
            texts: self.texts.clone(),
            ..OpenLine::default()
        }
    }
}

/// The width a block is measured in: wide enough for anything real.
pub(super) const MEASURE_WIDTH: usize = 1 << 20;

pub struct Cx<'a> {
    pub env: &'a Env,
    pub diags: &'a mut Vec<Diag>,
    /// The chit's start values, for `{reset}` and `=default`.
    pub start: Style,
    pub style: Style,
    pub(super) frames: Vec<(String, Style)>,
    /// Width available here, in dots.
    pub width: usize,
    pub in_canvas: bool,
    /// The stroke of a drawn line that doesn't give `stroke=`, in dots, when
    /// it isn't the usual 2: an icon's drawing scales it with the text.
    pub default_stroke: Option<f64>,
    /// The block being laid out will be drawn as a picture (it has layers),
    /// so it can take its drawn form straight away.
    pub drawn: bool,
    /// How far what's laid out here is turned, clockwise, in degrees: the
    /// `{turn}` blocks round it, added up (0, 90, 180 or 270).
    pub turned: u32,
    /// Laying out only to measure natural width (a table sizing its
    /// columns): `width` is effectively unlimited, things that fill the
    /// width take none ([`Cx::fill_width`]), and problems aren't reported
    /// (the real layout reports them).
    pub measuring: bool,
    /// The source line the current line started on.
    pub(super) line_src: usize,
    /// The tag being laid out, for pieces that point back at it.
    pub(super) call_at: Span,
    /// Where the text being added was written.
    pub(super) text_src: Span,
    pub pieces: Vec<Piece>,
    /// The line being built: [`Cx::flush`] ends it and starts another.
    pub(super) line: OpenLine,
    pub(super) line_start: bool,
    /// The line was just ended by `{br}` (or a newline in a value), with
    /// this many pieces then: a new line in the source straight after it
    /// ends the next one too, so `{br}` is always one line break more than
    /// the source has.
    pub(super) after_br: Option<usize>,
    /// How many pieces there were after the last `{br}`: a block keeps
    /// its lines up to there, empty ones too, as they were written on
    /// purpose.
    pub(super) br_kept: usize,
    pub(super) last_blank: bool,
}

impl<'a> Cx<'a> {
    pub fn new(env: &'a Env, diags: &'a mut Vec<Diag>, start: Style) -> Cx<'a> {
        Cx {
            env,
            diags,
            style: start.clone(),
            start,
            frames: Vec::new(),
            width: env.printer.width_dots,
            in_canvas: false,
            default_stroke: None,
            drawn: false,
            turned: 0,
            measuring: false,
            line_src: 0,
            call_at: Span::default(),
            text_src: Span::default(),
            pieces: Vec::new(),
            line: OpenLine::default(),
            line_start: true,
            after_br: None,
            br_kept: 0,
            last_blank: false,
        }
    }

    pub fn printer(&self) -> &Printer {
        &self.env.printer
    }

    pub fn pitch(&self) -> usize {
        self.env.printer.line_pitch_dots
    }

    /// The alignment in force, whether it's the start one, never set (then
    /// a right-to-left paragraph prints at the right), and the direction.
    pub(super) fn align_now(&self) -> (Align, bool, Dir) {
        (self.style.align, !self.style.align_set, self.style.dir)
    }

    pub(super) fn flow(&self) -> Flow {
        Flow {
            wrap: self.style.wrap,
            overflow: self.style.overflow,
            hyph: Hyph::from_style(&self.style),
            spacing: self.style.spacing,
            spacing_at: self.style.spacing_at.clone(),
        }
    }

    /// The modes in force with a block's own `modes` applied, as its
    /// content is laid out with them. A bad value is reported where the
    /// content is laid out, so it's skipped here.
    pub fn style_with(&self, modes: &[(String, Option<String>)]) -> Style {
        let mut s = self.style.clone();
        for (m, v) in modes {
            if crate::modes::mode_def(m).is_some() {
                let _ = s.set(m, v.as_deref(), &self.start);
            }
        }
        s
    }

    pub fn look(&self) -> Look {
        Look::from_style(&self.style)
    }

    pub fn diag(&mut self, d: Diag) {
        self.diags.push(d);
    }

    /// A length in dots. `reference` is what `%` is a percentage of.
    /// Measuring, the width is unlimited, so a share of it across takes
    /// none, as a rule does ([`Cx::fill_width`]).
    pub fn length(&self, l: Length, axis: Axis, reference: usize) -> usize {
        let p = &self.env.printer;
        let v = match l {
            Length::Pct(_) if self.measuring && axis == Axis::Across => 0.0,
            Length::Ch(n) => n * p.ch_dots() as f64,
            Length::Line(n) => n * p.line_pitch_dots as f64,
            Length::Mm(n) => p.mm(n),
            Length::Dots(n) => n,
            Length::Pct(n) => n / 100.0 * reference as f64,
            Length::Bare(n) => {
                if self.in_canvas {
                    p.mm(n)
                } else if axis == Axis::Across {
                    n * p.ch_dots() as f64
                } else {
                    n * p.line_pitch_dots as f64
                }
            }
        };
        // Over the guard (or not a number at all): noted for the tag, and
        // taken as the guard, so nothing grows from it.
        let most = crate::limits::max_dots(p);
        if v.is_nan() || v > most {
            let mut over = self.env.too_long.borrow_mut();
            if !over.iter().any(|(at, _)| *at == self.call_at) {
                over.push((self.call_at.clone(), v));
            }
            return most as usize;
        }
        v.max(0.0).round() as usize
    }

    /// Parse and convert an option value, reporting a bad one.
    pub fn length_arg(
        &mut self,
        v: &str,
        axis: Axis,
        reference: usize,
        span: &Span,
    ) -> Option<usize> {
        match parse_length(v) {
            Some(l) => Some(self.length(l, axis, reference)),
            None => {
                self.diag(Diag::error(
                    diag::BAD_VALUE,
                    span.clone(),
                    format!("`{v}` is not a length"),
                ));
                None
            }
        }
    }

    /// Warn when `stroke=` (its value `v`, at `span`) is a bare number:
    /// lines, or mm in a drawing, where dots are easily meant. Its value is
    /// kept; the warning says what it became.
    pub fn warn_bare_stroke(&mut self, v: &str, span: &Span) {
        let Some(Length::Bare(n)) = parse_length(v) else {
            return;
        };
        if self.measuring || n == 0.0 {
            return;
        }
        let dots = self.length(Length::Bare(n), Axis::Down, 0);
        let v = v.trim();
        let unit = match (self.in_canvas, n == 1.0) {
            (true, _) => "mm",
            (false, true) => "line",
            (false, false) => "lines",
        };
        let dots_word = if dots == 1 { "dot" } else { "dots" };
        let suffix = if n == 1.0 { "dot" } else { "dots" };
        self.diag(Diag::warning(
            diag::BARE_STROKE,
            span.clone(),
            format!(
                "`stroke={v}` is {v} {unit} ({dots} {dots_word}) thick; for dots write `stroke={v}{suffix}`"
            ),
        ));
    }

    pub fn run(&mut self, items: &[Item]) {
        for it in items {
            match it {
                Item::Text(s, sp) | Item::Isolate(s, sp) => {
                    if self.line.cells.is_empty() {
                        self.line_src = sp.line;
                    }
                    self.text_src = sp.clone();
                    self.text(s)
                }
                Item::Newline { blank, tags_only } => self.newline(*blank, *tags_only),
                Item::Modes {
                    name,
                    sets,
                    span,
                    at,
                } => {
                    self.frames.push((name.clone(), self.style.clone()));
                    self.apply_modes_at(sets, span, at);
                    if !self.line.cells.is_empty()
                        && sets.iter().any(|(m, _)| m == "align" || m == "dir")
                    {
                        self.line.align = Some(self.align_now());
                    }
                    if !self.line.cells.is_empty()
                        && sets.iter().any(|(m, _)| {
                            matches!(
                                m.as_str(),
                                "wrap" | "overflow" | "hyphenate" | "lang" | "spacing"
                            )
                        })
                    {
                        self.line.flow = Some(self.flow());
                    }
                }
                Item::ModeOff { name, span } => {
                    match self.frames.iter().rposition(|(n, _)| n == name) {
                        Some(p) => {
                            self.style = self.frames[p].1.clone();
                            self.frames.truncate(p);
                        }
                        None => self.diag(
                            Diag::warning(
                                diag::MISMATCHED_CLOSE,
                                span.clone(),
                                format!("`{{/{name}}}` closes nothing"),
                            )
                            .help(format!("there's no open `{{{name}}}` here")),
                        ),
                    }
                }
                Item::Reset => self.style = self.start.clone(),
                Item::Seal(inner) => {
                    let (saved, depth) = (self.style.clone(), self.frames.len());
                    self.run(inner);
                    self.style = saved;
                    self.frames.truncate(depth);
                }
                Item::Call(call) => match self.env.registry.get(call.name) {
                    Some(f) => {
                        // A line that starts with an item (an icon, a field) is from its line.
                        if self.line.cells.is_empty()
                            && call.span.file.as_deref() != Some("<prelude>")
                            && call.span.line > 0
                        {
                            self.line_src = call.span.line;
                        }
                        self.call(f, call)
                    }
                    None => self.diag(Diag::error(
                        diag::UNKNOWN_TAG,
                        call.span.clone(),
                        format!("unknown tag `{}`", call.name),
                    )),
                },
            }
        }
    }

    /// Lay out a feature call. A block's layers (`{behind}`, `{front}`) are
    /// taken out first; if there are any, the block is drawn as a picture at
    /// its finished size and the layers are drawn over it.
    fn call(&mut self, f: &dyn Feature, call: &Call) {
        let outer = std::mem::replace(&mut self.call_at, call.span.clone());
        self.call_inner(f, call);
        self.call_at = outer;
    }

    /// Where the tag being laid out was written.
    pub fn at(&self) -> Span {
        self.call_at.clone()
    }

    /// Run `f` as if laying out the tag at `at`: what it finds, such as a
    /// length over the guard ([`Cx::length`]), points there.
    pub fn at_tag<T>(&mut self, at: &Span, f: impl FnOnce(&mut Cx<'a>) -> T) -> T {
        let outer = std::mem::replace(&mut self.call_at, at.clone());
        let r = f(self);
        self.call_at = outer;
        r
    }

    fn call_inner(&mut self, f: &dyn Feature, call: &Call) {
        if f.layer().is_some() || call.children.is_empty() {
            return f.layout(call, self);
        }
        let (content, layers) = crate::draw::split_layers(&call.children, self);
        let inner = Call {
            children: content,
            ..call.clone()
        };
        if layers.is_empty() {
            // Without any layer that draws nothing.
            return f.layout(&inner, self);
        }
        // Under raster=never the block prints without its layers.
        if self.style_with(&call.args.modes).raster == crate::modes::RasterMode::Never {
            if !self.measuring {
                for (_, l) in &layers {
                    self.diag(
                        Diag::warning(
                            diag::CANNOT_DRAW,
                            l.span.clone(),
                            "this layer needs drawing (layers are always drawn), and raster=never forbids it: it's left out",
                        )
                        .help("allow drawing here (`raster=auto`)"),
                    );
                }
            }
            return f.layout(&inner, self);
        }
        self.flush();
        if self.measuring {
            // Layers don't change a block's size.
            f.layout(&inner, self);
            return;
        }
        let start = self.pieces.len();
        let was = std::mem::replace(&mut self.drawn, true);
        f.layout(&inner, self);
        self.drawn = was;
        self.flush();
        let pieces = self.pieces.split_off(start);
        if pieces.is_empty() {
            return;
        }
        let (x, w, align) = self.extent(&pieces);
        let full = crate::draw::stack(&pieces, self.width, self);
        let mut bmp = if x == 0 && w == full.w {
            full
        } else {
            full.crop(x, 0, w, full.h)
        };
        crate::draw::apply_layers(&mut bmp, &layers, self);
        self.push(Piece::Pic {
            bmp,
            align,
            why: crate::plan::Reason::new(
                crate::plan::why::LAYER,
                format!("{} with a layer", call.name),
            ),
            at: call.span.clone(),
            unturned: None,
        });
    }

    /// Where laid-out pieces sit across the current width: the left edge
    /// and width of what they cover, and an alignment that puts a picture
    /// that wide back in the same place.
    fn extent(&self, pieces: &[Piece]) -> (usize, usize, Align) {
        let avail = self.width;
        let (mut x0, mut x1, mut first) = (avail, 0, None);
        for p in pieces {
            let (w, a) = match p {
                Piece::Line(l) => (l.content_width(), l.align),
                Piece::Pic { bmp, align, .. } => (bmp.w, *align),
                Piece::Native(n) => (n.fallback.w, n.align),
                _ => continue,
            };
            let w = w.min(avail);
            let x = offset(a, avail - w);
            x0 = x0.min(x);
            x1 = x1.max(x + w);
            first.get_or_insert(a);
        }
        if x1 <= x0 {
            return (0, avail, Align::Left);
        }
        let w = x1 - x0;
        let align = [
            first.unwrap_or(Align::Left),
            Align::Left,
            Align::Right,
            Align::Center,
        ]
        .into_iter()
        .find(|&a| offset(a, avail - w) == x0);
        match align {
            Some(a) => (x0, w, a),
            None => (0, avail, Align::Left),
        }
    }

    pub fn apply_modes(&mut self, sets: &[(String, Option<String>)], span: &Span) {
        self.apply_modes_at(sets, span, &[]);
    }

    fn apply_modes_at(&mut self, sets: &[(String, Option<String>)], tag: &Span, at: &[Span]) {
        for (i, (m, v)) in sets.iter().enumerate() {
            let span = at.get(i).unwrap_or(tag);
            if let ("font", Some(name)) = (m.as_str(), v.as_deref()) {
                if !crate::modes::BUILTIN_FONTS.contains(&name) && name != "default" {
                    self.set_outline_font(name, span);
                    continue;
                }
            }
            match self.style.set(m, v.as_deref(), &self.start) {
                Err(e) => self
                    .diags
                    .push(Diag::error(diag::BAD_VALUE, span.clone(), e)),
                Ok(()) if m == "size" && v.as_deref() != Some("default") => {
                    self.style.size_at = span.clone()
                }
                Ok(()) if m == "spacing" && v.as_deref() != Some("default") => {
                    self.style.spacing_at = span.clone()
                }
                Ok(()) if m == "lang" => {
                    if let Some((msg, help)) = crate::hyphen::check(&self.style.lang) {
                        self.diags
                            .push(Diag::warning(diag::BAD_VALUE, span.clone(), msg).help(help));
                    }
                }
                Ok(()) => {}
            }
        }
    }

    /// `font=name` for a font that isn't built in: one from the printer's `[fonts]`.
    fn set_outline_font(&mut self, name: &str, span: &Span) {
        let fonts = &self.env.fonts;
        match fonts.get(name) {
            Some(Some(id)) => self.style.font = FontKind::Outline(id),
            Some(None) => self.diags.push(
                Diag::error(
                    diag::BAD_FONT,
                    span.clone(),
                    format!("font `{name}` didn't load: its text prints in `mono`"),
                )
                .help("see the warning about it from the printer settings"),
            ),
            None => {
                let all: Vec<&str> = crate::modes::BUILTIN_FONTS
                    .iter()
                    .copied()
                    .chain(fonts.names.iter().map(|(n, _)| n.as_str()))
                    .collect();
                let list = all
                    .iter()
                    .map(|n| format!("`{n}`"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let msg = match diag::did_you_mean(name, all.iter().copied()) {
                    Some(s) => format!("there's no font `{name}`: did you mean `{s}`?"),
                    None => format!("there's no font `{name}`"),
                };
                let help = if fonts.names.is_empty() {
                    format!(
                        "fonts here: {list}. Others are named in the printer settings' `[fonts]`"
                    )
                } else {
                    format!("fonts here: {list}")
                };
                self.diags
                    .push(Diag::error(diag::BAD_VALUE, span.clone(), msg).help(help));
            }
        }
    }

    /// The look `c` is drawn in, starting from `look`: its own font if that
    /// has `c`, otherwise the first `fallback` font that has it. `None` if
    /// none has it (the emoji font isn't counted here).
    pub fn resolve(&self, c: char, look: Look) -> Option<Look> {
        let p = &self.env.printer;
        // A full-width character in `mono` that the printer's double-byte
        // set has, and no code page: from the printer's own font.
        if look.font == CellFont::A
            && !p.codepages.has(c)
            && p.double_byte.is_some_and(|d| d.encode(c).is_some())
        {
            let drawn = self
                .env
                .fonts
                .fallback
                .iter()
                .copied()
                .find(|&id| crate::outline::face(id).has(c));
            return Some(Look {
                font: CellFont::Kanji(drawn, p.double_byte_size),
                ..look
            });
        }
        if look.font.has(c, &p.codepages) {
            return Some(look);
        }
        // A fallback character in text that can only print whole sizes
        // takes that whole size too, so the line reads as one.
        let fine = match look.font {
            CellFont::Outline(_) => look.fine,
            _ => crate::modes::hundredths(look.size),
        };
        self.env
            .fonts
            .fallback
            .iter()
            .find(|&&id| crate::outline::face(id).has(c))
            .map(|&id| Look {
                font: CellFont::Outline(id),
                fine,
                fallback: true,
                ..look
            })
    }

    /// Warn (once per chit) that a fractional size was rounded because the
    /// font can only print whole sizes.
    pub(super) fn warn_rounded(&mut self) {
        if self.measuring || self.env.warned_size.replace(true) {
            return;
        }
        let (w, h) = self.style.fine;
        let f = |k: u16| {
            let s = format!("{}.{:02}", k / 100, k % 100);
            s.trim_end_matches('0').trim_end_matches('.').to_owned()
        };
        let written = if w == h {
            format!("{}x", f(w))
        } else {
            format!("{}x{}", f(w), f(h))
        };
        let (rw, rh) = self.style.size;
        let rounded = if rw == rh {
            format!("{rw}x")
        } else {
            format!("{rw}x{rh}")
        };
        self.diags.push(
            Diag::warning(diag::INEXACT, self.style.size_at.clone(), format!("size `{written}` needs an outline font: this font prints only whole sizes, so it prints at `{rounded}`"))
                .help("use a font from the printer settings' `[fonts]` for a fractional size, or a whole size like `2x`"),
        );
    }
}
