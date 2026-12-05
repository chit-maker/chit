//! The cells a line is made of ([`Inline`]), how each looks ([`Look`],
//! [`CellFont`]), and a line of them as laid out ([`TextLine`]).

use std::rc::Rc;

use crate::codepage::double::CellSize;
use crate::diag::Span;
use crate::modes::{Align, FontKind, Style};
use crate::raster::Bitmap;

use super::wrap::longest_unbreakable;
use super::Piece;

/// Fonts a text cell can be drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CellFont {
    /// Printer Font A, 12x24. The settings' `raster_font` when raster.
    A,
    /// Printer Font B, 9x17. Spleen 8x16 in a 9-dot cell when raster.
    B,
    /// Spleen 12x24, raster only.
    Spleen12,
    /// Spleen 8x16 in an 8-dot cell, raster only (used by `fit`).
    Spleen8,
    /// Spleen 6x12, raster only (used by `fit`).
    Spleen6,
    /// An outline font ([`crate::outline::face`]), raster only and
    /// proportional: see [`Look::advance`].
    Outline(u16),
    /// The printer's double-byte font (`double_byte` in the settings), in
    /// cells of its size at `1x` (`double_byte_size`, mostly 24x24: two
    /// Font A cells). Native; when its line goes raster it's drawn from the
    /// outline font named here (the first `fallback` font that has it), or
    /// as a box.
    Kanji(Option<u16>, CellSize),
}

impl CellFont {
    /// The cell width of a monospace font. Outline fonts are proportional:
    /// measure their characters with [`Look::advance`].
    pub fn cell_w(self) -> usize {
        match self {
            CellFont::A | CellFont::Spleen12 | CellFont::Outline(_) => 12,
            CellFont::Kanji(_, cell) => cell.w as usize,
            CellFont::B => 9,
            CellFont::Spleen8 => 8,
            CellFont::Spleen6 => 6,
        }
    }
    /// Glyph height in dots.
    pub fn cell_h(self) -> usize {
        match self {
            CellFont::A | CellFont::Spleen12 | CellFont::Outline(_) => 24,
            CellFont::Kanji(_, cell) => cell.h as usize,
            CellFont::B => 17,
            CellFont::Spleen8 => 16,
            CellFont::Spleen6 => 12,
        }
    }
    pub fn native(self) -> bool {
        matches!(self, CellFont::A | CellFont::B | CellFont::Kanji(..))
    }

    /// Does this font draw `c` (natively, from one of the printer's code
    /// `pages`, or as raster)?
    pub fn has(self, c: char, pages: &crate::codepage::CodePages) -> bool {
        use crate::font::Font;
        match self {
            CellFont::A | CellFont::B => {
                c.is_ascii() || pages.has(c) || Font::spleen_12x24().has(c)
            }
            CellFont::Spleen12 => Font::spleen_12x24().has(c),
            CellFont::Spleen8 => Font::spleen_8x16().has(c),
            CellFont::Spleen6 => Font::spleen_6x12().has(c),
            CellFont::Outline(id) => crate::outline::face(id).has(c),
            // Only [`Cx::resolve`] gives it, a character at a time.
            CellFont::Kanji(..) => false,
        }
    }
}

/// How one text cell looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Look {
    pub bold: bool,
    pub underline: u8,
    pub inverse: bool,
    pub italic: bool,
    pub strike: bool,
    pub font: CellFont,
    /// The whole size (rounded), for fonts that only scale in whole steps.
    pub size: (u8, u8),
    /// The size as written, in hundredths: what outline fonts use.
    pub fine: (u16, u16),
    /// Where it sits on a line with taller text (`vpos`).
    pub vpos: crate::modes::VAlign,
    /// `raster=always` was in force.
    pub force_raster: bool,
    /// `raster=never` was in force.
    pub never_raster: bool,
    /// It's a fallback font's, because the font written (or the printer)
    /// lacks the character: `explain` then gives the lack as the reason.
    pub fallback: bool,
}

impl Look {
    pub fn plain() -> Look {
        Look::from_style(&Style::default())
    }

    pub fn from_style(s: &Style) -> Look {
        Look {
            bold: s.bold,
            underline: s.underline,
            inverse: s.inverse,
            italic: s.italic,
            strike: s.strike,
            font: match s.font {
                FontKind::Mono => CellFont::A,
                FontKind::MonoSmall => CellFont::B,
                FontKind::Spleen => CellFont::Spleen12,
                FontKind::Outline(id) => CellFont::Outline(id),
            },
            size: s.size,
            fine: s.fine,
            vpos: s.vpos,
            force_raster: s.raster == crate::modes::RasterMode::Always,
            never_raster: s.raster == crate::modes::RasterMode::Never,
            fallback: false,
        }
    }

    /// The cell width of a monospace font. Use [`Look::advance`] to measure
    /// a character, which is right for outline fonts too.
    pub fn char_w(&self) -> usize {
        self.font.cell_w() * self.size.0 as usize
    }

    /// How wide `c` prints in this look, in dots.
    pub fn advance(&self, c: char) -> usize {
        match self.font {
            CellFont::Outline(id) => crate::outline::advance(id, c, self.bold, self.fine),
            _ => self.char_w(),
        }
    }

    /// The size this look is drawn at, in hundredths: exact for outline
    /// fonts, whole for the rest.
    pub fn drawn_size(&self) -> (u16, u16) {
        match self.font {
            CellFont::Outline(_) => self.fine,
            _ => crate::modes::hundredths(self.size),
        }
    }

    /// Set a whole size.
    pub fn set_size(&mut self, size: (u8, u8)) {
        self.size = size;
        self.fine = crate::modes::hundredths(size);
    }

    /// The height of a character cell at this size, in dots: 24 at `1x`.
    pub fn cell_h(&self) -> usize {
        (24 * self.drawn_size().1 as usize + 50) / 100
    }

    /// Is the size a fraction this look's font can't print (so it's rounded)?
    pub fn rounds_size(&self) -> bool {
        !matches!(self.font, CellFont::Outline(_))
            && self.fine != crate::modes::hundredths(self.size)
    }
}

/// Something on a line.
#[derive(Clone, Debug, PartialEq)]
pub enum Inline {
    Ch(char, Look),
    /// A combining mark, drawn over the cell before it (its letter, in the
    /// same grapheme cluster). It takes no room, and a line never breaks
    /// before it.
    Mark(char, Look),
    /// `{leader}`: filled when the line is finished, with its pattern
    /// (`char=-=`) repeated. The first character measures it. Filled, each
    /// character of the fill is a leader of its own ([`Pattern::Part`]),
    /// so a drawn line can put them on the grid native characters print on
    /// ([`crate::plan::draw_line`]).
    Leader(char, Look, Span, Pattern),
    /// A picture in the line, already sized to the text, and what it is,
    /// which `explain` gives as the reason.
    Pic(Rc<Bitmap>, Look, PicKind),
    /// White space of this many dots (from boxes and tables).
    Gap(usize),
    /// A cluster of a word shaped as one ([`crate::writing::shape`]): Arabic
    /// letters joined, an Indic syllable. Outline fonts only.
    Shaped(Rc<crate::writing::Shaped>),
    /// `{field}`: an empty box to write in by hand, `h` dots tall with a
    /// line `stroke` dots thick, whatever the text's size. Its foot is at
    /// the foot of the descenders of the line's tallest text, and the line
    /// is as tall as it needs ([`TextLine::natural_height`]). `w: None`
    /// fills the rest of the line, sharing it with any leader and other
    /// such fields, and is set when the line is finished; it's never less
    /// than `min` dots, moving to a line of its own if it must.
    Field {
        look: Look,
        w: Option<usize>,
        min: usize,
        h: usize,
        stroke: usize,
    },
}

/// A leader's pattern.
#[derive(Clone, Debug, PartialEq)]
pub enum Pattern {
    /// Not yet filled: the pattern written, repeated to fill the room left.
    Open(String),
    /// One character of a fill: the pattern it's from, and which of the
    /// pattern's characters it is. A pattern of more than one character
    /// is laid on a grid of whole characters from the edge of the space
    /// the line starts at ([`phase_patterns`]), so each character falls
    /// in the same columns on every line.
    Part(Rc<str>, usize),
}

impl Pattern {
    /// One character of a fill that isn't a pattern.
    pub fn single() -> Pattern {
        Pattern::Part(Rc::from(""), 0)
    }
}

/// Lay each leader pattern of more than one character on a grid of whole
/// characters from the edge of the line's space where it starts (the left,
/// or the right in a right-to-left line): the character in grid column `c`
/// counted from there is the pattern's `c % len`th, so a pattern lines up
/// from one line to the next whatever text is before it. Only where the
/// pattern's characters are all as wide.
pub(super) fn phase_patterns(l: &mut TextLine) {
    let patterned = |c: &Inline| {
        matches!(c, Inline::Leader(_, look, _, Pattern::Part(pat, _))
            if pat.chars().count() > 1
                && pat.chars().all(|ch| look.advance(ch) == look.advance(pat.chars().next().unwrap_or('.'))))
    };
    if !l.cells.iter().any(patterned) {
        return;
    }
    let free = l.width.saturating_sub(l.content_width());
    let mut x = match l.align {
        Align::Left | Align::Justify => 0,
        Align::Center => free / 2,
        Align::Right => free,
    };
    for c in &mut l.cells {
        let w = c.width();
        if patterned(c) {
            if let Inline::Leader(ch, _, _, Pattern::Part(pat, k)) = c {
                let p = w.max(1);
                // Counted from the edge the line starts at: the right, in
                // a right-to-left line.
                let from = if l.rtl {
                    l.width.saturating_sub(x + w)
                } else {
                    x
                };
                *k = (from + p / 2) / p % pat.chars().count();
                *ch = pat.chars().nth(*k).unwrap_or(*ch);
            }
        }
        x += w;
    }
}

/// What a picture in a line is.
#[derive(Clone, Debug, PartialEq)]
pub enum PicKind {
    /// `{icon}`: native where the printer can define characters.
    Icon,
    /// An emoji, drawn from the emoji font: the text it draws.
    Emoji(Rc<str>),
    /// Something else that's always drawn, said as `explain` says it.
    Drawn(&'static str),
}

/// A soft hyphen (`{-}`): a place a word may break. It takes no room, and
/// becomes `-` if a line breaks there.
pub const SOFT_HYPHEN: char = '\u{AD}';

impl Inline {
    pub fn width(&self) -> usize {
        match self {
            Inline::Mark(..) => 0,
            c if c.is_invisible() => 0,
            Inline::Ch(c, l) | Inline::Leader(c, l, ..) => l.advance(*c),
            Inline::Pic(b, ..) => b.w,
            Inline::Gap(n) => *n,
            Inline::Field { w, .. } => w.unwrap_or(0),
            Inline::Shaped(s) => s.width,
        }
    }
    /// Does it fill the rest of the line: a leader not yet filled, or a
    /// field without a width?
    pub fn fills(&self) -> bool {
        matches!(self, Inline::Leader(.., Pattern::Open(_)))
            || matches!(self, Inline::Field { w: None, .. })
    }
    /// Is it drawn whatever else is on its line: a letter in an outline
    /// font, a word shaped as one, or a picture other than an icon?
    pub(super) fn drawn(&self) -> bool {
        match self {
            Inline::Ch(_, l) | Inline::Mark(_, l) | Inline::Leader(_, l, ..) => {
                matches!(l.font, CellFont::Outline(_))
            }
            Inline::Shaped(_) => true,
            Inline::Pic(_, _, what) => *what != PicKind::Icon,
            _ => false,
        }
    }
    /// The least room it takes: a leader one character, a filling field
    /// its minimum, anything else its width.
    pub(super) fn least(&self) -> usize {
        match self {
            Inline::Leader(c, l, ..) => l.advance(*c).max(1),
            Inline::Field { w: None, min, .. } => *min,
            other => other.width(),
        }
    }
    pub(super) fn is_space(&self) -> bool {
        matches!(self, Inline::Ch(' ', _))
    }
    pub(super) fn is_soft(&self) -> bool {
        matches!(self, Inline::Ch(SOFT_HYPHEN, _))
    }
    /// A character that prints nothing: a soft hyphen, a zero-width space
    /// or a word joiner, which steer line breaks, or a joiner (ZWJ, ZWNJ)
    /// kept in a word that's shaped, or a direction mark, which steers the
    /// order of a line until it's finished.
    pub fn is_invisible(&self) -> bool {
        match self {
            Inline::Ch(
                SOFT_HYPHEN
                | crate::text::ZWSP
                | crate::text::WORD_JOINER
                | '\u{200C}'
                | '\u{200D}',
                _,
            ) => true,
            Inline::Ch(c, _) => crate::text::is_direction_mark(*c),
            _ => false,
        }
    }
    /// A direction mark ([`crate::text::is_direction_mark`]).
    pub(super) fn is_direction_mark(&self) -> bool {
        matches!(self, Inline::Ch(c, _) if crate::text::is_direction_mark(*c))
    }
    /// Is it the rest of a grapheme cluster, so no break goes before it: a
    /// mark, or a spacing mark in a column of its own?
    pub(super) fn joins_previous(&self) -> bool {
        match self {
            Inline::Mark(..) => true,
            Inline::Ch(c, _) => crate::text::is_spacing(*c),
            Inline::Shaped(s) => s.width == 0,
            _ => false,
        }
    }
    /// The height it's drawn at, in hundredths of a line (100: one line).
    /// A field has none: its height is in dots, whatever the text's size,
    /// and the line makes room for it ([`TextLine::natural_height`]).
    pub fn size_h(&self) -> u16 {
        match self {
            Inline::Ch(_, l)
            | Inline::Mark(_, l)
            | Inline::Leader(_, l, ..)
            | Inline::Pic(_, l, _) => l.drawn_size().1,
            Inline::Shaped(s) => s.look.drawn_size().1,
            Inline::Gap(_) => 100,
            Inline::Field { .. } => 0,
        }
    }
    /// How tall its character cell is, in dots: 24 for `mono` at `1x`, 17
    /// for `mono-small`. Nothing on the line may be cut, so lines are never
    /// closer together than their tallest cell.
    pub fn cell_h(&self) -> usize {
        match self {
            Inline::Ch(_, l) | Inline::Mark(_, l) | Inline::Leader(_, l, ..) => match l.font {
                CellFont::Outline(_) => l.cell_h(),
                f => f.cell_h() * l.size.1 as usize,
            },
            Inline::Pic(b, ..) => b.h,
            Inline::Field { .. } => 0,
            Inline::Shaped(s) => s.look.cell_h(),
            Inline::Gap(_) => 0,
        }
    }
}

/// Rows from the top of a field's line to the top of its box.
pub const FIELD_HEAD: usize = 2;
/// The row, of a 24-row cell at `1x` (scaled with the line's tallest
/// text), that a field's box ends on: the foot of the descenders.
pub const FIELD_FOOT: usize = 23;

/// `k` hundredths of `n` dots, rounded to whole dots.
pub fn of_dots(n: usize, k: usize) -> usize {
    (n * k + 50) / 100
}

/// The size of the tallest text in `cells`, in hundredths of a line:
/// `1x` (100) if there's none. A field isn't text.
pub fn tallest(cells: &[Inline]) -> usize {
    cells
        .iter()
        .map(|c| c.size_h() as usize)
        .max()
        .filter(|&m| m > 0)
        .unwrap_or(100)
}

/// The widest of measured pieces: their natural width.
pub fn natural_of(pieces: &[Piece]) -> usize {
    pieces
        .iter()
        .map(|p| match p {
            Piece::Line(l) => l.content_width(),
            Piece::Pic { bmp, .. } => bmp.w,
            Piece::Native(n) => n.fallback.w,
            _ => 0,
        })
        .max()
        .unwrap_or(0)
}

/// The longest word in measured pieces: the narrowest they go without
/// breaking a word. Spaces, gaps and box-drawing characters (a nested
/// table's lines) separate words, and a word is as long as its longest
/// stretch a line can't break inside ([`break_opportunities`](super::wrap): a Thai
/// word, a Chinese character with the punctuation it holds on to); a
/// picture is one word.
pub fn min_of(pieces: &[Piece]) -> usize {
    let sep = |c: &Inline| match c {
        Inline::Ch(ch, _) => {
            *ch == ' ' || *ch == crate::text::ZWSP || ('\u{2500}'..='\u{257F}').contains(ch)
        }
        Inline::Gap(_) => true,
        _ => false,
    };
    pieces
        .iter()
        .map(|p| match p {
            Piece::Line(l) => l
                .cells
                .split(sep)
                .map(longest_unbreakable)
                .max()
                .unwrap_or(0),
            Piece::Pic { bmp, .. } => bmp.w,
            Piece::Native(n) => n.fallback.w,
            _ => 0,
        })
        .max()
        .unwrap_or(0)
}

pub fn cells_width(cells: &[Inline]) -> usize {
    cells.iter().map(Inline::width).sum()
}

/// A printed line of text cells.
#[derive(Clone, Debug, PartialEq)]
pub struct TextLine {
    pub cells: Vec<Inline>,
    pub align: Align,
    /// Width available to the line, in dots.
    pub width: usize,
    /// The source line it came from, for problems found later (0: unknown).
    pub line: usize,
    /// How far down the next line starts, in dots, when `spacing=` set it
    /// (never less than the tallest cell). `None`: the natural height.
    pub spacing: Option<usize>,
    /// It's in a right-to-left paragraph, and its cells are in the order
    /// they print ([`crate::writing::reorder`]).
    pub rtl: bool,
    /// Its cells in the order they were written, when they were put in
    /// the order they print (direction marks and all), for `chit explain`.
    pub written: Option<Vec<Inline>>,
}

/// One character of the printer's font A, in dots: the native grid.
const CH: usize = 12;

impl TextLine {
    pub fn content_width(&self) -> usize {
        cells_width(&self.cells)
    }
    /// Height in dots: its spacing, or its natural height.
    pub fn height(&self, pitch: usize) -> usize {
        self.spacing.unwrap_or_else(|| self.natural_height(pitch))
    }
    /// The size of its tallest text, in hundredths of a line: `1x` (100)
    /// if it has none.
    pub fn tallest(&self) -> usize {
        tallest(&self.cells)
    }
    /// The tallest text's size times the line pitch, rounded to whole dots
    /// (a `2.4x` line is 2.4 lines tall), and any room a field needs over
    /// the text ([`TextLine::field_room`]).
    pub fn natural_height(&self, pitch: usize) -> usize {
        of_dots(pitch, self.tallest()) + self.field_room()
    }
    /// The rows a field needs over the line's text. The text sits at the
    /// foot of the line and a field's foot at the foot of its descenders
    /// (row 23 of a 24-row cell, scaled), so a field taller than that
    /// reaches up into room the line adds for it, with [`FIELD_HEAD`] rows
    /// clear over it.
    pub fn field_room(&self) -> usize {
        let foot = of_dots(FIELD_FOOT, self.tallest());
        self.cells
            .iter()
            .filter_map(|c| match c {
                Inline::Field { h, .. } => Some((FIELD_HEAD + h).saturating_sub(foot)),
                _ => None,
            })
            .max()
            .unwrap_or(0)
    }
    /// The closest the next line can be: the tallest cell's height, under
    /// any room a field takes over the text.
    pub fn min_spacing(&self) -> usize {
        let cells = self.cells.iter().map(Inline::cell_h).max().unwrap_or(0);
        match self.field_room() {
            0 => cells,
            room => room + cells.max(of_dots(24, self.tallest())),
        }
    }
    /// The line padded out to its full width with gaps, so alignment is
    /// baked in. Used when a box or table composes lines.
    pub fn padded(&self) -> Vec<Inline> {
        let w = self.content_width();
        let free = self.width.saturating_sub(w);
        // A centred line on the character grid stays on it: an odd number
        // of `ch` to spare leaves the extra one on the right.
        let half = if free.is_multiple_of(CH) {
            free / (2 * CH) * CH
        } else {
            free / 2
        };
        let (l, r) = match self.align {
            Align::Left | Align::Justify => (0, free),
            Align::Center => (half, free - half),
            Align::Right => (free, 0),
        };
        let mut v = Vec::with_capacity(self.cells.len() + 2);
        if l > 0 {
            v.push(Inline::Gap(l));
        }
        v.extend(self.cells.iter().cloned());
        if r > 0 {
            v.push(Inline::Gap(r));
        }
        v
    }
}
