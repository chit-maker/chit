//! The ESC/POS bytes for stored logos, and the printer's replies to them.
//!
//! From Epson's manuals (TM-T90, TM-T88III): what isn't confirmed on a
//! printer yet is marked *(check)*.

use super::Key;
#[cfg(any(test, feature = "logos"))]
use crate::raster::Bitmap;
#[cfg(feature = "logos")]
use crate::wire::DLE;
use crate::wire::{FS, GS};

#[cfg(feature = "logos")]
/// The largest NV graphics (`GS ( L`): 8192 x 2304 dots.
pub const GRAPHICS_MAX: (usize, usize) = (8192, 2304);
#[cfg(feature = "logos")]
/// The largest NV bit image (`FS q`): 1023 x 288 bytes, 8184 x 2304 dots.
pub const BIT_IMAGE_MAX: (usize, usize) = (1023 * 8, 288 * 8);

/// Print a stored logo, `size` (across, down) each 1 or 2.
/// A number is `FS p n m`; two characters are `GS ( L` fn 69.
pub fn print(key: Key, size: (u8, u8)) -> Vec<u8> {
    match key {
        Key::Number(n) => vec![FS, b'p', n, (size.0 - 1) | (size.1 - 1) << 1],
        Key::Code([a, b]) => vec![GS, b'(', b'L', 6, 0, 48, 69, a, b, size.0, size.1],
    }
}

#[cfg(any(test, feature = "logos"))]
/// Store `bmp` as NV graphics under `key` (fn 67, raster format, one
/// colour). Over 65535 bytes the same body goes in `GS 8 L`.
pub fn define_graphics(key: [u8; 2], bmp: &Bitmap) -> Vec<u8> {
    let (_, data) = bmp.pack_rows();
    let mut out = graphics_header(key, bmp.w, bmp.h);
    out.extend_from_slice(&data);
    out
}

/// The bytes before the data of [`define_graphics`] for a `w` x `h` logo.
pub fn graphics_header(key: [u8; 2], w: usize, h: usize) -> Vec<u8> {
    let len = 11 + w.div_ceil(8) * h;
    let mut out = if len <= 0xFFFF {
        vec![GS, b'(', b'L', len as u8, (len >> 8) as u8]
    } else {
        let mut v = vec![GS, b'8', b'L'];
        v.extend_from_slice(&(len as u32).to_le_bytes());
        v
    };
    out.extend([
        48,
        67,
        48,
        key[0],
        key[1],
        1,
        w as u8,
        (w >> 8) as u8,
        h as u8,
        (h >> 8) as u8,
        49,
    ]);
    out
}

#[cfg(feature = "logos")]
/// Delete one NV graphics logo (fn 66).
pub fn delete_graphics(key: [u8; 2]) -> Vec<u8> {
    vec![GS, b'(', b'L', 4, 0, 48, 66, key[0], key[1]]
}

#[cfg(feature = "logos")]
/// Delete every NV graphics logo (fn 65, "CLR").
pub fn delete_all_graphics() -> Vec<u8> {
    vec![GS, b'(', b'L', 5, 0, 48, 65, b'C', b'L', b'R']
}

#[cfg(feature = "logos")]
/// Ask for the keys of the NV graphics held (fn 64, "KC").
pub fn list_graphics() -> Vec<u8> {
    vec![GS, b'(', b'L', 4, 0, 48, 64, b'K', b'C']
}

#[cfg(feature = "logos")]
/// Ask for the NV graphics memory left, in bytes (fn 51).
pub fn free_space() -> Vec<u8> {
    vec![GS, b'(', b'L', 2, 0, 48, 51]
}

#[cfg(feature = "logos")]
/// Ask for the printer status (`DLE EOT 1`). Its answer after a write says
/// the printer has finished writing.
pub const STATUS: [u8; 3] = [DLE, 4, 1];

#[cfg(any(test, feature = "logos"))]
/// Store the numbered logos 1..n with one `FS q`, which replaces every one
/// the printer held. Each is a multiple of 8 dots each way (see
/// [`super::pad8`]); data goes by columns, top byte first, top dot in the
/// high bit.
pub fn define_bit_images(images: &[Bitmap]) -> Vec<u8> {
    let mut out = vec![FS, b'q', images.len() as u8];
    for b in images {
        let (x, y) = (b.w / 8, b.h / 8);
        out.extend([x as u8, (x >> 8) as u8, y as u8, (y >> 8) as u8]);
        for col in 0..b.w {
            for row in 0..y {
                let mut byte = 0u8;
                for bit in 0..8 {
                    if b.get(col, row * 8 + bit) {
                        byte |= 0x80 >> bit;
                    }
                }
                out.push(byte);
            }
        }
    }
    out
}

#[cfg(feature = "logos")]
/// The bytes an NV graphics logo takes, for the free-space check: its
/// define command's body.
pub fn graphics_size(bmp: &Bitmap) -> usize {
    11 + bmp.w.div_ceil(8) * bmp.h
}

#[cfg(feature = "logos")]
/// A number reply to fn 48 or 51: `37 id digits NUL`. Returns the number
/// (or why it isn't one) and the bytes it took, or `None` if it hasn't all
/// arrived.
pub fn parse_number(buf: &[u8], id: u8) -> Option<(Result<usize, String>, usize)> {
    let start = buf.windows(2).position(|w| w == [0x37, id])?;
    let end = buf[start..].iter().position(|&b| b == 0)? + start;
    let digits = &buf[start + 2..end];
    let n = std::str::from_utf8(digits)
        .ok()
        .and_then(|s| s.parse().ok());
    Some((
        n.ok_or_else(|| format!("the printer's reply isn't a number: {digits:02X?}")),
        end + 1,
    ))
}

#[cfg(feature = "logos")]
/// One block of the key list (fn 64): `37 72 status keys… NUL`, status 40
/// for the last block, 41 if more follow. Returns the keys, whether more
/// follow, and the bytes it took; `None` if it hasn't all arrived.
pub fn parse_key_block(buf: &[u8]) -> Option<(Vec<[u8; 2]>, bool, usize)> {
    let start = buf.windows(2).position(|w| w == [0x37, 0x72])?;
    let more = *buf.get(start + 2)? == 0x41;
    let end = buf[start + 3..].iter().position(|&b| b == 0)? + start + 3;
    let keys = buf[start + 3..end].as_chunks::<2>().0.to_vec();
    Some((keys, more, end + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_commands() {
        assert_eq!(print(Key::Number(2), (1, 1)), [FS, b'p', 2, 0]);
        assert_eq!(print(Key::Number(2), (2, 1)), [FS, b'p', 2, 1]);
        assert_eq!(print(Key::Number(2), (1, 2)), [FS, b'p', 2, 2]);
        assert_eq!(print(Key::Number(2), (2, 2)), [FS, b'p', 2, 3]);
        assert_eq!(
            print(Key::Code(*b"A1"), (2, 1)),
            [GS, b'(', b'L', 6, 0, 48, 69, b'A', b'1', 2, 1]
        );
    }

    #[test]
    fn define_graphics_bytes() {
        let mut b = Bitmap::new(9, 2);
        b.ink(0, 0);
        b.ink(8, 1);
        let v = define_graphics(*b"A1", &b);
        // p = 11 + 2 rows of 2 bytes: a row is the width in whole bytes.
        assert_eq!(
            v,
            [GS, b'(', b'L', 15, 0, 48, 67, 48, b'A', b'1', 1, 9, 0, 2, 0, 49, 0x80, 0, 0, 0x80]
        );
        // Over 65535 bytes: GS 8 L with a four-byte length.
        let big = define_graphics(*b"A1", &Bitmap::new(800, 700));
        assert_eq!(&big[..3], [GS, b'8', b'L']);
        assert_eq!(big[3..7], 70011u32.to_le_bytes());
        assert_eq!(big.len(), 7 + 11 + 100 * 700);
    }

    #[test]
    fn define_bit_images_bytes() {
        let mut b = Bitmap::new(8, 16);
        b.ink(0, 0);
        b.ink(1, 15);
        let v = define_bit_images(&[b.clone(), b]);
        assert_eq!(&v[..3], [FS, b'q', 2]);
        // x = 1, y = 2, then 8 columns of 2 bytes.
        assert_eq!(&v[3..7], [1, 0, 2, 0]);
        assert_eq!(&v[7..11], [0x80, 0, 0, 0x01]);
        assert_eq!(v.len(), 3 + 2 * (4 + 16));
        // The wire walker measures it the same.
        assert_eq!(
            crate::wire::command_len(&v, 0),
            crate::wire::Len::Whole(v.len())
        );
    }

    #[cfg(feature = "logos")]
    #[test]
    fn replies() {
        assert_eq!(
            parse_number(b"\x37\x33123456\x00", 0x33),
            Some((Ok(123456), 9))
        );
        assert_eq!(parse_number(b"\x37\x3312", 0x33), None);
        assert!(matches!(
            parse_number(b"\x37\x33x\x00", 0x33),
            Some((Err(_), 4))
        ));
        assert_eq!(
            parse_key_block(b"\x37\x72\x41A1B2\x00"),
            Some((vec![*b"A1", *b"B2"], true, 8))
        );
        assert_eq!(
            parse_key_block(b"\x37\x72\x40\x00"),
            Some((vec![], false, 4))
        );
        assert_eq!(parse_key_block(b"\x37\x72\x40A1"), None);
    }
}
