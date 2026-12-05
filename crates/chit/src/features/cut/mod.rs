//! `{cut}`: finish the chit.

use crate::features::{opt, Call, Feature, Kind, Opt, Ty};
use crate::layout::{Cx, Piece};

pub struct Cut;

const OPTS: &[Opt] = &[opt(
    "partial",
    Ty::Flag,
    None,
    "Leave a hinge: `{cut partial}`.",
)];

impl Feature for Cut {
    fn name(&self) -> &'static str {
        "cut"
    }
    fn doc(&self) -> &'static str {
        include_str!("cut.md")
    }
    /// Nothing of its own goes on the line, so `icon=` isn't offered.
    fn holds_text(&self) -> bool {
        false
    }
    fn kind(&self) -> Kind {
        Kind::Item
    }
    fn summary(&self) -> &'static str {
        "Feed the paper past the blade, then cut."
    }
    fn options(&self) -> &'static [Opt] {
        OPTS
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        cx.push(Piece::Cut {
            partial: call.args.flag("partial"),
            at: call.span.clone(),
        });
    }
}
