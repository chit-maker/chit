//! A line of text as the printer's own characters: the runs to send, or
//! why the line has to be drawn.

use super::why::{self, Reason};
use super::{lacks, prints, Band, Defined, Run, DEFINED_BASE, MAX_DEFINED};
use crate::codepage::CodePages;
use crate::layout::{CellFont, Inline, Look, PicKind, TextLine};
use crate::modes::Align;
use crate::settings::Printer;

/// How many Font A (12-dot) and Font B (9-dot) spaces make `n` dots,
/// using as few Font B ones as can be.
fn spaces(n: usize) -> Option<(usize, usize)> {
    (0..4)
        .find(|b| n >= 9 * b && (n - 9 * b).is_multiple_of(12))
        .map(|b| ((n - 9 * b) / 12, b))
}

/// One character of a native line, with the look it prints in: a [`Run`]
/// with no text yet. They're grouped into runs once the line is whole.
type Unit = (char, Run);

fn unit(c: char, look: &Look) -> Unit {
    (
        c,
        Run {
            text: String::new(),
            page: 0,
            bold: look.bold,
            underline: look.underline,
            inverse: look.inverse,
            font_b: look.font == CellFont::B,
            size: look.size,
            defined: false,
            kanji: matches!(look.font, CellFont::Kanji(..)),
            to: 0,
        },
    )
}

/// The band that prints `l` natively, its lines `pitch` dots apart, or why
/// it can't be: the reason `chit explain` gives for drawing it. Icons it
/// prints as characters are added to `defined`.
pub(super) fn native_line(
    l: &TextLine,
    pitch: usize,
    p: &Printer,
    defined: &mut Defined,
) -> Result<Band, Reason> {
    // A move to a dot is sent in a left-aligned line: a centred or
    // right-aligned one with a move is sent with its place before it.
    let padded;
    let mut l = l;
    let (mut units, mut cells) = native_units(l, p, defined.on)?;
    if matches!(l.align, Align::Center | Align::Right) && units.iter().any(|u| u.1.to > 0) {
        padded = TextLine {
            cells: l.padded(),
            align: Align::Left,
            ..l.clone()
        };
        l = &padded;
        (units, cells) = native_units(l, p, defined.on)?;
    }
    if !cells.is_empty() {
        let want: Vec<_> = cells.iter().map(|c| c.1).collect();
        let Some(ix) = defined.take(&want) else {
            return Err(Reason::new(
                why::ICON,
                format!("icon: more than the {MAX_DEFINED} characters a printer can define"),
            ));
        };
        for ((u, _), i) in cells.iter().zip(ix) {
            units[*u].0 = char::from_u32(DEFINED_BASE + i as u32).unwrap();
        }
    }
    trim_spare_spaces(&mut units, l.align);
    bold_through_spaces(&mut units);
    let mut runs: Vec<Run> = Vec::new();
    for (b, look) in units {
        match runs.last_mut() {
            // A move is a run of its own.
            _ if look.to > 0 => runs.push(Run {
                text: String::new(),
                ..look
            }),
            Some(r) if r.same_look(&look) => r.text.push(b),
            _ => runs.push(Run {
                text: b.to_string(),
                ..look
            }),
        }
    }
    Ok(Band::Native {
        align: l.align,
        runs,
        pitch,
    })
}

/// The icons' cells a line needs defined, each with the unit that prints it.
type IconCells = Vec<(usize, crate::features::icon::Cell)>;

/// A line as the characters the printer would print, one at a time, or why
/// it can't print it. `icons`: the printer can define characters, so an
/// icon can be some.
fn native_units(l: &TextLine, p: &Printer, icons: bool) -> Result<(Vec<Unit>, IconCells), Reason> {
    let mut units: Vec<Unit> = Vec::new();
    let plain = Look::plain();
    let mut cells: IconCells = Vec::new();
    // Gaps side by side are one gap: spaces fill it more easily.
    let mut merged: Vec<Inline> = Vec::with_capacity(l.cells.len());
    for c in &l.cells {
        match (merged.last_mut(), c) {
            (Some(Inline::Gap(a)), Inline::Gap(b)) => *a += b,
            _ => merged.push(c.clone()),
        }
    }
    let mut gap = None;
    // Where each cell starts, from the start of the line.
    let mut x = 0;
    for c in &merged {
        let at = x;
        x += c.width();
        match c {
            // Prints nothing: it only steered the line breaks.
            c if c.is_invisible() => {}
            Inline::Mark(ch, _) => {
                return Err(Reason::new(
                    why::COMBINING_MARK,
                    format!("a mark (U+{:04X}) drawn over its letter", *ch as u32),
                ))
            }
            Inline::Shaped(s) => {
                // A fallback font's word: the letter the printer lacks is why.
                let lacked = s
                    .look
                    .fallback
                    .then(|| s.text.chars().find(|&c| !prints(c, p)))
                    .flatten();
                return Err(match lacked {
                    Some(ch) => lacks(ch, p),
                    None => Reason::new(
                        why::OUTLINE_FONT,
                        format!(
                            "font {} is an outline font",
                            crate::outline::face(s.face()).name
                        ),
                    ),
                });
            }
            Inline::Ch(ch, look) | Inline::Leader(ch, look, ..) => {
                native_char(*ch, look, l, p)?;
                units.push(unit(*ch, look));
            }
            Inline::Pic(bmp, look, PicKind::Icon) if icons => {
                if raised(look, l) {
                    return Err(Reason::new(
                        why::RAISED,
                        "icon raised off the baseline (vpos)",
                    ));
                }
                // As drawn in a raster line: no bold, underline or inverse band.
                let icon = Look {
                    bold: false,
                    underline: 0,
                    inverse: false,
                    ..*look
                };
                for cell in crate::features::icon::cells(bmp, look)? {
                    match cell {
                        Some(cell) => {
                            cells.push((units.len(), cell));
                            units.push((
                                ' ',
                                Run {
                                    defined: true,
                                    ..unit(' ', &icon).1
                                },
                            ));
                        }
                        None => units.push(unit(' ', &icon)),
                    }
                }
            }
            Inline::Pic(_, _, PicKind::Icon) => {
                return Err(Reason::new(
                    why::NO_DEFINED_CHARACTERS,
                    "icon: the printer lacks ESC &",
                ))
            }
            Inline::Pic(_, _, PicKind::Emoji(e)) => {
                return Err(Reason::new(
                    why::EMOJI,
                    format!("emoji `{e}` is always drawn"),
                ))
            }
            Inline::Pic(_, _, PicKind::Drawn(what)) => return Err(Reason::new(why::DRAWN, *what)),
            Inline::Field { .. } => return Err(Reason::new(why::FIELD, "a field is a drawn box")),
            Inline::Gap(n) => {
                // Font A spaces are 12 dots and Font B's 9, so a gap off the
                // 12-dot grid (small text in a box) is made of some of each,
                // and one they can't make is a move to its end. Without the
                // move, it's said only if nothing else stops the line: a
                // letter that has to be drawn says more about why it is.
                let Some((a, b)) = spaces(*n) else {
                    if p.moves_to_dot() {
                        units.push((
                            ' ',
                            Run {
                                to: at + n,
                                ..unit(' ', &plain).1
                            },
                        ));
                    } else {
                        gap.get_or_insert(Reason::new(why::GAP, format!("a gap of {n} dots that spaces can't make (Font A spaces are 12 dots, Font B's 9) and the printer lacks ESC $")));
                    }
                    continue;
                };
                let small = Look {
                    font: CellFont::B,
                    ..plain
                };
                units.extend(std::iter::repeat_n(unit(' ', &small), b));
                units.extend(std::iter::repeat_n(unit(' ', &plain), a));
            }
        }
    }
    match gap {
        Some(gap) => Err(gap),
        None => Ok((units, cells)),
    }
}

/// Is a cell with this look raised off the line's baseline: `vpos` set,
/// and smaller than the line's tallest text?
fn raised(look: &Look, l: &TextLine) -> bool {
    look.vpos != crate::modes::VAlign::Bottom
        && look.drawn_size().1 < l.cells.iter().map(Inline::size_h).max().unwrap_or(100)
}

/// Can the printer print `ch` of the line `l` as written, in its `look`?
/// If not, why.
fn native_char(ch: char, look: &Look, l: &TextLine, p: &Printer) -> Result<(), Reason> {
    if look.force_raster {
        return Err(Reason::new(why::RASTER_ALWAYS, "raster=always"));
    }
    if raised(look, l) {
        return Err(Reason::new(
            why::RAISED,
            "text raised off the baseline (vpos)",
        ));
    }
    // Drawn in a fallback font because the printer lacks it:
    // the lack is why, not the font it's drawn in.
    if look.fallback && !prints(ch, p) {
        return Err(lacks(ch, p));
    }
    if !look.font.native() {
        return Err(match look.font {
            CellFont::Spleen12 => Reason::new(why::RASTER_FONT, "font spleen is raster"),
            CellFont::Outline(id) => Reason::new(
                why::OUTLINE_FONT,
                format!("font {} is an outline font", crate::outline::face(id).name),
            ),
            _ => Reason::new(why::SHRUNK, "shrunk below the printer's fonts"),
        });
    }
    if look.italic {
        return Err(Reason::new(why::ITALIC, "italic"));
    }
    if look.strike {
        return Err(Reason::new(why::STRIKE, "strike"));
    }
    if !p.codepages.has(ch) && !matches!(look.font, CellFont::Kanji(..)) {
        return Err(lacks(ch, p));
    }
    Ok(())
}

/// A space that shows nothing: no underline or inverse to draw.
fn blank(u: &Unit) -> bool {
    u.0 == ' ' && u.1.underline == 0 && !u.1.inverse && !u.1.defined
}

/// Trailing blank spaces print nothing, so they aren't sent. A centred
/// line keeps its place if as many go from the front as from the back.
/// A tall space stays: it makes the line tall.
fn trim_spare_spaces(units: &mut Vec<Unit>, align: Align) {
    let spare = |u: &Unit| blank(u) && u.1.size.1 == 1;
    let lead = units.iter().take_while(|u| spare(u)).count();
    let trail = units
        .iter()
        .rev()
        .take_while(|u| spare(u))
        .count()
        .min(units.len() - lead);
    let whole = |u: &Unit| !u.1.font_b && u.1.size == (1, 1) && u.1.to == 0;
    match align {
        Align::Left | Align::Justify => units.truncate(units.len() - trail),
        Align::Center
            if units[..lead]
                .iter()
                .chain(&units[units.len() - trail..])
                .all(whole) =>
        {
            let k = lead.min(trail);
            units.truncate(units.len() - k);
            units.drain(..k);
        }
        _ => {}
    }
}

/// Bold doesn't show on a blank space, so a run of them takes the bold of
/// the text before it (or after it, at the start): no switching off and
/// on around the gaps in a bold line.
fn bold_through_spaces(units: &mut [Unit]) {
    let mut i = 0;
    while i < units.len() {
        if !blank(&units[i]) {
            i += 1;
            continue;
        }
        let j = (i..units.len())
            .find(|&j| !blank(&units[j]))
            .unwrap_or(units.len());
        let bold = if i > 0 {
            Some(units[i - 1].1.bold)
        } else {
            units.get(j).map(|u| u.1.bold)
        };
        if let Some(bold) = bold {
            for u in &mut units[i..j] {
                u.1.bold = bold;
            }
        }
        i = j;
    }
}

/// The nearest native version of a line, for `raster=never`. An icon that
/// can be defined characters stays (when the printer has them, `defined`).
pub(super) fn degrade(l: &TextLine, pages: &CodePages, defined: bool) -> TextLine {
    let cells = l
        .cells
        .iter()
        .flat_map(|c| match c {
            Inline::Ch(ch, look) => {
                let mut k = *look;
                k.italic = false;
                k.strike = false;
                k.force_raster = false;
                if !k.font.native() {
                    k.font = CellFont::A;
                }
                let ch = if pages.has(*ch)
                    || c.is_invisible()
                    || matches!(k.font, CellFont::Kanji(..))
                {
                    *ch
                } else {
                    '?'
                };
                vec![Inline::Ch(ch, k)]
            }
            // The letter prints without its mark.
            Inline::Mark(..) => vec![],
            // A shaped cluster: none of its letters is in a code page.
            Inline::Shaped(s) => {
                let mut k = s.look;
                k.italic = false;
                k.strike = false;
                k.force_raster = false;
                k.font = CellFont::A;
                vec![Inline::Ch('?', k)]
            }
            Inline::Pic(bmp, look, PicKind::Icon)
                if defined && crate::features::icon::cells(bmp, look).is_ok() =>
            {
                vec![c.clone()]
            }
            // An icon or emoji becomes a square, `■`, in as much room as it took.
            Inline::Pic(bmp, look, _) => {
                let mut k = *look;
                k.italic = false;
                k.strike = false;
                k.force_raster = false;
                if !k.font.native() {
                    k.font = CellFont::A;
                }
                let rest = bmp.w.saturating_sub(k.advance('■')).div_ceil(12) * 12;
                let mut v = vec![Inline::Ch('■', k)];
                if rest > 0 {
                    v.push(Inline::Gap(rest));
                }
                v
            }
            Inline::Gap(n) => vec![Inline::Gap(n.div_ceil(12) * 12)],
            // A field becomes a line to write on.
            Inline::Field { look, w, .. } => {
                let mut k = *look;
                k.force_raster = false;
                k.font = CellFont::A;
                k.set_size((1, 1));
                vec![Inline::Ch('_', k); w.unwrap_or(0) / 12]
            }
            other => vec![other.clone()],
        })
        .collect();
    TextLine { cells, ..l.clone() }
}
