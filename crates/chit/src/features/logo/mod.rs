//! `{logo}`: a logo the printer holds, by its key in the printer settings'
//! `[logos]`.

use crate::diag::{self, Diag};
use crate::features::{opt, pos, Call, Feature, Kind, Opt, Ty};
use crate::layout::{Cx, Native, NativeKind, Piece};
use crate::logos::{self, Key, SIZES};
use crate::raster::Bitmap;

pub struct Logo;

const OPTS: &[Opt] = &[
    pos("key", Ty::Text, "The logo's key in the printer settings' `[logos]`: two characters (`A1`) or a number (1-255)."),
    opt("size", Ty::Choice(SIZES), Some("1x"), "How the printer scales it: `2x` doubles it each way, `2x1` makes it wide, `1x2` tall."),
];

impl Feature for Logo {
    fn name(&self) -> &'static str {
        "logo"
    }
    fn doc(&self) -> &'static str {
        include_str!("logo.md")
    }
    fn kind(&self) -> Kind {
        Kind::Item
    }
    fn summary(&self) -> &'static str {
        "A logo the printer holds in its memory."
    }
    fn options(&self) -> &'static [Opt] {
        OPTS
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        let Some(written) = call.args.get("key") else {
            cx.diag(
                Diag::error(
                    diag::MISSING_REQUIRED,
                    call.span.clone(),
                    "`logo` needs a key: `{logo A1}`",
                )
                .help("the keys are in the printer settings' `[logos]`"),
            );
            return;
        };
        let key = match Key::parse(written) {
            Ok(k) => k,
            Err(e) => {
                cx.diag(Diag::error(
                    diag::BAD_VALUE,
                    call.args.span("key", &call.span),
                    e,
                ));
                return;
            }
        };
        let size = logos::size(call.args.get("size").unwrap_or("1x"));
        if !held_here(key, call, cx) {
            return;
        }
        let p = &cx.env.printer;
        // A two-character key on a printer without `GS ( L` is drawn.
        let usable = matches!(key, Key::Number(_)) || p.has_graphics();
        let found = p.logos.get(key).map(|l| {
            let stored = l.stored && usable;
            (
                stored,
                if stored {
                    l.stored_dots(p).map(|(d, _)| d)
                } else {
                    l.dots(p)
                },
            )
        });
        let (stored, dots) = match found {
            None => {
                if !cx.measuring {
                    cx.diag(
                        Diag::warning(diag::UNKNOWN_LOGO, call.span.clone(), format!("logo `{key}` isn't in the printer settings' `[logos]`: the printer is asked for it anyway, and where it's drawn it's a labelled box"))
                            .help("store it with `chit logo upload`, or list it under `[logos]` if the printer has it"),
                    );
                }
                (true, None)
            }
            Some((stored, Ok(d))) => (stored, Some(d.scaled(size.0 as usize, size.1 as usize))),
            Some((stored, Err(e))) => {
                if !cx.measuring {
                    cx.diag(
                        Diag::error(
                            diag::BAD_LOGO,
                            call.span.clone(),
                            format!("logo `{key}`: {e}"),
                        )
                        .help("fix its file in the printer settings' `[logos]`"),
                    );
                }
                (stored, None)
            }
        };
        if let Some(d) = &dots {
            if d.w > cx.width && !cx.measuring {
                let what = if stored {
                    "the printer cuts off the rest, and where it's drawn it's shrunk to fit"
                } else {
                    "it's shrunk to fit"
                };
                cx.diag(Diag::warning(diag::DOES_NOT_FIT, call.span.clone(), format!("logo `{key}` is {} dots wide, but there's room for {}: {what}", d.w, cx.width)).help("store it narrower with `chit logo upload --width`, or use a smaller `size=`"));
            }
        }
        let align = cx.style.align;
        if stored {
            let fallback = match dots {
                Some(d) => shrink(&d, cx.width),
                None => logos::placeholder(key, cx.printer().line_pitch_dots),
            };
            let never =
                (cx.style.raster == crate::modes::RasterMode::Never).then(|| call.span.clone());
            cx.push(Piece::Native(Native {
                kind: NativeKind::Logo { key, size },
                align,
                fallback,
                never,
                at: call.span.clone(),
            }));
        } else if let Some(d) = dots {
            use crate::plan::{why, Reason};
            let (short, why) = match usable {
                true => (
                    "the printer doesn't hold it: `stored = false`",
                    Reason::new(
                        why::LOGO_NOT_STORED,
                        format!("the printer doesn't hold logo {key} (`stored = false`)"),
                    ),
                ),
                false => (
                    "the printer lacks `GS ( L`",
                    Reason::new(
                        why::LOGO_NO_GRAPHICS,
                        format!("the printer lacks `GS ( L`, which logo {key} needs"),
                    ),
                ),
            };
            if cx.left_out_never(&call.span, "this logo", short) {
                return;
            }
            cx.push(Piece::Pic {
                bmp: shrink(&d, cx.width),
                align,
                why,
                at: cx.at(),
                unturned: None,
            });
        }
    }
}

/// Can the printer print the logo `key` as written? A two-character key
/// needs `GS ( L`: on a printer that lacks it, warn that it's drawn from
/// its file, or, with no file in the settings, left out (and say so: false).
fn held_here(key: Key, call: &Call, cx: &mut Cx) -> bool {
    let p = &cx.env.printer;
    if matches!(key, Key::Number(_)) || p.has_graphics() {
        return true;
    }
    // Not stored: drawn as any such logo is, nothing lost.
    let listed = p.logos.get(key).map(|l| l.stored);
    if listed == Some(false) {
        return true;
    }
    let never = cx.style.raster == crate::modes::RasterMode::Never;
    let drawn = listed.is_some() && !never;
    if cx.measuring {
        return drawn;
    }
    let what = match (listed, never) {
        (Some(_), false) => "it's drawn from its file",
        (Some(_), true) => "raster=never forbids drawing it from its file, so it's left out",
        (None, _) => {
            "it isn't in the printer settings' `[logos]`, so there's no file to draw: it's left out"
        }
    };
    cx.diag(
        Diag::warning(
            diag::NO_GRAPHICS_LOGO,
            call.span.clone(),
            format!("logo `{key}` has a two-character key, which needs `GS ( L`, and this printer lacks it: {what}"),
        )
        .help("store it under a numbered key, which the printer keeps with `FS q`: `chit logo upload --key 1`"),
    );
    drawn
}

/// `b` no wider than `max` dots, keeping its shape (nearest dot).
fn shrink(b: &Bitmap, max: usize) -> Bitmap {
    if b.w <= max || max == 0 {
        return b.clone();
    }
    let h = (max * b.h).div_ceil(b.w).max(1);
    let mut out = Bitmap::new(max, h);
    for y in 0..h {
        for x in 0..max {
            if b.get(x * b.w / max, y * b.h / h) {
                out.ink(x as i64, y as i64);
            }
        }
    }
    out
}
