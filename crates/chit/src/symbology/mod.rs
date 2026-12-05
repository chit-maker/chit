//! Barcode symbologies: each one's encoding tables, check characters, and
//! the modules (its narrowest bars and spaces) it draws.
//!
//! These are the one copy of the rules, used by the barcode feature (to
//! check `{barcode}` data and draw it as a picture) and by the preview (to
//! draw the barcodes in any program's `GS k` bytes), so the preview draws
//! the same bars the printer is sent. How each side reads its input stays
//! with it: `{barcode}`'s options and its choice of Code 128 code sets in
//! the feature, Epson's `GS k` data forms in the preview.

pub mod codabar;
pub mod code128;
pub mod code39;
pub mod code93;
pub mod ean;
pub mod itf;

/// Modules written as `0` and `1`, `1` a bar.
fn bits(s: &str) -> Vec<bool> {
    s.chars().map(|c| c == '1').collect()
}

/// Alternate bars and spaces of the given widths in modules, starting
/// with a bar.
fn widths(w: impl IntoIterator<Item = usize>, out: &mut Vec<bool>) {
    for (i, n) in w.into_iter().enumerate() {
        out.extend(std::iter::repeat_n(i % 2 == 0, n));
    }
}

/// [`widths`] written as digits, as in `"212222"`.
fn digit_widths(s: &str, out: &mut Vec<bool>) {
    widths(s.chars().map(|c| c.to_digit(10).unwrap() as usize), out);
}
