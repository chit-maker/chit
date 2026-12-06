//! Writing that isn't a row of separate letters left to right: right-to-left
//! writing (Hebrew, Arabic, Persian, Urdu) and writing whose letters join or
//! combine (Arabic, the Indic languages, Thai).
//!
//! - **Shaping** ([`shape`]): a word in such writing, in an outline font,
//!   is shaped as one ([`crate::outline::shape`]), so its letters join. It's
//!   done on a whole line before it's broken, so the widths wrapping uses
//!   are the widths that print.
//! - **Order** ([`direction`], [`reorder`]): a line with right-to-left
//!   letters in it, or in a paragraph set right to left (`dir=rtl`), is put
//!   in the order it prints by the Unicode Bidirectional Algorithm (UAX #9).
//!   The direction is the paragraph's: `dir=` if it says, else from its
//!   first letter that has one. Direction marks (RLM, the isolates) are read
//!   as the algorithm says. The line is broken in the order it was written,
//!   then each printed line is reordered on its own (with the marks still
//!   open from the lines before it, [`carried`]), and brackets in
//!   right-to-left text are mirrored.
//!
//! A line with no right-to-left letters, not set right to left, and
//! nothing to shape is left as it is, so other text prints exactly as it
//! always has.

use std::rc::Rc;

use unicode_bidi::{bidi_class, BidiClass, Level, ParagraphBidiInfo};

use crate::layout::{CellFont, Inline, Look};
use crate::modes::Dir;

/// One word's cluster, shaped: what [`Inline::Shaped`] holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Shaped {
    /// Its characters, in the order they were written.
    pub text: String,
    pub look: Look,
    pub width: usize,
    pub glyphs: Vec<crate::outline::Placed>,
}

impl Shaped {
    /// The face it's drawn in.
    pub fn face(&self) -> u16 {
        match self.look.font {
            CellFont::Outline(id) => id,
            _ => unreachable!("only outline fonts are shaped"),
        }
    }
}

/// Does `c` belong to writing that needs shaping to print right: Hebrew
/// (for its points), Syriac, Arabic and the writing that uses its letters,
/// Thaana, NKo, the Indic scripts, Thai, Lao, Tibetan, Myanmar, Khmer and
/// Mongolian?
pub fn needs_shaping(c: char) -> bool {
    matches!(c as u32,
        0x0590..=0x08FF // Hebrew, Arabic, Syriac, Thaana, NKo, Samaritan, Mandaic, Arabic Extended
        | 0x0900..=0x0DFF // Devanagari to Sinhala
        | 0x0E00..=0x0FFF // Thai, Lao, Tibetan
        | 0x1000..=0x109F // Myanmar
        | 0x1780..=0x18AF // Khmer, Mongolian
        | 0xA8E0..=0xA8FF // Devanagari Extended
        | 0xFB1D..=0xFDFF // Hebrew and Arabic presentation forms
        | 0xFE70..=0xFEFF)
}

/// Is `c` a joiner (ZWJ, ZWNJ), which says whether letters either side of
/// it join? Kept in a shaped word, where it prints nothing.
pub fn is_joiner(c: char) -> bool {
    matches!(c, '\u{200C}' | '\u{200D}')
}

/// The character the bidirectional algorithm sees for a cell. A leader is
/// a tab, a segment separator: what's either side of it is ordered on its
/// own, and in a right-to-left paragraph the part written first prints at
/// the right, whatever its letters (`Total{leader}12.50` under `dir=rtl`).
fn rep(c: &Inline) -> char {
    match c {
        Inline::Leader(..) => '\t',
        Inline::Ch(ch, _) | Inline::Mark(ch, _) => *ch,
        Inline::Shaped(s) => s.text.chars().next().unwrap_or('\u{FFFC}'),
        Inline::Gap(_) => ' ',
        // A picture or a box to write in: a neutral object.
        Inline::Pic(..) | Inline::Field { .. } => '\u{FFFC}',
    }
}

/// Is `c` a right-to-left letter (or a mark that makes text right to left)?
fn is_rtl(c: char) -> bool {
    matches!(
        bidi_class(c),
        BidiClass::R | BidiClass::AL | BidiClass::RLE | BidiClass::RLO | BidiClass::RLI
    )
}

/// The text the bidirectional algorithm reads for `cells`: a character each.
fn text_of(cells: &[Inline]) -> String {
    cells
        .iter()
        .map(rep)
        .map(|c| {
            if matches!(bidi_class(c), BidiClass::B) {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// The paragraph direction of `cells` under `dir=`, if they need reordering
/// at all: always under `rtl`; otherwise only if some letter (or mark) in
/// them is right to left. Under `auto` it's from the first letter that has a
/// direction (UAX #9 rules P2 and P3), left to right if none has.
pub fn direction(cells: &[Inline], dir: Dir) -> Option<Level> {
    if dir == Dir::Rtl {
        return Some(Level::rtl());
    }
    if !cells.iter().any(|c| is_rtl(rep(c))) {
        return None;
    }
    if dir == Dir::Ltr {
        return Some(Level::ltr());
    }
    Some(auto_level(&text_of(cells)))
}

/// The direction of a paragraph under `auto`: from its first letter that
/// has one, outside isolates (UAX #9 rules P2 and P3). If only isolated
/// text has a direction (a line that's only a parameter's value, which
/// chit isolates), from the first letter in that, so a Hebrew name on a
/// line of its own runs right to left. Left to right if no letter has one.
fn auto_level(text: &str) -> Level {
    first_strong(text, true)
        .or_else(|| first_strong(text, false))
        .unwrap_or_else(Level::ltr)
}

/// The direction of the first letter in `text` that has one, skipping
/// what's between an isolate and its PDI if `skip_isolates`.
fn first_strong(text: &str, skip_isolates: bool) -> Option<Level> {
    let mut depth = 0usize;
    for c in text.chars() {
        match bidi_class(c) {
            BidiClass::LRI | BidiClass::RLI | BidiClass::FSI if skip_isolates => depth += 1,
            BidiClass::PDI if skip_isolates => depth = depth.saturating_sub(1),
            _ if depth > 0 => {}
            BidiClass::L => return Some(Level::ltr()),
            BidiClass::R | BidiClass::AL => return Some(Level::rtl()),
            _ => {}
        }
    }
    None
}

/// Does text run right to left under `dir=`: `rtl`, or `auto` with its
/// first letter that has a direction right to left? For a table, `text` is
/// all its cells' text, in the order written.
pub fn runs_rtl(text: &str, dir: Dir) -> bool {
    match dir {
        Dir::Rtl => true,
        Dir::Ltr => false,
        Dir::Auto => text_direction(text).is_some_and(|d| d.is_rtl()),
    }
}

/// The paragraph direction of a string, as [`direction`] gives it: `None`
/// if it has no right-to-left letters.
pub fn text_direction(s: &str) -> Option<Level> {
    s.chars().any(is_rtl).then(|| auto_level(s))
}

/// For each printed line of a paragraph (in the order written), the
/// embeddings, overrides and isolates still open where it starts, opened on
/// a line before it: a mark lasts to the end of its paragraph, or to its
/// PDF or PDI, not to the end of the printed line it's on. Each line is put
/// in order on its own ([`reorder`]), so these go first on it to keep a
/// value's isolate round the part of it that wrapped, and its override in
/// it. An FSI goes as the LRI or RLI it was, from its text on every line.
pub fn carried(lines: &[&[Inline]]) -> Vec<Vec<char>> {
    let text: Vec<char> = lines.iter().flat_map(|l| l.iter().map(rep)).collect();
    // The direction an FSI at `i` takes: its first letter before its PDI.
    let fsi = |i: usize| {
        let mut depth = 0usize;
        for &c in &text[i + 1..] {
            match bidi_class(c) {
                BidiClass::LRI | BidiClass::RLI | BidiClass::FSI => depth += 1,
                BidiClass::PDI if depth == 0 => break,
                BidiClass::PDI => depth -= 1,
                BidiClass::B => break,
                _ if depth > 0 => {}
                BidiClass::L => return '\u{2066}',
                BidiClass::R | BidiClass::AL => return '\u{2067}',
                _ => {}
            }
        }
        '\u{2066}'
    };
    let mut open: Vec<char> = Vec::new();
    let mut out = Vec::with_capacity(lines.len());
    let mut i = 0;
    for l in lines {
        out.push(open.clone());
        for _ in 0..l.len() {
            let c = text[i];
            match bidi_class(c) {
                BidiClass::LRE | BidiClass::RLE | BidiClass::LRO | BidiClass::RLO => open.push(c),
                BidiClass::LRI | BidiClass::RLI => open.push(c),
                BidiClass::FSI => open.push(fsi(i)),
                BidiClass::PDF => {
                    if open.last().is_some_and(|&o| !is_isolate(o)) {
                        open.pop();
                    }
                }
                BidiClass::PDI => {
                    if let Some(k) = open.iter().rposition(|&o| is_isolate(o)) {
                        open.truncate(k);
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
    out
}

fn is_isolate(c: char) -> bool {
    matches!(c, '\u{2066}'..='\u{2068}')
}

/// Each cell's embedding level in a paragraph of direction `base`.
fn levels(cells: &[Inline], base: Level) -> Vec<Level> {
    let text = text_of(cells);
    let info = ParagraphBidiInfo::new(&text, Some(base));
    text.char_indices().map(|(i, _)| info.levels[i]).collect()
}

/// Shape the words in `cells` that need it ([`needs_shaping`]), in a line
/// whose direction is `base` (`None`: no right-to-left letters). A word is a
/// run of letters in the same outline font and look, at the same level,
/// with no space in it; each becomes [`Inline::Shaped`] cells, a cluster
/// each, in the order written. Shaped cells already in `cells` are shaped
/// again from their characters, for a line whose sizes changed.
pub fn shape(cells: Vec<Inline>, base: Option<Level>) -> Vec<Inline> {
    let cells = unshape(cells);
    let shapeable = |c: &Inline| match c {
        Inline::Ch(ch, l) | Inline::Mark(ch, l) => {
            matches!(l.font, CellFont::Outline(_))
                && (is_joiner(*ch) || !(c.is_invisible() || *ch == ' ' || ch.is_whitespace()))
        }
        _ => false,
    };
    if !cells.iter().any(|c| shapeable(c) && needs_shaping(rep(c))) {
        return cells;
    }
    let lv = match base {
        Some(b) => levels(&cells, b),
        None => vec![Level::ltr(); cells.len()],
    };
    let look = |c: &Inline| match c {
        Inline::Ch(_, l) | Inline::Mark(_, l) => *l,
        _ => unreachable!(),
    };
    let mut out = Vec::with_capacity(cells.len());
    let mut i = 0;
    while i < cells.len() {
        if !shapeable(&cells[i]) {
            out.push(cells[i].clone());
            i += 1;
            continue;
        }
        let l = look(&cells[i]);
        let j = (i..cells.len())
            .find(|&j| !shapeable(&cells[j]) || look(&cells[j]) != l || lv[j] != lv[i])
            .unwrap_or(cells.len());
        let run = &cells[i..j];
        if !run.iter().any(|c| needs_shaping(rep(c))) {
            out.extend(run.iter().cloned());
            i = j;
            continue;
        }
        let chars: Vec<char> = run.iter().map(rep).collect();
        let text: String = chars.iter().collect();
        // The letters touching the word, in other looks, so it joins to them,
        // through a direction mark (a parameter's isolate) between.
        let near = |r: &mut dyn Iterator<Item = &Inline>| -> String {
            r.filter(|c| !crate::text::is_direction_mark(rep(c)))
                .take_while(|c| shapeable(c))
                .take(4)
                .map(rep)
                .collect()
        };
        let pre: String = near(&mut cells[..i].iter().rev()).chars().rev().collect();
        let post = near(&mut cells[j..].iter());
        let CellFont::Outline(id) = l.font else {
            unreachable!()
        };
        let Some(clusters) =
            crate::outline::shape(id, &text, lv[i].is_rtl(), l.bold, l.fine, &pre, &post)
        else {
            out.extend(run.iter().cloned());
            i = j;
            continue;
        };
        for (k, c) in clusters.iter().enumerate() {
            let end = clusters.get(k + 1).map_or(chars.len(), |n| n.start);
            let text: String = chars[c.start..end.max(c.start)].iter().collect();
            out.push(Inline::Shaped(Rc::new(Shaped {
                text,
                look: l,
                width: c.width,
                glyphs: c.glyphs.clone(),
            })));
        }
        i = j;
    }
    out
}

/// Shaped cells back to the characters they were made of.
pub fn unshape(cells: Vec<Inline>) -> Vec<Inline> {
    if !cells.iter().any(|c| matches!(c, Inline::Shaped(_))) {
        return cells;
    }
    let mut out = Vec::with_capacity(cells.len());
    for c in cells {
        match c {
            Inline::Shaped(s) => {
                for (k, ch) in s.text.chars().enumerate() {
                    let mark = k > 0 && crate::text::is_mark(ch) && !crate::text::is_spacing(ch);
                    out.push(if mark {
                        Inline::Mark(ch, s.look)
                    } else {
                        Inline::Ch(ch, s.look)
                    });
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// Put one printed line, in the order it was written, into the order it
/// prints, in a paragraph of direction `base`: UAX #9 rules L1 and L2, a
/// mark staying on its letter. Brackets and the like in right-to-left runs
/// are mirrored (`(` prints as `)`), except in shaped words, whose font
/// has done it. A leader's characters ([`rep`]) stay leaders, in place.
pub fn reorder(cells: &mut Vec<Inline>, base: Level) {
    if cells.is_empty() {
        return;
    }
    // Groups: a cell and the marks on it, which move together.
    let mut groups: Vec<Vec<Inline>> = Vec::new();
    for c in cells.drain(..) {
        match groups.last_mut() {
            Some(g) if matches!(c, Inline::Mark(..)) => g.push(c),
            _ => groups.push(vec![c]),
        }
    }
    let text: String = groups
        .iter()
        .map(|g| rep(&g[0]))
        .map(|c| {
            if matches!(bidi_class(c), BidiClass::B) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let info = ParagraphBidiInfo::new(&text, Some(base));
    let lv = info.reordered_levels_per_char(0..text.len());
    let order = ParagraphBidiInfo::reorder_visual(&lv);
    let mut groups: Vec<Option<Vec<Inline>>> = groups.into_iter().map(Some).collect();
    for i in order {
        let mut g = groups[i].take().expect("a permutation");
        if lv[i].is_rtl() {
            for c in &mut g {
                if let Inline::Ch(ch, _) = c {
                    if let Some(m) = unicode_bidi_mirroring::get_mirrored(*ch) {
                        *ch = m;
                    }
                }
            }
        }
        cells.extend(g);
    }
}

/// A printed line's cells (in the order they print) in the order they were
/// written, near enough, as [`logical`] does for its text: `None` if
/// nothing in it is right to left, so the orders are the same.
pub fn written(cells: &[Inline], rtl: bool) -> Option<Vec<Inline>> {
    let any = cells.iter().any(|c| match c {
        Inline::Ch(ch, _) => is_rtl(*ch),
        Inline::Shaped(s) => s.text.chars().any(is_rtl),
        _ => false,
    });
    if !rtl && !any {
        return None;
    }
    let mut cells = cells.to_vec();
    reorder(&mut cells, if rtl { Level::rtl() } else { Level::ltr() });
    Some(cells)
}

/// The text of a printed line (in the order it prints) in the order it was
/// written, near enough for `chit explain`: reordering a line twice gives it
/// back, for all but the most tangled. A run of three or more of the same
/// sign (`.....`) is taken for a leader, which separates what's either side
/// as it did when the line was put in order.
pub fn logical(s: &str, rtl: bool) -> String {
    if !rtl && !s.chars().any(is_rtl) {
        return s.to_owned();
    }
    // A letter and its marks move together.
    let units: Vec<&str> = crate::text::clusters(s).collect();
    let sign = |i: usize| {
        units
            .get(i)
            .filter(|u| {
                u.chars().count() == 1
                    && u.chars()
                        .all(|c| !c.is_alphanumeric() && !c.is_whitespace())
            })
            .copied()
    };
    let leader: Vec<bool> = (0..units.len())
        .map(|i| {
            (i.saturating_sub(2)..=i)
                .any(|k| sign(k).is_some() && (k..k + 3).all(|j| sign(j) == sign(k)))
        })
        .collect();
    let text: String = units
        .iter()
        .zip(&leader)
        .map(|(u, &l)| {
            if l {
                '\t'
            } else {
                u.chars().next().unwrap_or(' ')
            }
        })
        .map(|c| {
            if matches!(bidi_class(c), BidiClass::B) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let info = ParagraphBidiInfo::new(&text, Some(if rtl { Level::rtl() } else { Level::ltr() }));
    let lv = info.reordered_levels_per_char(0..text.len());
    ParagraphBidiInfo::reorder_visual(&lv)
        .into_iter()
        .map(|i| {
            let mut chars = units[i].chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if lv[i].is_rtl() && !leader[i] => {
                    unicode_bidi_mirroring::get_mirrored(c)
                        .unwrap_or(c)
                        .to_string()
                }
                _ => units[i].to_owned(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tab is a leader's dot, as on a line before it's put in order.
    fn cells(s: &str) -> Vec<Inline> {
        s.chars()
            .map(|c| match c {
                '\t' => Inline::Leader(
                    '.',
                    Look::plain(),
                    crate::diag::Span::default(),
                    crate::layout::Pattern::single(),
                ),
                c if crate::text::is_mark(c) => Inline::Mark(c, Look::plain()),
                c => Inline::Ch(c, Look::plain()),
            })
            .collect()
    }

    fn visual(s: &str) -> String {
        let mut c = cells(s);
        let base = direction(&c, Dir::Auto).unwrap_or(Level::ltr());
        reorder(&mut c, base);
        c.iter().map(shown).collect()
    }

    /// The character a cell prints: a leader's own, not the tab it's taken
    /// for while the line is put in order.
    fn shown(c: &Inline) -> char {
        match c {
            Inline::Leader(ch, ..) => *ch,
            c => rep(c),
        }
    }

    #[test]
    fn left_to_right_is_left_alone() {
        assert_eq!(direction(&cells("Total 12.50"), Dir::Auto), None);
        assert_eq!(direction(&cells("寿司 ¥1200"), Dir::Auto), None);
    }

    #[test]
    fn paragraph_direction_from_first_letter() {
        assert!(direction(&cells("שלום world"), Dir::Auto).unwrap().is_rtl());
        assert!(direction(&cells("12 שלום"), Dir::Auto).unwrap().is_rtl());
        assert!(direction(&cells("hello שלום"), Dir::Auto).unwrap().is_ltr());
    }

    /// `s` in the order it prints under `dir`, without its direction marks.
    fn visual_in(s: &str, dir: Dir) -> String {
        let mut c = cells(s);
        if let Some(base) = direction(&c, dir) {
            reorder(&mut c, base);
        }
        c.iter()
            .map(shown)
            .filter(|&ch| !crate::text::is_direction_mark(ch))
            .collect()
    }

    #[test]
    fn isolated_text_decides_only_when_nothing_else_does() {
        assert!(direction(&cells("\u{2068}שלום\u{2069}"), Dir::Auto)
            .unwrap()
            .is_rtl());
        assert!(direction(&cells("\u{2068}שלום\u{2069} paid"), Dir::Auto)
            .unwrap()
            .is_ltr());
        assert!(text_direction("\u{2068}שלום\u{2069} 12").unwrap().is_rtl());
    }

    #[test]
    fn marks_carry_to_the_lines_they_wrap_onto() {
        let a = cells("x \u{2068}AB \u{202E}cd");
        let b = cells("ef\u{2069} 12");
        let c = cells("34");
        let open = carried(&[&a, &b, &c]);
        // The FSI was an LRI (its first letter is `A`); the PDI closes both.
        assert_eq!(open, [vec![], vec!['\u{2066}', '\u{202E}'], vec![]]);
    }

    #[test]
    fn paragraph_direction_as_set() {
        // `rtl` puts even an English line in order, starting at the right.
        assert!(direction(&cells("Total 12.50"), Dir::Rtl).unwrap().is_rtl());
        assert_eq!(visual_in("Total 12.50", Dir::Rtl), "Total 12.50");
        assert_eq!(visual_in("Total שלום", Dir::Rtl), "םולש Total");
        // A leader's sides are mirrored: the part written first at the right.
        assert_eq!(visual_in("Total\t\t\t12.50", Dir::Rtl), "12.50...Total");
        assert_eq!(visual_in("שוקו\t\t\t12", Dir::Auto), "12...וקוש");
        // `ltr` keeps the written order of the parts; a line with no
        // right-to-left letters isn't touched.
        assert!(direction(&cells("שלום world"), Dir::Ltr).unwrap().is_ltr());
        assert_eq!(direction(&cells("Total"), Dir::Ltr), None);
        assert_eq!(visual_in("שוקו\t\t\t12", Dir::Ltr), "וקוש...12");
    }

    #[test]
    fn direction_marks() {
        // An RLM first makes the paragraph right to left.
        assert!(direction(&cells("\u{200F}Total 12"), Dir::Auto)
            .unwrap()
            .is_rtl());
        // An RLM after a full stop keeps it with the Hebrew before it.
        assert_eq!(visual_in("Say שלום!", Dir::Auto), "Say םולש!");
        assert_eq!(visual_in("Say שלום!\u{200F}", Dir::Auto), "Say !םולש");
        // An isolate keeps English and a number together in a Hebrew line.
        assert_eq!(
            visual_in("קוד \u{2066}AB 12\u{2069} כאן", Dir::Auto),
            "ןאכ AB 12 דוק"
        );
        // An isolate's letters don't set the paragraph's direction.
        assert!(direction(&cells("\u{2067}שלום\u{2069} world"), Dir::Auto)
            .unwrap()
            .is_ltr());
    }

    #[test]
    fn visual_order() {
        // Hebrew alone reads right to left.
        assert_eq!(visual("שלום"), "םולש");
        // Numbers stay left to right inside it, and lead to the left.
        assert_eq!(visual("מחיר 12.50"), "12.50 ריחמ");
        // A price after a leader in an Arabic line ends up on the left.
        assert_eq!(visual("قهوة.....4.00"), "4.00.....ةوهق");
        // Hebrew inside English: only the Hebrew word turns.
        assert_eq!(visual("Pay שלום now"), "Pay םולש now");
        // English inside Hebrew keeps its own order, in its place.
        assert_eq!(visual("קפה Latte גדול"), "לודג Latte הפק");
        // Brackets in right-to-left text are mirrored, so they still enclose.
        assert_eq!(visual("קפה (גדול)"), "(לודג) הפק");
        // A point stays on its letter.
        assert_eq!(visual("מִי"), "ימִ");
    }

    #[test]
    fn logical_undoes_visual() {
        for s in ["שלום", "מחיר 12.50", "Pay שלום now", "קפה (גדול)", "מִי"] {
            let rtl = direction(&cells(s), Dir::Auto).unwrap().is_rtl();
            assert_eq!(logical(&visual(s), rtl), s);
        }
        // A leader's sides, whichever way the line runs.
        for (s, dir) in [
            ("Total\t\t\t12.50", Dir::Rtl),
            ("שוקו\t\t\t12", Dir::Ltr),
            ("שוקו\t\t\t12", Dir::Auto),
        ] {
            let written = s.replace('\t', ".");
            assert_eq!(
                logical(
                    &visual_in(s, dir),
                    direction(&cells(s), dir).unwrap().is_rtl()
                ),
                written,
                "{dir:?}"
            );
        }
    }
}
