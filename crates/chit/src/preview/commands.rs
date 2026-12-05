//! The preview's command table: for each ESC/POS command, its name and
//! what the preview does with it. The preview, the byte listing
//! ([`crate::disasm`]), the printer settings' `lacks` and the generated
//! preview reference (`docs/reference/preview.md`) all read it, so they
//! always agree.
//!
//! How long a command is comes from the wire walker's table
//! ([`crate::wire::command_len`]), which the filter shares: one place says
//! where a command ends, this one says what it means.

use crate::wire::{DLE, ESC, FS, GS};

/// What the preview does with a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// It changes the printout, and the preview draws it.
    Drawn,
    /// It doesn't change the printout (status, drawer, beeper, settings):
    /// skipped without a note.
    Quiet,
    /// It changes the printout but the preview can't draw it: skipped with
    /// a note saying why.
    Noted(&'static str),
}

/// The reference's sections, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Text,
    Lines,
    Position,
    Images,
    Codes,
    PageMode,
    Kanji,
    Printer,
}

impl Group {
    #[cfg(feature = "docs")]
    pub const ALL: [Group; 8] = [
        Group::Text,
        Group::Lines,
        Group::Position,
        Group::Images,
        Group::Codes,
        Group::PageMode,
        Group::Kanji,
        Group::Printer,
    ];

    #[cfg(feature = "docs")]
    pub fn title(self) -> &'static str {
        match self {
            Group::Text => "Text",
            Group::Lines => "Lines, feeds and cuts",
            Group::Position => "Position and margins",
            Group::Images => "Images and logos",
            Group::Codes => "Barcodes and 2D codes",
            Group::PageMode => "Page mode",
            Group::Kanji => "Kanji",
            Group::Printer => "Printer, status and control",
        }
    }
}

/// A byte a row also looks at, past its prefix: the byte at `at` is one of
/// `any`. `label` names it in the reference (`fn`, `cn`, `n`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sel {
    pub at: usize,
    pub label: &'static str,
    pub any: &'static [u8],
}

/// One row of the table: the commands starting with `prefix` (and
/// matching `when`), what they're called and what the preview does with
/// them. The first row that matches a command is its row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    pub prefix: &'static [u8],
    pub when: &'static [Sel],
    pub name: &'static str,
    pub effect: Effect,
    pub group: Group,
}

impl Command {
    fn matches(&self, cmd: &[u8]) -> bool {
        cmd.starts_with(self.prefix)
            && (self.prefix.len() > 1 || cmd.len() == 1)
            && self
                .when
                .iter()
                .all(|s| s.any.contains(&cmd.get(s.at).copied().unwrap_or(0)))
    }

    /// How the command is spelled, as in the preview's notes and the
    /// printer settings' `lacks`: `ESC L`, `GS ( L`.
    pub fn form(&self) -> String {
        spell(self.prefix)
    }

    /// Is it a page-mode command (`lacks = ["page mode"]`)?
    pub fn page_mode(&self) -> bool {
        self.group == Group::PageMode
    }
}

const PAGE_MODE: &str = "page mode isn't previewed, so what follows is drawn as standard mode";
const NV: &str = "stored (NV or downloaded) images aren't previewed";
const MACRO: &str = "macros aren't previewed";

/// The name `lacks` takes for every page-mode command at once.
pub const PAGE_MODE_GROUP: &str = "page mode";

macro_rules! row {
    ([$($p:expr),*], $name:expr, $effect:expr, $group:ident) => {
        Command { prefix: &[$($p),*], when: &[], name: $name, effect: $effect, group: Group::$group }
    };
    ([$($p:expr),*] $($at:literal $label:literal [$($v:expr),*])+, $name:expr, $effect:expr, $group:ident) => {
        Command { prefix: &[$($p),*], when: &[$(Sel { at: $at, label: $label, any: &[$($v),*] }),+], name: $name, effect: $effect, group: Group::$group }
    };
}

use Effect::{Drawn, Noted, Quiet};

/// Every command the preview knows. Order matters only among rows with
/// the same prefix: the first that matches wins.
pub const TABLE: &[Command] = &[
    row!([b'\n'], "line feed", Drawn, Lines),
    row!([b'\t'], "tab", Drawn, Position),
    row!([0x00], "ignored control", Quiet, Printer),
    row!([b'\r'], "ignored control", Quiet, Printer),
    row!([0x0C], "ignored control", Quiet, Printer),
    row!([0x18], "ignored control", Quiet, Printer),
    // ESC
    row!([ESC, b'@'], "reset", Drawn, Printer),
    row!([ESC, b'!'], "print mode", Drawn, Text),
    row!([ESC, b' '], "character spacing", Drawn, Text),
    row!([ESC, b'$'], "absolute position", Drawn, Position),
    row!([ESC, b'\\'], "relative position", Drawn, Position),
    row!([ESC, b'%'], "user characters on/off", Drawn, Text),
    row!([ESC, b'&'], "define user characters", Drawn, Text),
    row!([ESC, b'?'], "cancel user character", Drawn, Text),
    row!([ESC, b'*'], "bit image", Drawn, Images),
    row!([ESC, b'-'], "underline", Drawn, Text),
    row!([ESC, b'2'], "default line spacing", Drawn, Lines),
    row!([ESC, b'3'], "line spacing", Drawn, Lines),
    row!([ESC, b'D'], "tab stops", Drawn, Position),
    row!([ESC, b'E'], "bold", Drawn, Text),
    row!([ESC, b'G'], "double-strike", Drawn, Text),
    row!([ESC, b'J'], "feed dots", Drawn, Lines),
    row!([ESC, b'K'], "reverse feed dots", Drawn, Lines),
    row!([ESC, b'M'], "font", Drawn, Text),
    row!([ESC, b'R'], "international characters", Drawn, Text),
    row!([ESC, b'V'], "90° rotation", Drawn, Text),
    row!([ESC, b'a'], "align", Drawn, Position),
    row!([ESC, b'd'], "feed lines", Drawn, Lines),
    row!([ESC, b'e'], "reverse feed lines", Drawn, Lines),
    row!([ESC, b'i'], "partial cut", Drawn, Lines),
    row!([ESC, b'm'], "partial cut", Drawn, Lines),
    row!([ESC, b'r'], "print colour", Drawn, Text),
    row!([ESC, b't'], "code page", Drawn, Text),
    row!([ESC, b'{'], "upside down", Drawn, Text),
    row!([ESC, b'L'], "page mode", Noted(PAGE_MODE), PageMode),
    // Page-mode settings, ignored in standard mode.
    row!([ESC, b'S'], "standard mode", Quiet, PageMode),
    row!([ESC, b'T'], "page direction", Quiet, PageMode),
    row!([ESC, b'W'], "page area", Quiet, PageMode),
    row!([ESC, 0x0C], "print page", Quiet, PageMode),
    row!([ESC, b'(', b'A'], "beeper", Quiet, Printer),
    row!([ESC, b'B'], "buzzer", Quiet, Printer),
    row!([ESC, b'<'], "return home", Quiet, Printer),
    row!([ESC, b'='], "select peripheral", Quiet, Printer),
    row!([ESC, b'U'], "unidirectional", Quiet, Printer),
    row!([ESC, b'c'], "panel and sensors", Quiet, Printer),
    row!([ESC, b'p'], "drawer kick", Quiet, Printer),
    row!([ESC, b'u'], "status", Quiet, Printer),
    row!([ESC, b'v'], "status", Quiet, Printer),
    // GS
    row!([GS, b'!'], "character size", Drawn, Text),
    row!([GS, b'B'], "inverse", Drawn, Text),
    row!([GS, b'H'], "barcode text", Drawn, Codes),
    row!([GS, b'h'], "barcode height", Drawn, Codes),
    row!([GS, b'w'], "barcode width", Drawn, Codes),
    row!([GS, b'k'], "barcode", Drawn, Codes),
    row!([GS, b'L'], "left margin", Drawn, Position),
    row!([GS, b'W'], "print area width", Drawn, Position),
    row!([GS, b'V'], "cut", Drawn, Lines),
    row!([GS, b'v', b'0'], "raster image", Drawn, Images),
    // `GS 8 L` / `GS ( L`, by `fn`. Stored graphics (fn 69) are drawn from
    // the printer settings' `[logos]`; storing, deleting and listing them
    // change nothing printed.
    row!([GS, b'8', b'L'] 8 "fn" [112, 2, 50, 69], "graphics", Drawn, Images),
    row!([GS, b'8', b'L'] 8 "fn" [0, 1, 48, 49, 51, 64, 65, 66, 67, 68], "graphics", Quiet, Images),
    row!([GS, b'8', b'L'], "graphics", Noted(NV), Images),
    row!([GS, b'(', b'L'] 6 "fn" [112, 2, 50, 69], "graphics", Drawn, Images),
    row!([GS, b'(', b'L'] 6 "fn" [0, 1, 48, 49, 51, 64, 65, 66, 67, 68], "graphics", Quiet, Images),
    row!([GS, b'(', b'L'], "graphics", Noted(NV), Images),
    // `GS ( k`, by `cn`: QR, PDF417 and DataMatrix are drawn; MaxiCode and
    // Aztec are placeholders, with a note. Asking for a symbol's size
    // (fn 82) changes nothing printed.
    row!([GS, b'(', b'k'] 5 "cn" [49] 6 "fn" [82], "QR code", Quiet, Codes),
    row!([GS, b'(', b'k'] 5 "cn" [49], "QR code", Drawn, Codes),
    row!([GS, b'(', b'k'] 5 "cn" [48] 6 "fn" [82], "PDF417", Quiet, Codes),
    row!([GS, b'(', b'k'] 5 "cn" [48], "PDF417", Drawn, Codes),
    row!([GS, b'(', b'k'] 5 "cn" [50] 6 "fn" [82], "MaxiCode", Quiet, Codes),
    row!([GS, b'(', b'k'] 5 "cn" [50], "MaxiCode", Drawn, Codes),
    row!([GS, b'(', b'k'] 5 "cn" [51] 6 "fn" [82], "GS1 DataBar", Quiet, Codes),
    row!([GS, b'(', b'k'] 5 "cn" [51], "GS1 DataBar", Noted("GS1 DataBar and composite symbols aren't previewed"), Codes),
    row!([GS, b'(', b'k'] 5 "cn" [52] 6 "fn" [82], "composite symbol", Quiet, Codes),
    row!([GS, b'(', b'k'] 5 "cn" [52], "composite symbol", Noted("GS1 DataBar and composite symbols aren't previewed"), Codes),
    row!([GS, b'(', b'k'] 5 "cn" [53] 6 "fn" [82], "Aztec code", Quiet, Codes),
    row!([GS, b'(', b'k'] 5 "cn" [53], "Aztec code", Drawn, Codes),
    row!([GS, b'(', b'k'] 5 "cn" [54] 6 "fn" [82], "DataMatrix", Quiet, Codes),
    row!([GS, b'(', b'k'] 5 "cn" [54], "DataMatrix", Drawn, Codes),
    row!([GS, b'(', b'N'] 5 "fn" [48], "character colour", Drawn, Text),
    row!(
        [GS, b'(', b'N'],
        "character effects",
        Noted("background colour and shading aren't previewed"),
        Text
    ),
    row!(
        [GS, b'(', b'A'],
        "test print",
        Noted("the printer's test print isn't previewed"),
        Printer
    ),
    row!(
        [GS, b'(', b'P'],
        "page-mode graphics",
        Noted(PAGE_MODE),
        PageMode
    ),
    row!(
        [GS, b'(', b'Q'],
        "page-mode graphics",
        Noted(PAGE_MODE),
        PageMode
    ),
    row!([GS, b'(', b'C'], "printer setting", Quiet, Printer),
    row!([GS, b'(', b'D'], "printer setting", Quiet, Printer),
    row!([GS, b'(', b'E'], "printer setting", Quiet, Printer),
    row!([GS, b'(', b'H'], "printer setting", Quiet, Printer),
    row!([GS, b'(', b'K'], "printer setting", Quiet, Printer),
    row!([GS, b'(', b'M'], "printer setting", Quiet, Printer),
    row!([GS, b'(', b'z'], "printer setting", Quiet, Printer),
    row!(
        [GS, b'f'],
        "barcode text font",
        Noted("barcode text is drawn in Font A"),
        Codes
    ),
    row!(
        [GS, b'P'],
        "motion units",
        Noted("positions are drawn in dots, whatever the motion units"),
        Position
    ),
    row!([GS, b'*'], "define downloaded image", Quiet, Images),
    row!([GS, b'/'], "print downloaded image", Noted(NV), Images),
    row!([GS, b':'], "macro", Noted(MACRO), Printer),
    row!([GS, b'^'], "macro", Noted(MACRO), Printer),
    row!([GS, b'$'], "page-mode position", Quiet, PageMode),
    row!([GS, b'\\'], "page-mode position", Quiet, PageMode),
    row!([GS, b'a'], "status", Quiet, Printer),
    row!([GS, b'r'], "status", Quiet, Printer),
    row!([GS, b'I'], "status", Quiet, Printer),
    row!([GS, b'j'], "status", Quiet, Printer),
    row!([GS, b'g'], "status", Quiet, Printer),
    row!([GS, b'b'], "smoothing", Quiet, Printer),
    row!([GS, b'E'], "printer setting", Quiet, Printer),
    row!([GS, b'T'], "printer setting", Quiet, Printer),
    row!([GS, b'c'], "printer setting", Quiet, Printer),
    // FS
    // Two-byte characters are read in the printer settings' `double_byte`
    // set, and drawn from their `fallback` fonts.
    row!([FS, b'&'], "kanji mode on", Drawn, Kanji),
    row!([FS, b'C'], "kanji code system", Drawn, Kanji),
    row!([FS, b'.'], "kanji mode off", Drawn, Kanji),
    row!([FS, b'!'], "kanji print mode", Drawn, Kanji),
    row!([FS, b'-'], "kanji underline", Drawn, Kanji),
    row!([FS, b'S'], "kanji spacing", Drawn, Kanji),
    row!([FS, b'W'], "kanji quadruple size", Drawn, Kanji),
    row!([FS, b'2'], "define kanji", Quiet, Kanji),
    row!([FS, b'(', b'A'], "kanji type", Quiet, Kanji),
    row!([FS, b'(', b'E'], "receipt enhancement", Quiet, Printer),
    row!(
        [FS, b'(', b'C'],
        "code conversion",
        Noted("UTF-8 code conversion isn't previewed, so bytes are read as the code page"),
        Text
    ),
    row!([FS, b'q'], "define NV images", Quiet, Images),
    // Drawn from the printer settings' `[logos]`.
    row!([FS, b'p'], "print NV image", Drawn, Images),
    row!([DLE, 0x04], "real-time command", Quiet, Printer),
    row!([DLE, 0x05], "real-time command", Quiet, Printer),
    row!([DLE, 0x14], "real-time command", Quiet, Printer),
];

/// The command at the start of `cmd` (one whole command, as
/// [`crate::wire::command_len`] measures it). `None` for one the table
/// doesn't know, which the preview notes.
pub fn lookup(cmd: &[u8]) -> Option<&'static Command> {
    TABLE.iter().find(|c| c.matches(cmd))
}

/// How a command is spelled in a note and in `lacks`: `ESC Z`, `GS ( L`,
/// `control byte 07`.
pub fn spell(cmd: &[u8]) -> String {
    let ch = |b: u8| {
        if b.is_ascii_graphic() {
            (b as char).to_string()
        } else if b == b' ' {
            "SP".into()
        } else {
            format!("{b:02X}")
        }
    };
    let prefix = match cmd[0] {
        ESC => "ESC",
        GS => "GS",
        FS => "FS",
        DLE => "DLE",
        b => return format!("control byte {b:02X}"),
    };
    let Some(&b) = cmd.get(1) else {
        return prefix.into();
    };
    let mut s = format!("{prefix} {}", ch(b));
    if matches!(b, b'(' | b'8') {
        if let Some(&c) = cmd.get(2) {
            s += &format!(" {}", ch(c));
        }
    }
    s
}

/// Is `name` something the printer settings' `lacks` can list: a
/// command's form from the table (`GS ( L`, `ESC L`), or `page mode`?
/// Single control bytes can't be lacked.
pub fn lackable(name: &str) -> bool {
    name == PAGE_MODE_GROUP || TABLE.iter().any(|c| c.prefix.len() > 1 && c.form() == name)
}

/// Every name `lacks` can list, for "did you mean" hints.
pub fn lackable_names() -> Vec<String> {
    std::iter::once(PAGE_MODE_GROUP.to_string())
        .chain(
            TABLE
                .iter()
                .filter(|c| c.prefix.len() > 1)
                .map(|c| c.form()),
        )
        .collect()
}

/// Does `lacks` (the printer settings' list) include command `c`?
pub fn lacked(c: &Command, lacks: &[String]) -> bool {
    lacks
        .iter()
        .any(|l| (c.page_mode() && l == PAGE_MODE_GROUP) || (c.prefix.len() > 1 && *l == c.form()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_command_has_a_length() {
        // The table only lists commands the walker can measure.
        for cmd in [
            &[ESC, b'$', 0, 0][..],
            &[ESC, b'{', 1],
            &[GS, b'L', 0, 0],
            &[GS, b'(', b'L', 2, 0, 48, 50],
            &[FS, b'.'],
        ] {
            assert!(lookup(cmd).is_some());
            assert!(
                matches!(crate::wire::command_len(cmd, 0), crate::wire::Len::Whole(n) if n == cmd.len()),
                "{cmd:02X?}"
            );
        }
    }

    #[test]
    fn unknown_is_none() {
        assert_eq!(lookup(&[ESC, b'Z']), None);
        assert_eq!(lookup(&[GS, b'(', b'J', 0, 0]), None);
        assert_eq!(lookup(&[GS, b'(', b'k', 3, 0, 55, 81, 0]), None);
        // A control byte is one byte long.
        assert_eq!(lookup(b"\nx"), None);
    }

    #[test]
    fn sub_bytes_pick_the_row() {
        assert_eq!(
            lookup(&[GS, b'(', b'L', 6, 0, 48, 69, b'A', b'1', 1, 1])
                .unwrap()
                .effect,
            Effect::Drawn
        );
        assert_eq!(
            lookup(&[GS, b'(', b'L', 2, 0, 48, 64]).unwrap().effect,
            Effect::Quiet
        );
        assert_eq!(
            lookup(&[GS, b'(', b'L', 2, 0, 48, 83]).unwrap().effect,
            Effect::Noted(NV)
        );
        let size = lookup(&[GS, b'(', b'k', 3, 0, 48, 82, 48]).unwrap();
        assert_eq!((size.name, size.effect), ("PDF417", Effect::Quiet));
    }

    #[test]
    fn lacks_names() {
        for ok in ["GS ( L", "ESC L", "FS p", "GS v", "ESC SP", "page mode"] {
            assert!(lackable(ok), "{ok}");
        }
        for bad in ["GS(L", "gs ( l", "graphics", "control byte 0A", "ESC Z", ""] {
            assert!(!lackable(bad), "{bad}");
        }
        let lacks = ["page mode".to_owned()];
        assert!(lacked(lookup(&[GS, b'$', 0, 0]).unwrap(), &lacks));
        assert!(!lacked(lookup(&[GS, b'L', 0, 0]).unwrap(), &lacks));
        assert!(lacked(
            lookup(&[GS, b'8', b'L', 2, 0, 0, 0, 48, 50]).unwrap(),
            &["GS 8 L".to_owned()]
        ));
        assert!(!lacked(
            lookup(&[GS, b'8', b'L', 2, 0, 0, 0, 48, 50]).unwrap(),
            &["GS ( L".to_owned()]
        ));
    }
}
