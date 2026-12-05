//! Images: raster (`GS v 0`), graphics (`GS ( L` / `GS 8 L`), bit images
//! (`ESC *`) and user-defined characters (`ESC &`).

use super::page::Ink;
use crate::raster::Bitmap;

/// Rows of `bytes_w` bytes each, leftmost dot in the high bit.
pub fn rows(data: &[u8], bytes_w: usize, h: usize) -> Bitmap {
    let mut bmp = Bitmap::new(bytes_w * 8, h);
    for y in 0..h {
        for x in 0..bytes_w * 8 {
            if data
                .get(y * bytes_w + x / 8)
                .is_some_and(|byte| byte & (0x80 >> (x % 8)) != 0)
            {
                bmp.ink(x as i64, y as i64);
            }
        }
    }
    bmp
}

/// Columns of `bytes_h` bytes each, top dot in the high bit.
fn columns(data: &[u8], w: usize, bytes_h: usize) -> Bitmap {
    let mut bmp = Bitmap::new(w, bytes_h * 8);
    for x in 0..w {
        for y in 0..bytes_h * 8 {
            if data
                .get(x * bytes_h + y / 8)
                .is_some_and(|byte| byte & (0x80 >> (y % 8)) != 0)
            {
                bmp.ink(x as i64, y as i64);
            }
        }
    }
    bmp
}

/// `GS v 0 m xL xH yL yH d...`: a raster image, `m` doubling width (bit 0)
/// and height (bit 1).
pub fn raster(cmd: &[u8]) -> Bitmap {
    let at = |k: usize| cmd.get(k).copied().unwrap_or(0) as usize;
    let (bw, h) = (at(4) | at(5) << 8, at(6) | at(7) << 8);
    let img = rows(cmd.get(8..).unwrap_or_default(), bw, h);
    let m = at(3) % 48;
    if m == 0 {
        img
    } else {
        img.scaled(1 + (m & 1), 1 + (m >> 1 & 1))
    }
}

/// `ESC * m nL nH d...`: a bit image that goes on the line. 8-dot modes
/// (0, 1) are a third of the vertical density, so each dot is 3 tall;
/// single density (0, 32) is half the horizontal, so each dot is 2 wide.
pub fn bit_image(cmd: &[u8]) -> Bitmap {
    let at = |k: usize| cmd.get(k).copied().unwrap_or(0) as usize;
    let (m, n) = (at(2), at(3) | at(4) << 8);
    let tall = m >= 32;
    let img = columns(
        cmd.get(5..).unwrap_or_default(),
        n,
        if tall { 3 } else { 1 },
    );
    let sx = if m == 0 || m == 32 { 2 } else { 1 };
    img.scaled(sx, if tall { 1 } else { 3 })
}

/// Graphics stored with `GS ( L` / `GS 8 L` fn 112, waiting for fn 50 to
/// print them.
#[derive(Default)]
pub struct Graphics {
    stored: Vec<(Bitmap, Ink)>,
}

impl Graphics {
    /// One graphics command's body (from `m fn`). Returns what to print, if
    /// it's a print.
    pub fn command(&mut self, body: &[u8]) -> Option<Vec<(Bitmap, Ink)>> {
        let at = |k: usize| body.get(k).copied().unwrap_or(0) as usize;
        match at(1) {
            112 => {
                // m fn a bx by c xL xH yL yH d...
                let (bx, by, c) = (at(3).clamp(1, 2), at(4).clamp(1, 2), at(5));
                let (w, h) = (at(6) | at(7) << 8, at(8) | at(9) << 8);
                let img = rows(body.get(10..).unwrap_or_default(), w.div_ceil(8), h)
                    .crop(0, 0, w, h)
                    .scaled(bx, by);
                // Colour 1 starts a new picture; colour 2 (red) adds to it.
                let ink = if c == 50 { Ink::Red } else { Ink::Black };
                if ink == Ink::Black {
                    self.stored.clear();
                }
                self.stored.retain(|(_, i)| *i != ink);
                self.stored.push((img, ink));
                None
            }
            2 | 50 => Some(std::mem::take(&mut self.stored)),
            _ => None,
        }
    }
}

/// User-defined characters (`ESC &`), and whether they're on (`ESC %`).
#[derive(Default)]
pub struct UserChars {
    pub on: bool,
    chars: std::collections::HashMap<u8, Bitmap>,
}

impl UserChars {
    /// `ESC & y c1 c2 [x d1...d(y*x)]...`: define characters c1 to c2,
    /// each x dots wide and y bytes tall, by columns.
    pub fn define(&mut self, cmd: &[u8]) {
        let at = |k: usize| cmd.get(k).copied().unwrap_or(0) as usize;
        let (y, c1, c2) = (at(2), at(3), at(4));
        let mut k = 5;
        for c in c1..=c2 {
            let x = at(k);
            let data = cmd
                .get(k + 1..(k + 1 + x * y).min(cmd.len()))
                .unwrap_or_default();
            self.chars.insert(c as u8, columns(data, x, y));
            k += 1 + x * y;
        }
    }

    /// `ESC ? n`: forget character n.
    pub fn cancel(&mut self, c: u8) {
        self.chars.remove(&c);
    }

    /// Character `b`'s dots, if user characters are on and it's defined.
    pub fn get(&self, b: u8) -> Option<&Bitmap> {
        self.chars.get(&b).filter(|_| self.on)
    }
}
