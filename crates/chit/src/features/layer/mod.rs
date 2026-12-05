//! `{behind}` and `{front}`: drawings behind or in front of a block, at the
//! block's final size. The `behind=` and `front=` options on a block take a
//! `|` list of drawing macros and become these.
//!
//! The core takes these out of any block and draws them over it (see
//! `Cx::call`); a feature only says it's a layer. Its own `layout` runs only
//! when one is somewhere a block can't take it.

use crate::diag::{self, Diag};
use crate::features::{opt, Applies, Call, Feature, How, Kind, Layer, Opt, Provided, Ty};
use crate::layout::Cx;

pub struct Behind;
pub struct Front;

const BEHIND_OPT: &[Provided] = &[Provided {
    opt: opt("behind", Ty::Text, None, "Drawing macros behind the block, `|`-separated: `behind=torn`, `behind=\"stamp text=PAID\"`."),
    on: Applies::Blocks,
    how: How::Child,
}];

const FRONT_OPT: &[Provided] = &[Provided {
    opt: opt(
        "front",
        Ty::Text,
        None,
        "Drawing macros in front of the block, `|`-separated.",
    ),
    on: Applies::Blocks,
    how: How::Child,
}];

impl Feature for Behind {
    fn name(&self) -> &'static str {
        "behind"
    }
    fn doc(&self) -> &'static str {
        include_str!("behind.md")
    }
    fn folder(&self) -> &'static str {
        "layer"
    }
    fn layer(&self) -> Option<Layer> {
        Some(Layer::Behind)
    }
    fn provides(&self) -> &'static [Provided] {
        BEHIND_OPT
    }
    /// Drawings layered on its block, with no line for an icon to come before, so `icon=` isn't offered.
    fn holds_text(&self) -> bool {
        false
    }
    fn kind(&self) -> Kind {
        Kind::Block
    }
    fn summary(&self) -> &'static str {
        "Inside a block: one-off drawings behind it, sized to the finished block."
    }
    fn options(&self) -> &'static [Opt] {
        &[]
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        misplaced(call, cx);
    }
}

impl Feature for Front {
    fn name(&self) -> &'static str {
        "front"
    }
    fn doc(&self) -> &'static str {
        include_str!("front.md")
    }
    fn folder(&self) -> &'static str {
        "layer"
    }
    fn part_of(&self) -> Option<&'static str> {
        Some("behind")
    }
    fn layer(&self) -> Option<Layer> {
        Some(Layer::Front)
    }
    fn provides(&self) -> &'static [Provided] {
        FRONT_OPT
    }
    /// Drawings layered on its block, with no line for an icon to come before, so `icon=` isn't offered.
    fn holds_text(&self) -> bool {
        false
    }
    fn kind(&self) -> Kind {
        Kind::Block
    }
    fn summary(&self) -> &'static str {
        "Inside a block: one-off drawings in front of it, e.g. a PAID stamp."
    }
    fn options(&self) -> &'static [Opt] {
        &[]
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        misplaced(call, cx);
    }
}

fn misplaced(call: &Call, cx: &mut Cx) {
    cx.diag(Diag::warning(
        diag::MISPLACED,
        call.span.clone(),
        format!("`{{{}}}` only works directly inside a block", call.name),
    ));
}
