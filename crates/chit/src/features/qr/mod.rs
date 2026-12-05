//! `{qr}`: QR codes, native where the printer can.

use qrcode::{Color, EcLevel, QrCode};

use crate::diag::{self, Diag};
use crate::features::{int_in, opt, pos, Call, Feature, Kind, Opt, Ty};
use crate::layout::{Cx, Native, NativeKind, Piece};
use crate::raster::Bitmap;

pub struct Qr;

const OPTS: &[Opt] = &[
    pos("data", Ty::Text, "What the code holds. The body works too."),
    opt("size", Ty::Int, Some("6"), "Module size in dots, 1-16."),
    opt(
        "level",
        Ty::Choice(&["L", "M", "Q", "H"]),
        Some("M"),
        "Error correction: how much of the code can be lost.",
    ),
    opt(
        "quiet",
        Ty::Choice(&["on", "off"]),
        Some("on"),
        "The white margin round the code (raster only).",
    ),
];

impl Feature for Qr {
    fn name(&self) -> &'static str {
        "qr"
    }
    fn doc(&self) -> &'static str {
        include_str!("qr.md")
    }
    fn kind(&self) -> Kind {
        Kind::BodyOptional("data")
    }
    fn summary(&self) -> &'static str {
        "A QR code."
    }
    fn options(&self) -> &'static [Opt] {
        OPTS
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        let data = call
            .args
            .get("data")
            .map(str::to_owned)
            .or_else(|| call.body_text.as_ref().map(|t| t.trim().to_owned()))
            .unwrap_or_default();
        if data.is_empty() {
            cx.diag(Diag::error(
                diag::MISSING_REQUIRED,
                call.span.clone(),
                "`qr` needs data: `{qr https://example.com}`",
            ));
            return;
        }
        let asked = int_in(call, cx, "size", 6, 1, 16) as u8;
        let (lvl, ec) = match call.args.get("level").unwrap_or("M") {
            "L" => (48, EcLevel::L),
            "Q" => (50, EcLevel::Q),
            "H" => (51, EcLevel::H),
            _ => (49, EcLevel::M),
        };
        let quiet = call.args.get("quiet") != Some("off");
        let Ok(code) = QrCode::with_error_correction_level(data.as_bytes(), ec) else {
            cx.diag(Diag::error(
                diag::BAD_VALUE,
                call.span.clone(),
                "too much data for a QR code",
            ));
            return;
        };
        // Too wide for its space: the largest size that fits. The width
        // counts the quiet zone, as the layout does.
        let across = code.width() + if quiet { 8 } else { 0 };
        let fits = cx.width / across;
        let size = if cx.measuring || fits >= asked as usize {
            asked
        } else if fits == 0 {
            let help = if quiet {
                "use less data, a lower `level=`, or `quiet=off`"
            } else {
                "use less data, or a lower `level=`"
            };
            cx.diag(Diag::error(diag::DOES_NOT_FIT, call.span.clone(), format!("the QR code is {across} modules across, but there's room for {} dots: it doesn't fit even at size=1", cx.width)).help(help));
            return;
        } else {
            let wide = across * asked as usize;
            cx.diag(
                Diag::warning(diag::DOES_NOT_FIT, call.span.clone(), format!("the QR code would be {wide} dots wide at size={asked}, but there's room for {}: it's printed at size={fits}", cx.width))
                    .help(format!("use size={fits}, or less data")),
            );
            fits as u8
        };
        let fallback = draw(&code, size as usize, quiet);
        let align = cx.style.align;
        // `GS ( k` sends the data as it is, and its length in two bytes.
        let len = data.len() + 3;
        if !cx.env.printer.native_qr {
            // Drawn: no data or length is sent.
        } else if crate::realtime::find(data.as_bytes()).next().is_some() {
            cx.diag(
                Diag::error(diag::REALTIME_IN_CODE, call.span.clone(), format!("the QR code's data holds a printer command ({}): it's left out", crate::realtime::describe_all(data.as_bytes())))
                    .help("a printer acts on these bytes wherever they come, even inside a QR code's data: take the control characters out"),
            );
            return;
        } else if crate::realtime::starts(len as u8, (len >> 8) as u8) {
            cx.diag(
                Diag::warning(diag::REALTIME_IN_CODE, call.span.clone(), format!("{} bytes of QR data would make its length a printer command ({}): it's drawn as a picture", data.len(), crate::realtime::describe(&[len as u8, (len >> 8) as u8], 0)))
                    .help("a byte more or less of data sends it natively"),
            );
            cx.push(Piece::Pic {
                bmp: fallback,
                align,
                why: crate::plan::Reason::new(
                    crate::plan::why::QR_LENGTH,
                    "its length would make a printer command",
                ),
                at: call.span.clone(),
                unturned: None,
            });
            return;
        }
        cx.push(Piece::Native(Native {
            kind: NativeKind::Qr {
                data: data.into_bytes(),
                module: size,
                level: lvl,
                quiet: call.args.at.get("quiet").cloned(),
            },
            align,
            fallback,
            never: (cx.style.raster == crate::modes::RasterMode::Never).then(|| call.span.clone()),
            at: call.span.clone(),
        }));
    }
}

/// The QR code for `data` drawn with `module`-dot modules, and a quiet zone
/// of 4 modules if `quiet`. `None` if there's too much data.
pub fn render(data: &[u8], ec: EcLevel, module: usize, quiet: bool) -> Option<Bitmap> {
    QrCode::with_error_correction_level(data, ec)
        .ok()
        .map(|c| draw(&c, module, quiet))
}

fn draw(code: &QrCode, module: usize, quiet: bool) -> Bitmap {
    let n = code.width();
    let q = if quiet { 4 } else { 0 };
    let mut b = Bitmap::new((n + 2 * q) * module, (n + 2 * q) * module);
    for y in 0..n {
        for x in 0..n {
            if code[(x, y)] == Color::Dark {
                b.fill_rect(
                    ((x + q) * module) as i64,
                    ((y + q) * module) as i64,
                    module as i64,
                    module as i64,
                    true,
                );
            }
        }
    }
    b
}
