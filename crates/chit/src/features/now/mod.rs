//! `{now}`: the time the interpreter turns the chit into printer bytes.

use crate::diag::{self, Diag};
use crate::features::{opt, Call, Feature, Kind, Opt, Ty};
use crate::layout::Cx;

pub struct Now;

const OPTS: &[Opt] = &[
    opt(
        "format",
        Ty::Text,
        Some("%a %-d %b %Y, %H:%M"),
        "A strftime-style pattern, using the codes in the table in `{now}`'s reference.",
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
        let now = cx.env.now.zoned().clone();
        // In the zone itself, so `%Z` gives its abbreviation (`ACST`).
        let zoned = match call.args.get("tz") {
            None => None,
            Some(tz) => match zone(tz) {
                Some(z) => Some(now.timestamp().to_zoned_datetime(z)),
                None => {
                    cx.diag(
                        Diag::error(
                            diag::BAD_VALUE,
                            call.args.span("tz", &call.span),
                            format!("unknown time zone `{tz}`"),
                        )
                        .help("use a name like `Australia/Darwin`"),
                    );
                    None
                }
            },
        };
        let fmt = call.args.get("format").unwrap_or("%a %-d %b %Y, %H:%M");
        let text = pattern(fmt)
            .map_err(|code| format!("`{code}` isn't one of the format codes"))
            .and_then(|p| {
                let r = match &zoned {
                    Some(z) => {
                        // The abbreviation as the tz database spells it
                        // (`ChST`): jiff's `%Z` would capitalise it.
                        let info = z.time_zone().to_offset_info(z.timestamp());
                        let abbr = info.abbreviation().replace('%', "%%");
                        jiff::fmt::strtime::format(p.zoned.join(&abbr), z)
                    }
                    None => jiff::fmt::strtime::format(&p.local, &now),
                };
                r.map_err(|e| format!("`{fmt}` can't be formatted: {e}"))
            });
        match text {
            Ok(t) => cx.inline_text(&t),
            Err(message) => cx.diag(
                Diag::error(
                    diag::BAD_VALUE,
                    call.args.span("format", &call.span),
                    message,
                )
                .help("the codes are in the table in `{now}`'s reference"),
            ),
        }
    }
}

/// A format pattern, checked and written for jiff: `zoned` for a time in a
/// named zone, in pieces to be joined by its abbreviation where `%Z` was,
/// and `local` for one with only an offset, where `%Z` is the offset with a
/// colon (`+09:30`).
struct Pattern {
    zoned: Vec<String>,
    local: String,
}

/// The codes `format=` takes (the table in `now.md`): those `-` may take,
/// then the rest. Anything else is refused here, so what a pattern means
/// doesn't depend on the library that formats it.
const NUMBERS: &str = "dmHIj";
const OTHERS: &str = "YybBaAVMSpPzZ";

/// `fmt` checked against the codes, or the first code that isn't one
/// (`%Q`, `%-a`, `%5d`, or a lone `%` at the end).
fn pattern(fmt: &str) -> Result<Pattern, String> {
    let mut p = Pattern {
        zoned: vec![String::new()],
        local: String::new(),
    };
    let mut chars = fmt.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            p.zoned.last_mut().expect("a piece").push(c);
            p.local.push(c);
            continue;
        }
        // A code: `%`, any flags or width, then one character.
        let mut code = String::from("%");
        for c in chars.by_ref() {
            code.push(c);
            if !"-_0^#:.123456789".contains(c) {
                break;
            }
        }
        let (zoned, local) = match code.as_str() {
            "%%" => ("%%", "%%"),
            "%Z" => {
                p.zoned.push(String::new());
                p.local += "%:z";
                continue;
            }
            c if c.len() == 2 && OTHERS.contains(&c[1..]) => (c, c),
            c if c.len() == 2 && NUMBERS.contains(&c[1..]) => (c, c),
            c if c.len() == 3 && c.starts_with("%-") && NUMBERS.contains(&c[2..]) => (c, c),
            _ => return Err(code),
        };
        *p.zoned.last_mut().expect("a piece") += zoned;
        p.local += local;
    }
    Ok(p)
}

/// The zone `name` from the tz database chit carries, spelt exactly as it is
/// there, so the same chit prints the same on every machine.
fn zone(name: &str) -> Option<jiff::tz::TimeZone> {
    static DB: std::sync::OnceLock<jiff::tz::TimeZoneDatabase> = std::sync::OnceLock::new();
    let z = DB
        .get_or_init(jiff::tz::TimeZoneDatabase::bundled)
        .get(name)
        .ok()?;
    (z.iana_name() == Some(name)).then_some(z)
}

#[cfg(test)]
mod tests {
    /// What `{now …}` prints at the time `at`, as one line.
    fn now(at: &str, args: &str) -> String {
        let opts = crate::Config {
            now: Some(at.into()),
            ..crate::Config::default()
        }
        .options()
        .unwrap();
        let src = format!("{{now {args}}}\n");
        let out = crate::compile(&src, &opts);
        assert!(out.diags.is_empty(), "{src}: {:?}", out.diags);
        assert_eq!(out.plan.len(), 1, "{src}: one line, not wrapped");
        out.plan[0].what.clone()
    }

    /// Every code `format=` promises (the table in `now.md`), in two
    /// patterns, at instants that tell them apart: single-digit fields, a
    /// whole-hour, a zero and a negative offset, midnight and noon. Without
    /// `tz=`, `%Z` is the offset with a colon, whole hours included.
    #[test]
    fn every_code_in_the_table() {
        let date = r#"format="%Y|%y|%m|%b|%B|%d|%a|%A|%j|%V""#;
        let time = r#"format="%H|%I|%M|%S|%p|%P|%z|%Z|%%""#;
        for (at, want_date, want_time) in [
            (
                "2026-11-23T19:05:00+09:30",
                "2026|26|11|Nov|November|23|Mon|Monday|327|48",
                "19|07|05|00|PM|pm|+0930|+09:30|%",
            ),
            (
                "2026-01-05T09:03:07+10:00",
                "2026|26|01|Jan|January|05|Mon|Monday|005|02",
                "09|09|03|07|AM|am|+1000|+10:00|%",
            ),
            (
                "2026-06-01T00:00:00+00:00",
                "2026|26|06|Jun|June|01|Mon|Monday|152|23",
                "00|12|00|00|AM|am|+0000|+00:00|%",
            ),
            (
                "2026-03-08T12:00:00-05:00",
                "2026|26|03|Mar|March|08|Sun|Sunday|067|10",
                "12|12|00|00|PM|pm|-0500|-05:00|%",
            ),
        ] {
            assert_eq!(now(at, date), want_date, "at {at}");
            assert_eq!(now(at, time), want_time, "at {at}");
        }
        // `Z` is the zero offset.
        assert_eq!(
            now("2026-06-01T00:00:00Z", r#"format="%z %Z""#),
            "+0000 +00:00"
        );
    }

    /// `-` drops the leading zero on the number codes, and only that.
    #[test]
    fn a_dash_drops_the_leading_zero() {
        let dash = r#"format="%-d %-m %-H %-I %-j""#;
        for (at, want) in [
            ("2026-01-05T09:03:07+10:00", "5 1 9 9 5"),
            ("2026-06-01T00:00:00+00:00", "1 6 0 12 152"),
            ("2026-03-08T12:00:00-05:00", "8 3 12 12 67"),
            ("2026-11-23T19:05:00+09:30", "23 11 19 7 327"),
        ] {
            assert_eq!(now(at, dash), want, "at {at}");
        }
    }

    /// `%V` is the ISO week: 1 January can be in the last week of the year
    /// before, and the last days of December in week 1 of the next.
    #[test]
    fn iso_weeks_across_the_new_year() {
        let f = r#"format="%a %d %b %Y, day %j, week %V""#;
        for (at, want) in [
            (
                "2026-12-31T08:00:00-05:00",
                "Thu 31 Dec 2026, day 365, week 53",
            ),
            (
                "2027-01-01T08:00:00-05:00",
                "Fri 01 Jan 2027, day 001, week 53",
            ),
            (
                "2027-01-03T08:00:00-05:00",
                "Sun 03 Jan 2027, day 003, week 53",
            ),
            (
                "2027-01-04T08:00:00-05:00",
                "Mon 04 Jan 2027, day 004, week 01",
            ),
            (
                "2025-12-29T10:00:00+00:00",
                "Mon 29 Dec 2025, day 363, week 01",
            ),
        ] {
            assert_eq!(now(at, f), want, "at {at}");
        }
    }

    /// With `tz=`, the time is in that zone, across its daylight-saving
    /// changes, and `%Z` is the zone's abbreviation.
    #[test]
    fn zones_and_their_abbreviations() {
        let f = r#"format="%a %-d %b %H:%M %Z %z""#;
        for (at, tz, want) in [
            // Sydney leaves daylight saving at 03:00 on 5 April 2026.
            (
                "2026-04-04T15:59:00Z",
                "Australia/Sydney",
                "Sun 5 Apr 02:59 AEDT +1100",
            ),
            (
                "2026-04-04T16:00:00Z",
                "Australia/Sydney",
                "Sun 5 Apr 02:00 AEST +1000",
            ),
            // New York starts it at 02:00 on 8 March 2026.
            (
                "2026-03-08T06:59:00Z",
                "America/New_York",
                "Sun 8 Mar 01:59 EST -0500",
            ),
            (
                "2026-03-08T07:00:00Z",
                "America/New_York",
                "Sun 8 Mar 03:00 EDT -0400",
            ),
            (
                "2026-11-23T19:05:00+09:30",
                "Australia/Darwin",
                "Mon 23 Nov 19:05 ACST +0930",
            ),
            // The abbreviation as the tz database spells it, not capitalised.
            (
                "2026-11-23T19:05:00+09:30",
                "Pacific/Guam",
                "Mon 23 Nov 19:35 ChST +1000",
            ),
            // A zone can put the time on another day.
            (
                "2026-01-05T09:03:07+10:00",
                "UTC",
                "Sun 4 Jan 23:03 UTC +0000",
            ),
        ] {
            assert_eq!(now(at, &format!("tz={tz} {f}")), want, "at {at} in {tz}");
        }
    }

    /// The problems `{now …}` gives, and what it prints.
    fn problems(args: &str) -> (Vec<String>, String) {
        let opts = crate::Config {
            now: Some("2026-11-23T19:05:00+09:30".into()),
            ..crate::Config::default()
        }
        .options()
        .unwrap();
        let out = crate::compile(&format!("[{{now {args}}}]\n"), &opts);
        let messages = out.diags.iter().map(|d| d.message.clone()).collect();
        (messages, out.plan[0].what.clone())
    }

    /// A code that isn't in the table is an error and prints nothing,
    /// whatever a formatting library would make of it: other codes, `-` on
    /// a code that gives words, and other flags and widths.
    #[test]
    fn other_codes_are_errors() {
        for (format, code) in [
            ("%e", "%e"),
            ("%F", "%F"),
            ("%c", "%c"),
            ("%f", "%f"),
            ("%Q", "%Q"),
            ("%H:%M %s", "%s"),
            ("%^a", "%^a"),
            ("%5d", "%5d"),
            ("%-a", "%-a"),
            ("%-Y", "%-Y"),
            ("%_d", "%_d"),
            ("%0d", "%0d"),
            ("%#Z", "%#Z"),
            ("%:z", "%:z"),
            ("%.3f", "%.3f"),
            ("100%", "%"),
        ] {
            let (messages, printed) = problems(&format!("format=\"{format}\""));
            assert_eq!(
                messages,
                [format!("`{code}` isn't one of the format codes")],
                "{format}"
            );
            assert_eq!(printed, "[]", "{format}");
        }
    }

    /// A zone is spelt exactly as the tz database spells it; an unknown one
    /// is an error, and the time prints in the local zone.
    #[test]
    fn zone_names_are_exact() {
        let (messages, printed) = problems(r#"tz=australia/darwin format="%H:%M %Z""#);
        assert_eq!(messages, ["unknown time zone `australia/darwin`"]);
        assert_eq!(printed, "[19:05 +09:30]");
        let (messages, printed) = problems(r#"tz=Australia/Darwin format="%H:%M %Z""#);
        assert!(messages.is_empty(), "{messages:?}");
        assert_eq!(printed, "[19:05 ACST]");
    }
}
