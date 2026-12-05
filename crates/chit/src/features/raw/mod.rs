//! `{raw …}`: bytes straight to the printer.

use crate::diag::{self, Diag};
use crate::features::{pos, Call, Feature, Kind, Opt, Ty};
use crate::layout::{Cx, Piece};

pub struct Raw;

const OPTS: &[Opt] = &[pos("bytes", Ty::Text, "Hex bytes: `{raw 1b 70 00 19 fa}`.")];

impl Feature for Raw {
    fn name(&self) -> &'static str {
        "raw"
    }
    fn doc(&self) -> &'static str {
        include_str!("raw.md")
    }
    /// Nothing of its own goes on the line, so `icon=` isn't offered.
    fn holds_text(&self) -> bool {
        false
    }
    fn kind(&self) -> Kind {
        Kind::Item
    }
    fn summary(&self) -> &'static str {
        "Send bytes straight to the printer: the escape hatch."
    }
    fn options(&self) -> &'static [Opt] {
        OPTS
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        if !cx.env.allow_raw {
            cx.diag(
                Diag::error(
                    diag::RAW_DISABLED,
                    call.span.clone(),
                    "raw bytes are turned off by the caller: nothing sent",
                )
                .help("`{raw}`, `{drawer}`, `{beep}` and `{status}` send them; allow them with `--raw` (`raw=True` in Python)"),
            );
            return;
        }
        if call.args.given.contains("bytes") && !cx.env.param_sources {
            cx.diag(crate::expand::param_refused(
                call.args.span("bytes", &call.span),
                "give the raw bytes",
            ));
            return;
        }
        if cx.in_canvas {
            cx.diag(
                Diag::error(
                    diag::RAW_IN_CANVAS,
                    call.span.clone(),
                    "`{raw}` can't go inside a canvas",
                )
                .help("a canvas is drawn as an image; put the raw bytes before or after it"),
            );
            return;
        }
        let hex: String = call
            .args
            .get("bytes")
            .unwrap_or("")
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        if hex.is_empty() {
            cx.diag(Diag::error(
                diag::MISSING_REQUIRED,
                call.span.clone(),
                "`raw` needs bytes: `{raw 1b 42 03 02}`",
            ));
            return;
        }
        if !hex.len().is_multiple_of(2) || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            cx.diag(
                Diag::error(
                    diag::BAD_VALUE,
                    call.args.span("bytes", &call.span),
                    format!("`{hex}` isn't hex bytes"),
                )
                .help("write pairs of hex digits: `{raw 1b 2d 01}`"),
            );
            return;
        }
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        if !crate::emit::leaves_settings(&bytes) {
            cx.diag(Diag::hint(diag::RAW_EFFECTS, call.span.clone(), "chit doesn't track what raw bytes do; settings they change may affect what follows"));
        }
        cx.push(Piece::Raw(bytes, call.span.clone()));
    }
}
