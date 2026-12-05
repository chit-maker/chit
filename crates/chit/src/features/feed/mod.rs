//! `{feed n}` and `{space n}`: spacing down and across.

use crate::diag::{self, Diag};
use crate::features::{Call, Feature, Kind, Opt, Ty};
use crate::layout::{parse_length, Axis, Cx, Inline, Length, Piece};

pub struct Feed;
pub struct Space;

const FEED_OPTS: &[Opt] = &[Opt {
    name: "n",
    ty: Ty::Length,
    default: Some("1"),
    doc: "How far down. A bare number is lines.",
    positional: true,
    def: None,
    shows: None,
}];
const SPACE_OPTS: &[Opt] = &[Opt {
    name: "n",
    ty: Ty::Length,
    default: Some("1"),
    doc: "How far across. A bare number is `ch`.",
    positional: true,
    def: None,
    shows: None,
}];

impl Feature for Feed {
    fn name(&self) -> &'static str {
        "feed"
    }
    fn doc(&self) -> &'static str {
        include_str!("feed.md")
    }
    /// Nothing of its own goes on the line, so `icon=` isn't offered.
    fn holds_text(&self) -> bool {
        false
    }
    fn kind(&self) -> Kind {
        Kind::Item
    }
    fn summary(&self) -> &'static str {
        "Move the paper down: `{feed}` is one line, `{feed 3}` three, `{feed 5mm}`."
    }
    fn options(&self) -> &'static [Opt] {
        FEED_OPTS
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        let v = call.args.get("n").unwrap_or("1").to_owned();
        let at = call.args.span("n", &call.span);
        match parse_length(&v) {
            Some(Length::Pct(_)) => {
                cx.diag(
                    Diag::error(
                        diag::BAD_VALUE,
                        at,
                        format!(
                            "`{v}` isn't a distance down: a feed has nothing to be a percentage of"
                        ),
                    )
                    .help("use lines (`{feed 2}`), `mm` or `dots`"),
                );
                return;
            }
            Some(
                Length::Ch(n) | Length::Line(n) | Length::Mm(n) | Length::Dots(n) | Length::Bare(n),
            ) if n < 0.0 => {
                cx.diag(
                    Diag::warning(
                        diag::BAD_VALUE,
                        at,
                        format!("`{v}` would feed backwards: nothing is fed"),
                    )
                    .help("the paper only goes forward: use a positive distance"),
                );
                return;
            }
            _ => {}
        }
        if let Some(d) = cx.length_arg(&v, Axis::Down, 0, &at) {
            // Over its limit, the job is refused; the plan still shows the feed.
            if let Some(over) = crate::limits::feed(&at, d, &cx.env.printer, &cx.env.limits) {
                if !cx.measuring {
                    cx.diag(over);
                }
            }
            cx.push(Piece::Feed(d));
        }
    }
}

impl Feature for Space {
    fn name(&self) -> &'static str {
        "space"
    }
    fn doc(&self) -> &'static str {
        include_str!("space.md")
    }
    fn part_of(&self) -> Option<&'static str> {
        Some("feed")
    }
    fn folder(&self) -> &'static str {
        "feed"
    }
    /// It moves across, with no content for an icon to come before, so `icon=` isn't offered.
    fn holds_text(&self) -> bool {
        false
    }
    fn kind(&self) -> Kind {
        Kind::Item
    }
    fn summary(&self) -> &'static str {
        "Move across: `{space}` is one `ch`, `{space 4}` four."
    }
    fn options(&self) -> &'static [Opt] {
        SPACE_OPTS
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        let v = call.args.get("n").unwrap_or("1").to_owned();
        let at = call.args.span("n", &call.span);
        if let Some(d) = cx.length_arg(&v, Axis::Across, cx.width, &at) {
            // A space reaching the end of the line stops there, and ends the
            // line: the next word starts a new one, whole.
            let room = cx.line_room();
            if cx.measuring || d < room {
                cx.inline(Inline::Gap(d));
                return;
            }
            if d > room {
                cx.diag(Diag::warning(diag::DOES_NOT_FIT, at, format!("`{{space {v}}}` is wider than what's left of the line: it's shortened to the end of the line")).help("make it smaller, or use `{leader char=\" \"}` to push what follows to the right edge"));
            }
            cx.inline(Inline::Gap(room));
            cx.end_line();
        }
    }
}
