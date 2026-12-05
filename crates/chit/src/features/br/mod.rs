//! `{br}`: end the line here.

use crate::features::{Call, Feature, Kind, Opt};
use crate::layout::Cx;

pub struct Br;

impl Feature for Br {
    fn name(&self) -> &'static str {
        "br"
    }
    fn doc(&self) -> &'static str {
        include_str!("br.md")
    }
    fn kind(&self) -> Kind {
        Kind::Item
    }
    fn summary(&self) -> &'static str {
        "A line break, wherever it's written: always one more than the source has."
    }
    fn options(&self) -> &'static [Opt] {
        &[]
    }
    /// Nothing of its own goes on the line, so `icon=` isn't offered.
    fn holds_text(&self) -> bool {
        false
    }
    fn text(&self) -> Option<&'static str> {
        Some("\n")
    }
    fn layout(&self, _call: &Call, cx: &mut Cx) {
        cx.line_break();
    }
}
