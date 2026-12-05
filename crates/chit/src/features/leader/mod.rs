//! `{leader}`: fill the gap between two parts of a line.

use crate::diag::{self, Diag};
use crate::features::{opt, Call, Feature, Kind, Opt, Ty};
use crate::layout::{CellFont, Cx, Inline, Look, Pattern};

pub struct Leader;

const OPTS: &[Opt] = &[opt(
    "char",
    Ty::Text,
    Some("."),
    "What fills the gap: a character, or a pattern that repeats.",
)];

impl Feature for Leader {
    fn name(&self) -> &'static str {
        "leader"
    }
    fn doc(&self) -> &'static str {
        include_str!("leader.md")
    }
    fn kind(&self) -> Kind {
        Kind::Item
    }
    fn summary(&self) -> &'static str {
        "Fill the rest of the line, so the text after it ends at the right edge."
    }
    fn options(&self) -> &'static [Opt] {
        OPTS
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        let at = call.args.span("char", &call.span);
        let pat = match call.args.get("char") {
            Some("") => {
                if !cx.measuring {
                    cx.diag(
                        Diag::warning(
                            diag::BAD_VALUE,
                            at.clone(),
                            "`char=` is empty: printing an ordinary leader",
                        )
                        .help("give a character or pattern, e.g. `char=-`"),
                    );
                }
                ".".to_owned()
            }
            Some(c) => c.to_owned(),
            None => ".".to_owned(),
        };
        let ch = pat.chars().next().unwrap_or('.');
        let look = cx.look();
        // In an outline font that lacks the character, a fallback font's (or mono's).
        let look = cx.resolve(ch, look).unwrap_or(Look {
            font: CellFont::A,
            ..look
        });
        for c in pat.chars() {
            if cx.resolve(c, look).is_none() && !CellFont::A.has(c, &cx.env.printer.codepages) {
                cx.missing_at(c, at.clone());
            }
        }
        cx.inline(Inline::Leader(
            ch,
            look,
            call.span.clone(),
            Pattern::Open(pat),
        ));
    }
}

#[cfg(test)]
mod tests {
    /// The text of the native line in `src`'s bytes that holds `needle`.
    fn line_with(src: &str, needle: &str) -> String {
        let out = crate::compile(src, &crate::Options::default());
        assert!(out.diags.is_empty(), "{src}: {:?}", out.diags);
        out.bytes
            .split(|&b| b == b'\n')
            .map(|l| String::from_utf8_lossy(l).into_owned())
            .find(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("no line with {needle} in {src}"))
    }

    /// Guards where a pattern starts: counted from the edge its line starts
    /// at, so the pattern's first character is in the first column there,
    /// the left in a left-to-right line and the right in a right-to-left
    /// one.
    #[test]
    fn a_pattern_counts_from_where_its_line_starts() {
        let ltr = line_with("{leader char=-=}Tea\n", "Tea");
        let ltr = &ltr[ltr.find('-').unwrap()..];
        assert!(ltr.starts_with("-=-="), "{ltr}");
        let rtl = line_with("{dir=rtl}{leader char=-=}Tea{/dir}\n", "Tea");
        // Printed left to right: `Tea` at the left, then the fill to the
        // right edge, where the line starts.
        let rtl = &rtl[..=rtl.rfind(['-', '=']).unwrap()];
        assert!(rtl.ends_with("=-=-"), "{rtl}");
    }
}
