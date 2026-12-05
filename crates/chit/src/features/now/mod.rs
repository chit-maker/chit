//! `{now}`: the time the interpreter turns the chit into printer bytes.

use chrono::TimeZone;

use crate::diag::{self, Diag};
use crate::features::{opt, Call, Feature, Kind, Opt, Ty};
use crate::layout::Cx;

pub struct Now;

const OPTS: &[Opt] = &[
    opt(
        "format",
        Ty::Text,
        Some("%a %-d %b %Y, %H:%M"),
        "A strftime pattern, as Jinja, Python and Rust use.",
    ),
    opt(
        "tz",
        Ty::Text,
        None,
        "A time zone such as `Australia/Darwin`. Default: the interpreter's local zone.",
    ),
];

impl Feature for Now {
    fn name(&self) -> &'static str {
        "now"
    }
    fn doc(&self) -> &'static str {
        include_str!("now.md")
    }
    fn kind(&self) -> Kind {
        Kind::Item
    }
    fn summary(&self) -> &'static str {
        "The date and time the chit is interpreted into printer bytes."
    }
    fn options(&self) -> &'static [Opt] {
        OPTS
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        let fmt = call
            .args
            .get("format")
            .unwrap_or("%a %-d %b %Y, %H:%M")
            .to_owned();
        let now = cx.env.now;
        let text = match call.args.get("tz") {
            Some(tz) => match tz.parse::<chrono_tz::Tz>() {
                // In the zone itself, so `%Z` gives its abbreviation (`ACST`).
                Ok(z) => format_time(&z.from_utc_datetime(&now.naive_utc()), &fmt),
                Err(_) => {
                    cx.diag(
                        Diag::error(
                            diag::BAD_VALUE,
                            call.args.span("tz", &call.span),
                            format!("unknown time zone `{tz}`"),
                        )
                        .help("use a name like `Australia/Darwin`"),
                    );
                    format_time(&now, &fmt)
                }
            },
            None => format_time(&now, &fmt),
        };
        match text {
            Some(t) => cx.inline_text(&t),
            None => cx.diag(Diag::error(
                diag::BAD_VALUE,
                call.args.span("format", &call.span),
                format!("`{fmt}` isn't a valid strftime format"),
            )),
        }
    }
}

fn format_time<Z: chrono::TimeZone>(t: &chrono::DateTime<Z>, fmt: &str) -> Option<String>
where
    Z::Offset: std::fmt::Display,
{
    use std::fmt::Write;
    let mut s = String::new();
    write!(s, "{}", t.format(fmt)).ok()?;
    Some(s)
}
