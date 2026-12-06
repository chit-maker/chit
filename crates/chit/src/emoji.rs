//! Emoji in ordinary text, drawn as raster from Noto Emoji (monochrome,
//! SIL Open Font Licence), sized like icons.
//!
//! A single emoji is looked up by character. A sequence (a ZWJ family, a
//! flag, a keycap, a tag sequence) is shaped with `harfrust` against the
//! same font, which joins it into one glyph if the font has one.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::OnceLock;

use crate::raster::Bitmap;

const NOTO_EMOJI: &[u8] = include_bytes!("../fonts/noto-emoji/NotoEmoji.ttf");

fn font() -> &'static fontdue::Font {
    static F: OnceLock<fontdue::Font> = OnceLock::new();
    F.get_or_init(|| {
        fontdue::Font::from_bytes(NOTO_EMOJI, fontdue::FontSettings::default())
            .expect("Noto Emoji loads")
    })
}

/// Skin-tone modifiers and variation selectors (text or emoji
/// presentation). They steer how an emoji looks in colour; on 1-bit paper
/// they print nothing.
pub fn is_modifier(c: char) -> bool {
    matches!(c, '\u{FE0E}' | '\u{FE0F}') || ('\u{1F3FB}'..='\u{1F3FF}').contains(&c)
}

/// Does the emoji font draw `c`?
pub fn has(c: char) -> bool {
    font().lookup_glyph_index(c) != 0
}

/// Is the grapheme cluster `cluster` an emoji sequence, which prints as
/// one picture: emoji joined by ZWJ, a flag (two regional indicators), a
/// keycap, or an emoji with tag characters (subdivision flags)?
pub fn is_sequence(cluster: &str) -> bool {
    let joins = |c: char| matches!(c, '\u{200D}' | '\u{20E3}' | '\u{1F1E6}'..='\u{1F1FF}' | '\u{E0020}'..='\u{E007F}');
    // More than one thing to join: not a letter with a stray ZWJ after it.
    cluster
        .chars()
        .filter(|&c| !is_modifier(c) && c != '\u{200D}')
        .count()
        > 1
        && cluster.chars().any(joins)
}

/// The glyph the emoji font joins `cluster` into, if it has one. Tried
/// without skin tones and variation selectors first (they print nothing
/// here), then as written, since some fonts list a sequence with `U+FE0F`.
fn joined_glyph(cluster: &str) -> Option<u16> {
    static FONT: OnceLock<harfrust::Font> = OnceLock::new();
    let font = harfrust::ShaperFont::new(
        FONT.get_or_init(|| harfrust::Font::new(NOTO_EMOJI, 0).expect("Noto Emoji loads")),
    );
    let shape = |s: &str| {
        let mut buf = harfrust::Buffer::new();
        buf.push_str(s);
        buf.guess_segment_properties();
        // Can't fail today; if harfrust ever does, the sequence isn't joined.
        harfrust::shape(&font, &mut buf, harfrust::ShapeOptions::new()).ok()?;
        match buf.glyph_infos() {
            [g] if g.glyph_id != 0 => u16::try_from(g.glyph_id).ok(),
            _ => None,
        }
    };
    let bare: String = cluster.chars().filter(|&c| !is_modifier(c)).collect();
    shape(&bare).or_else(|| shape(cluster))
}

/// Pictures drawn so far, by the text they draw and their height: `None`
/// for a sequence the font can't join.
type Cache = HashMap<(String, usize), Option<Rc<Bitmap>>>;

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(HashMap::new());
}

/// `c` drawn `height` dots tall, in a square cell.
pub fn bitmap(c: char, height: usize) -> Rc<Bitmap> {
    let mut buf = [0u8; 4];
    cached(c.encode_utf8(&mut buf), height, || {
        Some(font().lookup_glyph_index(c))
    })
    .expect("a single emoji always draws")
}

/// The emoji sequence `cluster` drawn as one picture `height` dots tall,
/// in a square cell like a single emoji. `None` if the font has no glyph
/// joining it.
pub fn sequence(cluster: &str, height: usize) -> Option<Rc<Bitmap>> {
    cached(cluster, height, || joined_glyph(cluster))
}

fn cached(key: &str, height: usize, glyph: impl FnOnce() -> Option<u16>) -> Option<Rc<Bitmap>> {
    CACHE.with(|cache| {
        cache
            .borrow_mut()
            .entry((key.to_owned(), height))
            .or_insert_with(|| glyph().map(|g| Rc::new(draw(g, height))))
            .clone()
    })
}

/// Glyph `index` of the emoji font, centred in a square `height` dots a side.
fn draw(index: u16, height: usize) -> Bitmap {
    let px = height as f32 * 0.86;
    let (m, cov) = font().rasterize_indexed(index, px);
    let mut b = Bitmap::new(height, height);
    let ox = (height as i64 - m.width as i64) / 2;
    let oy = (height as i64 - m.height as i64) / 2;
    for y in 0..m.height {
        for x in 0..m.width {
            if cov[y * m.width + x] >= 48 {
                b.ink(ox + x as i64, oy + y as i64);
            }
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequences() {
        assert!(is_sequence("\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}"));
        assert!(is_sequence("\u{1F1EF}\u{1F1F5}"));
        assert!(is_sequence("1\u{FE0F}\u{20E3}"));
        assert!(!is_sequence("\u{1F44D}\u{1F3FD}"));
        assert!(!is_sequence("\u{2764}\u{FE0F}"));
        assert!(!is_sequence("a\u{200D}"));
    }

    #[test]
    fn joins_what_the_font_has() {
        for s in [
            "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
            "\u{1F1EF}\u{1F1F5}",
            "1\u{FE0F}\u{20E3}",
            "\u{1F469}\u{1F3FD}\u{200D}\u{1F4BB}",
            "\u{1F3F4}\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}",
        ] {
            assert!(joined_glyph(s).is_some(), "{s}");
        }
        // A hamburger joined to fries isn't an emoji.
        assert_eq!(joined_glyph("\u{1F354}\u{200D}\u{1F35F}"), None);
    }
}
