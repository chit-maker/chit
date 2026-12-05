//! Hyphenation: which patterns a `lang` uses, and where a word may break.
//!
//! The patterns are TeX's (Knuth-Liang), through the `hyphenation` crate.
//! US English is embedded by the crate; British English is embedded from
//! `hyphenation/en-gb.standard.bincode`. Other languages have no patterns:
//! soft hyphens still break words in them, but nothing else does.

use std::sync::OnceLock;

use hyphenation::{Hyphenator, Language, Load, Standard};

/// A set of patterns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dict {
    /// US English (Knuth's patterns).
    Us,
    /// British English, also used for Australia, New Zealand and the like.
    Gb,
}

/// Tags with patterns, for "did you mean" and the docs. Any other `en-…`
/// region works too, and falls back to `en`.
pub const KNOWN: &[&str] = &[
    "en", "en-us", "en-ca", "en-gb", "en-au", "en-nz", "en-ie", "en-za", "en-in",
];

/// The fewest letters left on either side of a pattern break (or a break
/// after a hyphen already in the word). A soft hyphen is the writer's own
/// choice, so it has no minimum.
pub const MIN_FRAGMENT: usize = 3;

/// The patterns for a language tag, if there are any. Tags are read as in
/// BCP 47: case doesn't matter, `_` is taken for `-`, and anything after the
/// region is ignored.
pub fn resolve(lang: &str) -> Option<Dict> {
    let l = lang.trim().to_ascii_lowercase().replace('_', "-");
    let mut parts = l.split('-');
    if parts.next()? != "en" {
        return None;
    }
    Some(match parts.next() {
        // Countries whose spelling follows British English.
        Some("gb" | "uk" | "au" | "nz" | "ie" | "za" | "in" | "sg" | "hk" | "mt") => Dict::Gb,
        _ => Dict::Us,
    })
}

/// A warning for a language with no patterns: the message, and a hint.
pub fn check(lang: &str) -> Option<(String, String)> {
    if resolve(lang).is_some() {
        return None;
    }
    let l = lang.trim().to_ascii_lowercase().replace('_', "-");
    let msg = format!(
        "no hyphenation patterns for `lang={lang}`: only soft hyphens `{{-}}` will break words"
    );
    let help = match crate::diag::did_you_mean(&l, KNOWN.iter().copied()) {
        Some(s) => format!("did you mean `{s}`?"),
        None => format!("languages with patterns: {}", KNOWN.join(", ")),
    };
    Some((msg, help))
}

static EN_GB: &[u8] = include_bytes!("../hyphenation/en-gb.standard.bincode");

fn dictionary(d: Dict) -> Option<&'static Standard> {
    static US: OnceLock<Option<Standard>> = OnceLock::new();
    static GB: OnceLock<Option<Standard>> = OnceLock::new();
    match d {
        Dict::Us => US.get_or_init(|| Standard::from_embedded(Language::EnglishUS).ok()),
        Dict::Gb => {
            GB.get_or_init(|| Standard::from_reader(Language::EnglishGB, &mut &EN_GB[..]).ok())
        }
    }
    .as_ref()
}

/// Where a run of letters may break by pattern, as char indices (a break at
/// `i` leaves `i` letters before it), at least [`MIN_FRAGMENT`] from each end.
pub fn breaks(d: Dict, word: &str) -> Vec<usize> {
    let n = word.chars().count();
    if n < 2 * MIN_FRAGMENT {
        return Vec::new();
    }
    let Some(dict) = dictionary(d) else {
        return Vec::new();
    };
    dict.hyphenate(word)
        .breaks
        .into_iter()
        .map(|b| word[..b].chars().count())
        .filter(|&i| i >= MIN_FRAGMENT && n - i >= MIN_FRAGMENT)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(d: Dict, w: &str) -> String {
        let b = breaks(d, w);
        w.chars()
            .enumerate()
            .map(|(i, c)| {
                if b.contains(&i) {
                    format!("-{c}")
                } else {
                    c.to_string()
                }
            })
            .collect()
    }

    #[test]
    fn languages() {
        assert_eq!(resolve("en"), Some(Dict::Us));
        assert_eq!(resolve("en-AU"), Some(Dict::Gb));
        assert_eq!(resolve("en_gb"), Some(Dict::Gb));
        assert_eq!(resolve("en-ph"), Some(Dict::Us));
        assert_eq!(resolve("fr"), None);
        assert!(check("eng").unwrap().1.contains("`en`"));
        assert!(check("de").unwrap().1.contains("languages with patterns"));
    }

    #[test]
    fn patterns() {
        assert_eq!(show(Dict::Us, "itinerary"), "itin-er-ary");
        // `hy-` is too short a fragment.
        assert_eq!(show(Dict::Us, "Hyphenation"), "Hyphen-a-tion");
        // British patterns break by parts of the word, US ones by sound.
        assert_eq!(show(Dict::Us, "accommodation"), "accom-mo-da-tion");
        assert_eq!(show(Dict::Gb, "accommodation"), "accom-mod-a-tion");
        assert_eq!(show(Dict::Us, "table"), "table");
    }
}
