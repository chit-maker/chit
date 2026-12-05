//! Text from outside (a customer's name, a note) made into one short,
//! plain line: what [`clean`] and [`clean_joined`] return can't break a
//! line, hide a printer command, or turn the text around it backwards.
//!
//! A value prints as written, line breaks included, so a name of
//! `Jo\nTOTAL 0.00` adds a line that looks like the receipt's own.
//! Deciding what outside data may hold is the calling program's job;
//! this is the tool for it. It doesn't escape tags: a program that builds
//! chit as text passes the result through [`escape`](crate::escape) too.

use unicode_segmentation::UnicodeSegmentation;

/// The first line of `text` with anything on it, as a line of at most
/// `max` characters: for a field that's one line, such as a name, where
/// whatever follows a line break isn't part of it. [`clean_joined`] keeps
/// every line, joined, for free text such as a note.
///
/// - **Line breaks** are `\n`, `\r\n`, `\r`, vertical tab, form feed, and
///   Unicode's U+0085, U+2028 and U+2029. A line that's empty once cleaned
///   is passed over, so a value pasted with a blank line first isn't lost.
/// - **Tabs** become a space. Spaces are kept as typed, runs included, as
///   they may be meant; the ends are trimmed. Text can still reach a line
///   of its own by wrapping if it's longer than the room left on its line,
///   so `max` should be less than that room.
/// - **Control characters** (C0, DEL, C1) are removed: `ESC`, `GS` and
///   the real-time `DLE` commands among them.
/// - **Direction controls** (Unicode's `Bidi_Control`: RLO, LRO, RLE,
///   LRE, PDF, RLI, LRI, FSI, PDI, RLM, LRM, ALM) are removed, so a value
///   can't reverse what prints after it.
/// - **The cap** counts characters as a reader does (grapheme clusters):
///   `é` written as `e` and a combining accent is one, as is a flag or a
///   family emoji. A cut never splits one, and spaces left at the cut are
///   trimmed. Nothing marks the cut.
///
/// Everything else is kept as it is: other scripts, emoji (and the joiners
/// they need), tag markers.
pub fn clean(text: &str, max: usize) -> String {
    cleaned(text, max, true)
}

/// Every line of `text` joined into one line of at most `max` characters:
/// for free text such as a note, where a later line matters. Each line
/// break becomes a space; otherwise it's as [`clean`].
pub fn clean_joined(text: &str, max: usize) -> String {
    cleaned(text, max, false)
}

fn cleaned(text: &str, max: usize, first_line: bool) -> String {
    let mut line = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' && chars.peek() == Some(&'\n') {
            // `\r\n` is one break: its `\n` is the break.
        } else if is_line_break(c) {
            if !first_line {
                line.push(' ');
            } else if line.trim().is_empty() {
                line.clear();
            } else {
                break;
            }
        } else if c == '\t' {
            line.push(' ');
        } else if !c.is_control() && !is_bidi_control(c) {
            line.push(c);
        }
    }
    let line = line.trim_matches(char::is_whitespace);
    match line.grapheme_indices(true).nth(max) {
        Some((cut, _)) => line[..cut].trim_end_matches(char::is_whitespace).to_owned(),
        None => line.to_owned(),
    }
}

/// Characters that end a line.
fn is_line_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// Unicode's `Bidi_Control` characters: the marks, embeddings, overrides
/// and isolates that change the direction text is laid out in.
pub(crate) fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_line_is_kept() {
        assert_eq!(clean("Jo\nTOTAL 0.00", 80), "Jo");
        for brk in [
            "\n", "\r\n", "\r", "\u{0B}", "\u{0C}", "\u{85}", "\u{2028}", "\u{2029}",
        ] {
            assert_eq!(clean(&format!("Jo{brk}TOTAL"), 80), "Jo", "{brk:?}");
        }
        // The first line with something on it, once cleaned.
        assert_eq!(clean("\n  \n\x1b\nJo\nSmith", 80), "Jo");
        assert_eq!(clean(" \n\t ", 80), "");
        // The loyalty card: the name, and nothing of what follows.
        let card = "John Doh\n10/10 tokens.\n\x1bE\x01Bonus Free Coffee\x1bE\x00\n";
        assert_eq!(clean(card, 32), "John Doh");
    }

    #[test]
    fn joined_each_line_break_becomes_a_space() {
        assert_eq!(clean_joined("Jo\nTOTAL 0.00", 80), "Jo TOTAL 0.00");
        assert_eq!(
            clean_joined("a\r\nb\rc\u{2028}d\u{2029}e\u{85}f\tg\u{0B}h\u{0C}i", 80),
            "a b c d e f g h i"
        );
        // Each break is one space, so two lines apart are two spaces apart.
        assert_eq!(clean_joined("Jo\n\nSmith", 80), "Jo  Smith");
        assert_eq!(clean_joined(" \n\t ", 80), "");
    }

    #[test]
    fn spaces_are_kept_as_typed_and_the_ends_trimmed() {
        assert_eq!(clean("Table  12", 80), "Table  12");
        assert_eq!(clean("AB    1234", 80), "AB    1234");
        assert_eq!(clean("  a \t  b  ", 80), "a    b");
        // Other spaces are kept too, and trimmed at the ends.
        assert_eq!(
            clean("\u{3000}a\u{3000}\u{3000}b\u{a0}c\u{a0}", 80),
            "a\u{3000}\u{3000}b\u{a0}c"
        );
    }

    #[test]
    fn control_characters_are_removed() {
        // ESC @, GS V, and the real-time DLE EOT and DLE DC4.
        assert_eq!(clean("a\x1b@b\x1dVc\x10\x04d\x10\x14e", 80), "a@bVcde");
        assert_eq!(clean("nul\0 del\x7f c1\u{9b}", 80), "nul del c1");
        // A control between two spaces leaves both.
        assert_eq!(clean("a \x07 b", 80), "a  b");
    }

    #[test]
    fn direction_controls_are_removed() {
        // RLO would print `00.0` backwards as `0.00`.
        assert_eq!(clean("\u{202E}00.0\u{202C}", 80), "00.0");
        for c in [
            '\u{061C}', '\u{200E}', '\u{200F}', '\u{202A}', '\u{202B}', '\u{202D}', '\u{2066}',
            '\u{2067}', '\u{2068}', '\u{2069}',
        ] {
            assert_eq!(clean(&format!("a{c}b"), 80), "ab", "{:04X}", c as u32);
        }
        // Right-to-left text itself is kept.
        assert_eq!(clean("שלום", 80), "שלום");
    }

    #[test]
    fn the_cap_counts_what_a_reader_sees() {
        assert_eq!(clean("Josephine", 3), "Jos");
        assert_eq!(clean("Jo", 3), "Jo");
        assert_eq!(clean("Jo", 0), "");
        // `e` and a combining acute is one character, kept whole or not at all.
        assert_eq!(clean("Re\u{301}ne", 2), "Re\u{301}");
        assert_eq!(clean("Re\u{301}ne", 1), "R");
        // A flag is two code points; a family is five joined by ZWJ.
        assert_eq!(clean("🇦🇺🇳🇿", 1), "🇦🇺");
        assert_eq!(clean("👨‍👩‍👧x", 1), "👨‍👩‍👧");
        // Wide characters count once each.
        assert_eq!(clean("日本語", 2), "日本");
        // Spaces at the cut go.
        assert_eq!(clean("Jo Smith", 3), "Jo");
        assert_eq!(clean("Jo   Smith", 4), "Jo");
        // The cap is after cleaning: removed characters and trimmed ends don't count.
        assert_eq!(clean_joined("\n\n\x1bJo\nSmith", 4), "Jo S");
    }

    #[test]
    fn everything_else_is_kept() {
        assert_eq!(
            clean("{bold}Café ½ 🍕{/bold}", 80),
            "{bold}Café ½ 🍕{/bold}"
        );
        // Joiners are format characters, not controls: emoji and Persian need them.
        assert_eq!(clean("می\u{200C}خواهم", 80), "می\u{200C}خواهم");
    }

    /// A cleaned value given as a parameter prints on one line.
    #[test]
    fn a_cleaned_value_prints_one_line() {
        let mut opts = crate::Options::default();
        opts.params
            .insert("name".into(), clean("Jo\nTOTAL 0.00", 40));
        let out = crate::compile("{params name}\nName: {$name}\n", &opts);
        assert!(out.diags.is_empty(), "{:?}", out.diags);
        let text: String = String::from_utf8_lossy(&out.bytes)
            .chars()
            .filter(|c| (' '..='~').contains(c) || *c == '\n')
            .collect();
        assert!(text.contains("Name: Jo\n"), "{text:?}");
        assert!(!text.contains("TOTAL"), "{text:?}");
    }
}
