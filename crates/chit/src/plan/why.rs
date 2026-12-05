//! Why a piece prints as it does: each reason a value to match on (its
//! [`Cause`]) with the sentence `chit explain` prints for it.

/// A kind of reason, named by a code that never changes meaning: what a
/// program matches on. The sentence beside it says the particulars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cause {
    pub code: &'static str,
    /// What it means, in a line, for the reference.
    pub about: &'static str,
}

macro_rules! causes {
    ($($konst:ident = $code:literal $about:literal;)*) => {
        $(
            #[doc = $about]
            pub const $konst: Cause = Cause { code: $code, about: $about };
        )*
        /// Every cause, in order.
        pub const ALL: &[Cause] = &[$($konst),*];
    };
}

pub use causes::*;

/// Every reason's cause, as [`Reason::cause`] holds it: compare a reason's
/// cause with one of these (`r.cause == chit::causes::OUTLINE_FONT`), or
/// with its code (`r.cause.code == "outline-font"`).
pub mod causes {
    use super::Cause;

    causes! {
        // A line of text is drawn because of what's in it.
        RASTER_ALWAYS = "raster-always" "`raster=always` is in force";
        MISSING_CHARACTER = "missing-character" "a character none of the printer's code pages (or its double-byte set) has";
        OUTLINE_FONT = "outline-font" "text in an outline font";
        RASTER_FONT = "raster-font" "text in a font chit draws, such as `spleen`";
        SHRUNK = "shrunk" "text smaller than the printer's own fonts";
        ITALIC = "italic" "italic text: the printer has no italic";
        STRIKE = "strike" "struck-through text: the printer has no strike";
        RAISED = "raised" "text or an icon raised off the baseline (`vpos`)";
        COMBINING_MARK = "combining-mark" "a mark drawn over its letter";
        EMOJI = "emoji" "an emoji, always drawn";
        FIELD = "field" "a `{field}`, a drawn box";
        GAP = "gap" "a gap spaces can't make, on a printer without `ESC $`";
        ICON = "icon" "an icon that can't be the printer's own characters: not whole characters at its size, in a font other than `mono`, or more than the printer can define";
        NO_DEFINED_CHARACTERS = "no-defined-characters" "an icon, on a printer that can't define characters (`ESC &`)";
        DRAWN = "drawn" "a part of a line that's always drawn, such as a rounded corner";
        BOX_LINES_JOINED = "box-lines-joined" "lines of box-drawing characters, drawn so they join: the settings don't say the printer's own join (`native_box_lines`), or it steps more than 24 dots a line (`min_line_dots`)";
        // Said of a line, native or drawn, besides why.
        DEFINED_CHARACTERS = "defined-characters" "icons printed as characters chit defines on the printer (`ESC &`)";
        DOUBLE_BYTE = "double-byte" "the printer's own full-width characters, from its double-byte set";
        CODE_PAGE = "code-page" "characters from a code page other than the first the printer lists";
        SPACING = "spacing" "lines spaced apart (`spacing=`), or lines of box-drawing characters kept 24 dots apart so they join";
        BOX_LINES_GAP = "box-lines-gap" "lines of box-drawing characters that won't join, kept native by `raster=never`: the printer steps more than 24 dots a line";    DEGRADED = "degraded" "under `raster=never`, printed as near as the printer's own characters allow; the next reason says what needed drawing";
        GROWN = "grown" "a drawn line made taller, so none of its ink is cut";
        // A picture: why the tag that made it is drawn.
        IMAGE = "image" "an `{image}`: pictures are always drawn";
        CANVAS = "canvas" "a `{canvas}`";
        DRAWING = "drawing" "a `{draw}`";
        TURN = "turn" "a turned block (`{turn}`) drawn as one picture: on its side (90 or 270), or inside another turn";
        NO_UPSIDE_DOWN = "no-upside-down" "a `{turn 180}`, on a printer whose settings don't give it upside-down mode (`native_upside_down`)";
        TURN_ALL_DRAWN = "turn-all-drawn" "a `{turn 180}` with no text the printer could print itself: one picture is simpler";
        LAYER = "layer" "a block with a layer (`behind=` or `front=`)";
        RULE = "rule" "a `{rule}` its style, height or icon makes a drawing";
        BOX = "box" "a `{box}` the printer's box-drawing characters can't make";
        ROTATED_CELL = "rotated-cell" "a table cell turned with `rotate=`";
        TABLE_SPACED_LINES = "table-spaced-lines" "a table whose lines are spaced apart";
        TABLE_LAYER = "table-layer" "a table with a cell that has a layer";
        TABLE_FILLED = "table-filled" "a table with a filled cell";
        TABLE_PICTURE = "table-picture" "a table with a picture or a turned cell";
        TABLE_OFF_GRID = "table-off-grid" "a table with a column width that isn't whole characters";
        TABLE_IN_DRAWN_BLOCK = "table-in-drawn-block" "a table inside a block that's drawn";
        TABLE_TALL = "table-tall" "a table with text taller than a line";
        TABLE_REACHING = "table-reaching" "a table with lines down it and text whose ink reaches past its line";
        TABLE_OFF_CENTRE = "table-off-centre" "a table with a middle cell that can't be centred in whole lines";
        TABLE_SPREAD = "table-spread" "a table whose lines are spaced apart, so its lines are drawn to join";
        LOGO_NOT_STORED = "logo-not-stored" "a `{logo}` the printer doesn't hold (`stored = false`)";
        LOGO_NO_GRAPHICS = "logo-no-graphics" "a `{logo}` with a two-character key, on a printer that lacks `GS ( L`";
        QR_LENGTH = "qr-length" "a QR code whose length would make a printer command";
        BARCODE_BRACE = "barcode-brace" "a Code 128 barcode whose data holds `{`: printers misread it in their own";
        NO_NATIVE_CODE = "no-native-code" "a QR code or barcode, on a printer whose settings don't say it makes its own (`native_qr`, `native_barcode`)";
        // In a `{turn 180}` sent upside down (`ESC {`).
        UPSIDE_DOWN = "upside-down" "a line in a `{turn 180}`, turned by the printer in upside-down mode (`ESC {`)";
        TURN_FLIPPED = "turn-flipped" "a picture or drawn line in a `{turn 180}` sent upside down: chit turns it, as the printer doesn't turn pictures";
        TURN_CODE = "turn-code" "a barcode, QR code or stored logo in a `{turn 180}` sent upside down: drawn turned, as not every printer turns its own";
        // Raw bytes.
        RAW_KEEPS_SETTINGS = "raw-keeps-settings" "`{raw}` bytes that change no print settings";
        RAW_UNKNOWN = "raw-unknown" "`{raw}` bytes chit doesn't understand";
    }
}

/// One reason, as `chit explain` gives it: its cause, and the sentence
/// with the particulars.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reason {
    pub cause: Cause,
    pub text: String,
}

impl Reason {
    pub(crate) fn new(cause: Cause, text: impl Into<String>) -> Reason {
        Reason {
            cause,
            text: text.into(),
        }
    }
}

/// Reasons as `chit explain` prints them: one after another, `; ` between,
/// and a [`DEGRADED`] line's reason after a colon.
pub fn sentence(reasons: &[Reason]) -> String {
    let mut s = String::new();
    let mut after = "";
    for r in reasons {
        s += after;
        s += &r.text;
        after = if r.cause == DEGRADED { ": " } else { "; " };
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_names_and_never_shared() {
        for (i, c) in ALL.iter().enumerate() {
            assert!(
                c.code
                    .chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch == '-'),
                "{}",
                c.code
            );
            assert!(
                !ALL[..i].iter().any(|d| d.code == c.code),
                "{} twice",
                c.code
            );
        }
    }

    #[test]
    fn a_degraded_line_says_what_needed_drawing() {
        let rs = [
            Reason::new(DEGRADED, "degraded"),
            Reason::new(ITALIC, "italic"),
            Reason::new(DEFINED_CHARACTERS, "icons as defined characters"),
        ];
        assert_eq!(
            sentence(&rs),
            "degraded: italic; icons as defined characters"
        );
    }
}
