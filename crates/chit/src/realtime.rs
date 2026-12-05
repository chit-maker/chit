//! Real-time commands: bytes a printer acts on wherever it finds them.
//!
//! `DLE EOT n` (status), `DLE ENQ n` (recover, clear buffers) and `DLE DC4
//! fn …` (open the cash drawer, power off, clear buffers) are read as soon
//! as they arrive, even in the middle of another command's data: Epson's
//! "Notes of Real-time Commands" say so, and printers do it (one tested
//! answered status requests hidden in a photo's raster data).
//! So chit never sends `10 04`, `10 05` or `10 14` it didn't mean to,
//! whatever follows: in pictures it clears a dot to break one, in barcode
//! and QR data it's an error, in `{raw}` a warning, and anywhere else a
//! bug ([`crate::emit`] scans every block it makes).

/// `DLE`, the first byte of every real-time command.
pub const DLE: u8 = 0x10;

/// Does `a b` start a real-time command? `DLE` then `EOT`, `ENQ` or `DC4`.
pub fn starts(a: u8, b: u8) -> bool {
    a == DLE && matches!(b, 0x04 | 0x05 | 0x14)
}

/// Where in `bytes` a real-time command starts (each `DLE` of one).
pub fn find(bytes: &[u8]) -> impl Iterator<Item = usize> + '_ {
    bytes
        .windows(2)
        .enumerate()
        .filter(|(_, w)| starts(w[0], w[1]))
        .map(|(i, _)| i)
}

/// The real-time command starting at `bytes[i]`, in words: its name, its
/// function byte if there is one, and what it does.
pub fn describe(bytes: &[u8], i: usize) -> String {
    let arg = bytes.get(i + 2).copied();
    let n = arg.map(|n| format!(" {n}")).unwrap_or_default();
    match bytes.get(i + 1) {
        Some(0x04) => format!("DLE EOT{n}: asks for the printer's status"),
        Some(0x05) => match arg {
            Some(1) => "DLE ENQ 1: recovers from an error and carries on".into(),
            Some(2) => "DLE ENQ 2: recovers from an error and clears the buffers".into(),
            _ => format!("DLE ENQ{n}: a real-time request to the printer"),
        },
        _ => match arg {
            Some(1) => "DLE DC4 1: opens the cash drawer".into(),
            Some(2) => "DLE DC4 2: turns the printer off".into(),
            Some(3) => "DLE DC4 3: sounds the buzzer".into(),
            Some(7) => "DLE DC4 7: sends a status back".into(),
            Some(8) => "DLE DC4 8: clears the buffers".into(),
            _ => format!("DLE DC4{n}: a real-time command"),
        },
    }
}

/// Like [`describe`], but a status request or recovery is named without its
/// argument, so the many a picture can hold count as one kind.
pub fn kind(bytes: &[u8], i: usize) -> String {
    match bytes.get(i + 1) {
        Some(0x04) => "DLE EOT: a status request".into(),
        Some(0x05) => "DLE ENQ: a real-time request (recover, clear buffers)".into(),
        _ => describe(bytes, i),
    }
}

/// The real-time commands that `bytes` would hold, named once each, for a
/// message: "DLE DC4 1: opens the cash drawer; DLE EOT 1: …".
pub fn describe_all(bytes: &[u8]) -> String {
    let mut seen: Vec<String> = Vec::new();
    for i in find(bytes) {
        let d = describe(bytes, i);
        if !seen.contains(&d) {
            seen.push(d);
        }
    }
    seen.join("; ")
}

/// A real-time command hidden in one ESC/POS command `cmd` (whole, as
/// [`crate::wire::command_len`] measures it): starting inside it after its
/// first byte, or made by its last byte and `next`, the byte after it. A
/// real-time command on its own (`cmd` is `DLE EOT n`) isn't hidden. Where
/// it starts in `cmd`, and in words.
pub fn hidden(cmd: &[u8], next: Option<u8>) -> Option<(usize, String)> {
    if cmd.len() < 2 {
        return None;
    }
    let mut with_next = cmd.to_vec();
    with_next.extend(next);
    let at = find(&with_next).find(|&i| i >= 1 && i < cmd.len());
    at.map(|i| (i, kind(&with_next, i)))
}

/// Break every real-time command in `data`, a picture's dots, by clearing
/// the one dot of its `DLE` byte (`0x10`, one black dot among seven white,
/// so in a light patch: taking away a lone dot shows least, and `0x00` can
/// start nothing). `next` is the byte sent after the data, if known, and a
/// last `0x10` before a byte that would complete a command is cleared too.
/// Returns where each cleared byte was.
pub fn clear(data: &mut [u8], next: Option<u8>) -> Vec<usize> {
    let mut cleared = Vec::new();
    for i in 0..data.len() {
        let after = data.get(i + 1).copied().or(next);
        if after.is_some_and(|b| starts(data[i], b)) {
            data[i] = 0;
            cleared.push(i);
        }
    }
    cleared
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_and_names() {
        let b = [
            0x00, 0x10, 0x14, 0x01, 0x00, 0x08, 0x10, 0x04, 0x01, 0x10, 0x10,
        ];
        assert_eq!(find(&b).collect::<Vec<_>>(), [1, 6]);
        assert_eq!(describe(&b, 1), "DLE DC4 1: opens the cash drawer");
        assert_eq!(
            describe_all(&b),
            "DLE DC4 1: opens the cash drawer; DLE EOT 1: asks for the printer's status"
        );
    }

    #[test]
    fn clears_one_dot_each() {
        let mut d = [0x10, 0x14, 0x10, 0x10, 0x05, 0x10];
        assert_eq!(clear(&mut d, Some(0x04)), [0, 3, 5]);
        assert_eq!(d, [0x00, 0x14, 0x10, 0x00, 0x05, 0x00]);
        assert_eq!(find(&d).count(), 0);
        // A last 0x10 before a command's first byte stays.
        let mut d = [0xFF, 0x10];
        assert!(clear(&mut d, Some(0x1D)).is_empty());
    }
}
