//! The plan: decide, piece by piece, what prints natively and what goes
//! raster. `chit explain` prints this plan.

use crate::codepage::CodePages;
use crate::diag::{self, Diag, Span};
use crate::layout::{Inline, Native, NativeKind, Piece, TextLine};
use crate::modes::Align;
use crate::raster::Bitmap;
use crate::settings::Printer;

mod drawn;
mod native;
mod upside;
pub mod why;

pub use drawn::{draw_line, reach, render_line, Inked};
use native::{degrade, native_line};
pub use why::{Cause, Reason};

/// A run of native text with one look, on one code page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    /// The `ESC t` number of the page it prints from, chosen by
    /// [`pick_pages`] once the whole block is planned.
    pub page: u8,
    pub bold: bool,
    pub underline: u8,
    pub inverse: bool,
    pub font_b: bool,
    pub size: (u8, u8),
    /// User-defined characters (`ESC %` on): the text is their codes, from
    /// [`Band::Define`], not on any code page.
    pub defined: bool,
    /// Full-width characters from the printer's double-byte set (`FS &`
    /// on), not on any code page.
    pub kanji: bool,
    /// A move to this dot from the start of the line (`ESC $`) in place
    /// of text, past a gap spaces can't make; 0 for none. A run of its
    /// own, with no text, in a left-aligned line.
    pub to: usize,
}

impl Run {
    /// Do the two print alike, apart from their code page?
    fn same_look(&self, o: &Run) -> bool {
        (
            self.bold,
            self.underline,
            self.inverse,
            self.font_b,
            self.size,
            self.defined,
            self.kanji,
            self.to,
        ) == (
            o.bold,
            o.underline,
            o.inverse,
            o.font_b,
            o.size,
            o.defined,
            o.kanji,
            o.to,
        )
    }
}

/// The most characters `ESC &` can define: codes 32 to 126.
pub const MAX_DEFINED: usize = 95;

/// Icons' cells defined as user characters (`ESC &`) for a block, in the
/// order lines asked for them. Until the block is planned a run holds each
/// as a stand-in, `DEFINED_BASE` plus its index here; then they're given
/// the codes up to 126 (the top of the range, the codes tried on a printer).
struct Defined {
    /// The printer has `ESC &` and `ESC %`.
    on: bool,
    cells: Vec<crate::features::icon::Cell>,
}

const DEFINED_BASE: u32 = 0xF0000;

impl Defined {
    /// Indexes for a line's cells, defining the new ones: all or none, so a
    /// line that doesn't fit leaves no cells behind.
    fn take(&mut self, want: &[crate::features::icon::Cell]) -> Option<Vec<usize>> {
        let mut added: Vec<crate::features::icon::Cell> = Vec::new();
        for c in want {
            if !self.cells.contains(c) && !added.contains(c) {
                added.push(*c);
            }
        }
        if self.cells.len() + added.len() > MAX_DEFINED {
            return None;
        }
        self.cells.extend(added);
        Some(
            want.iter()
                .map(|c| self.cells.iter().position(|d| d == c).unwrap())
                .collect(),
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Band {
    /// `pitch` is the line spacing in dots: tighter than usual for lines of
    /// box-drawing characters, so vertical borders join up, or what
    /// `spacing=` asked for.
    Native {
        align: Align,
        runs: Vec<Run>,
        pitch: usize,
    },
    /// A picture, with where each part of it was written: (first row,
    /// tag), for problems found when it's sent.
    Raster(Bitmap, Vec<(usize, Span)>),
    Code(Native),
    Feed(usize),
    Cut {
        partial: bool,
    },
    Raw(Vec<u8>, Span),
    /// Upside-down mode (`ESC {`) on or off: the lines between are sent
    /// last first, so they read in order with the paper turned.
    UpsideDown(bool),
    /// User-defined characters (`ESC &`) for icons, codes `first` on, each
    /// a Font A cell. Sent before anything else in the block.
    Define {
        first: u8,
        cells: Vec<crate::features::icon::Cell>,
    },
}

/// One line of `chit explain`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub what: String,
    /// `native` or `raster`.
    pub how: &'static str,
    /// What it is: `text` (a line), `picture`, `qr`, `barcode`, `logo`,
    /// `feed`, `cut` or `raw`.
    pub kind: &'static str,
    /// Why it prints as it does, first to last; none for what needs no saying.
    pub reasons: Vec<Reason>,
    /// Where it was written; line 0 when that isn't known.
    pub at: Span,
}

impl Step {
    /// The reasons as `chit explain` prints them.
    pub fn why(&self) -> String {
        why::sentence(&self.reasons)
    }
}

/// Plan a block. `page` is the code page the printer is on when it starts.
pub fn plan(
    pieces: &[Piece],
    p: &Printer,
    page: u8,
    diags: &mut Vec<Diag>,
) -> (Vec<Band>, Vec<Step>) {
    let mut plan = Planning::new(p, diags);
    for piece in pieces {
        plan.watch_cuts(piece);
        // What the piece before left for this one: that it was a raster
        // text line, and the ink it reached below its box.
        let (was_text, spill) = (std::mem::take(&mut plan.after_text), plan.below.take());
        plan.piece(piece, was_text, spill);
    }
    plan.finish(page)
}

/// A block's plan as it's made, piece by piece.
struct Planning<'a> {
    p: &'a Printer,
    diags: &'a mut Vec<Diag>,
    bands: Vec<Band>,
    steps: Vec<Step>,
    /// Each native text line's band and step, to name its code page.
    texts: Vec<(usize, usize)>,
    /// Said once a block: `spacing` on a line of box-drawing characters,
    /// and a gap the printer's line step leaves between such lines.
    warned_boxy: bool,
    warned_gap: bool,
    /// The last band was a raster text line.
    after_text: bool,
    /// The ink a spaced raster text line reached below its box, for the
    /// next raster text line, with that line's band and step.
    below: Option<(usize, usize, Inked)>,
    /// Has anything printed since the last cut (or the start), and was
    /// there a cut?
    printed: bool,
    cut_before: bool,
    /// The icons defined as characters for the block.
    defined: Defined,
}

impl<'a> Planning<'a> {
    fn new(p: &'a Printer, diags: &'a mut Vec<Diag>) -> Planning<'a> {
        // A printer that lacks either command draws icons as pictures.
        let lacked = |c: &str| p.lacks.iter().any(|l| l == c);
        Planning {
            p,
            diags,
            bands: Vec::new(),
            steps: Vec::new(),
            texts: Vec::new(),
            warned_boxy: false,
            warned_gap: false,
            after_text: false,
            below: None,
            printed: false,
            cut_before: false,
            defined: Defined {
                on: !lacked("ESC &") && !lacked("ESC %"),
                cells: Vec::new(),
            },
        }
    }

    /// Warn of a cut with nothing printed before it: it cuts off a sliver
    /// of blank paper.
    fn watch_cuts(&mut self, piece: &Piece) {
        match piece {
            Piece::Line(_) | Piece::Pic { .. } | Piece::Native(_) => self.printed = true,
            Piece::Cut { at, .. } => {
                if !self.printed {
                    let msg = if self.cut_before {
                        "a cut with nothing printed since the last cut"
                    } else {
                        "a cut before anything has printed"
                    };
                    self.diags.push(Diag::warning(diag::BLANK_CUT, at.clone(), msg).help("it's sent as written, and cuts off a sliver of blank paper: remove it if it isn't wanted"));
                }
                (self.printed, self.cut_before) = (false, true);
            }
            _ => {}
        }
    }

    /// Plan a line of text: native if the printer can print it as written,
    /// else, under `raster=never`, the nearest it can print, else drawn.
    /// `was_text` and `spill` are what the piece before left
    /// ([`Planning::after_text`], [`Planning::below`]).
    fn text_line(&mut self, l: &TextLine, was_text: bool, spill: Option<(usize, usize, Inked)>) {
        let p = self.p;
        if l.spacing.is_some_and(|s| s != BOX_PITCH) && boxy(l) && !self.warned_boxy {
            self.warned_boxy = true;
            self.diags.push(
                Diag::warning(diag::UNUSED_OPTION, Span::at(l.line, 1), format!("`spacing` isn't used on lines with box-drawing characters: they stay {BOX_PITCH} dots apart, so they join"))
                    .help("for a spaced frame, use `{box}`: with spaced lines, its border is drawn"),
            );
        }
        let never = never_raster(l);
        if !never && boxy(l) && (gapped(l, p) || !p.native_box_lines) {
            return self.raster_text(l, gap_why(p), was_text, spill);
        }
        let why = match native_line(l, band_pitch(l, p), p, &mut self.defined) {
            Ok(b) => {
                let why = icons_why(&b).into_iter().chain(kanji_why(&b, p)).collect();
                self.native_text(l, l, b, why);
                settle(spill, &mut self.bands, &mut self.steps);
                return;
            }
            Err(why) => written_why(l, why, p, &self.defined),
        };
        if never {
            self.diags.push(
                Diag::warning(
                    diag::CANNOT_DRAW,
                    Span::at(l.line, 1),
                    format!("line \"{}\" needs drawing ({}), and raster=never forbids it: printed as near as native allows", describe(l), why.text),
                )
                .help("allow drawing here (`raster=auto`), or write it with what the printer has"),
            );
            let degraded = degrade(l, &p.codepages, self.defined.on);
            if let Ok(b) = native_line(&degraded, band_pitch(l, p), p, &mut self.defined) {
                let why = [Reason::new(why::DEGRADED, "degraded"), why]
                    .into_iter()
                    .chain(icons_why(&b))
                    .collect();
                self.native_text(l, &degraded, b, why);
                settle(spill, &mut self.bands, &mut self.steps);
                return;
            }
        }
        self.raster_text(l, why, was_text, spill);
    }

    /// Add a native line: `b` is the band for the line `l`, printed as
    /// `sent` (`l` itself, or the nearest the printer has), and `why` is
    /// what `chit explain` says of it.
    fn native_text(&mut self, l: &TextLine, sent: &TextLine, b: Band, why: Vec<Reason>) {
        gaps(sent, self.p, &mut self.warned_gap, self.diags);
        self.texts.push((self.bands.len(), self.steps.len()));
        self.steps.push(Step {
            what: describe(l),
            how: "native",
            kind: "text",
            reasons: native_why(l, why, self.p),
            at: Span::at(l.line, 1),
        });
        self.bands.push(b);
    }

    /// Add a line drawn as a picture, for the reason `why`. Ink past the
    /// line's box grows it to fit, so none is cut. A spaced line's goes
    /// over the room of the raster text line next to it instead, when
    /// there's one: `was_text` says the band before is one, and `spill` is
    /// the ink that line reached below its box.
    fn raster_text(
        &mut self,
        l: &TextLine,
        why: Reason,
        was_text: bool,
        mut spill: Option<(usize, usize, Inked)>,
    ) {
        let p = self.p;
        let inked = draw_line(l, p.width_dots, p);
        let (mut up, mut down) = inked.reach;
        if let (true, true, Some(Band::Raster(prev, _))) =
            (l.spacing.is_some(), was_text, self.bands.last_mut())
        {
            inked.spill_up(prev);
            up = 0;
        }
        if l.spacing.is_some() {
            down = 0;
        }
        let mut reasons = spaced_why(l, vec![why]);
        reasons.extend(grown_why(up, down));
        self.steps.push(Step {
            what: describe(l),
            how: "raster",
            kind: "text",
            reasons,
            at: Span::at(l.line, 1),
        });
        let mut bmp = inked.grown(up, down);
        if let Some((_, _, s)) = spill.take() {
            s.spill_down(&mut bmp);
        }
        if l.spacing.is_some() && inked.reach.1 > 0 {
            self.below = Some((self.bands.len(), self.steps.len() - 1, inked));
        }
        self.bands
            .push(Band::Raster(bmp, vec![(0, Span::at(l.line, 1))]));
        self.after_text = true;
    }

    /// Plan a piece. `was_text` and `spill` are what the piece before left
    /// for it: a line of text takes them up ([`Planning::text_line`]); any
    /// other piece settles the spill where it is.
    fn piece(&mut self, piece: &Piece, was_text: bool, mut spill: Option<(usize, usize, Inked)>) {
        let p = self.p;
        let native = |kind, what: String, reasons: Vec<Reason>, at: &Span| Step {
            what,
            how: "native",
            kind,
            reasons,
            at: at.clone(),
        };
        match piece {
            Piece::Line(l) => return self.text_line(l, was_text, spill),
            Piece::Pic {
                bmp,
                align,
                why,
                at,
                unturned,
            } => {
                settle(spill.take(), &mut self.bands, &mut self.steps);
                if let Some(pieces) = unturned {
                    if self.upside_down(pieces, bmp, *align) {
                        return;
                    }
                }
                self.steps.push(Step {
                    what: format!("picture {}x{} dots", bmp.w, bmp.h),
                    how: "raster",
                    kind: "picture",
                    reasons: vec![why.clone()],
                    at: at.clone(),
                });
                self.bands.push(Band::Raster(
                    place(bmp, *align, p.width_dots),
                    vec![(0, at.clone())],
                ));
            }
            Piece::Native(n) => self.code(n),
            Piece::Feed(d) => {
                self.steps.push(native(
                    "feed",
                    format!("feed {d} dots"),
                    Vec::new(),
                    &Span::default(),
                ));
                self.bands.push(Band::Feed(*d));
            }
            Piece::Cut { partial, at } => {
                let what = if *partial { "partial cut" } else { "cut" };
                self.steps.push(native("cut", what.into(), Vec::new(), at));
                self.bands.push(Band::Cut { partial: *partial });
            }
            Piece::Raw(b, at) => {
                let why = if crate::emit::leaves_settings(b) {
                    Reason::new(
                        why::RAW_KEEPS_SETTINGS,
                        "a command that changes no print settings",
                    )
                } else {
                    Reason::new(why::RAW_UNKNOWN, "not understood by chit")
                };
                self.steps.push(native(
                    "raw",
                    format!("raw {} bytes", b.len()),
                    vec![why],
                    at,
                ));
                self.bands.push(Band::Raw(b.clone(), at.clone()));
            }
        }
        settle(spill, &mut self.bands, &mut self.steps);
    }

    /// Plan a barcode, QR code or stored logo: the printer's own if it has
    /// one, else its picture, or nothing under `raster=never`.
    fn code(&mut self, n: &Native) {
        let p = self.p;
        let (what, kind) = code_names(n);
        let ok = match &n.kind {
            NativeKind::Qr { .. } => p.native_qr,
            NativeKind::Barcode { .. } => p.native_barcode,
            // Being listed is being held: one that isn't is drawn by the logo itself.
            NativeKind::Logo { .. } => true,
        };
        if ok {
            if let NativeKind::Qr {
                quiet: Some(at), ..
            } = &n.kind
            {
                self.diags.push(
                    Diag::warning(diag::UNUSED_OPTION, at.clone(), "`quiet` does nothing on a native QR code: the printer gives it its own margin")
                        .help("only a drawn code takes `quiet`: remove it"),
                );
            }
            self.steps.push(Step {
                what,
                how: "native",
                kind,
                reasons: Vec::new(),
                at: n.at.clone(),
            });
            self.bands.push(Band::Code(n.clone()));
        } else if let Some(at) = &n.never {
            let setting = code_setting(n);
            self.diags.push(
                Diag::warning(diag::CANNOT_DRAW, at.clone(), format!("this {what} needs drawing (the settings don't say the printer makes its own {what}s, `{setting}`), and raster=never forbids it: it's left out"))
                    .help(format!("allow drawing here (`raster=auto`), or, if the printer has its own, say so in its settings (`{setting}`)")),
            );
        } else {
            self.steps.push(Step {
                reasons: vec![Reason::new(
                    why::NO_NATIVE_CODE,
                    format!(
                        "the settings don't say the printer makes its own {what}s (`{}`)",
                        code_setting(n)
                    ),
                )],
                what,
                how: "raster",
                kind,
                at: n.at.clone(),
            });
            self.bands.push(Band::Raster(
                place(&n.fallback, n.align, p.width_dots),
                vec![(0, n.at.clone())],
            ));
        }
    }

    /// Finish the plan, once every piece is in: the code page each run
    /// prints from (`page` is the one the printer starts on), the icons'
    /// characters, and pictures one under another joined.
    fn finish(mut self, page: u8) -> (Vec<Band>, Vec<Step>) {
        let p = self.p;
        settle(self.below.take(), &mut self.bands, &mut self.steps);
        pick_pages(&mut self.bands, &p.codepages, page);
        for (b, s) in self.texts {
            if let Some(why) = other_pages(&self.bands[b], &p.codepages) {
                self.steps[s].reasons.push(why);
            }
        }
        upside::join(&mut self.bands);
        if !self.defined.cells.is_empty() {
            define_cells(&mut self.bands, self.defined.cells);
        }
        let bands = if p.merge_raster {
            merge(self.bands)
        } else {
            self.bands
        };
        (bands, self.steps)
    }
}

/// What `chit explain` calls a barcode, QR code or stored logo, and its kind.
fn code_names(n: &Native) -> (String, &'static str) {
    match &n.kind {
        NativeKind::Qr { .. } => ("QR code".to_owned(), "qr"),
        NativeKind::Barcode { .. } => ("barcode".to_owned(), "barcode"),
        NativeKind::Logo { key, .. } => (format!("stored logo {key}"), "logo"),
    }
}

/// Give the icons' `cells` their codes, the top of the range up to 126, in
/// the runs that print them, and define them before anything else in the
/// block.
fn define_cells(bands: &mut Vec<Band>, cells: Vec<crate::features::icon::Cell>) {
    let first = (127 - cells.len()) as u8;
    for b in bands.iter_mut() {
        let Band::Native { runs, .. } = b else {
            continue;
        };
        for r in runs.iter_mut().filter(|r| r.defined) {
            r.text = r
                .text
                .chars()
                .map(|c| char::from(first + (c as u32 - DEFINED_BASE) as u8))
                .collect();
        }
    }
    bands.insert(0, Band::Define { first, cells });
}

/// For `chit explain`: `why`, with a line's spacing if it isn't the
/// natural one.
fn spaced_why(l: &TextLine, mut why: Vec<Reason>) -> Vec<Reason> {
    match (l.spacing, boxy(l)) {
        (Some(_), true) => why.push(Reason::new(
            why::SPACING,
            format!("lines {BOX_PITCH} dots apart, to join borders"),
        )),
        (Some(s), false) => why.push(Reason::new(why::SPACING, format!("lines {s} dots apart"))),
        (None, _) => {}
    }
    why
}

/// For `chit explain`, of a native line: [`spaced_why`], and box lines
/// that won't join on this printer (native only under `raster=never`).
fn native_why(l: &TextLine, why: Vec<Reason>, p: &Printer) -> Vec<Reason> {
    let mut why = spaced_why(l, why);
    if gapped(l, p) {
        why.push(Reason::new(
            why::BOX_LINES_GAP,
            format!(
                "box lines gap here: the printer steps at least {} dots",
                p.min_line_dots
            ),
        ));
    }
    why
}

/// Would this line's box-drawing characters leave a gap to the next line
/// if printed native? The printer steps further than they are tall
/// (`min_line_dots`), so such lines are drawn instead. (Lines are drawn too
/// on a printer whose settings don't say its own join, `native_box_lines`,
/// but that's not known to gap, so it isn't warned of.)
fn gapped(l: &TextLine, p: &Printer) -> bool {
    boxy(l) && p.min_line_dots > BOX_PITCH
}

/// For `chit explain`: why a line of box-drawing characters is drawn.
fn gap_why(p: &Printer) -> Reason {
    let text = match p.min_line_dots > BOX_PITCH {
        true => format!(
            "box lines drawn to join: the printer steps at least {} dots",
            p.min_line_dots
        ),
        false => "box lines drawn to join: the settings don't say the printer's own join (`native_box_lines`)".to_owned(),
    };
    Reason::new(why::BOX_LINES_JOINED, text)
}

/// Does anything in the line forbid drawing it (`raster=never`)?
fn never_raster(l: &TextLine) -> bool {
    l.cells.iter().any(|c| match c {
        Inline::Ch(_, k)
        | Inline::Mark(_, k)
        | Inline::Pic(_, k, _)
        | Inline::Field { look: k, .. } => k.never_raster,
        Inline::Shaped(s) => s.look.never_raster,
        _ => false,
    })
}

/// For `chit explain`: how much a line grew to fit its ink.
fn grown_why(up: usize, down: usize) -> Option<Reason> {
    let dots = |n: usize| {
        if n == 1 {
            "1 dot".to_owned()
        } else {
            format!("{n} dots")
        }
    };
    let text = match (up, down) {
        (0, 0) => return None,
        (u, 0) => format!("grown {} above, to fit its ink", dots(u)),
        (0, d) => format!("grown {} below, to fit its ink", dots(d)),
        (u, d) => format!("grown {} above and {d} below, to fit its ink", dots(u)),
    };
    Some(Reason::new(why::GROWN, text))
}

/// Grow the band of a spaced line whose ink reaches below its box, when
/// no raster text line under it took the ink, by as much as the ink needs.
fn settle(pending: Option<(usize, usize, Inked)>, bands: &mut [Band], steps: &mut [Step]) {
    let Some((i, k, s)) = pending else { return };
    let Band::Raster(b, _) = &mut bands[i] else {
        return;
    };
    let down = s.reach.1;
    let mut g = Bitmap::new(b.w, b.h + down);
    g.blit(b, 0, 0);
    g.blit(&s.bmp.crop(0, s.above + s.h, s.bmp.w, down), 0, b.h as i64);
    *b = g;
    steps[k].reasons.extend(grown_why(0, down));
}

/// Choose the code page for every native character in the block, starting
/// on `page`, and split runs where the page changes. Done over the whole
/// block at once, so a page that serves several lines is picked once.
fn pick_pages(bands: &mut [Band], pages: &CodePages, page: u8) {
    let runs = || {
        bands
            .iter()
            .filter_map(|b| {
                if let Band::Native { runs, .. } = b {
                    Some(runs)
                } else {
                    None
                }
            })
            .flatten()
            .filter(|r| !r.defined && !r.kanji)
    };
    let text: Vec<char> = runs().flat_map(|r| r.text.chars()).collect();
    // The planner only lets through characters some page has.
    let chosen = pages
        .choose(&text, page)
        .expect("every native character is on a page");
    let mut chosen = chosen.into_iter();
    for b in bands.iter_mut() {
        let Band::Native { runs, .. } = b else {
            continue;
        };
        let mut split: Vec<Run> = Vec::with_capacity(runs.len());
        for r in runs.drain(..) {
            if r.defined || r.kanji || r.to > 0 {
                split.push(r);
                continue;
            }
            for c in r.text.chars() {
                let page = chosen.next().unwrap_or(0);
                match split.last_mut() {
                    Some(last) if last.page == page && last.same_look(&r) => last.text.push(c),
                    _ => split.push(Run {
                        text: c.to_string(),
                        page,
                        ..r.clone()
                    }),
                }
            }
        }
        *runs = split;
    }
}

/// For `chit explain`: the code pages a native line's characters past
/// ASCII came from, when that's not the first page listed.
fn other_pages(b: &Band, pages: &CodePages) -> Option<Reason> {
    let Band::Native { runs, .. } = b else {
        return None;
    };
    let first = pages.iter().next().map(|p| p.page);
    let mut used: Vec<&str> = Vec::new();
    for r in runs
        .iter()
        .filter(|r| !r.defined && !r.kanji && Some(r.page) != first && !r.text.is_ascii())
    {
        let name = pages.get(r.page).map_or("?", |p| p.name.as_str());
        if !used.contains(&name) {
            used.push(name);
        }
    }
    (!used.is_empty())
        .then(|| Reason::new(why::CODE_PAGE, format!("code page {}", used.join(", "))))
}

/// For `chit explain`: a native line's icons are defined characters.
fn icons_why(b: &Band) -> Option<Reason> {
    match b {
        Band::Native { runs, .. } if runs.iter().any(|r| r.defined) => Some(Reason::new(
            why::DEFINED_CHARACTERS,
            "icons as defined characters",
        )),
        _ => None,
    }
}

/// For `chit explain`: a native line's full-width characters are the
/// printer's own, from its double-byte set.
fn kanji_why(b: &Band, p: &Printer) -> Option<Reason> {
    match (b, p.double_byte) {
        (Band::Native { runs, .. }, Some(d)) if runs.iter().any(|r| r.kanji) => Some(Reason::new(
            why::DOUBLE_BYTE,
            format!("the printer's own {} characters", d.title()),
        )),
        _ => None,
    }
}

fn describe(l: &TextLine) -> String {
    let text = |c: &Inline| match c {
        c if c.is_invisible() => String::new(),
        Inline::Ch(ch, _) | Inline::Mark(ch, _) | Inline::Leader(ch, ..) => ch.to_string(),
        Inline::Pic(..) => "▣".into(),
        Inline::Field { w, .. } => format!(
            "[{}]",
            "_".repeat((w.unwrap_or(0) / 12).saturating_sub(2).max(1))
        ),
        Inline::Gap(n) => " ".repeat((n / 12).max(1)),
        Inline::Shaped(s) => s.text.clone(),
    };
    // In the order written, as the source has it: a line put in the order
    // it prints kept it. A line made of others side by side (a table's
    // cells, a box's content) is put back a piece at a time: what's
    // between its gaps and borders.
    if let Some(cells) = &l.written {
        let s: String = cells.iter().map(text).collect();
        let s = s.trim_end();
        return if s.is_empty() {
            "(blank line)".into()
        } else {
            s.to_owned()
        };
    }
    let mut s = String::new();
    let mut piece = String::new();
    for c in &l.cells {
        let sep = !l.rtl
            && match c {
                Inline::Gap(_) => true,
                Inline::Ch(ch, _) => BOX_CHARS.contains(*ch),
                _ => false,
            };
        if sep {
            s += &crate::writing::logical(&piece, l.rtl);
            piece.clear();
            s += &text(c);
        } else {
            piece += &text(c);
        }
    }
    s += &crate::writing::logical(&piece, l.rtl);
    let s = s.trim_end().to_owned();
    if s.is_empty() {
        "(blank line)".into()
    } else {
        s
    }
}

const BOX_CHARS: &str = "│║┃╎┊┆╏┌┐└┘├┤┬┴┼╔╗╚╝╠╣╦╩╬╒╓╕╖╘╙╛╜╞╟╡╢╤╥╧╨╪╫╭╮╰╯┏┓┗┛┣┫┳┻╋";

/// The line pitch of lines with box-drawing characters: the glyph height,
/// so vertical borders join up.
pub const BOX_PITCH: usize = 24;

/// Does the line have box-drawing characters that join the lines above or
/// below?
fn boxy(l: &TextLine) -> bool {
    l.cells
        .iter()
        .any(|c| matches!(c, Inline::Ch(ch, _) if BOX_CHARS.contains(*ch)))
}

/// Warn, once a block, that a native line of box-drawing characters won't
/// join the next on this printer: it steps further than they are tall,
/// and `raster=never` keeps the line from being drawn.
fn gaps(l: &TextLine, p: &Printer, warned: &mut bool, diags: &mut Vec<Diag>) {
    if *warned || !gapped(l, p) {
        return;
    }
    *warned = true;
    let (min, gap) = (p.min_line_dots, p.min_line_dots - BOX_PITCH);
    diags.push(
        Diag::warning(
            diag::BOX_LINES_GAP,
            Span::at(l.line, 1),
            format!("box-drawing lines won't join on this printer: they're {BOX_PITCH} dots tall, and it steps at least {min} (`min_line_dots`), so a {gap}-dot gap shows between rows"),
        )
        .help("raster=never keeps them native: allow drawing here (`raster=auto`) and chit draws them joined"),
    );
}

/// The setting that says the printer makes its own code of `n`'s kind.
fn code_setting(n: &Native) -> &'static str {
    match n.kind {
        NativeKind::Qr { .. } => "native_qr",
        _ => "native_barcode",
    }
}

/// Line pitch for a line: the glyph height for lines with box-drawing
/// characters (so borders join), otherwise the printer's pitch.
pub fn line_pitch(l: &TextLine, p: &Printer) -> usize {
    if boxy(l) {
        BOX_PITCH
    } else {
        p.line_pitch_dots
    }
}

/// How far down the next line starts, in dots: the line's `spacing`, or its
/// natural height. Box-drawing lines keep theirs, so borders join.
pub fn line_spacing(l: &TextLine, p: &Printer) -> usize {
    let pitch = line_pitch(l, p);
    if boxy(l) {
        l.natural_height(pitch)
    } else {
        l.height(pitch)
    }
}

/// The line spacing a native line is sent with (`ESC 3 n`): its `spacing`,
/// or the line pitch. The printer feeds at least the tallest character,
/// so a tall line needs no more.
fn band_pitch(l: &TextLine, p: &Printer) -> usize {
    match l.spacing {
        Some(s) if !boxy(l) => s,
        _ => line_pitch(l, p),
    }
}

/// Why a line is drawn, `why` as found in the order it prints, found again
/// in the order it was written if that's different (right-to-left writing
/// in it), so the reason is the first thing written that needs drawing.
fn written_why(l: &TextLine, why: Reason, p: &Printer, defined: &Defined) -> Reason {
    let Some(cells) = crate::writing::written(&l.cells, l.rtl) else {
        return why;
    };
    let back = TextLine { cells, ..l.clone() };
    let mut defined = Defined {
        on: defined.on,
        cells: defined.cells.clone(),
    };
    native_line(&back, band_pitch(l, p), p, &mut defined)
        .err()
        .unwrap_or(why)
}

/// Can the printer print `c` in its own font: from a code page, or from
/// its double-byte set?
fn prints(c: char, p: &Printer) -> bool {
    p.codepages.has(c) || p.double_byte.is_some_and(|d| d.encode(c).is_some())
}

/// Why `c` is drawn, for `explain`: the printer's fonts lack it.
fn lacks(c: char, p: &Printer) -> Reason {
    let text = match p.double_byte {
        Some(d) => format!(
            "`{c}` isn't in the printer's {} set (double_byte = {}) or its code pages",
            d.title(),
            d.name()
        ),
        None => format!("`{c}` isn't in any code page this printer has"),
    };
    Reason::new(why::MISSING_CHARACTER, text)
}

/// Put `src` on a band `width` dots wide, placed by `align`.
pub fn place(src: &Bitmap, align: Align, width: usize) -> Bitmap {
    if src.w == width {
        return src.clone();
    }
    let mut b = Bitmap::new(width, src.h);
    b.blit(src, place_x(src.w, align, width) as i64, 0);
    b
}

/// How far in [`place`] puts something `w` dots wide, on a band `width` wide.
fn place_x(w: usize, align: Align, width: usize) -> usize {
    let free = width.saturating_sub(w);
    match align {
        Align::Left | Align::Justify => 0,
        Align::Center => free / 2,
        Align::Right => free,
    }
}

fn merge(bands: Vec<Band>) -> Vec<Band> {
    let mut out: Vec<Band> = Vec::new();
    for b in bands {
        if let (Band::Raster(next, next_at), Some(Band::Raster(prev, at))) = (&b, out.last_mut()) {
            if prev.w == next.w {
                let mut m = Bitmap::new(prev.w, prev.h + next.h);
                m.blit(prev, 0, 0);
                m.blit(next, 0, prev.h as i64);
                at.extend(next_at.iter().map(|(row, s)| (row + prev.h, s.clone())));
                *prev = m;
                continue;
            }
        }
        out.push(b);
    }
    out
}
