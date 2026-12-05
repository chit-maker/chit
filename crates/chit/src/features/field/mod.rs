//! `{field}`: an empty box for writing in by hand.

use crate::diag::{self, Diag};
use crate::features::{opt, Call, Feature, Kind, Opt, Ty};
use crate::layout::{Axis, Cx, Inline, Length};

pub struct Field;

/// The narrowest a field that fills the line gets, in `ch`. Less room than
/// this and it moves to a line of its own.
const MIN_CH: f64 = 8.0;

const OPTS: &[Opt] = &[
    opt(
        "width",
        Ty::Length,
        None,
        "A fixed width. Default: the rest of the line.",
    ),
    opt(
        "height",
        Ty::Length,
        Some("5.25mm"),
        "How tall the box is, line included: 42 dots at 203 dpi.",
    ),
    opt(
        "stroke",
        Ty::Length,
        Some("2dots"),
        "How thick the box's line is.",
    ),
];

/// A height or stroke from `call`, in dots: `None`, with a warning, if it
/// isn't one (a `%` has nothing to be a part of).
fn down(call: &Call, cx: &mut Cx, name: &str) -> Option<usize> {
    let v = call.args.get(name)?;
    let at = call.args.span(name, &call.span);
    if v.trim().ends_with('%') {
        if !cx.measuring {
            cx.diag(
                Diag::warning(
                    diag::BAD_VALUE,
                    at,
                    format!("a field's `{name}=` can't be a `%`: the default is used"),
                )
                .help("give it in `mm` or `dots`"),
            );
        }
        return None;
    }
    cx.length_arg(v, Axis::Down, 0, &at)
}

impl Feature for Field {
    fn name(&self) -> &'static str {
        "field"
    }
    fn doc(&self) -> &'static str {
        include_str!("field.md")
    }
    fn kind(&self) -> Kind {
        Kind::Item
    }
    fn summary(&self) -> &'static str {
        "An empty box to write in by hand, filling the rest of the line."
    }
    fn options(&self) -> &'static [Opt] {
        OPTS
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        let look = cx.look();
        let min = cx.length(Length::Ch(MIN_CH), Axis::Across, 0);
        let h =
            down(call, cx, "height").unwrap_or_else(|| cx.length(Length::Mm(5.25), Axis::Down, 0));
        if h == 0 {
            if !cx.measuring {
                let at = call.args.span("height", &call.span);
                cx.diag(
                    Diag::warning(
                        diag::DOES_NOTHING,
                        at,
                        "a field with no height prints nothing",
                    )
                    .help("leave `height=` off for the usual 5.25 mm, or give one like `12mm`"),
                );
            }
            return;
        }
        let stroke = down(call, cx, "stroke").unwrap_or(2);
        if let Some(v) = call.args.get("stroke") {
            cx.warn_bare_stroke(v, &call.args.span("stroke", &call.span));
        }
        if stroke == 0 && !cx.measuring {
            let at = call.args.span("stroke", &call.span);
            cx.diag(
                Diag::warning(
                    diag::DOES_NOTHING,
                    at,
                    "a field with `stroke=0` has no line: it prints as blank space",
                )
                .help("leave `stroke=` off for the usual 2 dots"),
            );
        }
        let at = call.args.span("width", &call.span);
        let w = match call.args.get("width") {
            Some(v) => match cx.length_arg(v, Axis::Across, cx.width, &at) {
                Some(0) => {
                    if !cx.measuring {
                        cx.diag(Diag::warning(diag::DOES_NOTHING, at, "a field with no width prints nothing").help("give it a width like `10ch`, or leave `width=` off to fill the line"));
                    }
                    return;
                }
                Some(w) if w > cx.width => {
                    if !cx.measuring {
                        cx.diag(
                            Diag::warning(diag::DOES_NOT_FIT, at, format!("`width={v}` is wider than the space here: the field is shortened to fit"))
                                .help("use `width=100%` for the full width"),
                        );
                    }
                    Some(cx.width)
                }
                Some(w) => Some(w),
                None => return,
            },
            None => None,
        };
        cx.inline(Inline::Field {
            look,
            w,
            min,
            h,
            stroke,
        });
    }
}
