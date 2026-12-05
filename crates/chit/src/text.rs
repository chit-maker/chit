//! How chit reads Unicode text: normalised to NFC, split into grapheme
//! clusters, which marks take a column of their own, and what it does with
//! characters that print nothing.
//!
//! Layout asks here; nothing else in chit needs to know these rules.

use std::borrow::Cow;
use std::sync::OnceLock;

use unicode_normalization::{is_nfc_quick, IsNormalized, UnicodeNormalization};
use unicode_segmentation::UnicodeSegmentation;

/// `s` in Unicode NFC. The same text, so `e` + U+0301 becomes `é`, which a
/// code page can print natively.
pub fn nfc(s: &str) -> Cow<'_, str> {
    match is_nfc_quick(s.chars()) {
        IsNormalized::Yes => Cow::Borrowed(s),
        _ => Cow::Owned(s.nfc().collect()),
    }
}

/// The extended grapheme clusters of `s` (UAX #29): what a reader sees as
/// one character, e.g. a letter with its marks, or an emoji sequence. A
/// line never breaks inside one, and it's as wide as its first character
/// plus any spacing marks in it ([`is_spacing`]).
pub fn clusters(s: &str) -> impl Iterator<Item = &str> {
    s.graphemes(true)
}

/// Where a line may break in `s`, as byte offsets of the character a new
/// line would start with (never 0 or `s.len()`): the Unicode line breaking
/// algorithm (UAX #14), by ICU4X. A line breaks after spaces, not before
/// them; between Chinese and Japanese characters, but not before `。` or
/// after `「`; at a dash or after a slash, but not inside a number. Thai, Lao,
/// Khmer and Burmese, written without spaces between words, break between
/// the words of ICU4X's dictionaries.
///
/// Chit keeps rules of its own over it ([`keeps_together`]): a
/// hyphen-minus is hyphenation's to break after, Korean breaks between
/// words, not syllables, a slash between two letters holds outside a URL,
/// and a number keeps the multiplier and currency or unit sign after it.
pub fn line_breaks(s: &str) -> Vec<usize> {
    use icu_segmenter::{options::LineBreakOptions, LineSegmenter, LineSegmenterBorrowed};
    static SEGMENTER: OnceLock<LineSegmenterBorrowed<'static>> = OnceLock::new();
    let seg = SEGMENTER.get_or_init(|| LineSegmenter::new_dictionary(LineBreakOptions::default()));
    seg.segment_str(s)
        .filter(|&i| i > 0 && i < s.len() && !keeps_together(&s[..i], &s[i..]))
        .collect()
}

/// Does chit keep together what UAX #14 would break between `before` and
/// `after`? After a hyphen-minus: whether a word breaks there is
/// hyphenation's choice (`hyphenate`, with enough letters each side), so
/// `well-known` and `e-mail` stay whole unless it's on. Between two Hangul
/// syllables: Korean puts spaces between its words and breaks there, as
/// CSS's `word-break: keep-all` does, rather than inside a word. After a
/// slash between two letters (`and/or`, `N/A`): it joins them, unless it's
/// in a URL, where a line may break after any slash. After a number, before
/// a multiplier, a currency or unit sign, or more of the number (`1,200円`,
/// `120元`, `5㎏`, `1万円`, `3億5千万円`): they're read as one, as `12.50€`,
/// `100%` and `5kg` already are by UAX #14.
fn keeps_together(before: &str, after: &str) -> bool {
    let (Some(b), Some(a)) = (before.chars().next_back(), after.chars().next()) else {
        return false;
    };
    let slash_between_letters = || {
        b == '/'
            && a.is_alphabetic()
            && before[..before.len() - 1]
                .chars()
                .next_back()
                .is_some_and(char::is_alphabetic)
    };
    b == '-'
        || (is_hangul(b) && is_hangul(a))
        || (slash_between_letters() && !in_url(before, after))
        || (ends_with_number(before)
            && (is_multiplier(a) || is_unit_sign(a) || (is_multiplier(b) && a.is_numeric())))
        || inside_fullwidth_number(before, b, a)
}

/// Is the place between `b` (the last of `before`) and `a` inside a number
/// written in fullwidth digits (`１２`, `１，２００`, `３．５`)? UAX #14
/// reads each as an ideograph, with a break allowed between any two;
/// ASCII digits it already keeps together.
fn inside_fullwidth_number(before: &str, b: char, a: char) -> bool {
    let digit = |c: char| ('０'..='９').contains(&c);
    let separator = |c: char| matches!(c, '，' | '．' | ',' | '.');
    let before_b = || before[..before.len() - b.len_utf8()].chars().next_back();
    (digit(b) && digit(a)) || (separator(b) && digit(a) && before_b().is_some_and(digit))
}

/// Does `before` end with a number, with any multipliers in or after it
/// (`1`, `1万`, `3億5千`)?
fn ends_with_number(before: &str) -> bool {
    before
        .trim_end_matches(is_multiplier)
        .chars()
        .next_back()
        .is_some_and(char::is_numeric)
}

/// A multiplier written after a number in Chinese and Japanese: thousand
/// (`千`), ten thousand (`万`, `萬`), a hundred million (`億`, `亿`) and a
/// trillion (`兆`).
fn is_multiplier(c: char) -> bool {
    matches!(c, '千' | '万' | '萬' | '億' | '亿' | '兆')
}

/// Is the place between `before` and `after` inside a URL: text, between
/// spaces, that has `://` in it or starts with `www.`?
fn in_url(before: &str, after: &str) -> bool {
    let head = before.rsplit(char::is_whitespace).next().unwrap_or("");
    let tail = after.split(char::is_whitespace).next().unwrap_or("");
    let word = format!("{head}{tail}");
    let word = word.trim_start_matches(|c: char| !c.is_alphanumeric());
    word.contains("://")
        || word
            .get(..4)
            .is_some_and(|w| w.eq_ignore_ascii_case("www."))
}

/// A currency or unit sign that UAX #14 would let a line break before after
/// a number: the yen and yuan (`円`, `元`, `圓`, `圆`), the won (`원`), a
/// squared unit (`㎏`, `㎞`, `㌔`) and fullwidth letters (`ｋｇ`). The
/// other currency signs (`$`, `€`, `¥`, `₩`) and `%` already stay.
fn is_unit_sign(c: char) -> bool {
    matches!(c, '円' | '元' | '圓' | '圆' | '원' | '\u{3300}'..='\u{33FF}' | 'Ａ'..='Ｚ' | 'ａ'..='ｚ')
}

/// Is `word` in writing that puts no spaces between words (Thai, Lao,
/// Khmer, Burmese, Chinese, Japanese)? A word of it too long for the line
/// is better broken where a zero-width space says than hyphenated.
pub fn unspaced_writing(word: &str) -> bool {
    word.chars().any(|c| {
        matches!(c,
            '\u{0E00}'..='\u{0EFF}' // Thai, Lao
            | '\u{1000}'..='\u{109F}' | '\u{AA60}'..='\u{AA7F}' | '\u{A9E0}'..='\u{A9FF}' // Burmese
            | '\u{1780}'..='\u{17FF}' | '\u{19E0}'..='\u{19FF}' // Khmer
            | '\u{3040}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' | '\u{FF66}'..='\u{FF9F}' // kana
            | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3FFFF}' // Han
        )
    })
}

/// A Hangul syllable or jamo.
fn is_hangul(c: char) -> bool {
    matches!(c, '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}' | '\u{A960}'..='\u{A97F}' | '\u{AC00}'..='\u{D7AF}' | '\u{D7B0}'..='\u{D7FF}' | '\u{FFA0}'..='\u{FFDC}')
}

/// Is `c` a combining mark (general category M: Mn, Mc or Me)? One that
/// starts a cluster has no letter of its own before it.
pub fn is_mark(c: char) -> bool {
    unicode_normalization::char::is_combining_mark(c)
}

/// Does `c`, after the first character of a cluster, take a column of its
/// own? Spacing marks do (category Mc, such as Devanagari vowel signs), and
/// so do Thai and Lao SARA AM (U+0E33, U+0EB3) and the halfwidth katakana
/// voiced marks (U+FF9E, U+FF9F): UAX #11 gives each a column, and receipt
/// printers print each in a cell of its own. Other marks (Mn, Me) are
/// drawn over their letter and take none.
pub fn is_spacing(c: char) -> bool {
    matches!(c, '\u{0E33}' | '\u{0EB3}' | '\u{FF9E}' | '\u{FF9F}') || in_table(c, SPACING_MARKS)
}

/// Is `c` a variation selector (VS1–VS256)? It only chooses a form of the
/// character before it, so it prints nothing and takes no room.
fn is_variation_selector(c: char) -> bool {
    matches!(c, '\u{FE00}'..='\u{FE0F}' | '\u{E0100}'..='\u{E01EF}')
}

/// A character that takes no room: a format character (category Cf) or a
/// variation selector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invisible {
    /// U+200B zero-width space: a line may break there.
    BreakHere,
    /// U+2060 word joiner: a line may not break either side of it.
    NoBreak,
    /// ZWJ, ZWNJ, the byte-order mark and variation selectors: nothing to
    /// print (a ZWJ still joins emoji, see [`crate::emoji::is_sequence`],
    /// and VS15/VS16 are still read with emoji, see
    /// [`crate::emoji::is_modifier`]).
    Nothing,
    /// A direction mark ([`is_direction_mark`]): the bidirectional
    /// algorithm reads it, and it prints nothing.
    Direction,
    /// One chit doesn't handle: left out, with a warning.
    Unknown,
}

pub const ZWSP: char = '\u{200B}';
pub const WORD_JOINER: char = '\u{2060}';

/// Is `c` one of Unicode's direction marks, which steer the bidirectional
/// algorithm (UAX #9): LRM, RLM and ALM; the embeddings and overrides
/// LRE, RLE, LRO, RLO and PDF; the isolates LRI, RLI, FSI and PDI?
pub fn is_direction_mark(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// What `c` is if it's invisible. The soft hyphen
/// isn't one here: layout breaks words at it (see
/// [`crate::layout::cells::SOFT_HYPHEN`]).
pub fn invisible(c: char) -> Option<Invisible> {
    match c {
        ZWSP => Some(Invisible::BreakHere),
        WORD_JOINER => Some(Invisible::NoBreak),
        _ if is_direction_mark(c) => Some(Invisible::Direction),
        '\u{200C}' | '\u{200D}' | '\u{FEFF}' => Some(Invisible::Nothing),
        _ if is_variation_selector(c) => Some(Invisible::Nothing),
        '\u{AD}' => None,
        _ if is_format(c) => Some(Invisible::Unknown),
        _ => None,
    }
}

/// Is `c` in general category Cf (format)? From Unicode 16.
fn is_format(c: char) -> bool {
    const CF: &[(u32, u32)] = &[
        (0x00AD, 0x00AD),
        (0x0600, 0x0605),
        (0x061C, 0x061C),
        (0x06DD, 0x06DD),
        (0x070F, 0x070F),
        (0x0890, 0x0891),
        (0x08E2, 0x08E2),
        (0x180E, 0x180E),
        (0x200B, 0x200F),
        (0x202A, 0x202E),
        (0x2060, 0x2064),
        (0x2066, 0x206F),
        (0xFEFF, 0xFEFF),
        (0xFFF9, 0xFFFB),
        (0x110BD, 0x110BD),
        (0x110CD, 0x110CD),
        (0x13430, 0x1343F),
        (0x1BCA0, 0x1BCA3),
        (0x1D173, 0x1D17A),
        (0xE0001, 0xE0001),
        (0xE0020, 0xE007F),
    ];
    in_table(c, CF)
}

/// Is `c` in one of the ranges of `table`?
fn in_table(c: char, table: &[(u32, u32)]) -> bool {
    let c = c as u32;
    table.iter().any(|&(a, b)| (a..=b).contains(&c))
}

/// The spacing marks (general category Mc), from Unicode 17.
const SPACING_MARKS: &[(u32, u32)] = &[
    (0x0903, 0x0903),
    (0x093B, 0x093B),
    (0x093E, 0x0940),
    (0x0949, 0x094C),
    (0x094E, 0x094F),
    (0x0982, 0x0983),
    (0x09BE, 0x09C0),
    (0x09C7, 0x09C8),
    (0x09CB, 0x09CC),
    (0x09D7, 0x09D7),
    (0x0A03, 0x0A03),
    (0x0A3E, 0x0A40),
    (0x0A83, 0x0A83),
    (0x0ABE, 0x0AC0),
    (0x0AC9, 0x0AC9),
    (0x0ACB, 0x0ACC),
    (0x0B02, 0x0B03),
    (0x0B3E, 0x0B3E),
    (0x0B40, 0x0B40),
    (0x0B47, 0x0B48),
    (0x0B4B, 0x0B4C),
    (0x0B57, 0x0B57),
    (0x0BBE, 0x0BBF),
    (0x0BC1, 0x0BC2),
    (0x0BC6, 0x0BC8),
    (0x0BCA, 0x0BCC),
    (0x0BD7, 0x0BD7),
    (0x0C01, 0x0C03),
    (0x0C41, 0x0C44),
    (0x0C82, 0x0C83),
    (0x0CBE, 0x0CBE),
    (0x0CC0, 0x0CC4),
    (0x0CC7, 0x0CC8),
    (0x0CCA, 0x0CCB),
    (0x0CD5, 0x0CD6),
    (0x0CF3, 0x0CF3),
    (0x0D02, 0x0D03),
    (0x0D3E, 0x0D40),
    (0x0D46, 0x0D48),
    (0x0D4A, 0x0D4C),
    (0x0D57, 0x0D57),
    (0x0D82, 0x0D83),
    (0x0DCF, 0x0DD1),
    (0x0DD8, 0x0DDF),
    (0x0DF2, 0x0DF3),
    (0x0F3E, 0x0F3F),
    (0x0F7F, 0x0F7F),
    (0x102B, 0x102C),
    (0x1031, 0x1031),
    (0x1038, 0x1038),
    (0x103B, 0x103C),
    (0x1056, 0x1057),
    (0x1062, 0x1064),
    (0x1067, 0x106D),
    (0x1083, 0x1084),
    (0x1087, 0x108C),
    (0x108F, 0x108F),
    (0x109A, 0x109C),
    (0x1715, 0x1715),
    (0x1734, 0x1734),
    (0x17B6, 0x17B6),
    (0x17BE, 0x17C5),
    (0x17C7, 0x17C8),
    (0x1923, 0x1926),
    (0x1929, 0x192B),
    (0x1930, 0x1931),
    (0x1933, 0x1938),
    (0x1A19, 0x1A1A),
    (0x1A55, 0x1A55),
    (0x1A57, 0x1A57),
    (0x1A61, 0x1A61),
    (0x1A63, 0x1A64),
    (0x1A6D, 0x1A72),
    (0x1B04, 0x1B04),
    (0x1B35, 0x1B35),
    (0x1B3B, 0x1B3B),
    (0x1B3D, 0x1B41),
    (0x1B43, 0x1B44),
    (0x1B82, 0x1B82),
    (0x1BA1, 0x1BA1),
    (0x1BA6, 0x1BA7),
    (0x1BAA, 0x1BAA),
    (0x1BE7, 0x1BE7),
    (0x1BEA, 0x1BEC),
    (0x1BEE, 0x1BEE),
    (0x1BF2, 0x1BF3),
    (0x1C24, 0x1C2B),
    (0x1C34, 0x1C35),
    (0x1CE1, 0x1CE1),
    (0x1CF7, 0x1CF7),
    (0x302E, 0x302F),
    (0xA823, 0xA824),
    (0xA827, 0xA827),
    (0xA880, 0xA881),
    (0xA8B4, 0xA8C3),
    (0xA952, 0xA953),
    (0xA983, 0xA983),
    (0xA9B4, 0xA9B5),
    (0xA9BA, 0xA9BB),
    (0xA9BE, 0xA9C0),
    (0xAA2F, 0xAA30),
    (0xAA33, 0xAA34),
    (0xAA4D, 0xAA4D),
    (0xAA7B, 0xAA7B),
    (0xAA7D, 0xAA7D),
    (0xAAEB, 0xAAEB),
    (0xAAEE, 0xAAEF),
    (0xAAF5, 0xAAF5),
    (0xABE3, 0xABE4),
    (0xABE6, 0xABE7),
    (0xABE9, 0xABEA),
    (0xABEC, 0xABEC),
    (0x11000, 0x11000),
    (0x11002, 0x11002),
    (0x11082, 0x11082),
    (0x110B0, 0x110B2),
    (0x110B7, 0x110B8),
    (0x1112C, 0x1112C),
    (0x11145, 0x11146),
    (0x11182, 0x11182),
    (0x111B3, 0x111B5),
    (0x111BF, 0x111C0),
    (0x111CE, 0x111CE),
    (0x1122C, 0x1122E),
    (0x11232, 0x11233),
    (0x11235, 0x11235),
    (0x112E0, 0x112E2),
    (0x11302, 0x11303),
    (0x1133E, 0x1133F),
    (0x11341, 0x11344),
    (0x11347, 0x11348),
    (0x1134B, 0x1134D),
    (0x11357, 0x11357),
    (0x11362, 0x11363),
    (0x113B8, 0x113BA),
    (0x113C2, 0x113C2),
    (0x113C5, 0x113C5),
    (0x113C7, 0x113CA),
    (0x113CC, 0x113CD),
    (0x113CF, 0x113CF),
    (0x11435, 0x11437),
    (0x11440, 0x11441),
    (0x11445, 0x11445),
    (0x114B0, 0x114B2),
    (0x114B9, 0x114B9),
    (0x114BB, 0x114BE),
    (0x114C1, 0x114C1),
    (0x115AF, 0x115B1),
    (0x115B8, 0x115BB),
    (0x115BE, 0x115BE),
    (0x11630, 0x11632),
    (0x1163B, 0x1163C),
    (0x1163E, 0x1163E),
    (0x116AC, 0x116AC),
    (0x116AE, 0x116AF),
    (0x116B6, 0x116B6),
    (0x1171E, 0x1171E),
    (0x11720, 0x11721),
    (0x11726, 0x11726),
    (0x1182C, 0x1182E),
    (0x11838, 0x11838),
    (0x11930, 0x11935),
    (0x11937, 0x11938),
    (0x1193D, 0x1193D),
    (0x11940, 0x11940),
    (0x11942, 0x11942),
    (0x119D1, 0x119D3),
    (0x119DC, 0x119DF),
    (0x119E4, 0x119E4),
    (0x11A39, 0x11A39),
    (0x11A57, 0x11A58),
    (0x11A97, 0x11A97),
    (0x11B61, 0x11B61),
    (0x11B65, 0x11B65),
    (0x11B67, 0x11B67),
    (0x11C2F, 0x11C2F),
    (0x11C3E, 0x11C3E),
    (0x11CA9, 0x11CA9),
    (0x11CB1, 0x11CB1),
    (0x11CB4, 0x11CB4),
    (0x11D8A, 0x11D8E),
    (0x11D93, 0x11D94),
    (0x11D96, 0x11D96),
    (0x11EF5, 0x11EF6),
    (0x11F03, 0x11F03),
    (0x11F34, 0x11F35),
    (0x11F3E, 0x11F3F),
    (0x11F41, 0x11F41),
    (0x1612A, 0x1612C),
    (0x16F51, 0x16F87),
    (0x16FF0, 0x16FF1),
    (0x1D165, 0x1D166),
    (0x1D16D, 0x1D172),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composes() {
        assert_eq!(nfc("e\u{301}"), "é");
        assert_eq!(nfc("\u{438}\u{306}"), "й");
        assert!(matches!(nfc("plain"), Cow::Borrowed(_)));
        // No precomposed form: the mark stays.
        assert_eq!(nfc("q\u{308}"), "q\u{308}");
    }

    #[test]
    fn clusters_keep_marks_and_sequences() {
        let v: Vec<&str> =
            clusters("q\u{308}a\u{1F468}\u{200D}\u{1F469}\u{1F1EF}\u{1F1F5}").collect();
        assert_eq!(
            v,
            [
                "q\u{308}",
                "a",
                "\u{1F468}\u{200D}\u{1F469}",
                "\u{1F1EF}\u{1F1F5}"
            ]
        );
        // Thai: a letter with its vowel marks.
        assert_eq!(clusters("น้ำ").count(), 1);
    }

    /// `s` with `|` where a line may break.
    fn breaks(s: &str) -> String {
        let at = line_breaks(s);
        let mut out = String::new();
        for (i, c) in s.char_indices() {
            if at.contains(&i) {
                out.push('|');
            }
            out.push(c);
        }
        out
    }

    #[test]
    fn line_breaks_english() {
        assert_eq!(breaks("the quick  brown"), "the |quick  |brown");
        // Numbers, dates, fractions and prices stay whole.
        assert_eq!(
            breaks("1,234.56 2026-12-24 1/2 $12.50 12.50€ 99.95%"),
            "1,234.56 |2026-12-24 |1/2 |$12.50 |12.50€ |99.95%"
        );
        // After a dash (and before an em dash); not after a hyphen-minus,
        // which is hyphenation's.
        assert_eq!(breaks("9am–5pm—every e-mail"), "9am–|5pm|—|every |e-mail");
        // Not after a slash between two letters, except in a URL.
        assert_eq!(
            breaks("and/or N/A A/C either/or 24/7 km/h"),
            "and/or |N/A |A/C |either/or |24/7 |km/h"
        );
        assert_eq!(
            breaks("https://x.com/a/b www.x.com/a/b (WWW.x.com/a) x.com/a/b"),
            "https://|x.com/|a/|b |www.x.com/|a/|b |(WWW.x.com/|a) |x.com/a/b"
        );
        // Not before closing punctuation, nor after an opening bracket.
        assert_eq!(
            breaks("(see p. 4) “quoted” e.g. done!"),
            "(see |p. |4) |“quoted” |e.g. |done!"
        );
    }

    #[test]
    fn line_breaks_cjk() {
        // Not before 。、」！ or small kana and ー, nor after 「.
        assert_eq!(
            breaks("ありがとう。「りょうしゅうしょ」！コーヒー"),
            "あ|り|が|と|う。|「りょ|う|しゅ|う|しょ」！|コー|ヒー"
        );
        assert_eq!(breaks("欢迎光临，谢谢"), "欢|迎|光|临，|谢|谢");
        // A number keeps the currency or unit sign after it.
        assert_eq!(
            breaks("合計1,200円 总计120元 합계 1,200원 5㎏ ５ｋｇ"),
            "合|計|1,200円 |总|计|120元 |합계 |1,200원 |5㎏ |５ｋ|ｇ"
        );
        // And the multipliers after it, with the rest of the number.
        assert_eq!(
            breaks("約1万円で3億5千万円、12万元。万一"),
            "約|1万円|で|3億5千万円、|12万元。|万|一"
        );
        // Fullwidth digits too, with their separators.
        assert_eq!(
            breaks("約１２万元で１，２００円、３．５ｋｍ。１２，"),
            "約|１２万元|で|１，２００円、|３．５ｋ|ｍ。|１２，"
        );
        // Korean breaks at its spaces, not between syllables.
        assert_eq!(
            breaks("다음에 또 방문해 주세요."),
            "다음에 |또 |방문해 |주세요."
        );
    }

    #[test]
    fn line_breaks_between_words() {
        // Thai, Lao, Khmer and Burmese, from ICU4X's dictionaries.
        assert_eq!(breaks("ขอบคุณที่ใช้บริการ"), "ขอบคุณ|ที่|ใช้|บริการ");
        assert!(line_breaks("ຂອບໃຈຫຼາຍໆທີ່ມາໃຊ້ບໍລິການ").len() >= 3);
        assert!(line_breaks("សូមអរគុណសម្រាប់ការមកទិញ").len() >= 3);
        assert!(line_breaks("ကျေးဇူးတင်ပါတယ်ဆိုင်ကိုလာ").len() >= 3);
        // A zero-width space is a break; a word joiner keeps words together.
        assert_eq!(
            breaks("ab\u{200B}cd 漢\u{2060}字"),
            "ab\u{200B}|cd |漢\u{2060}字"
        );
    }

    #[test]
    fn invisibles() {
        assert_eq!(invisible(ZWSP), Some(Invisible::BreakHere));
        assert_eq!(invisible(WORD_JOINER), Some(Invisible::NoBreak));
        assert_eq!(invisible('\u{200D}'), Some(Invisible::Nothing));
        assert_eq!(invisible('\u{200E}'), Some(Invisible::Direction));
        assert_eq!(invisible('\u{2068}'), Some(Invisible::Direction));
        assert_eq!(invisible('\u{206A}'), Some(Invisible::Unknown));
        assert_eq!(invisible('\u{AD}'), None);
        assert_eq!(invisible('a'), None);
        // Variation selectors, VS1 to VS256.
        for c in ['\u{FE00}', '\u{FE0D}', '\u{FE0F}', '\u{E0100}', '\u{E01EF}'] {
            assert_eq!(invisible(c), Some(Invisible::Nothing), "U+{:04X}", c as u32);
        }
    }

    #[test]
    fn spacing_marks() {
        // Thai and Lao SARA AM, Devanagari vowel signs and visarga, the
        // halfwidth voiced marks: a column each.
        for c in [
            '\u{0E33}', '\u{0EB3}', '\u{093F}', '\u{0940}', '\u{0903}', '\u{FF9E}', '\u{FF9F}',
        ] {
            assert!(is_spacing(c), "U+{:04X}", c as u32);
        }
        // Marks drawn over (or under) their letter: Thai MAI THO and SARA
        // II, Devanagari anusvara and vowel sign u, an acute accent.
        for c in [
            '\u{0E49}', '\u{0E35}', '\u{0902}', '\u{0941}', '\u{0301}', 'a',
        ] {
            assert!(!is_spacing(c), "U+{:04X}", c as u32);
        }
        assert!(
            is_mark('\u{0301}') && is_mark('\u{093F}') && !is_mark('\u{0E33}') && !is_mark('a')
        );
    }
}
