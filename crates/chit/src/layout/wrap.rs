//! Line breaking on its own cells: where a line may break, words and
//! hyphenation, justifying and ellipsis.

use crate::modes::Align;

use super::cells::{cells_width, CellFont, Inline, Look, PicKind};
use super::Hyph;

/// How many cells `cells` would be with no word shaped: one each, but a
/// shaped cluster one for each of its characters, as it was made of
/// ([`crate::writing::unshape`]). Shaping a line doesn't change it, so a
/// place in a line is the same before and after.
pub(super) fn units(cells: &[Inline]) -> usize {
    cells
        .iter()
        .map(|c| match c {
            Inline::Shaped(s) => s.text.chars().count(),
            _ => 1,
        })
        .sum()
}

/// How far in something sits with `free` dots to spare.
/// A space between two characters drawn from the same outline font, in
/// text whose own font is another, takes that font's space: Hebrew, Arabic
/// or Thai words are set as their font sets them. A space next to text in
/// the current font keeps that font's width, so `mono` columns don't move.
pub(super) fn font_spaces(mut cells: Vec<Inline>) -> Vec<Inline> {
    let face = |c: &Inline| match c {
        Inline::Ch(ch, l) | Inline::Mark(ch, l) if *ch != ' ' => match l.font {
            CellFont::Outline(id) => Some(id),
            _ => None,
        },
        Inline::Shaped(s) => Some(s.face()),
        _ => None,
    };
    let mut i = 1;
    while i < cells.len() {
        if !cells[i].is_space() {
            i += 1;
            continue;
        }
        let j = (i..cells.len())
            .find(|&j| !cells[j].is_space())
            .unwrap_or(cells.len());
        // The characters either side that print: a direction mark between
        // (a parameter's isolate) takes no part.
        let before = cells[..i].iter().rev().find(|c| !c.is_invisible());
        let after = cells[j..].iter().find(|c| !c.is_invisible());
        if let (Some(a), Some(b)) = (before.and_then(face), after.and_then(face)) {
            if a == b && crate::outline::face(a).has_space() {
                for c in &mut cells[i..j] {
                    if let Inline::Ch(_, l) = c {
                        if l.font != CellFont::Outline(a) {
                            let fine = if matches!(l.font, CellFont::Outline(_)) {
                                l.fine
                            } else {
                                crate::modes::hundredths(l.size)
                            };
                            *l = Look {
                                font: CellFont::Outline(a),
                                fine,
                                ..*l
                            };
                        }
                    }
                }
            }
        }
        i = j;
    }
    cells
}

pub(super) fn offset(align: Align, free: usize) -> usize {
    match align {
        Align::Left | Align::Justify => 0,
        Align::Center => free / 2,
        Align::Right => free,
    }
}

/// May a line break between `before` and `after`? Not inside a grapheme
/// cluster, nor either side of a word joiner.
pub(super) fn may_break(before: &Inline, after: &Inline) -> bool {
    let wj = |c: &Inline| matches!(c, Inline::Ch(crate::text::WORD_JOINER, _));
    !after.joins_previous() && !wj(before) && !wj(after)
}

/// Where a line may start among `cells`: `out[i]` is true if a line may
/// break before cell `i` (`out` has one more entry than `cells`, and the
/// first and last are false). The places are UAX #14's
/// ([`crate::text::line_breaks`]), read across tags and looks as the text
/// was written, and never inside a grapheme cluster or next to a word
/// joiner. An emoji picture breaks as the emoji would; other pictures,
/// gaps and fields as a letter would, staying with the word they touch.
fn break_opportunities(cells: &[Inline]) -> Vec<bool> {
    let mut s = String::new();
    let mut starts = Vec::with_capacity(cells.len());
    for c in cells {
        starts.push(s.len());
        match c {
            Inline::Ch(ch, _) | Inline::Mark(ch, _) => s.push(*ch),
            Inline::Shaped(sh) => s.push_str(&sh.text),
            Inline::Pic(_, _, PicKind::Emoji(_)) => s.push('\u{1F642}'),
            _ => s.push('A'),
        }
    }
    let mut out = vec![false; cells.len() + 1];
    for b in crate::text::line_breaks(&s) {
        let i = starts.partition_point(|&x| x < b);
        if i > 0 && i < cells.len() && starts[i] == b && may_break(&cells[i - 1], &cells[i]) {
            out[i] = true;
        }
    }
    out
}

/// The widest stretch of `cells` a line can't break inside, without the
/// spaces it ends with: the narrowest they go without breaking a word.
pub(super) fn longest_unbreakable(cells: &[Inline]) -> usize {
    let opp = break_opportunities(cells);
    let mut best = 0;
    let mut from = 0;
    for i in 1..=cells.len() {
        if i == cells.len() || opp[i] {
            let mut seg = &cells[from..i];
            while let [rest @ .., last] = seg {
                if !last.is_space() {
                    break;
                }
                seg = rest;
            }
            best = best.max(cells_width(seg));
            from = i;
        }
    }
    best
}

/// Break into lines no wider than `w`, at the last place a line may break
/// that fits ([`break_opportunities`]): after spaces, and wherever UAX #14
/// allows, as between Chinese characters or Thai words. Only a stretch
/// longer than the line with no such place breaks by character, and never
/// inside a grapheme cluster or next to a word joiner if it can help it.
/// The spaces at a break go: a line doesn't end with them and its
/// continuation doesn't start with them.
pub fn break_cells(cells: Vec<Inline>, w: usize) -> Vec<Vec<Inline>> {
    let opp = break_opportunities(&cells);
    let n = cells.len();
    let mut out: Vec<Vec<Inline>> = Vec::new();
    let mut line: Vec<Inline> = Vec::new();
    // Where `line` starts in `cells`.
    let mut start = 0;
    let mut cur = 0;
    let trim_end = |l: &mut Vec<Inline>| {
        while l.last().is_some_and(Inline::is_space) {
            l.pop();
        }
    };
    for k in 0..n {
        let c = cells[k].clone();
        let cw = c.width();
        if cur + cw > w && !line.is_empty() && !c.joins_previous() {
            if c.is_space() {
                // Break here if a line may start after these spaces, which
                // are dropped below. If not (a space before `!` in French,
                // after an opening quote), the space hangs past the edge
                // until what follows it breaks the line.
                let end = (k..n).find(|&j| !cells[j].is_space()).unwrap_or(n);
                if end == n || opp[end] {
                    trim_end(&mut line);
                    out.push(std::mem::take(&mut line));
                    cur = 0;
                }
            } else {
                // The last place a line may break, after something printed
                // (not an indent).
                let at = line
                    .iter()
                    .position(|x| !x.is_space())
                    .and_then(|f| (start + f + 1..=k).rev().find(|&j| opp[j]));
                if let Some(j) = at {
                    let tail = line.split_off(j - start);
                    trim_end(&mut line);
                    out.push(std::mem::replace(&mut line, tail));
                    start = j;
                    cur = cells_width(&line);
                }
                // A word as long as the line (or a wide character after a
                // narrow word) breaks by character: at the last place it
                // may that leaves room for `c`, else right here.
                if cur + cw > w && !line.is_empty() {
                    let next = |j: usize| line.get(j).unwrap_or(&c);
                    let j = (1..=line.len())
                        .rev()
                        .take_while(|&j| cells_width(&line[j..]) + cw <= w)
                        .find(|&j| may_break(&line[j - 1], next(j)))
                        .unwrap_or(line.len());
                    let tail = line.split_off(j);
                    out.push(std::mem::replace(&mut line, tail));
                    start += j;
                    cur = cells_width(&line);
                }
            }
        }
        if line.is_empty() {
            if !out.is_empty() && c.is_space() {
                continue;
            }
            start = k;
        }
        cur += cw;
        line.push(c);
    }
    if !line.is_empty() || out.is_empty() {
        out.push(line);
    }
    out
}

pub(super) fn take_width(cells: Vec<Inline>, w: usize) -> Vec<Inline> {
    let mut cur = 0;
    cells
        .into_iter()
        .take_while(|c| {
            cur += c.width();
            cur <= w
        })
        .collect()
}

/// Cut short and end with `...` (native) or `…` (if the line is raster
/// anyway).
pub(super) fn ellipsize(cells: Vec<Inline>, w: usize) -> Vec<Inline> {
    let look = cells
        .iter()
        .rev()
        .find_map(|c| {
            if let Inline::Ch(_, l) = c {
                Some(*l)
            } else {
                None
            }
        })
        .unwrap_or_else(Look::plain);
    let raster = !look.font.native();
    let dots: Vec<Inline> = if raster {
        vec![Inline::Ch('…', look)]
    } else {
        vec![Inline::Ch('.', look); 3]
    };
    let mut kept = take_width(cells, w.saturating_sub(cells_width(&dots)));
    while kept.last().is_some_and(Inline::is_space) {
        kept.pop();
    }
    kept.extend(dots);
    kept
}

/// Greedy word wrap. Words are what spaces separate, where a line may
/// break after the spaces. A word that doesn't fit on the line may break
/// where UAX #14 allows inside it (between Thai words, Chinese characters,
/// at a dash or after a slash), at a soft hyphen, or (with `hyphenate` on) at
/// a pattern point or after a hyphen, if enough of it fits to be worth it
/// ([`crate::hyphen::MIN_FRAGMENT`] letters): the last of these that fits.
/// Words longer than the line that can't break any of those ways break by
/// character; those words are returned too, so the writer can be told.
pub fn wrap_words(
    cells: Vec<Inline>,
    w: usize,
    hyph: Hyph,
) -> (Vec<Vec<Inline>>, Vec<(String, usize)>) {
    let words = split_words(cells);
    let first_look = words
        .first()
        .and_then(|(_, w, _, _)| w.first())
        .and_then(|c| {
            if let Inline::Ch(_, l) = c {
                Some(*l)
            } else {
                None
            }
        })
        .unwrap_or_else(Look::plain);
    let strip =
        |v: Vec<Inline>| -> Vec<Inline> { v.into_iter().filter(|c| !c.is_soft()).collect() };
    let mut lines: Vec<Vec<Inline>> = Vec::new();
    let mut line: Vec<Inline> = Vec::new();
    let mut lw = 0;
    let mut broken = Vec::new();
    for (space, word, inside, mut word_at) in words {
        let space = space.unwrap_or(Inline::Ch(' ', first_look));
        let sw = cells_width(std::slice::from_ref(&space));
        let mut breaks = break_points(&word, &inside, hyph);
        let mut word = word;
        loop {
            let ww = cells_width(&word);
            let gap = if line.is_empty() { 0 } else { sw };
            if lw + gap + ww <= w {
                if gap > 0 {
                    line.push(space.clone());
                }
                lw += gap + ww;
                line.extend(strip(word));
                break;
            }
            // Break the word, with as much as fits on this line.
            if let Some(&(at, how)) = breaks
                .iter()
                .rev()
                .find(|&&(i, how)| lw + gap + head(&word[..i], how).1 <= w)
            {
                word_at += units(&word[..at]);
                let tail = word.split_off(at);
                if gap > 0 {
                    line.push(space.clone());
                }
                line.extend(head(&word, how).0);
                lines.push(std::mem::take(&mut line));
                lw = 0;
                breaks = breaks
                    .into_iter()
                    .filter(|&(b, _)| b > at)
                    .map(|(b, how)| (b - at, how))
                    .collect();
                word = tail;
                continue;
            }
            if !line.is_empty() {
                // Try again on a line of its own.
                lines.push(std::mem::take(&mut line));
                lw = 0;
                continue;
            }
            let word = strip(word);
            broken.push((printed_text(&word), word_at));
            let mut parts = break_cells(word, w);
            let last = parts.pop().unwrap_or_default();
            lines.extend(parts);
            lw = cells_width(&last);
            line = last;
            break;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    (lines, broken)
}

/// A word to wrap: the space written before it, which keeps its own look
/// (after `{italic}Word{/italic} plain`, the space is plain), its cells,
/// where UAX #14 lets a line break inside it, and the unit ([`units`]) it
/// starts at.
type WrapWord = (Option<Inline>, Vec<Inline>, Vec<usize>, usize);

/// Split a line's cells into the words [`wrap_words`] wraps.
fn split_words(cells: Vec<Inline>) -> Vec<WrapWord> {
    let opp = break_opportunities(&cells);
    // Where each cell starts, in units from the line's start.
    let mut first = Vec::with_capacity(cells.len());
    let mut u = 0;
    for c in &cells {
        first.push(u);
        u += units(std::slice::from_ref(c));
    }
    let mut words: Vec<WrapWord> = Vec::new();
    let mut cur = Vec::new();
    let mut cur_at = 0;
    let mut inside = Vec::new();
    let mut sep: Option<Inline> = None;
    let mut pending: Option<Inline> = None;
    for (k, c) in cells.into_iter().enumerate() {
        if c.is_space() {
            pending.get_or_insert(c);
            continue;
        }
        if let Some(sp) = pending.take() {
            if cur.is_empty() || opp[k] {
                if !cur.is_empty() {
                    words.push((
                        sep.take(),
                        std::mem::take(&mut cur),
                        std::mem::take(&mut inside),
                        cur_at,
                    ));
                }
                sep = Some(sp);
            } else {
                // A space a line may not break after (before `!` in
                // French, after an opening quote) stays in the word.
                cur.push(sp);
            }
        } else if opp[k] && !cur.is_empty() {
            inside.push(cur.len());
        }
        if cur.is_empty() {
            cur_at = first[k];
        }
        cur.push(c);
    }
    if !cur.is_empty() {
        words.push((sep, cur, inside, cur_at));
    }
    words
}

/// The text of cells that print, to name a word in a warning.
fn printed_text(cells: &[Inline]) -> String {
    cells
        .iter()
        .filter(|c| !c.is_invisible())
        .map(|c| match c {
            Inline::Ch(ch, _) | Inline::Mark(ch, _) => ch.to_string(),
            Inline::Shaped(s) => s.text.clone(),
            _ => String::new(),
        })
        .collect()
}

/// How a word breaks at a place: as it is, or hyphenated.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum BreakAs {
    /// Where UAX #14 allows (a zero-width space is one): nothing is added.
    Plain,
    /// At a soft hyphen, a pattern point or after a hyphen: the head ends
    /// with `-`.
    Hyphen,
}

/// Where a word may break, as cell indices (the head is `word[..i]`), and
/// how. `inside` are UAX #14's places ([`break_opportunities`]), which
/// always count. So do soft hyphens. With `hyphenate` on, so do the places
/// just after a hyphen, and pattern points in each run of letters, unless
/// the word has soft hyphens of its own (the writer has said where it
/// breaks). Never inside a grapheme cluster or next to a word joiner.
fn break_points(word: &[Inline], inside: &[usize], hyph: Hyph) -> Vec<(usize, BreakAs)> {
    let ch = |i: usize| {
        if let Inline::Ch(c, _) = word[i] {
            Some(c)
        } else {
            None
        }
    };
    let is_letter = |i: usize| ch(i).is_some_and(char::is_alphabetic);
    // A break needs something printable after it.
    let rest_prints = |i: usize| word[i..].iter().any(|c| !c.is_invisible());
    let soft: Vec<usize> = (1..word.len())
        .filter(|&i| word[i].is_soft() && rest_prints(i))
        .collect();
    let mut out: Vec<usize> = Vec::new();
    if soft.is_empty() && hyph.on {
        let min = crate::hyphen::MIN_FRAGMENT;
        // After a hyphen, with enough letters either side.
        for i in 1..word.len() {
            if ch(i) == Some('-')
                && i >= min
                && (i + 1..word.len()).filter(|&j| is_letter(j)).count() >= min
            {
                out.push(i + 1);
            }
        }
        if let Some(dict) = hyph.dict {
            let mut i = 0;
            while i < word.len() {
                if !is_letter(i) {
                    i += 1;
                    continue;
                }
                let start = i;
                while i < word.len() && is_letter(i) {
                    i += 1;
                }
                let run: String = (start..i).filter_map(ch).collect();
                out.extend(
                    crate::hyphen::breaks(dict, &run)
                        .into_iter()
                        .map(|b| start + b),
                );
            }
        }
    }
    out.extend(soft);
    // UAX #14 breaks after a soft hyphen; chit breaks before it, to print
    // it as `-`.
    let plain = inside
        .iter()
        .copied()
        .filter(|&i| rest_prints(i) && !word[i - 1].is_soft());
    let mut all: Vec<(usize, BreakAs)> = plain
        .map(|i| (i, BreakAs::Plain))
        .chain(out.into_iter().map(|i| (i, BreakAs::Hyphen)))
        .collect();
    all.retain(|&(i, _)| i > 0 && i < word.len() && may_break(&word[i - 1], &word[i]));
    // Plain first, so it's the one kept where both break.
    all.sort_unstable_by_key(|&(i, how)| (i, how == BreakAs::Hyphen));
    all.dedup_by_key(|&mut (i, _)| i);
    all
}

/// The head of a broken word as printed, and its width: soft hyphens
/// dropped and, if it's hyphenated, a `-` added (unless it already ends
/// with one).
fn head(head: &[Inline], how: BreakAs) -> (Vec<Inline>, usize) {
    let mut v: Vec<Inline> = head.iter().filter(|c| !c.is_soft()).cloned().collect();
    if how == BreakAs::Hyphen {
        let last = v.iter().rev().find_map(|c| {
            if let Inline::Ch(ch, l) = c {
                Some((*ch, *l))
            } else {
                None
            }
        });
        match last {
            Some(('-', _)) => {}
            Some((_, look)) => v.push(Inline::Ch('-', look)),
            None => v.push(Inline::Ch('-', Look::plain())),
        }
    }
    let w = cells_width(&v);
    (v, w)
}

/// Spread extra width over the spaces of a wrapped line.
pub(super) fn justify(line: Vec<Inline>, w: usize) -> Vec<Inline> {
    let spaces: Vec<usize> = line
        .iter()
        .enumerate()
        .filter(|(_, c)| c.is_space())
        .map(|(i, _)| i)
        .collect();
    if spaces.is_empty() {
        return line;
    }
    // Each space in turn takes another of itself while it fits: spaces
    // can differ in width (a Hebrew font's, `mono`'s).
    let mut free = w.saturating_sub(cells_width(&line));
    let mut add = vec![0; spaces.len()];
    loop {
        let mut added = false;
        for (k, &s) in spaces.iter().enumerate() {
            let sw = line[s].width().max(1);
            if sw <= free {
                add[k] += 1;
                free -= sw;
                added = true;
            }
        }
        if !added {
            break;
        }
    }
    let mut out = Vec::new();
    for (i, c) in line.into_iter().enumerate() {
        let n = spaces.iter().position(|&s| s == i).map_or(0, |k| add[k]);
        out.push(c.clone());
        for _ in 0..n {
            out.push(c.clone());
        }
    }
    out
}
