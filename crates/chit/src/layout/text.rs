//! Text into cells: grapheme clusters, combining marks, format
//! characters, and the font each character is drawn in, falling back
//! through the printer's fonts when one lacks it.

use crate::diag::{self, Diag, Span};

use super::cells::{CellFont, Inline, Look, PicKind, SOFT_HYPHEN};
use super::cx::Cx;

impl<'a> Cx<'a> {
    /// Add text to the line, one grapheme cluster at a time. The text is
    /// read as NFC first ([`crate::text`]), wherever it came from. A line
    /// end in it (`\n`, `\r\n` or a lone `\r`, which only a value can hold:
    /// the reader takes the source's own) breaks the line, as `{br}` does.
    pub(super) fn text(&mut self, s: &str) {
        let s = crate::text::nfc(s);
        let mut i = 0;
        for cluster in crate::text::clusters(&s) {
            if matches!(cluster, "\n" | "\r\n" | "\r") {
                self.line_break();
            } else {
                self.cluster(cluster, i);
            }
            i += cluster.chars().count();
        }
    }

    /// Add one grapheme cluster, starting at the `i`th character of the text
    /// being added: an emoji sequence as one picture, a cluster that starts
    /// with a mark on the letter before it, otherwise its first character,
    /// then any marks with it.
    fn cluster(&mut self, cluster: &str, i: usize) {
        let at = self.line.cells.len();
        self.cluster_cells(cluster, i);
        if self.line.cells.len() > at {
            if self.line.texts.last() != Some(&self.text_src) {
                self.line.texts.push(self.text_src.clone());
            }
            self.line.from.push((at, self.line.texts.len() - 1, i));
        }
    }

    /// [`Cx::cluster`]'s cells, without noting where they were written.
    fn cluster_cells(&mut self, cluster: &str, i: usize) {
        let look = self.look();
        let mut chars = cluster.chars();
        let Some(base) = chars.next() else { return };
        if crate::emoji::is_sequence(cluster) {
            if let Some(pic) = crate::emoji::sequence(cluster, look.cell_h()) {
                self.start_content();
                self.line
                    .cells
                    .push(Inline::Pic(pic, look, PicKind::Emoji(cluster.into())));
                return;
            }
            // The rest of the sequence is left out, as the warning says.
            self.unjoined(cluster, i);
            self.base(base, i);
            return;
        }
        if crate::text::is_mark(base) && crate::text::invisible(base).is_none() {
            self.loose_marks(cluster, i);
            return;
        }
        let Some(base_look) = self.base(base, i) else {
            return;
        };
        for (k, c) in chars.enumerate() {
            self.attached(c, base_look, i + 1 + k);
        }
    }

    /// The text has something on it: the line takes the current alignment
    /// and flow if it's the first thing.
    fn start_content(&mut self) {
        self.line_start = false;
        if self.line.cells.is_empty() {
            self.line.align = Some(self.align_now());
            self.line.flow = Some(self.flow());
        }
    }

    /// Add the first character of a cluster, the `i`th of the text. The
    /// look it's drawn in, for marks over it; `None` if it's left out.
    fn base(&mut self, c: char, i: usize) -> Option<Look> {
        let look = self.look();
        let c = if c == '\t' { ' ' } else { c };
        if c == SOFT_HYPHEN || c == crate::text::ZWSP {
            // Invisible unless a break lands on it. One before anything
            // else on the line can't be a break.
            if !self.line.cells.is_empty() {
                self.line.cells.push(Inline::Ch(c, look));
            }
            return None;
        }
        if c.is_control() {
            self.diags.push(Diag::warning(
                diag::CONTROL_CHAR,
                self.text_at(i),
                format!("control character U+{:04X} dropped", c as u32),
            ));
            return None;
        }
        if self.format_char(c, i) {
            return None;
        }
        if c == ' ' {
            if self.line_start && !self.style.indent_keep {
                return None;
            }
            if self.style.spaces_collapse && self.line.cells.last().is_some_and(Inline::is_space) {
                return None;
            }
        }
        if crate::emoji::is_modifier(c) {
            return None;
        }
        self.start_content();
        Some(self.glyph(c, look, i))
    }

    /// Put `c`, the `i`th character of the text, on the line in a cell of
    /// its own, starting from `look`; the look it's drawn in. A character
    /// the font lacks comes from the first fallback font that has it, then
    /// the emoji font (drawn like an icon), and otherwise prints as a box.
    fn glyph(&mut self, c: char, look: Look, i: usize) -> Look {
        if let Some(l) = self.resolve(c, look) {
            if l.rounds_size() {
                self.warn_rounded();
            }
            self.line.cells.push(Inline::Ch(c, l));
            return l;
        }
        if crate::emoji::has(c) {
            let pic = crate::emoji::bitmap(c, look.cell_h());
            self.line
                .cells
                .push(Inline::Pic(pic, look, PicKind::Emoji(c.to_string().into())));
            return look;
        }
        self.missing(c, i);
        // The box is Spleen's, in a cell of the usual size.
        let l = if matches!(look.font, CellFont::Outline(_)) {
            Look {
                font: CellFont::Spleen12,
                ..look
            }
        } else {
            look
        };
        self.line.cells.push(Inline::Ch(c, l));
        l
    }

    /// Add a character after the first in a cluster, the `i`th of the
    /// text, with a first character drawn in `base`: a spacing mark in a
    /// column of its own ([`crate::text::is_spacing`]), a mark drawn over
    /// it, or something that prints nothing.
    fn attached(&mut self, c: char, base: Look, i: usize) {
        if crate::emoji::is_modifier(c) || self.format_char(c, i) {
            return;
        }
        if crate::text::is_spacing(c) {
            self.glyph(c, base, i);
            return;
        }
        match self.resolve(c, base) {
            Some(l) => self.line.cells.push(Inline::Mark(c, l)),
            None => self.missing_mark(c, i),
        }
    }

    /// Add a cluster that starts with a mark, the `i`th character of the
    /// text. A tag split it from its letter (`e{bold}` and U+0301): it goes
    /// on that letter as if the tag weren't there, composed with it where
    /// NFC would, in the letter's look (a mark sits on its letter's font
    /// and size). With no letter before it on the source line, it goes on
    /// a dotted circle (U+25CC), as Unicode suggests, with a warning.
    fn loose_marks(&mut self, cluster: &str, i: usize) {
        let mut chars = cluster.chars();
        let Some(first) = chars.next() else { return };
        let look = match self.letter_look() {
            Some(look) => look,
            None => match self.dotted_circle(first, i) {
                Some(look) => look,
                None => return,
            },
        };
        if !self.compose_last(first) {
            self.attached(first, look, i);
        }
        for (k, c) in chars.enumerate() {
            self.attached(c, look, i + 1 + k);
        }
    }

    /// The look of the letter (or space) last on the line, which a mark a
    /// tag split from it goes on; `None` if the source line has none yet,
    /// or something else (a picture, a leader) is last.
    fn letter_look(&self) -> Option<Look> {
        if self.line_start {
            return None;
        }
        match self
            .line
            .cells
            .iter()
            .rev()
            .find(|c| !matches!(c, Inline::Mark(..)))?
        {
            c @ Inline::Ch(_, l) if !c.is_invisible() => Some(*l),
            _ => None,
        }
    }

    /// Compose the mark `m` with the letter last on the line, if NFC makes
    /// one character of them that a font has (`e` and U+0301 make `é`).
    fn compose_last(&mut self, m: char) -> bool {
        let Some(&Inline::Ch(b, l)) = self.line.cells.last() else {
            return false;
        };
        let both = format!("{b}{m}");
        let mut one = crate::text::nfc(&both)
            .chars()
            .collect::<Vec<_>>()
            .into_iter();
        let (Some(c), None) = (one.next(), one.next()) else {
            return false;
        };
        let Some(look) = self.resolve(c, l) else {
            return false;
        };
        *self.line.cells.last_mut().expect("checked above") = Inline::Ch(c, look);
        true
    }

    /// Warn that the mark `m`, the `i`th character of the text, has no
    /// letter before it, and put a dotted circle on the line for it; the
    /// circle's look. `None` if no font has the circle: the mark is left out.
    fn dotted_circle(&mut self, m: char, i: usize) -> Option<Look> {
        const CIRCLE: char = '\u{25CC}';
        let circle = self.resolve(CIRCLE, self.look());
        if !self.measuring {
            let what = if circle.is_some() {
                "it prints on a dotted circle `◌`"
            } else {
                "it's left out, as no font has a dotted circle `◌` to put it on"
            };
            let at = self.text_at(i);
            self.diags.push(
                Diag::warning(
                    diag::CONTROL_CHAR,
                    at,
                    format!(
                        "the mark U+{:04X} has no letter before it: {what}",
                        m as u32
                    ),
                )
                .help("write the mark straight after its letter, or remove it"),
            );
        }
        let look = circle?;
        self.start_content();
        self.line.cells.push(Inline::Ch(CIRCLE, look));
        Some(look)
    }

    /// If `c` is an invisible format character, deal with it and say so:
    /// a word joiner goes on the line (it takes no room but keeps a break
    /// away), as does a direction mark, ZWJ, ZWNJ, the byte-order mark and
    /// variation selectors print nothing, and any other is left out with a
    /// warning.
    fn format_char(&mut self, c: char, i: usize) -> bool {
        use crate::text::Invisible;
        match crate::text::invisible(c) {
            None => false,
            Some(Invisible::NoBreak) => {
                if !self.line.cells.is_empty() {
                    let look = self.look();
                    self.line.cells.push(Inline::Ch(c, look));
                }
                true
            }
            // A joiner in a word that's shaped says whether the letters
            // either side join (a ZWNJ keeps Persian `می‌خواهم` apart).
            Some(Invisible::Nothing) if crate::writing::is_joiner(c) => {
                if let Some(Inline::Ch(p, look) | Inline::Mark(p, look)) = self.line.cells.last() {
                    if matches!(look.font, CellFont::Outline(_))
                        && crate::writing::needs_shaping(*p)
                    {
                        let look = *look;
                        self.line.cells.push(Inline::Ch(c, look));
                    }
                }
                true
            }
            // A direction mark goes on the line for the bidirectional
            // algorithm, and comes off once the line is put in order.
            Some(Invisible::Direction) => {
                if self.line.cells.is_empty() {
                    self.line.align = Some(self.align_now());
                    self.line.flow = Some(self.flow());
                }
                let look = self.look();
                self.line.cells.push(Inline::Ch(c, look));
                true
            }
            Some(Invisible::BreakHere | Invisible::Nothing) => true,
            Some(Invisible::Unknown) => {
                let at = self.text_at(i);
                if !self.measuring && self.env.warned.borrow_mut().insert(c) {
                    self.diags.push(
                        Diag::warning(diag::CONTROL_CHAR, at, format!("invisible format character U+{:04X} is left out", c as u32))
                            .help("chit prints nothing for it and doesn't use it to lay out the line: remove it if it isn't wanted"),
                    );
                }
                true
            }
        }
    }

    /// Where the `i`th character of the text being added was written.
    fn text_at(&self, i: usize) -> Span {
        let mut at = self.text_src.clone();
        if at.col > 0 {
            at.col += i;
        }
        at
    }

    /// Warn that the emoji font has no picture joining the emoji sequence
    /// `seq`, starting at the `i`th character of the text: only its first prints.
    fn unjoined(&mut self, seq: &str, i: usize) {
        if self.measuring {
            return;
        }
        let codes: Vec<String> = seq.chars().map(|c| format!("U+{:04X}", c as u32)).collect();
        let at = self.text_at(i);
        self.diags.push(
            Diag::warning(diag::MISSING_GLYPH, at, format!("the emoji font has no picture for the sequence `{seq}` ({}): only its first emoji prints", codes.join(" ")))
                .help("check the sequence is a standard emoji (unicode.org/emoji/charts), or write the emoji separately"),
        );
    }

    /// Warn (once per character) that no font has `c`, the `i`th character
    /// of the text being added.
    fn missing(&mut self, c: char, i: usize) {
        let at = self.text_at(i);
        self.missing_at(c, at);
    }

    /// Warn (once per character) that no font has the mark `c`, the `i`th
    /// character of the text being added: it's left out.
    fn missing_mark(&mut self, c: char, i: usize) {
        if self.measuring || self.look().never_raster || !self.env.warned.borrow_mut().insert(c) {
            return;
        }
        let at = self.text_at(i);
        self.diags.push(Diag::warning(diag::MISSING_GLYPH, at, format!("no font has the mark U+{:04X}: it's left out, and the letter before it prints without it", c as u32)).help(self.font_help()));
    }

    /// The help for a character no font has.
    fn font_help(&self) -> &'static str {
        if self.env.fonts.names.is_empty() {
            "name a font that has it in the printer settings' `[fonts]` and list it in `fallback`"
        } else {
            "add a font that has it to the printer settings' `[fonts]` and to `fallback`"
        }
    }

    /// Warn (once per character) that no font has `c`, written at `at`.
    /// Under `raster=never` nothing is drawn, so no font is asked: the line
    /// that holds it says what it prints instead (`cannot-draw`).
    pub fn missing_at(&mut self, c: char, at: Span) {
        if self.measuring || self.look().never_raster || !self.env.warned.borrow_mut().insert(c) {
            return;
        }
        let help = self.font_help();
        self.diags.push(
            Diag::warning(
                diag::MISSING_GLYPH,
                at,
                format!("no font has `{c}` (U+{:04X}): it prints as a box", c as u32),
            )
            .help(help),
        );
    }
}
