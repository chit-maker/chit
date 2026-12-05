//! Text from outside (a customer's name, a note) made safe to paste into a
//! chit: what [`escape`] returns prints exactly that text, whatever it holds.
//!
//! Parameters (`{params}` filled by `--param`, `Options.params`, the proxy's
//! JSON) are already printed as plain text; this is for programs that build
//! chit as text.

use crate::syntax::Delimiters;

/// `text` as chit that prints `text`: each tag opener (`{`, or the
/// delimiters' own) is escaped (`\{`), which also covers comments and
/// `{$…}`. A backslash is special only just before an opener, so only one
/// that ends up there is treated: `\` then `{` comes out as `\` and `{lb}`
/// (the built-in for a literal `{`), since `\\{` reads as a backslash and
/// then a tag.
pub fn escape(text: &str, d: &Delimiters) -> String {
    if d.open.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len() + 8);
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix(d.open.as_str()) {
            if !d.escape.is_empty() && out.ends_with(&d.escape) {
                // `\{` in the text: `\\{lb}` reads as `\` then `{lb}`.
                out.push_str(&d.escape);
                out.push_str(&d.open);
                out.push_str("lb");
                out.push_str(&d.close);
            } else {
                out.push_str(&d.escape);
                out.push_str(&d.open);
            }
            rest = after;
        } else {
            let c = rest.chars().next().unwrap();
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a chit prints, as text: the bytes of its native lines (the
    /// cases are ASCII, so they print natively, as written).
    fn prints(src: &str) -> String {
        let out = crate::compile(src, &crate::Options::default());
        assert!(out.diags.is_empty(), "{src:?}: {:?}", out.diags);
        let s = String::from_utf8_lossy(&out.bytes).into_owned();
        // Keep only printable ASCII and newlines: the commands around the text drop out.
        s.chars().filter(|c| (' '..='~').contains(c)).collect()
    }

    #[test]
    fn escaped_text_prints_as_written() {
        for t in [
            "plain",
            "{bold}not bold{/bold}",
            "{-- not a comment --}",
            "{$name} and $name",
            "a } on its own",
            r"C:\Users\{x}",
            r"\\{",
            r"ends with \",
            "{{",
            "{price} 5.00 {/price}",
        ] {
            let src = escape(t, &Delimiters::default());
            let got = prints(&src);
            assert!(got.contains(t), "{t:?} → {src:?} printed {got:?}");
        }
    }

    #[test]
    fn other_delimiters() {
        let d = Delimiters::with_tags("<<", ">>");
        assert_eq!(escape("<<b>> {x}", &d), r"\<<b>> {x}");
    }
}
