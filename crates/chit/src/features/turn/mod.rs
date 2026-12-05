//! `{turn 90|180|270}…{/turn}`: a whole block laid out sideways or upside
//! down, then turned, e.g. a landscape ticket or a long banner.
//!
//! It's drawn as one picture (sideways), as big as
//! its content after turning, and placed across the paper by the alignment
//! outside it, like any picture. Turned 90 or 270, the room across the
//! paper is the most the block's height can be, and its length is what the
//! content needs, or `length=`. Turned 180, its content goes with the
//! picture, so the plan can send it in the printer's upside-down mode
//! instead, landing in the same place (`crate::plan::upside`).

use crate::diag::{self, Diag};
use crate::draw::stack;
use crate::features::{opt, pos, Call, DrawFn, Feature, Kind, Opt, Ty};
use crate::layout::{parse_length, Axis, Cx, Item, Length, Piece};
use crate::modes::RasterMode;
use crate::plan::{why, Reason};
use crate::raster::Bitmap;

pub struct Turn;

const OPTS: &[Opt] = &[
    pos("angle", Ty::Text, "How far to turn it, clockwise: `90`, `180` or `270`.").shows("`90`, `180`, `270`"),
    opt(
        "length",
        Ty::Length,
        None,
        "Turned 90 or 270: a fixed length along the paper, and the content wraps to it. Default: as long as the content needs.",
    )
    ,
    opt("x", Ty::Length, None, "In a canvas or layer: where its left edge goes."),
    opt("y", Ty::Length, None, "In a canvas or layer: where its top goes."),
];

impl Feature for Turn {
    fn name(&self) -> &'static str {
        "turn"
    }
    fn doc(&self) -> &'static str {
        include_str!("turn.md")
    }
    fn kind(&self) -> Kind {
        Kind::Block
    }
    fn summary(&self) -> &'static str {
        "A block laid out sideways or upside down, then turned: a landscape ticket, a long banner."
    }
    fn options(&self) -> &'static [Opt] {
        OPTS
    }
    fn drawer(&self) -> Option<DrawFn> {
        Some(draw_turn)
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        if cx.left_out_never(
            &call.span,
            "this turned block",
            "the printer can't turn a block",
        ) {
            return;
        }
        if !cx.measuring {
            if let Some(k) = ["x", "y"].into_iter().find(|k| call.args.has(k)) {
                cx.diag(
                    Diag::warning(
                        diag::UNUSED_OPTION,
                        call.args.span(k, &call.span),
                        format!(
                            "`{k}=` places a turn only in a canvas or layer: here it's ignored"
                        ),
                    )
                    .help("remove it; the turn sits in the flow like a picture"),
                );
            }
        }
        cx.flush();
        let Some(deg) = angle(call, cx) else {
            // Laid out as it is, so nothing written is lost.
            let pieces = cx.sub(&call.children, cx.width, &call.args.modes, &call.span);
            pieces.into_iter().for_each(|p| cx.push(p));
            return;
        };
        let room = cx.width;
        let length = call
            .args
            .get("length")
            .and_then(|v| {
                cx.length_arg(v, Axis::Across, room, &call.args.span("length", &call.span))
            })
            .filter(|&l| l > 0);
        if let Some((bmp, unturned)) = turned(call, deg, room, length, cx) {
            // Placed like a picture, by the alignment outside (already the
            // right under `dir=rtl`), however it's sent.
            let align = cx.style.align;
            let (why, unturned) = drawn_why(deg, unturned, cx);
            cx.push(Piece::Pic {
                bmp,
                align,
                why,
                at: cx.at(),
                unturned,
            });
        }
    }
}

/// Why a turned block is drawn, and, turned 180, its content laid out for
/// the plan to send upside down instead, when the printer can and drawing
/// isn't asked for. Turned on its side, a block needs page mode, which
/// chit doesn't use yet.
fn drawn_why(deg: u32, unturned: Option<Vec<Piece>>, cx: &Cx) -> (Reason, Option<Vec<Piece>>) {
    if deg != 180 {
        return (Reason::new(why::TURN, "a turned block is drawn"), None);
    }
    if !cx.printer().native_upside_down {
        let r = Reason::new(
            why::NO_UPSIDE_DOWN,
            "the printer settings don't give upside-down mode (`native_upside_down`)",
        );
        return (r, None);
    }
    if cx.style.raster == RasterMode::Always {
        return (Reason::new(why::RASTER_ALWAYS, "raster=always"), None);
    }
    let r = Reason::new(
        why::TURN_ALL_DRAWN,
        "upside down, with no text the printer could print itself",
    );
    (r, unturned.filter(|_| !cx.measuring))
}

/// The angle written, or `None` (reported) if it's missing or not a right
/// angle.
fn angle(call: &Call, cx: &mut Cx) -> Option<u32> {
    let report = !cx.measuring;
    let Some(v) = call.args.get("angle") else {
        if report {
            cx.diag(
                Diag::error(
                    diag::MISSING_REQUIRED,
                    call.span.clone(),
                    "`turn` needs an angle: its content is laid out unturned",
                )
                .help("write `{turn 90}`, `{turn 180}` or `{turn 270}`"),
            );
        }
        return None;
    };
    match v {
        "90" => Some(90),
        "180" => Some(180),
        "270" => Some(270),
        _ => {
            if report {
                let at = call.args.span("angle", &call.span);
                let d = if matches!(v, "0" | "360") {
                    Diag::error(
                        diag::BAD_VALUE,
                        at,
                        format!("`turn {v}` turns nothing: its content is laid out unturned"),
                    )
                    .help("remove the turn, or use 90, 180 or 270")
                } else {
                    Diag::error(diag::BAD_VALUE, at, format!("`{v}` isn't an angle `turn` takes: its content is laid out unturned"))
                        .help("use 90, 180 or 270 (clockwise): other angles come out jagged on a thermal printer")
                };
                cx.diag(d);
            }
            None
        }
    }
}

/// The call's content laid out and turned by `deg`, and, turned 180, the
/// content as laid out before turning. `room` is the width here: across
/// the paper, or the cell, box or canvas. `length` is a fixed length along
/// the turned block, in dots. `None` if there's nothing in it.
fn turned(
    call: &Call,
    deg: u32,
    room: usize,
    length: Option<usize>,
    cx: &mut Cx,
) -> Option<(Bitmap, Option<Vec<Piece>>)> {
    let (items, modes, span) = (&call.children, &call.args.modes, &call.span);
    if !has_content(items) {
        if !cx.measuring {
            cx.diag(
                Diag::warning(
                    diag::DOES_NOTHING,
                    span.clone(),
                    "this turn has nothing in it: it's left out",
                )
                .help("put something inside, or remove it"),
            );
        }
        return None;
    }
    let probe = cx.measure(items, modes, span);
    let was = cx.turned;
    cx.turned = (was + deg) % 360;
    if cx.turned == 0 && !cx.measuring {
        cx.diag(
            Diag::warning(
                diag::DOES_NOTHING,
                call.args.span("angle", span),
                "this turn and the ones round it add up to 360°: its content prints upright",
            )
            .help("remove both turns, or turn by a different angle"),
        );
    }
    if deg == 180 && call.args.has("length") && !cx.measuring {
        cx.diag(
            Diag::warning(diag::UNUSED_OPTION, call.args.span("length", span), "`length=` is for a turn of 90 or 270: upside down, the block keeps its width, and it's ignored")
                .help("remove it"),
        );
    }
    let img = if deg == 180 {
        let (img, pieces) = upside_down(call, room, &probe, cx);
        (img, Some(pieces))
    } else {
        (sideways(call, deg, room, length, &probe, cx), None)
    };
    cx.turned = was;
    Some(img)
}

/// Is anything written in a turn: a tag, or text that isn't blank?
fn has_content(items: &[Item]) -> bool {
    items.iter().any(|i| match i {
        Item::Call(_) => true,
        Item::Text(t, _) => !t.trim().is_empty(),
        Item::Seal(inner) => has_content(inner),
        _ => false,
    })
}

/// The content laid out `width` wide to be turned. While measuring at its
/// natural width, the probe already is that: laying it out again would
/// double the work at each turn inside, and turns nested a few dozen deep
/// would never finish.
fn again(
    probe: &[Piece],
    call: &Call,
    width: usize,
    modes: &[(String, Option<String>)],
    cx: &mut Cx,
) -> Vec<Piece> {
    if cx.measuring && width == crate::layout::natural_of(probe) {
        probe.to_vec()
    } else {
        cx.sub(&call.children, width, modes, &call.span)
    }
}

/// Turned 180: laid out as wide as its content, or the room if it's wider
/// or only fills (a rule, a leader), then turned; with the content as laid
/// out.
fn upside_down(call: &Call, room: usize, probe: &[Piece], cx: &mut Cx) -> (Bitmap, Vec<Piece>) {
    let w = match crate::layout::natural_of(probe) {
        0 if cx.measuring => 1,
        0 => room,
        n => n.min(room),
    };
    let pieces = again(probe, call, w, &call.args.modes, cx);
    let img = stack(&pieces, w, cx).rotated(180);
    (img, pieces)
}

/// Turned 90 or 270: laid out as long as the content (or `length`) and as
/// high as the content, then turned, so across the paper it's as wide as
/// its content. Content taller than the room is cut off, with a warning;
/// while measuring nothing is, so a turn in an `auto` column is as wide as
/// it needs.
fn sideways(
    call: &Call,
    deg: u32,
    room: usize,
    length: Option<usize>,
    probe: &[Piece],
    cx: &mut Cx,
) -> Bitmap {
    let span = &call.span;
    let mut modes = call.args.modes.clone();
    let len = match length {
        Some(l) => l.max(1),
        None => {
            // Lines as written, as the probe measured them.
            let wraps = cx.style.wrap
                || modes
                    .iter()
                    .any(|(m, v)| m == "wrap" && v.as_deref() != Some("off"));
            if wraps && !cx.measuring {
                cx.diag(
                    Diag::warning(diag::LENGTH_NEEDED, span.clone(), "wrapping needs a length: without `length=`, each line of a turn is as long as it's written")
                        .help("give the turn a `length=` to wrap to, e.g. `length=60mm`"),
                );
            }
            modes.push(("wrap".into(), Some("off".into())));
            match crate::layout::natural_of(probe) {
                0 if cx.measuring => 1,
                0 => {
                    cx.diag(
                        Diag::warning(diag::LENGTH_NEEDED, span.clone(), format!("nothing in this turn sets its length, only things that fill it: it's {room} dots long, the room across"))
                            .help("give it a `length=`, e.g. `length=60mm`"),
                    );
                    room
                }
                n => n,
            }
        }
    };
    let pieces = again(probe, call, len, &modes, cx);
    let body = stack(&pieces, len, cx);
    let high = if cx.measuring {
        body.h
    } else {
        body.h.min(room)
    };
    if body.h > high {
        let over = body.h - high;
        let mm = over as f64 / cx.printer().dots_per_mm;
        cx.diag(
            Diag::warning(diag::DOES_NOT_FIT, span.clone(), format!("the content is {} dots high, but the turn has room for {high}: the bottom {over} dots ({mm:.1} mm) are cut off", body.h))
                .help("make the content shorter or smaller, or split it into two turns"),
        );
    }
    let mut page = Bitmap::new(len, high.max(1));
    page.blit(&body, 0, 0);
    page.rotated(deg)
}

/// In a canvas or layer: the turned block with its top-left corner at
/// `x`, `y`, and the canvas to the right of `x` as its room.
fn draw_turn(c: &Call, bmp: &mut Bitmap, cx: &mut Cx) {
    let a = &c.args;
    let at = |k: &str, reference: usize, cx: &Cx| -> usize {
        a.get(k)
            .and_then(parse_length)
            .map_or(0, |l| cx.length(l, Axis::Down, reference))
    };
    let (x, y) = (at("x", bmp.w, cx), at("y", bmp.h, cx));
    let Some(deg) = angle(c, cx) else { return };
    let room = bmp.w.saturating_sub(x);
    if room == 0 {
        cx.diag(
            Diag::warning(
                diag::DOES_NOT_FIT,
                a.span("x", &c.span),
                "this turn starts past the canvas's right edge: it's left out",
            )
            .help("give a smaller `x=`"),
        );
        return;
    }
    // `length=` in the canvas's units; the content in the flow's.
    let length = a
        .get("length")
        .and_then(parse_length)
        .map(|l: Length| cx.length(l, Axis::Down, room))
        .filter(|&l| l > 0);
    let was = std::mem::replace(&mut cx.in_canvas, false);
    let img = turned(c, deg, room, length, cx);
    cx.in_canvas = was;
    let Some((img, _)) = img else { return };
    let past = (y + img.h).saturating_sub(bmp.h);
    if past > 0 {
        let mm = past as f64 / cx.printer().dots_per_mm;
        cx.diag(
            Diag::warning(diag::DOES_NOT_FIT, c.span.clone(), format!("the turn runs {past} dots ({mm:.1} mm) past the bottom of the canvas: that part is cut off"))
                .help("make the canvas taller, or give the turn a shorter `length=`"),
        );
    }
    bmp.blit(&img, x as i64, y as i64);
}
