//! [`Time`]: the moment `{now}` prints, with its offset from UTC.

use jiff::fmt::temporal::{DateTimeParser, PiecesOffset};
use jiff::tz::{Offset, TimeZone};
use jiff::{Timestamp, ZonedDateTime};

/// A moment and its offset from UTC: the time `{now}` prints
/// ([`Options::now`](crate::Options::now)).
///
/// Make one from text with [`Time::parse`] (or `str::parse`), from the
/// clock with [`Time::now`], or from Unix milliseconds with
/// [`Time::from_unix_millis`]. The offset is all it keeps of a zone: without
/// `tz=`, `{now format="%Z"}` prints the offset (`+09:30`).
///
/// Two `Time`s are equal when they're the same moment, even with different
/// offsets: `12:00Z` equals `21:30+09:30`, though they print differently.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Time(ZonedDateTime);

const EXAMPLE: &str = "2026-11-23T19:05:00+09:30";

impl Time {
    /// A date, a time and an offset from UTC (or `Z` for UTC), as RFC 3339
    /// and ISO 8601 write them: `2026-11-23T19:05:00+09:30`,
    /// `2026-11-23 19:05Z`, `2026-11-23T19:05:00.250-05:00`. A zone name in
    /// brackets after the offset (`[Australia/Darwin]`) is allowed and
    /// ignored. The error says what's missing.
    pub fn parse(text: &str) -> Result<Time, String> {
        static PARSER: DateTimeParser = DateTimeParser::new();
        let bad = || format!("`{text}` isn't a date and time such as `{EXAMPLE}`");
        let p = PARSER.parse_pieces(text).map_err(|_| bad())?;
        let time = p
            .time()
            .ok_or_else(|| format!("`{text}` has no time of day: give one, as in `{EXAMPLE}`"))?;
        let offset = match p.offset() {
            Some(PiecesOffset::Zulu) => Offset::UTC,
            Some(PiecesOffset::Numeric(n)) => n.offset(),
            None => {
                return Err(format!(
                    "`{text}` has no offset from UTC: add one, as in `{EXAMPLE}`, or `Z` for UTC"
                ))
            }
            Some(_) => return Err(bad()),
        };
        p.date()
            .to_datetime(time)
            .to_zoned_datetime(TimeZone::fixed(offset))
            .map(Time)
            .map_err(|_| bad())
    }

    /// Now, on the clock, with the local zone's offset. The local zone is
    /// `TZ` if set, else the system's, worked out with the tz data chit
    /// carries; if it can't be found (an unknown `TZ`, or a Windows zone
    /// with no tz database name), the offset is UTC's.
    pub fn now() -> Time {
        let now = ZonedDateTime::now();
        let offset = now.offset();
        Time(now.timestamp().to_zoned_datetime(TimeZone::fixed(offset)))
    }

    /// The moment `millis` milliseconds after 1970-01-01 00:00 UTC, at
    /// `offset_seconds` east of UTC (JavaScript's `Date`, for one, gives
    /// both). `None` if either is out of range.
    pub fn from_unix_millis(millis: i64, offset_seconds: i32) -> Option<Time> {
        let at = Timestamp::from_millisecond(millis).ok()?;
        let offset = Offset::from_seconds(offset_seconds).ok()?;
        Some(Time(at.to_zoned_datetime(TimeZone::fixed(offset))))
    }

    /// The moment, in the zone of its offset.
    pub(crate) fn zoned(&self) -> &ZonedDateTime {
        &self.0
    }
}

impl std::str::FromStr for Time {
    type Err = String;
    fn from_str(text: &str) -> Result<Time, String> {
        Time::parse(text)
    }
}

#[cfg(test)]
mod tests {
    use super::Time;

    /// The text, read back as RFC 3339 with seconds and fractions.
    fn read(text: &str) -> Result<String, String> {
        Time::parse(text).map(|t| t.zoned().strftime("%Y-%m-%dT%H:%M:%S%.f%::z").to_string())
    }

    #[test]
    fn reads_a_date_a_time_and_an_offset() {
        for (text, want) in [
            ("2026-11-23T19:05:00+09:30", "2026-11-23T19:05:00+09:30:00"),
            ("2026-11-23T09:35:00Z", "2026-11-23T09:35:00+00:00:00"),
            ("2026-11-23T09:35:00z", "2026-11-23T09:35:00+00:00:00"),
            ("2026-11-23 19:05:00-05:00", "2026-11-23T19:05:00-05:00:00"),
            // Fractions of a second, as JavaScript and Python give them.
            (
                "2026-11-23T19:05:00.123+09:30",
                "2026-11-23T19:05:00.123+09:30:00",
            ),
            (
                "2026-11-23T19:05:00.123456+09:30",
                "2026-11-23T19:05:00.123456+09:30:00",
            ),
            // An offset with seconds, as Python's `isoformat()` gives for some zones.
            (
                "2026-11-23T19:05:00+09:30:12",
                "2026-11-23T19:05:00+09:30:12",
            ),
            // ISO 8601's shorter forms.
            ("2026-11-23T19:05+0930", "2026-11-23T19:05:00+09:30:00"),
            (
                "2026-11-23T19:05:00+09:30[Australia/Darwin]",
                "2026-11-23T19:05:00+09:30:00",
            ),
        ] {
            assert_eq!(read(text).as_deref(), Ok(want), "{text}");
        }
    }

    #[test]
    fn says_what_is_missing() {
        assert_eq!(
            read("2026-11-23T19:05:00").unwrap_err(),
            "`2026-11-23T19:05:00` has no offset from UTC: add one, as in `2026-11-23T19:05:00+09:30`, or `Z` for UTC"
        );
        assert_eq!(
            read("2026-11-23").unwrap_err(),
            "`2026-11-23` has no time of day: give one, as in `2026-11-23T19:05:00+09:30`"
        );
        for text in [
            "noon",
            "",
            "2026-02-30T19:05:00+09:30",
            "2026-11-23T19:05:00+09:30 ",
        ] {
            assert_eq!(
                read(text).unwrap_err(),
                format!("`{text}` isn't a date and time such as `2026-11-23T19:05:00+09:30`"),
            );
        }
    }

    #[test]
    fn from_unix_millis_keeps_the_offset() {
        let t = Time::from_unix_millis(1_795_426_500_250, 9 * 3600 + 1800).unwrap();
        let text = t.zoned().strftime("%Y-%m-%dT%H:%M:%S%.f%:z").to_string();
        assert_eq!(text, "2026-11-23T19:05:00.25+09:30");
        assert!(Time::from_unix_millis(0, 30 * 3600).is_none());
    }
}
