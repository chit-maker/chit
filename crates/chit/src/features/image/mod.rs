//! `{image}`: pictures, always raster.

use base64::Engine;

use crate::diag::{self, Diag};
use crate::features::{opt, pos, Call, Feature, Kind, Opt, Ty};
use crate::layout::{parse_length, Axis, Cx, Length, Piece};
use crate::raster::Bitmap;

pub struct Image;

const OPTS: &[Opt] = &[
    pos(
        "src",
        Ty::Text,
        "A file, relative to the chit, or an `http://` or `https://` URL.",
    ),
    opt(
        "data",
        Ty::Text,
        None,
        "Embedded base64: PNG, JPEG, GIF or BMP. The body works too.",
    ),
    opt(
        "width",
        Ty::Length,
        None,
        "Default: the picture's own size, no wider than the space.",
    ),
    opt(
        "height",
        Ty::Length,
        None,
        "Default: from the width, keeping proportions.",
    ),
    opt(
        "fit",
        Ty::Choice(&["contain", "cover"]),
        Some("contain"),
        "Fit the whole picture inside `width` and `height`, or fill them and crop.",
    ),
    opt(
        "dither",
        Ty::Choice(&["floyd", "ordered", "threshold"]),
        Some("floyd"),
        "How grey becomes black and white.",
    ),
    opt("inverse", Ty::Flag, None, "Swap black and white."),
];

impl Feature for Image {
    fn name(&self) -> &'static str {
        "image"
    }
    fn doc(&self) -> &'static str {
        include_str!("image.md")
    }
    fn kind(&self) -> Kind {
        Kind::BodyOptional("data")
    }
    fn summary(&self) -> &'static str {
        "A picture from a file, a URL, or embedded data."
    }
    fn options(&self) -> &'static [Opt] {
        OPTS
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        if cx.left_out_never(&call.span, "this picture", "pictures are always drawn") {
            return;
        }
        let avail = cx.width;
        // Measured (a table sizing its columns), a `%` width has no space
        // to be part of: the picture counts at its own size, and is fitted
        // to the column it gets.
        let w = call
            .args
            .get("width")
            .filter(|v| !(cx.measuring && matches!(parse_length(v), Some(Length::Pct(_)))))
            .and_then(|v| cx.length_arg(v, Axis::Across, avail, &call.span));
        let h = match call.args.get("height") {
            Some(v) if matches!(parse_length(v), Some(Length::Pct(_))) => {
                if !cx.measuring {
                    cx.diag(
                        Diag::error(
                            diag::BAD_VALUE,
                            call.args.span("height", &call.span),
                            format!("a picture's height can't be a percentage (`{v}`): it's left out, and the height follows the width"),
                        )
                        .help("give it in `mm` or `dots`"),
                    );
                }
                None
            }
            Some(v) => cx.length_arg(v, Axis::Down, avail, &call.span),
            None => None,
        };
        if let Some(bmp) = bitmap(call, cx, w, h, avail, false) {
            let align = cx.style.align;
            cx.push(Piece::Pic {
                bmp,
                align,
                why: crate::plan::Reason::new(crate::plan::why::IMAGE, "images are always raster"),
                at: cx.at(),
                unturned: None,
            });
        }
    }
}

/// The raw image bytes a call refers to.
pub fn source_bytes(call: &Call, cx: &mut Cx) -> Option<Vec<u8>> {
    let data = call
        .args
        .get("data")
        .map(str::to_owned)
        .or_else(|| call.body_text.clone().filter(|t| !t.trim().is_empty()));
    if let Some(d) = data {
        let clean: String = d.chars().filter(|c| !c.is_whitespace()).collect();
        return match base64::engine::general_purpose::STANDARD.decode(clean.as_bytes()) {
            Ok(b) => Some(b),
            Err(e) => {
                cx.diag(Diag::error(
                    diag::BAD_IMAGE,
                    call.span.clone(),
                    format!("image data isn't valid base64: {e}"),
                ));
                None
            }
        };
    }
    let Some(src) = call.args.get("src") else {
        let msg = if call.name == "draw" {
            "`draw image` needs `src=` or `data=`: `{draw image src=logo.png}`"
        } else {
            "`image` needs a file or data: `{image logo.png}`"
        };
        cx.diag(Diag::error(diag::MISSING_REQUIRED, call.span.clone(), msg));
        return None;
    };
    if call.args.given.contains("src") && !cx.env.param_sources {
        cx.diag(crate::expand::param_refused(
            call.args.span("src", &call.span),
            "choose the picture's file or URL",
        ));
        return None;
    }
    if crate::fetch::is_url(src) {
        return fetch_url(src, call, cx);
    }
    if !cx.env.files.allowed {
        cx.diag(crate::expand::files_disabled(call.span.clone()));
        return None;
    }
    let base = cx.env.files.base.clone().unwrap_or_default();
    let path = if cx.env.files.confined() {
        match cx.env.files.find(&cx.env.source, src, &base) {
            Some(p) => p,
            None => {
                cx.diag(crate::expand::file_outside(call.span.clone(), src));
                return None;
            }
        }
    } else {
        crate::source::beside(&base, src)
    };
    match cx.env.source.read_named(&path) {
        Ok(b) => Some(b),
        Err(e) if crate::source::Refused::of(&e).is_some() => {
            let r = crate::source::Refused::of(&e).unwrap();
            cx.diag(r.diag(call.span.clone(), src));
            None
        }
        Err(e) => {
            cx.diag(Diag::error(
                diag::BAD_IMAGE,
                call.span.clone(),
                format!("can't read `{src}`: {e}"),
            ));
            None
        }
    }
}

/// Fetch an image URL, once per run.
fn fetch_url(url: &str, call: &Call, cx: &mut Cx) -> Option<Vec<u8>> {
    use crate::fetch::FetchError;
    let cached = cx.env.fetched.borrow().get(url).cloned();
    let result = cached.unwrap_or_else(|| {
        let r = crate::fetch::fetch(url, &cx.env.urls);
        cx.env
            .fetched
            .borrow_mut()
            .insert(url.to_owned(), r.clone());
        r
    });
    let span = call.span.clone();
    let d = match result {
        Ok(b) => return Some(b),
        Err(FetchError::Disabled) => Diag::error(
            diag::URLS_DISABLED,
            span,
            "fetching URLs is turned off by the caller",
        )
        .help("download the picture and use the file, or embed it with `data=`; or allow URLs with `--urls` (`urls=True` in Python)"),
        #[cfg(all(feature = "urls", not(target_arch = "wasm32")))]
        Err(FetchError::Private(host)) => Diag::error(
            diag::URL_PRIVATE,
            span,
            format!("`{url}` leads to `{host}`, a loopback or private address, and the caller allows public ones only"),
        )
        .help("download the picture and use the file, or embed it with `data=`; `--safe` never fetches from the local network"),
        #[cfg(all(feature = "urls", not(target_arch = "wasm32")))]
        Err(FetchError::TooLarge(n)) => Diag::error(
            diag::URL_TOO_LARGE,
            span,
            format!("`{url}` is larger than the {n}-byte limit"),
        ),
        #[cfg(all(feature = "urls", not(target_arch = "wasm32")))]
        Err(FetchError::Timeout(t)) => Diag::error(
            diag::URL_TIMEOUT,
            span,
            format!("`{url}` took longer than {} s", t.as_secs_f32()),
        ),
        Err(FetchError::Failed(why)) => Diag::error(
            diag::URL_FAILED,
            span,
            format!("can't fetch `{url}`: {why}"),
        ),
    };
    cx.diag(d);
    None
}

/// Decode, size, and dither a call's image. `crisp` scales with nearest
/// neighbour (for icons); otherwise smoothly.
pub fn bitmap(
    call: &Call,
    cx: &mut Cx,
    w: Option<usize>,
    h: Option<usize>,
    max_w: usize,
    crisp: bool,
) -> Option<Bitmap> {
    let bytes = source_bytes(call, cx)?;
    let grey = match Grey::decode(&bytes) {
        Ok(g) => g,
        Err(e) => {
            cx.diag(Diag::error(diag::BAD_IMAGE, call.span.clone(), e));
            return None;
        }
    };
    let (iw, ih) = (grey.w, grey.h);
    let fit_cover = call.args.get("fit") == Some("cover");
    let (tw, th) = match (w, h) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, (w * ih).div_ceil(iw)),
        (None, Some(h)) => ((h * iw).div_ceil(ih), h),
        (None, None) => {
            if iw > max_w {
                (max_w, (max_w * ih).div_ceil(iw))
            } else {
                (iw, ih)
            }
        }
    };
    if tw > max_w && (w.is_some() || h.is_some()) && !cx.measuring {
        cx.diag(Diag::warning(diag::DOES_NOT_FIT, call.span.clone(), format!("the picture would be {tw} dots wide, but there's room for {max_w}: it's shrunk to fit")).help(if call.name == "draw" { "give a smaller `w=` or `h=`, or `w=100%`" } else { "give a smaller `width=` or `height=`, or `width=100%`" }));
    }
    // Held to the space, a picture sized by one side keeps its shape.
    let (tw, th) = if tw > max_w && (w.is_none() || h.is_none()) {
        (max_w, (max_w * ih).div_ceil(iw))
    } else {
        (tw, th)
    };
    let (tw, th) = (tw.clamp(1, max_w.max(1)), th.max(1));
    let both = w.is_some() && h.is_some();
    let mode = if crisp {
        "threshold"
    } else {
        call.args.get("dither").unwrap_or("floyd")
    };
    Some(grey.dots(
        tw,
        th,
        Fit {
            cover: both && fit_cover,
            crisp,
        },
        call.args.flag("inverse"),
        mode,
    ))
}

/// A decoded picture as grey levels (0 black to 255 white), alpha
/// composited on white: what `{image}` and stored logos are made from.
pub struct Grey {
    pub w: usize,
    pub h: usize,
    px: Vec<f32>,
}

/// How [`Grey::dots`] fits the picture into the size asked for.
#[derive(Clone, Copy, Default)]
pub struct Fit {
    /// Fill and crop, rather than fit inside.
    pub cover: bool,
    /// Nearest neighbour (icons), rather than smooth.
    pub crisp: bool,
}

impl Grey {
    /// Decode PNG, JPEG, GIF or BMP bytes.
    pub fn decode(bytes: &[u8]) -> Result<Grey, String> {
        let img =
            ::image::load_from_memory(bytes).map_err(|e| format!("can't decode the image: {e}"))?;
        let rgba = img.to_rgba8();
        let (w, h) = (rgba.width() as usize, rgba.height() as usize);
        if w == 0 || h == 0 {
            return Err("the image is empty".into());
        }
        let px = rgba
            .pixels()
            .map(|p| {
                let a = p[3] as f32 / 255.0;
                let l = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
                l * a + 255.0 * (1.0 - a)
            })
            .collect();
        Ok(Grey { w, h, px })
    }

    /// The picture scaled into `tw` x `th` dots (centred, keeping its
    /// proportions), maybe inverted, and dithered with `mode`.
    pub fn dots(&self, tw: usize, th: usize, fit: Fit, inverse: bool, mode: &str) -> Bitmap {
        let (iw, ih) = (self.w, self.h);
        let sx = tw as f32 / iw as f32;
        let sy = th as f32 / ih as f32;
        let s = if fit.cover {
            sx.max(sy)
        } else {
            sx.min(sy).max(f32::MIN_POSITIVE)
        };
        let (dw, dh) = (
            ((iw as f32 * s).round() as usize).max(1),
            ((ih as f32 * s).round() as usize).max(1),
        );
        let (ox, oy) = ((tw as i64 - dw as i64) / 2, (th as i64 - dh as i64) / 2);
        let mut px = vec![255f32; tw * th];
        for y in 0..th {
            for x in 0..tw {
                let (rx, ry) = (x as i64 - ox, y as i64 - oy);
                if rx < 0 || ry < 0 || rx >= dw as i64 || ry >= dh as i64 {
                    continue;
                }
                px[y * tw + x] = if fit.crisp {
                    let sxp = ((rx as f32 + 0.5) / s).floor().min(iw as f32 - 1.0) as usize;
                    let syp = ((ry as f32 + 0.5) / s).floor().min(ih as f32 - 1.0) as usize;
                    self.px[syp * iw + sxp]
                } else {
                    area_sample(&self.px, iw, ih, rx as f32 / s, ry as f32 / s, 1.0 / s)
                };
            }
        }
        if inverse {
            for p in &mut px {
                *p = 255.0 - *p;
            }
        }
        dither(&px, tw, th, mode)
    }
}

fn area_sample(g: &[f32], w: usize, h: usize, x: f32, y: f32, size: f32) -> f32 {
    let x0 = x.floor().max(0.0) as usize;
    let y0 = y.floor().max(0.0) as usize;
    let x1 = ((x + size).ceil() as usize).clamp(x0 + 1, w);
    let y1 = ((y + size).ceil() as usize).clamp(y0 + 1, h);
    let (mut sum, mut n) = (0.0, 0.0);
    for yy in y0.min(h - 1)..y1 {
        for xx in x0.min(w - 1)..x1 {
            sum += g[yy * w + xx];
            n += 1.0;
        }
    }
    if n > 0.0 {
        sum / n
    } else {
        255.0
    }
}

pub fn dither(px: &[f32], w: usize, h: usize, mode: &str) -> Bitmap {
    let mut b = Bitmap::new(w, h);
    match mode {
        "threshold" => {
            for y in 0..h {
                for x in 0..w {
                    b.set(x as i64, y as i64, px[y * w + x] < 128.0);
                }
            }
        }
        "ordered" => {
            const M: [[f32; 4]; 4] = [
                [0., 8., 2., 10.],
                [12., 4., 14., 6.],
                [3., 11., 1., 9.],
                [15., 7., 13., 5.],
            ];
            for y in 0..h {
                for x in 0..w {
                    let t = (M[y % 4][x % 4] + 0.5) * 16.0;
                    b.set(x as i64, y as i64, px[y * w + x] < t);
                }
            }
        }
        _ => {
            let mut e = px.to_vec();
            for y in 0..h {
                for x in 0..w {
                    let old = e[y * w + x];
                    let ink = old < 128.0;
                    b.set(x as i64, y as i64, ink);
                    let err = old - if ink { 0.0 } else { 255.0 };
                    let mut add = |dx: i64, dy: i64, f: f32| {
                        let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                        if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                            e[ny as usize * w + nx as usize] += err * f;
                        }
                    };
                    add(1, 0, 7.0 / 16.0);
                    add(-1, 1, 3.0 / 16.0);
                    add(0, 1, 5.0 / 16.0);
                    add(1, 1, 1.0 / 16.0);
                }
            }
        }
    }
    b
}
