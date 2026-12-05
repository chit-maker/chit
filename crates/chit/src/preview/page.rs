//! The paper: a strip that grows as it's printed on, in black and, for
//! two-colour printers, red, and where it was cut.

use crate::raster::Bitmap;

/// An ink colour: `ESC r`, `GS ( N` and the colour of stored graphics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Ink {
    #[default]
    Black,
    Red,
}

/// One colour's dots, kept as bands added as the paper grows.
#[derive(Default)]
struct Plane {
    rows: Vec<Bitmap>,
}

impl Plane {
    fn ensure(&mut self, width: usize, y_end: usize) {
        let have: usize = self.rows.iter().map(|r| r.h).sum();
        if y_end > have {
            self.rows.push(Bitmap::new(width, (y_end - have).max(64)));
        }
    }

    fn blit(&mut self, width: usize, b: &Bitmap, x: i64, y: usize) {
        self.ensure(width, y + b.h);
        let mut top = 0;
        for r in &mut self.rows {
            if y + b.h > top && y < top + r.h {
                r.blit(b, x, y as i64 - top as i64);
            }
            top += r.h;
        }
    }

    fn finish(&self, width: usize, h: usize) -> Bitmap {
        let mut out = Bitmap::new(width, h);
        let mut top = 0;
        for r in &self.rows {
            out.blit(r, 0, top as i64);
            top += r.h;
        }
        out
    }
}

/// The paper, and how far down it the print head is.
pub struct Page {
    pub width: usize,
    /// The print position, in dots from the top.
    pub y: usize,
    /// The furthest the paper has been fed, for after a reverse feed.
    fed: usize,
    /// The blade-to-head gap: blank paper at the top of each piece.
    lead: usize,
    black: Plane,
    red: Option<Plane>,
    /// Where it was cut, in dots from the top.
    cuts: Vec<usize>,
}

/// The finished printout: the dots in each colour, and the cuts.
pub struct Printout {
    pub black: Bitmap,
    pub red: Option<Bitmap>,
    /// Where the paper was cut, in dots from the top, in order. A cut at the
    /// bottom (`black.h`) ends the paper.
    pub cuts: Vec<usize>,
}

impl Page {
    /// A page whose paper starts `lead` dots above the print head: the
    /// blank paper between the blade and the head that the last cut left,
    /// before power off too.
    pub fn new(width: usize, lead: usize) -> Page {
        Page {
            width,
            y: lead,
            fed: 0,
            lead,
            black: Plane::default(),
            red: None,
            cuts: Vec::new(),
        }
    }

    /// The blank each piece starts with, in dots.
    pub fn lead(&self) -> usize {
        self.lead
    }

    /// Put `b` on the paper with its top left at (x, y).
    pub fn blit(&mut self, b: &Bitmap, x: i64, y: usize, ink: Ink) {
        let plane = match ink {
            Ink::Black => &mut self.black,
            Ink::Red => self.red.get_or_insert_with(Plane::default),
        };
        plane.blit(self.width, b, x, y);
    }

    /// Feed back up the paper `n` dots (not past the top).
    pub fn feed_back(&mut self, n: usize) {
        self.fed = self.fed.max(self.y);
        self.y = self.y.saturating_sub(n);
    }

    /// Cut the paper at the print position.
    pub fn cut(&mut self) {
        self.cuts.push(self.y);
        // The paper between the blade and the head is past the head, so
        // the next piece starts with that much blank.
        self.y += self.lead;
    }

    /// The printout down to the print position (at least `min_h` tall):
    /// black, red if anything was printed in red, and the cuts. A cut with
    /// nothing printed below it ends the paper.
    pub fn finish(self, min_h: usize) -> Printout {
        let mut end = self.y.max(self.fed);
        // Nothing after the last cut: the paper ends at the cut, not after
        // the blank that the next piece would start with.
        if let Some(&c) = self.cuts.last() {
            if end <= c + self.lead {
                end = c;
            }
        }
        let h = end.max(min_h);
        let mut cuts: Vec<usize> = self
            .cuts
            .into_iter()
            .map(|c| if c >= end { h } else { c })
            .collect();
        // After a reverse feed a cut can come above an earlier one.
        cuts.sort_unstable();
        Printout {
            black: self.black.finish(self.width, h),
            red: self.red.map(|r| r.finish(self.width, h)),
            cuts,
        }
    }
}

/// The grey around the paper and in the gap a cut leaves.
const GREY: u8 = 160;
/// How wide the grey edge and a cut's gap are, in pixels.
const EDGE: usize = 4;

/// One row of the PNG: grey, or a row of the paper (`None` in its margin).
#[derive(Clone, Copy)]
enum Row {
    Grey,
    Paper(Option<usize>),
}

/// The PNG's rows, top to bottom: the grey top edge, `top` rows of
/// margin, the paper, and a grey gap at each cut. A cut at the bottom
/// ends the image exactly where the paper was cut, as on the printer; paper
/// that wasn't cut carries on into a margin below.
fn rows(h: usize, cuts: &[usize], margin: usize, top: usize) -> Vec<Row> {
    let mut rows = vec![Row::Grey; EDGE];
    rows.extend(std::iter::repeat_n(Row::Paper(None), top));
    let mut cuts = cuts.iter().peekable();
    for y in 0..h {
        while cuts.next_if(|&&c| c <= y).is_some() {
            rows.extend([Row::Grey; EDGE]);
        }
        rows.push(Row::Paper(Some(y)));
    }
    if cuts.peek().is_some() {
        rows.extend(cuts.flat_map(|_| [Row::Grey; EDGE]));
    } else {
        rows.extend(std::iter::repeat_n(Row::Paper(None), margin));
    }
    rows
}

/// A PNG of the printout with a paper margin (`top` of it above the dots:
/// none when the paper starts with its own lead), edged in grey on the top and
/// sides (not the bottom: the paper carries on unless it was cut), with a
/// grey gap at each cut. Greyscale, or RGB when there's red; red is drawn
/// over black, as a two-colour printer prints it.
pub fn png(
    black: &Bitmap,
    red: Option<&Bitmap>,
    cuts: &[usize],
    margin: usize,
    top: usize,
) -> Vec<u8> {
    let rows = rows(black.h, cuts, margin, top);
    let side = EDGE + margin;
    let (w, h) = (black.w + side * 2, rows.len());
    let pixel = |x: usize, row: Row| -> [u8; 3] {
        let Row::Paper(y) = row else { return [GREY; 3] };
        if x < EDGE || x >= w - EDGE {
            return [GREY; 3];
        }
        let Some((x, y)) = y
            .filter(|_| x >= side && x < side + black.w)
            .map(|y| (x - side, y))
        else {
            return [255; 3];
        };
        match (red.is_some_and(|r| r.get(x, y)), black.get(x, y)) {
            (true, _) => [204, 0, 0],
            (false, true) => [0, 0, 0],
            _ => [255; 3],
        }
    };
    let channels = if red.is_some() { 3 } else { 1 };
    let mut data = Vec::with_capacity(w * h * channels);
    for &row in &rows {
        for x in 0..w {
            data.extend_from_slice(&pixel(x, row)[..channels]);
        }
    }
    let mut png_out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png_out, w as u32, h as u32);
        enc.set_color(if red.is_some() {
            png::ColorType::Rgb
        } else {
            png::ColorType::Grayscale
        });
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().expect("png header");
        wr.write_image_data(&data).expect("png data");
    }
    png_out
}
