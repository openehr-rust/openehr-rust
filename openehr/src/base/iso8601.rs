//! ISO 8601 dates, times, date-times, and durations, with openEHR's partial
//! precision.
//!
//! # Why this exists instead of a date-time crate
//!
//! `DV_DATE.value` is typed `String` in the reference model, and openEHR means
//! it: `2024`, `2024-05`, and `2024-05-17` are all valid dates, and they are
//! **not the same date**. `2024-05` is a date known to month precision — a
//! birth date on a refugee's record, a diagnosis date recalled as "sometime in
//! May". A general date-time type either refuses these or silently completes
//! them to `2024-05-01`, and a silently completed date is a fabricated clinical
//! fact that no downstream reader can distinguish from a real one.
//!
//! So this module parses into a structure that **keeps the precision** and
//! prints back the exact input.
//!
//! # Comparison is partial, on purpose
//!
//! ```
//! use core::cmp::Ordering;
//! use openehr::base::iso8601::Date;
//!
//! let may: Date = "2024-05".parse().unwrap();
//! let june_first: Date = "2024-06-01".parse().unwrap();
//! let may_17: Date = "2024-05-17".parse().unwrap();
//!
//! // decidable: different months
//! assert_eq!(may.semantic_cmp(&june_first), Some(Ordering::Less));
//! // undecidable: May which day?
//! assert_eq!(may.semantic_cmp(&may_17), None);
//! ```
//!
//! `semantic_cmp` rather than [`PartialOrd`]: `Eq` on these types is lexical —
//! the stored text is the record (`db:M3.28`) — and Rust requires a
//! `PartialOrd` impl to agree with `Eq`. Chronological order and lexical
//! equality are different questions here on purpose; see `lib:A-32`.
//!
//! Returning `Less` for the last comparison — the choice a "just complete it to
//! the first of the month" implementation makes — would order a month-precision
//! date before every day in that month, so a query for "events before
//! 2024-05-17" would include an event that may have happened after it.
//!
//! # Scope
//!
//! Extended format only (`2024-05-17`, not `20240517`). The basic format is
//! valid ISO 8601 and openEHR does not forbid it, but accepting it would make
//! `2024` ambiguous between a year and a four-digit basic-format nothing
//! (`D3.13a`). Recorded as a limitation in `spec/audit.md` (`lib:A-02`)
//! rather than left to be discovered. It does appear in canonical JSON —
//! `EHRbase`'s test fixtures write `DV_DATE` as `"20190114"` — so a basic
//! date (`YYYYMMDD`) or time (`hhmm`, `hhmmss`) is refused under its own
//! name (`lib:A-161`). Until then it was refused as "year is not four
//! digits" or "hour is not two digits", which is false of it, and this
//! paragraph said the format did not appear in canonical JSON, a sentence
//! `lib:A-02` had withdrawn from the specification on 2026-09-05.

use crate::base::interval::SemanticOrd;
use crate::error::ParseError;
use core::cmp::Ordering;
use core::fmt;
use core::str::FromStr;

/// How much of a date is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DatePrecision {
    /// `2024`
    Year,
    /// `2024-05`
    Month,
    /// `2024-05-17`
    Day,
}

/// How much of a time is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TimePrecision {
    /// `10`
    Hour,
    /// `10:30`
    Minute,
    /// `10:30:15`
    Second,
    /// `10:30:15.250`
    Fraction,
}

/// A UTC offset, or `Z`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Offset {
    /// Signed offset from UTC in minutes.
    minutes: i32,
    /// Whether the source wrote `Z` rather than `+00:00`. Both mean UTC; both
    /// must print back as they came, because the string is the stored value.
    zulu: bool,
}

impl Offset {
    /// UTC written as `Z`.
    pub const UTC: Self = Self {
        minutes: 0,
        zulu: true,
    };

    /// The offset from UTC in minutes, east positive.
    #[must_use]
    pub fn minutes(&self) -> i32 {
        self.minutes
    }
}

impl fmt::Display for Offset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.zulu {
            return f.write_str("Z");
        }
        let sign = if self.minutes < 0 { '-' } else { '+' };
        let abs = self.minutes.abs();
        write!(f, "{sign}{:02}:{:02}", abs / 60, abs % 60)
    }
}

/// An ISO 8601 date, to year, month, or day precision.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Date {
    year: i32,
    month: Option<u8>,
    day: Option<u8>,
    text: String,
}

impl Date {
    /// The year.
    #[must_use]
    pub fn year(&self) -> i32 {
        self.year
    }

    /// The month, if known.
    #[must_use]
    pub fn month(&self) -> Option<u8> {
        self.month
    }

    /// The day, if known.
    #[must_use]
    pub fn day(&self) -> Option<u8> {
        self.day
    }

    /// How much of the date is known.
    #[must_use]
    pub fn precision(&self) -> DatePrecision {
        match (self.month, self.day) {
            (None, _) => DatePrecision::Year,
            (Some(_), None) => DatePrecision::Month,
            (Some(_), Some(_)) => DatePrecision::Day,
        }
    }

    /// The exact text this date was parsed from.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }

    fn key(&self) -> (i32, u8, u8) {
        (self.year, self.month.unwrap_or(0), self.day.unwrap_or(0))
    }

    fn epoch_day(&self) -> Option<i64> {
        Some(days_from_civil(self.year, self.month?, self.day?))
    }

    /// Compares on the components both dates know.
    ///
    /// Returns `None` when the known components are equal but one date knows
    /// more than the other — see the module header for why that is not `Less`.
    ///
    /// Not [`PartialOrd`]: `Eq` here is lexical (`db:M3.28` — the text is the
    /// stored value) and this comparison is semantic (chronological), and
    /// Rust requires the two to agree wherever `PartialOrd` is implemented.
    /// `Ord`/`PartialOrd` on a type whose `Eq` is lexical would be a silent
    /// invitation to `sort().dedup()`, which uses `==` and would not remove a
    /// duplicate instant written two different ways. See `lib:A-32`.
    #[must_use]
    pub fn semantic_cmp(&self, other: &Self) -> Option<Ordering> {
        let common = self.precision().min(other.precision());
        let (a, b) = (self.key(), other.key());
        let ord = match common {
            DatePrecision::Year => a.0.cmp(&b.0),
            DatePrecision::Month => (a.0, a.1).cmp(&(b.0, b.1)),
            DatePrecision::Day => a.cmp(&b),
        };
        match ord {
            Ordering::Equal if self.precision() != other.precision() => None,
            other_ord => Some(other_ord),
        }
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl FromStr for Date {
    type Err = ParseError;

    /// # Errors
    ///
    /// Returns [`ParseError`] if the text is not `YYYY`, `YYYY-MM`, or
    /// `YYYY-MM-DD` with in-range components. Day ranges are checked against
    /// the month, including February in leap years.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let parts: Vec<&str> = s.split('-').collect();
        let bad = |reason| ParseError::new("ISO8601 date", reason, s);

        let year_text = parts.first().copied().unwrap_or_default();
        // `D3.13a`: `20190114` is the basic format, refused by decision
        // (`lib:A-02`). Its year *is* four digits, so the check below would
        // misname it (`lib:A-161`).
        if parts.len() == 1 && year_text.len() == 8 && year_text.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(bad(
                "the ISO 8601 basic format (YYYYMMDD) is refused; write YYYY-MM-DD (D3.13a)",
            ));
        }
        if year_text.len() != 4 || !year_text.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad("year is not four digits"));
        }
        let year = ascii_4digits(year_text.as_bytes());

        let two = |text: &str, what| -> Result<u8, ParseError> {
            if text.len() != 2 || !text.bytes().all(|b| b.is_ascii_digit()) {
                return Err(bad(what));
            }
            Ok(ascii_2digits(text.as_bytes()))
        };

        let (month, day) = match parts.as_slice() {
            [_] => (None, None),
            [_, m] => (Some(two(m, "month is not two digits")?), None),
            [_, m, d] => (
                Some(two(m, "month is not two digits")?),
                Some(two(d, "day is not two digits")?),
            ),
            _ => return Err(bad("too many `-`-separated components")),
        };

        if month.is_some_and(|m| !(1..=12).contains(&m)) {
            return Err(bad("month is out of range"));
        }
        if let (Some(m), Some(d)) = (month, day)
            && (d < 1 || d > days_in_month(year, m))
        {
            return Err(bad("day is out of range for the month"));
        }

        Ok(Self {
            year,
            month,
            day,
            text: s.to_owned(),
        })
    }
}

/// Days from the civil epoch (1970-01-01) for a proleptic Gregorian date.
///
/// Howard Hinnant's `days_from_civil`, which is exact for the whole range of
/// `i32` years and needs no lookup table. Comparing or differencing instants
/// uses it only for dates with a known month and day (`D3.9`).
fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Days in a month, Gregorian, with the full leap rule.
///
/// The century exceptions matter here: 1900 was not a leap year, and dates of
/// birth in 1900 are still in live records.
///
/// `pub(crate)` because `rm::data_structures` needs it for interval-event
/// arithmetic and used to carry **its own copy** — identical but for the
/// fallback arm, and entirely untested (`lib:A-33`). One calendar, one place:
/// a leap rule fixed in one of two copies is a rule that disagrees with itself.
///
/// Returns `0` for a month outside 1–12, which is not a length but a refusal;
/// every caller must already have validated the month.
pub(crate) fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 0,
    }
}

/// An ISO 8601 time of day, to hour, minute, second, or fractional precision,
/// with an optional UTC offset.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Time {
    hour: u8,
    minute: Option<u8>,
    second: Option<u8>,
    /// Kept as text: `.5` and `.50` are the same quantity and different
    /// strings, and the string is what the record stores.
    fraction: Option<String>,
    offset: Option<Offset>,
    text: String,
}

impl Time {
    /// The hour, 0–23.
    #[must_use]
    pub fn hour(&self) -> u8 {
        self.hour
    }

    /// The minute, if known.
    #[must_use]
    pub fn minute(&self) -> Option<u8> {
        self.minute
    }

    /// The second, if known. `60` is accepted, for leap seconds.
    #[must_use]
    pub fn second(&self) -> Option<u8> {
        self.second
    }

    /// The fractional second as written, without its separator.
    #[must_use]
    pub fn fraction(&self) -> Option<&str> {
        self.fraction.as_deref()
    }

    /// The UTC offset, if the time carries one.
    #[must_use]
    pub fn offset(&self) -> Option<Offset> {
        self.offset
    }

    /// How much of the time is known.
    #[must_use]
    pub fn precision(&self) -> TimePrecision {
        match (self.minute, self.second, &self.fraction) {
            (None, _, _) => TimePrecision::Hour,
            (Some(_), None, _) => TimePrecision::Minute,
            (Some(_), Some(_), None) => TimePrecision::Second,
            (Some(_), Some(_), Some(_)) => TimePrecision::Fraction,
        }
    }

    /// The exact text this time was parsed from.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The offset-adjusted minute, second (including 60), and decimal fraction.
    #[must_use]
    fn ordering_key(&self, day: i64) -> (i64, u8, &str) {
        let minute = day * 1_440 + i64::from(self.hour) * 60 + i64::from(self.minute.unwrap_or(0))
            - i64::from(self.offset.map_or(0, |offset| offset.minutes));
        // Decimal fractions have an implicit trailing zero at every position.
        // Removing explicit trailing zeros makes digit-string order exact.
        let fraction = self.fraction().unwrap_or("").trim_end_matches('0');
        (minute, self.second.unwrap_or(0), fraction)
    }

    /// The first position after everything this time could mean, on the scale of
    /// [`Time::ordering_key`]: `09:00` covers the minute up to `09:01`. `None`
    /// for a time written with a fraction, which names one position.
    fn ordering_end(&self, day: i64) -> Option<(i64, u8, &'static str)> {
        let (minute, second, _) = self.ordering_key(day);
        match self.precision() {
            TimePrecision::Hour => Some((minute + 60, 0, "")),
            TimePrecision::Minute => Some((minute + 1, 0, "")),
            // A leap second included: `:61` still sorts before the next minute.
            TimePrecision::Second => Some((minute, second + 1, "")),
            TimePrecision::Fraction => None,
        }
    }
}

impl Time {
    /// Compares on the components both times know, after normalising to UTC.
    ///
    /// Returns `None` if exactly one side carries a UTC offset: a local time
    /// with no offset is unanchored, and could be up to 26 hours either side of
    /// the offset one. Also returns `None` when the known components agree but
    /// the precisions differ, for the reason given in the module header.
    ///
    /// A time covers everything its precision leaves open, so `09:00` against
    /// `09:00:30` is `None`: the first may be any second of that minute. Until
    /// `lib:A-166` a missing component was read as zero and the answer was
    /// `Less`.
    ///
    /// ```
    /// use core::cmp::Ordering;
    /// use openehr::base::iso8601::Time;
    ///
    /// let t = |s: &str| s.parse::<Time>().unwrap();
    /// assert_eq!(t("09:00Z").semantic_cmp(&t("09:00:30Z")), None);
    /// assert_eq!(t("09:00Z").semantic_cmp(&t("09:01:00Z")), Some(Ordering::Less));
    /// ```
    ///
    /// Not [`PartialOrd`] — see [`Date::semantic_cmp`] (`lib:A-32`).
    #[must_use]
    pub fn semantic_cmp(&self, other: &Self) -> Option<Ordering> {
        self.compare_on_days(0, other, 0)
    }

    fn compare_on_days(&self, day: i64, other: &Self, other_day: i64) -> Option<Ordering> {
        match (self.offset, other.offset) {
            (Some(_), None) | (None, Some(_)) => return None,
            _ => {}
        }
        let (a, b) = (self.ordering_key(day), other.ordering_key(other_day));
        // The earlier one must be over before the later one starts (`D3.14`).
        let established = match a.cmp(&b) {
            Ordering::Equal => self.precision() == other.precision(),
            Ordering::Less => self.ordering_end(day).is_none_or(|end| end <= b),
            Ordering::Greater => other.ordering_end(other_day).is_none_or(|end| end <= a),
        };
        established.then(|| a.cmp(&b))
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl FromStr for Time {
    type Err = ParseError;

    /// # Errors
    ///
    /// Returns [`ParseError`] if the text is not `hh[:mm[:ss[.sss]]]` with an
    /// optional `Z` or `±hh:mm` suffix, or if a component is out of range.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bad = |reason| ParseError::new("ISO8601 time", reason, s);
        let (body, offset) = split_offset(s).ok_or_else(|| bad("malformed UTC offset"))?;

        // `D3.10b`: ISO 8601 permits either `.` or `,` as the decimal sign —
        // openEHR's own external systems overwhelmingly write `,` (found
        // running EHRbase's own reference test corpus, `json_corpus.rs`,
        // `A-78`) — and `text` below stores the whole original string
        // regardless of which one appears, so accepting both here costs
        // nothing against `D3.10`'s "preserve the lexical form exactly":
        // `Display` never reconstructs from `fraction`, only from `text`.
        let (body, fraction) = match body.find(['.', ',']) {
            None => (body, None),
            Some(sep) => {
                let (head, frac) = (&body[..sep], &body[sep + 1..]);
                if frac.is_empty() || !frac.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(bad("fractional second is not a number"));
                }
                (head, Some(frac.to_owned()))
            }
        };

        let parts: Vec<&str> = body.split(':').collect();
        let two = |text: &str, what| -> Result<u8, ParseError> {
            if text.len() != 2 || !text.bytes().all(|b| b.is_ascii_digit()) {
                return Err(bad(what));
            }
            Ok(ascii_2digits(text.as_bytes()))
        };

        let (hour, minute, second) = match parts.as_slice() {
            // `D3.13a`, `lib:A-161`: `0915` and `091500` are the basic
            // format, which "hour is not two digits" would misname.
            [h] if matches!(h.len(), 4 | 6) && h.bytes().all(|b| b.is_ascii_digit()) => {
                return Err(bad(
                    "the ISO 8601 basic format (hhmm or hhmmss) is refused; write hh:mm or hh:mm:ss (D3.13a)",
                ));
            }
            [h] => (two(h, "hour is not two digits")?, None, None),
            [h, m] => (
                two(h, "hour is not two digits")?,
                Some(two(m, "minute is not two digits")?),
                None,
            ),
            [h, m, sec] => (
                two(h, "hour is not two digits")?,
                Some(two(m, "minute is not two digits")?),
                Some(two(sec, "second is not two digits")?),
            ),
            _ => return Err(bad("too many `:`-separated components")),
        };

        if fraction.is_some() && second.is_none() {
            return Err(bad("fractional part without a second"));
        }
        if hour > 23 {
            return Err(bad("hour is out of range"));
        }
        if minute.is_some_and(|m| m > 59) {
            return Err(bad("minute is out of range"));
        }
        // 60 is permitted: a leap second is a real instant, and a record that
        // captured one must not be rejected on read-back.
        if second.is_some_and(|sec| sec > 60) {
            return Err(bad("second is out of range"));
        }

        Ok(Self {
            hour,
            minute,
            second,
            fraction,
            offset,
            text: s.to_owned(),
        })
    }
}

/// Splits a trailing UTC offset from a time. Returns `None` if a suffix looks
/// like an offset but is malformed.
fn split_offset(s: &str) -> Option<(&str, Option<Offset>)> {
    if let Some(head) = s.strip_suffix('Z') {
        return Some((head, Some(Offset::UTC)));
    }
    // Search from the right, and only in the last 6 characters, so the `-` in a
    // date does not get mistaken for a sign when this is called on a date-time.
    // No sign at all is the common case — a local time — not a failure.
    let Some((idx, _)) = s
        .char_indices()
        .rev()
        .take(6)
        .find(|(_, c)| *c == '+' || *c == '-')
    else {
        return Some((s, None));
    };
    if idx == 0 {
        // The whole string is a sign and digits, which is an offset with no
        // time in front of it.
        return None;
    }
    let (head, tail) = s.split_at(idx);
    let sign = if tail.starts_with('-') { -1 } else { 1 };
    let digits = &tail[1..];
    // Checked before any split: `len()` counts *bytes*, so a single four-byte
    // character satisfies `digits.len() == 4` below and `split_at(2)` then
    // lands inside it and panics rather than returning `None` (**A-16**). An
    // offset is ASCII digits and an optional colon by definition, so rejecting
    // everything else here removes the whole class instead of that one index.
    if !digits.bytes().all(|b| b.is_ascii_digit() || b == b':') {
        return None;
    }
    let (hh, mm) = match digits.split_once(':') {
        Some((hh, mm)) => (hh, mm),
        None if digits.len() == 4 => digits.split_at(2),
        // Hours alone. Any length but two is refused by the check below, so
        // the arm needs no guard of its own (a guard here was unobservable).
        None => (digits, "00"),
    };
    if hh.len() != 2 || mm.len() != 2 {
        return None;
    }
    let hh: i32 = hh.parse().ok()?;
    let mm: i32 = mm.parse().ok()?;
    if hh > 14 || mm > 59 {
        return None;
    }
    Some((
        head,
        Some(Offset {
            minutes: sign * (hh * 60 + mm),
            zulu: false,
        }),
    ))
}

/// An ISO 8601 date-time: a [`Date`], optionally with a `T` and a [`Time`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DateTime {
    date: Date,
    time: Option<Time>,
    text: String,
}

impl DateTime {
    /// The date part.
    #[must_use]
    pub fn date(&self) -> &Date {
        &self.date
    }

    /// The time part, if the value carries one.
    #[must_use]
    pub fn time(&self) -> Option<&Time> {
        self.time.as_ref()
    }

    /// The UTC offset, if the value carries one.
    #[must_use]
    pub fn offset(&self) -> Option<Offset> {
        self.time.as_ref().and_then(Time::offset)
    }

    /// The exact text this date-time was parsed from.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl DateTime {
    /// The difference from `other` in whole seconds, positive when `self` is
    /// later.
    ///
    /// Returns `None` where the difference is not established: either value
    /// lacking a time of day or a full date, or exactly one of them carrying a
    /// UTC offset. A difference computed across an unanchored local time would
    /// be wrong by up to 26 hours.
    ///
    /// Each value counts from the earliest second it can mean: a missing minute
    /// or second is zero, and a fraction is dropped. Ask
    /// [`DateTime::semantic_cmp`] which of two values came first, not the sign
    /// of this difference.
    ///
    /// ```
    /// use openehr::base::iso8601::DateTime;
    ///
    /// let a: DateTime = "2026-07-31T09:00:00Z".parse().unwrap();
    /// let b: DateTime = "2026-07-31T17:30:00Z".parse().unwrap();
    /// assert_eq!(b.diff_seconds(&a), Some(30_600));
    /// assert_eq!(a.diff_seconds(&b), Some(-30_600));
    ///
    /// // Across a month boundary, and across the offset.
    /// let c: DateTime = "2026-08-01T00:00:00+01:00".parse().unwrap();
    /// assert_eq!(c.diff_seconds(&b), Some(19_800));
    ///
    /// // Not established: one local, one anchored.
    /// let local: DateTime = "2026-07-31T09:00:00".parse().unwrap();
    /// assert_eq!(local.diff_seconds(&a), None);
    /// ```
    #[must_use]
    pub fn diff_seconds(&self, other: &Self) -> Option<i64> {
        match (self.offset(), other.offset()) {
            (Some(_), None) | (None, Some(_)) => return None,
            _ => {}
        }
        Some(self.epoch_seconds()? - other.epoch_seconds()?)
    }

    /// Seconds from the civil epoch, normalised to UTC where an offset is
    /// present. `None` unless the value has a full date and a time of day.
    fn epoch_seconds(&self) -> Option<i64> {
        let time = self.time.as_ref()?;
        let days = self.date.epoch_day()?;
        let seconds = i64::from(time.hour()) * 3600
            + i64::from(time.minute().unwrap_or(0)) * 60
            + i64::from(time.second().unwrap_or(0));
        let offset = i64::from(time.offset().map_or(0, |o| o.minutes())) * 60;
        Some(days * 86_400 + seconds - offset)
    }
}

impl DateTime {
    /// Whether both values carry the same fraction of a second, so that
    /// [`DateTime::diff_seconds`] is exact and not rounded (`R4.12c`).
    pub(crate) fn same_fraction(&self, other: &Self) -> bool {
        let fraction = |value: &Self| {
            value
                .time()
                .and_then(Time::fraction)
                .map(|digits| digits.trim_end_matches('0').to_owned())
                .filter(|digits| !digits.is_empty())
        };
        fraction(self) == fraction(other)
    }

    /// Orders two values by the earliest instant each can mean.
    ///
    /// For choosing among values already known to qualify, such as "the last
    /// version committed by this time" (`V8.6`), where some choice must be made
    /// and must not depend on the order they are read in. It is **not** a claim
    /// about which came first: that is [`DateTime::semantic_cmp`], and it may
    /// be unknown. `None` when only one value carries a UTC offset, or when
    /// either has no time of day and the dates do not decide.
    ///
    /// ```
    /// use core::cmp::Ordering;
    /// use openehr::base::iso8601::DateTime;
    ///
    /// let dt = |s: &str| s.parse::<DateTime>().unwrap();
    /// let (minute, second) = (dt("2024-05-17T09:00Z"), dt("2024-05-17T09:00:30Z"));
    /// assert_eq!(minute.semantic_cmp(&second), None);
    /// assert_eq!(minute.earliest_cmp(&second), Some(Ordering::Less));
    /// ```
    #[must_use]
    pub fn earliest_cmp(&self, other: &Self) -> Option<Ordering> {
        if let (Some(a), Some(b)) = (&self.time, &other.time)
            && a.offset.is_some() == b.offset.is_some()
        {
            let days = (self.date.epoch_day()?, other.date.epoch_day()?);
            return Some(a.ordering_key(days.0).cmp(&b.ordering_key(days.1)));
        }
        self.semantic_cmp(other)
    }

    /// Compares timed values on a common calendar, accounting for UTC offsets.
    /// Date-only values retain the partial ordering of their known components.
    ///
    /// Not [`PartialOrd`] — see [`Date::semantic_cmp`] (`lib:A-32`).
    #[must_use]
    pub fn semantic_cmp(&self, other: &Self) -> Option<Ordering> {
        if let (Some(a), Some(b)) = (&self.time, &other.time) {
            return a.compare_on_days(self.date.epoch_day()?, b, other.date.epoch_day()?);
        }
        match self.date.semantic_cmp(&other.date)? {
            Ordering::Equal if self.time.is_some() || other.time.is_some() => None,
            order => Some(order),
        }
    }
}

impl fmt::Display for DateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl FromStr for DateTime {
    type Err = ParseError;

    /// # Errors
    ///
    /// Returns [`ParseError`] if either half is malformed, or if a `T`
    /// separator is present with nothing after it.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (date_text, time_text) = match s.split_once('T') {
            None => (s, None),
            Some((d, t)) => {
                if t.is_empty() {
                    return Err(ParseError::new(
                        "ISO8601 date-time",
                        "`T` with no time after it",
                        s,
                    ));
                }
                (d, Some(t))
            }
        };
        let date: Date = date_text
            .parse()
            .map_err(|e: ParseError| ParseError::new("ISO8601 date-time", e.reason, s))?;
        let time = time_text
            .map(str::parse::<Time>)
            .transpose()
            .map_err(|e: ParseError| ParseError::new("ISO8601 date-time", e.reason, s))?;
        // A time on a date that does not name a day places an instant inside a
        // month. Nothing can resolve that later, and it is far more often a
        // string-concatenation bug than a real partial value.
        if time.is_some() && date.precision() != DatePrecision::Day {
            return Err(ParseError::new(
                "ISO8601 date-time",
                "a time requires a full date",
                s,
            ));
        }
        Ok(Self {
            date,
            time,
            text: s.to_owned(),
        })
    }
}

/// An ISO 8601 duration: `[-]PnYnMnWnDTnHnMnS`.
///
/// openEHR permits the leading minus, which plain ISO 8601 does not, because
/// `HISTORY` offsets and `INSTRUCTION` timings need to express "two hours
/// before".
///
/// ```
/// use openehr::base::iso8601::Duration;
///
/// let d: Duration = "P1Y2M10DT2H30M".parse().unwrap();
/// assert_eq!(d.years(), 1);
/// assert_eq!(d.minutes(), 30);
/// assert!(!d.is_negative());
///
/// let back: Duration = "-PT2H".parse().unwrap();
/// assert!(back.is_negative());
/// assert_eq!(back.to_string(), "-PT2H");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Duration {
    negative: bool,
    years: u32,
    months: u32,
    weeks: u32,
    days: u32,
    hours: u32,
    minutes: u32,
    /// Seconds including any fractional part, kept as text for the same reason
    /// as [`Time::fraction`].
    seconds: Option<String>,
    text: String,
}

impl Duration {
    /// Whether the duration runs backwards.
    #[must_use]
    pub fn is_negative(&self) -> bool {
        self.negative
    }

    /// Years component.
    #[must_use]
    pub fn years(&self) -> u32 {
        self.years
    }

    /// Months component.
    #[must_use]
    pub fn months(&self) -> u32 {
        self.months
    }

    /// Weeks component.
    #[must_use]
    pub fn weeks(&self) -> u32 {
        self.weeks
    }

    /// Days component.
    #[must_use]
    pub fn days(&self) -> u32 {
        self.days
    }

    /// Hours component.
    #[must_use]
    pub fn hours(&self) -> u32 {
        self.hours
    }

    /// Minutes component.
    #[must_use]
    pub fn minutes(&self) -> u32 {
        self.minutes
    }

    /// Seconds component, as written.
    #[must_use]
    pub fn seconds(&self) -> Option<&str> {
        self.seconds.as_deref()
    }

    /// Whether every component is zero.
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.years == 0
            && self.months == 0
            && self.weeks == 0
            && self.days == 0
            && self.hours == 0
            && self.minutes == 0
            && self.seconds_value().is_some_and(|v| v == 0.0)
    }

    /// The seconds component as a number: `Some(0.0)` when none was written,
    /// and `None` when the text is not a finite number.
    ///
    /// The decimal sign may be `,` or `.` (`D3.10b`), and the text keeps
    /// whichever was written, so `,` is read as `.` here.
    fn seconds_value(&self) -> Option<f64> {
        let Some(text) = self.seconds.as_deref() else {
            // Fallback: no seconds component means zero seconds (ISO 8601 4.4.3.2:
            // a duration states only the components it has).
            return Some(0.0);
        };
        text.replace(',', ".").parse().ok()
    }

    /// The exact text this duration was parsed from.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The exact length: whole seconds, and the digits of any fraction without
    /// trailing zeros. `None` where there is no exact answer: a calendar
    /// duration, a negative one, or more whole seconds than an `i64` holds.
    pub(crate) fn exact_seconds(&self) -> Option<(i64, &str)> {
        if self.negative || self.years > 0 || self.months > 0 {
            return None;
        }
        // Fallback: no seconds component means zero seconds, as in
        // `seconds_value`.
        let text = self.seconds.as_deref().unwrap_or("0");
        let (whole, fraction) = text.split_once(['.', ',']).unwrap_or((text, ""));
        // `.5` has no whole part, which is zero seconds.
        let whole: i64 = if whole.is_empty() {
            0
        } else {
            whole.parse().ok()?
        };
        // Each component is a `u32`, so their sum fits easily; only the seconds
        // can overflow.
        let rest = i64::from(self.weeks) * 604_800
            + i64::from(self.days) * 86_400
            + i64::from(self.hours) * 3_600
            + i64::from(self.minutes) * 60;
        Some((whole.checked_add(rest)?, fraction.trim_end_matches('0')))
    }

    /// An **approximate** length in seconds, using 365.2425-day years and
    /// 30.436875-day months.
    ///
    /// Deliberately named `approx_`: a duration containing years or months has
    /// no exact length without an anchor date, because February is 28 or 29
    /// days and a year is 365 or 366. Use this for ordering and rough bucketing,
    /// never for computing a due date — `P1M` after 31 January is 28 February,
    /// which no fixed number of seconds produces.
    ///
    /// `None` when the seconds component is not a finite number, or the total
    /// is not finite (RCA-FLT-2): an unknown length, never `0`.
    #[must_use]
    pub fn approx_seconds(&self) -> Option<f64> {
        let secs = f64::from(self.years) * 365.2425 * 86_400.0
            + f64::from(self.months) * 30.436_875 * 86_400.0
            + f64::from(self.weeks) * 7.0 * 86_400.0
            + f64::from(self.days) * 86_400.0
            + f64::from(self.hours) * 3_600.0
            + f64::from(self.minutes) * 60.0
            + self.seconds_value()?;
        // The one check for a length no `f64` holds. Only the seconds can bring
        // one: every other component is a `u32`.
        if !secs.is_finite() {
            return None;
        }
        Some(if self.negative { -secs } else { secs })
    }
}

impl fmt::Display for Duration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl Duration {
    /// Orders by [`Duration::approx_seconds`], and refuses to order two
    /// durations whose approximations agree but whose component shapes differ —
    /// `P1M` and `P30D` are not comparable without a calendar anchor.
    ///
    /// Not [`PartialOrd`] — see [`Date::semantic_cmp`] (`lib:A-32`). Here the
    /// "semantic" value being compared is length, not chronological position,
    /// but the same lexical-`Eq`-versus-computed-order split applies: `.5`
    /// and `.50` are different stored strings and the same length.
    #[must_use]
    pub fn semantic_cmp(&self, other: &Self) -> Option<Ordering> {
        let (a, b) = (self.approx_seconds()?, other.approx_seconds()?);
        let calendarish = |d: &Self| d.years > 0 || d.months > 0;
        match a.partial_cmp(&b)? {
            Ordering::Equal
                if (calendarish(self) || calendarish(other)) && self.text != other.text =>
            {
                None
            }
            ord => Some(ord),
        }
    }
}

/// What a duration designator counts. Paired with its letter where the letters
/// are listed, so that the two `M`s cannot be confused and no letter is left for
/// a "none of these" arm (`W-23`).
#[derive(Clone, Copy)]
enum Component {
    Years,
    Months,
    Weeks,
    Days,
    Hours,
    Minutes,
    Seconds,
}

impl FromStr for Duration {
    type Err = ParseError;

    /// # Errors
    ///
    /// Returns [`ParseError`] if the text does not start with `P` (after an
    /// optional `-`), if a designator appears out of order or twice, if a
    /// designator has no number, or if the duration has no components at all.
    #[allow(clippy::too_many_lines)]
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bad = |reason| ParseError::new("ISO8601 duration", reason, s);
        let (negative, rest) = match s.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, s),
        };
        let Some(rest) = rest.strip_prefix('P') else {
            return Err(bad("does not start with `P`"));
        };

        let (date_part, time_part) = match rest.split_once('T') {
            None => (rest, ""),
            Some((d, t)) => {
                if t.is_empty() {
                    return Err(bad("`T` with no time components after it"));
                }
                (d, t)
            }
        };

        let mut out = Self {
            negative,
            years: 0,
            months: 0,
            weeks: 0,
            days: 0,
            hours: 0,
            minutes: 0,
            seconds: None,
            text: s.to_owned(),
        };
        let mut any = false;

        // Designators must appear in order and at most once. `P1D1D` and `P1M1Y`
        // are both rejected: the first double-counts, the second means a reader
        // that scans left to right and one that sums by designator disagree.
        let mut scan = |part: &str,
                        designators: &[(char, Component)],
                        is_time: bool|
         -> Result<(), ParseError> {
            let mut next_allowed = 0usize;
            let mut number = String::new();
            for ch in part.chars() {
                // `D3.10b`: `,` alongside `.` as the decimal sign — see
                // `Time::from_str`'s own comment; `number` keeps
                // whichever character was actually written, since
                // `out.seconds`' own callers (never `Display`, which
                // uses `text`) see it verbatim too.
                if ch.is_ascii_digit() || ((ch == '.' || ch == ',') && is_time) {
                    number.push(ch);
                    continue;
                }
                let Some(pos) = designators.iter().position(|(d, _)| *d == ch) else {
                    return Err(bad("unknown duration designator"));
                };
                if pos < next_allowed {
                    return Err(bad("duration designators are out of order or repeated"));
                }
                if number.is_empty() {
                    return Err(bad("designator with no number"));
                }
                next_allowed = pos + 1;
                any = true;
                let written = core::mem::take(&mut number);
                let whole = match designators[pos].1 {
                    Component::Seconds => {
                        if written.replace(',', ".").parse::<f64>().is_err() {
                            return Err(bad("seconds is not a number"));
                        }
                        out.seconds = Some(written);
                        continue;
                    }
                    Component::Years => &mut out.years,
                    Component::Months => &mut out.months,
                    Component::Weeks => &mut out.weeks,
                    Component::Days => &mut out.days,
                    Component::Hours => &mut out.hours,
                    Component::Minutes => &mut out.minutes,
                };
                if written.contains(['.', ',']) {
                    return Err(bad("only seconds may be fractional"));
                }
                *whole = written
                    .parse()
                    .map_err(|_| bad("component does not fit in u32"))?;
            }
            if number.is_empty() {
                Ok(())
            } else {
                Err(bad("number with no designator"))
            }
        };

        let date = [
            ('Y', Component::Years),
            ('M', Component::Months),
            ('W', Component::Weeks),
            ('D', Component::Days),
        ];
        let time = [
            ('H', Component::Hours),
            ('M', Component::Minutes),
            ('S', Component::Seconds),
        ];
        scan(date_part, &date, false)?;
        scan(time_part, &time, true)?;

        if !any {
            return Err(bad("no components"));
        }
        Ok(out)
    }
}

crate::impl_string_serde!(Date, "ISO8601 date");
crate::impl_string_serde!(Time, "ISO8601 time");
crate::impl_string_serde!(DateTime, "ISO8601 date-time");
crate::impl_string_serde!(Duration, "ISO8601 duration");

// `SemanticOrd`, delegating to each type's own inherent `semantic_cmp`
// above — not `impl_string_serde`-style macro reuse, and not
// `semantic_ord_via_partial_ord!` in `base::interval` (these four
// deliberately do not implement `PartialOrd`, for the reason
// `Date::semantic_cmp`'s own doc comment gives, `lib:A-32`).
//
// No blanket impl exists for `SemanticOrd`, deliberately (`base::interval`'s
// own doc comment): a type reaching `Interval<T>` needs an explicit impl,
// so that adding one is a decision, not a side effect of `T` happening to
// satisfy some other bound. This is that decision, made so `am::constraint`
// can bound `C_DATE`/`C_TIME`/`C_DATE_TIME`/`C_DURATION`'s own `constraint`
// field on `Interval<Date>` and friends the same way `C_INTEGER`/`C_REAL`
// already bound theirs on `Interval<i64>`/`Interval<Real>`.
impl SemanticOrd for Date {
    fn semantic_cmp(&self, other: &Self) -> Option<Ordering> {
        Self::semantic_cmp(self, other)
    }
}
impl SemanticOrd for Time {
    fn semantic_cmp(&self, other: &Self) -> Option<Ordering> {
        Self::semantic_cmp(self, other)
    }
}
impl SemanticOrd for DateTime {
    fn semantic_cmp(&self, other: &Self) -> Option<Ordering> {
        Self::semantic_cmp(self, other)
    }
}
impl SemanticOrd for Duration {
    fn semantic_cmp(&self, other: &Self) -> Option<Ordering> {
        Self::semantic_cmp(self, other)
    }
}

/// Converts 4 already-validated ASCII digit bytes to `i32`.
fn ascii_4digits(b: &[u8]) -> i32 {
    i32::from(b[0] - b'0') * 1000
        + i32::from(b[1] - b'0') * 100
        + i32::from(b[2] - b'0') * 10
        + i32::from(b[3] - b'0')
}

/// Converts 2 already-validated ASCII digit bytes to `u8`.
fn ascii_2digits(b: &[u8]) -> u8 {
    (b[0] - b'0') * 10 + (b[1] - b'0')
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    /// The `T`-with-nothing-after-it refusal in `DateTime::from_str`. Until
    /// this test it was reached only when a proptest generator happened to
    /// produce a trailing `T`, so the coverage ratchet measured 172 on one
    /// machine and 177 on the next (CI, 2026-11-25) with no code change.
    /// `D3.13a`, `lib:A-161`: the basic format is refused under its own
    /// name, in a date, a time, and either half of a date-time, and only
    /// where its length is a basic form; other lengths keep their own reason.
    #[test]
    fn the_basic_format_is_refused_by_name() {
        let basic =
            |e: ParseError| e.reason.contains("basic format") && e.reason.contains("D3.13a");
        for s in ["20190114", "20190114T09:15:00", "20190114T091500Z"] {
            let e = s.parse::<DateTime>().unwrap_err();
            assert!(basic(e.clone()), "{s}: {e}");
        }
        assert!(basic("20190114".parse::<Date>().unwrap_err()));
        for s in ["0915", "091500", "091500Z", "091500.5", "091500+01:00"] {
            let e = s.parse::<Time>().unwrap_err();
            assert!(basic(e.clone()), "{s}: {e}");
        }
        assert!(basic("2019-01-14T091500".parse::<DateTime>().unwrap_err()));
        // Not a basic form: the existing reasons stand.
        for (s, reason) in [
            ("201901", "year is not four digits"),
            ("2019011", "year is not four digits"),
            ("20190114-01", "year is not four digits"),
            ("2019a114", "year is not four digits"),
        ] {
            assert_eq!(s.parse::<Date>().unwrap_err().reason, reason, "{s}");
        }
        for (s, reason) in [
            ("091", "hour is not two digits"),
            ("09150", "hour is not two digits"),
            ("0915a0", "hour is not two digits"),
            ("09", ""),
        ] {
            match s.parse::<Time>() {
                Ok(_) => assert!(reason.is_empty(), "{s}"),
                Err(e) => assert_eq!(e.reason, reason, "{s}"),
            }
        }
    }

    #[test]
    fn a_date_time_with_a_t_and_no_time_is_refused() {
        for text in ["2024-01-01T", "2024T", "2024-05T"] {
            let error = text.parse::<DateTime>().unwrap_err();
            assert!(
                error.to_string().contains("no time after"),
                "{text}: {error}"
            );
        }
    }

    #[test]
    fn malformed_durations_are_refused_by_designator() {
        for text in [
            "PT1.5.5S",
            "PTxS",
            "P1.5D",
            "PT1.5M",
            "P99999999999D",
            "P1X",
            "PT1D",
        ] {
            assert!(text.parse::<Duration>().is_err(), "{text}");
        }
    }
    use crate::base::Interval;

    #[test]
    fn malformed_temporal_components_take_each_specific_refusal_path() {
        assert!("2024-13".parse::<Date>().is_err());
        assert_eq!(days_in_month(2024, 13), 0);

        let hour: Time = "12".parse().unwrap();
        assert_eq!(hour.precision(), TimePrecision::Hour);
        assert!("12:30.5".parse::<Time>().is_err());
        assert_eq!(split_offset("+1234"), None);

        assert!("PTnot-a-numberS".parse::<Duration>().is_err());
        assert!("P999999999999999999999Y".parse::<Duration>().is_err());
        assert!("P1Q".parse::<Duration>().is_err());
        assert!("P1".parse::<Duration>().is_err());
    }

    /// `Interval<Date>` etc. compile and behave correctly at all only because
    /// `SemanticOrd` is now implemented for these four types — before it
    /// existed, `Interval::closed::<Date>(...)` was a compile error, not a
    /// runtime gap. One test per type is enough: `Interval`'s own behaviour
    /// is already tested against `i32` in `base::interval`, and delegating to
    /// each type's already-tested inherent `semantic_cmp` is the entire
    /// implementation here.
    #[test]
    fn intervals_over_each_temporal_type_use_the_semantic_comparison() {
        let dates = Interval::closed(
            "2024-01-01".parse::<Date>().unwrap(),
            "2024-12-31".parse::<Date>().unwrap(),
        )
        .unwrap();
        assert!(dates.contains(&"2024-06-15".parse::<Date>().unwrap()));
        assert!(!dates.contains(&"2025-01-01".parse::<Date>().unwrap()));

        let times = Interval::closed(
            "08:00:00".parse::<Time>().unwrap(),
            "17:00:00".parse::<Time>().unwrap(),
        )
        .unwrap();
        assert!(times.contains(&"12:00:00".parse::<Time>().unwrap()));
        assert!(!times.contains(&"18:00:00".parse::<Time>().unwrap()));

        let date_times = Interval::closed(
            "2024-01-01T00:00:00Z".parse::<DateTime>().unwrap(),
            "2024-01-02T00:00:00Z".parse::<DateTime>().unwrap(),
        )
        .unwrap();
        assert!(date_times.contains(&"2024-01-01T12:00:00Z".parse::<DateTime>().unwrap()));
        assert!(!date_times.contains(&"2024-01-03T00:00:00Z".parse::<DateTime>().unwrap()));

        let durations = Interval::closed(
            "PT0S".parse::<Duration>().unwrap(),
            "PT1H".parse::<Duration>().unwrap(),
        )
        .unwrap();
        assert!(durations.contains(&"PT30M".parse::<Duration>().unwrap()));
        assert!(!durations.contains(&"PT2H".parse::<Duration>().unwrap()));
    }

    #[test]
    fn partial_dates_keep_their_precision_and_text() {
        for text in ["2024", "2024-05", "2024-05-17"] {
            let d: Date = text.parse().unwrap();
            assert_eq!(d.to_string(), text);
        }
        assert_eq!(
            "2024".parse::<Date>().unwrap().precision(),
            DatePrecision::Year
        );
        assert_eq!(
            "2024-05".parse::<Date>().unwrap().precision(),
            DatePrecision::Month
        );
    }

    #[test]
    fn a_coarser_date_is_not_ordered_inside_its_own_range() {
        let may: Date = "2024-05".parse().unwrap();
        let may_17: Date = "2024-05-17".parse().unwrap();
        // Mutation check for that behaviour: an implementation that completed
        // the missing day to 0 or 1 would answer Some(Less) here.
        assert_eq!(may.semantic_cmp(&may_17), None);
        // And the coarser value is still ordered where the answer is decidable.
        let april: Date = "2024-04".parse().unwrap();
        assert_eq!(april.semantic_cmp(&may_17), Some(Ordering::Less));
    }

    #[test]
    fn leap_day_validity_follows_the_gregorian_rule() {
        assert!("2024-02-29".parse::<Date>().is_ok());
        assert!("2023-02-29".parse::<Date>().is_err());
        assert!("2000-02-29".parse::<Date>().is_ok()); // divisible by 400
        assert!("1900-02-29".parse::<Date>().is_err()); // divisible by 100
    }

    #[test]
    fn offsets_normalise_before_comparison() {
        let london: Time = "12:00:00+01:00".parse().unwrap();
        let utc: Time = "11:00:00Z".parse().unwrap();
        assert_eq!(london.semantic_cmp(&utc), Some(Ordering::Equal));
    }

    #[test]
    fn a_local_time_is_not_comparable_with_an_anchored_one() {
        let local: Time = "11:00:00".parse().unwrap();
        let utc: Time = "11:00:00Z".parse().unwrap();
        assert_eq!(local.semantic_cmp(&utc), None);
    }

    #[test]
    fn date_time_rejects_a_time_on_a_partial_date() {
        assert!("2024-05T10:00:00".parse::<DateTime>().is_err());
        assert!("2024-05-17T10:00:00Z".parse::<DateTime>().is_ok());
    }

    #[test]
    fn date_times_compare_across_utc_day_boundaries() {
        use Ordering::{Equal, Less};
        let dt = |s: &str| s.parse::<DateTime>().unwrap();
        for (left, right, expected) in [
            (
                "2024-03-01T00:15:00+05:45",
                "2024-02-29T18:30:00Z",
                Some(Equal),
            ),
            (
                "2025-01-01T00:05:00+14:00",
                "2024-12-31T23:55:00-10:00",
                Some(Less),
            ),
            (
                "2024-12-31T20:00:00.499-04:00",
                "2025-01-01T00:00:00.5Z",
                Some(Less),
            ),
            ("2024-12-31T20:00-04:00", "2025-01-01T00:00:00Z", None),
            ("2024-12-31T20:00:00", "2025-01-01T00:00:00Z", None),
            // A date-only value and a timed one on the same day: the day says
            // nothing about which comes first, so they are incomparable. On
            // different days the date alone decides.
            ("2024-12-31", "2024-12-31T10:00:00Z", None),
            ("2024-12-30", "2024-12-31T10:00:00Z", Some(Less)),
            ("2016-12-31T23:59:60Z", "2017-01-01T00:00:00Z", Some(Less)),
        ] {
            assert_eq!(
                dt(left).semantic_cmp(&dt(right)),
                expected,
                "{left} vs {right}"
            );
            assert_eq!(
                dt(right).semantic_cmp(&dt(left)),
                expected.map(Ordering::reverse)
            );
        }
    }

    /// `D3.14`, `lib:A-166`: a time covers everything its precision leaves
    /// open. Every pair is asked both ways round.
    #[test]
    fn a_partial_time_is_ordered_only_where_every_reading_agrees() {
        use Ordering::{Equal, Greater, Less};
        let dt = |s: &str| format!("2026-08-01T{s}").parse::<DateTime>().unwrap();
        for (left, right, expected) in [
            // The same hour, minute or second: unknown.
            ("09Z", "09:30Z", None),
            ("09Z", "09:59:59.9Z", None),
            ("09:00Z", "09:00:30Z", None),
            ("09:00Z", "09:00:59.999Z", None),
            ("09:00Z", "09:00:60Z", None),
            ("09:00:00Z", "09:00:00.5Z", None),
            // The next one: known.
            ("09Z", "10Z", Some(Less)),
            ("09Z", "10:00:00.0Z", Some(Less)),
            ("09:00Z", "09:01:00Z", Some(Less)),
            ("09:00:00.9Z", "09:00:01Z", Some(Less)),
            ("09:00:60Z", "09:01Z", Some(Less)),
            // The one before, whatever the precision.
            ("09:00Z", "08:59:59.9Z", Some(Greater)),
            ("09Z", "08:59Z", Some(Greater)),
            // Offsets are normalised first, half-hour ones included: these two
            // hours overlap by thirty minutes.
            ("11:00+02:00", "09:00Z", Some(Equal)),
            ("11:00+02:00", "09:00:30Z", None),
            ("09+00:30", "09Z", None),
            ("09+00:30", "08:15Z", Some(Greater)),
        ] {
            let (a, b) = (dt(left), dt(right));
            assert_eq!(a.semantic_cmp(&b), expected, "{left} vs {right}");
            assert_eq!(
                b.semantic_cmp(&a),
                expected.map(Ordering::reverse),
                "{right} vs {left}"
            );
        }
    }

    #[test]
    fn the_earliest_reading_orders_what_the_comparison_leaves_open() {
        use Ordering::{Equal, Less};
        let cmp = |a: &str, b: &str| {
            a.parse::<DateTime>()
                .unwrap()
                .earliest_cmp(&b.parse().unwrap())
        };
        let minute = "2026-08-01T09:00Z";
        assert_eq!(cmp(minute, "2026-08-01T09:00:30Z"), Some(Less));
        assert_eq!(cmp(minute, "2026-08-01T11:00:00+02:00"), Some(Equal));
        assert_eq!(cmp("2026-07-31T23:00Z", minute), Some(Less));
        // An offset on one side only is still no answer.
        assert_eq!(cmp(minute, "2026-08-01T09:00:30"), None);
        // Without a time of day, the dates decide or nothing does.
        assert_eq!(cmp("2026-07-31", minute), Some(Less));
        assert_eq!(cmp("2026-08-01", minute), None);
    }

    #[test]
    fn an_exact_length_keeps_its_fraction_or_is_refused() {
        let exact = |s: &str| {
            s.parse::<Duration>()
                .unwrap()
                .exact_seconds()
                .map(|(whole, fraction)| (whole, fraction.to_owned()))
        };
        let some = |whole, fraction: &str| Some((whole, fraction.to_owned()));
        assert_eq!(exact("P1W2DT3H4M5S"), some(788_645, ""));
        assert_eq!(exact("PT1.50S"), some(1, "5"));
        assert_eq!(exact("PT1,5S"), some(1, "5"));
        assert_eq!(exact("PT.5S"), some(0, "5"));
        assert_eq!(exact("PT2.0S"), some(2, ""));
        assert_eq!(exact("PT9223372036854775807S"), some(i64::MAX, ""));
        for none in [
            "PT9223372036854775808S",
            "PT1M9223372036854775807S",
            "P1M",
            "P1Y",
            "-PT1S",
        ] {
            assert_eq!(exact(none), None, "{none}");
        }
    }

    #[test]
    fn differencing_two_instants_crosses_months_and_offsets() {
        let dt = |t: &str| t.parse::<DateTime>().unwrap();
        assert_eq!(
            dt("2026-07-31T17:30:00Z").diff_seconds(&dt("2026-07-31T09:00:00Z")),
            Some(30_600)
        );
        // Across a month boundary and a leap day.
        assert_eq!(
            dt("2024-03-01T00:00:00Z").diff_seconds(&dt("2024-02-28T00:00:00Z")),
            Some(172_800)
        );
        assert_eq!(
            dt("2023-03-01T00:00:00Z").diff_seconds(&dt("2023-02-28T00:00:00Z")),
            Some(86_400)
        );
        // Across a year and a century-rule non-leap year.
        assert_eq!(
            dt("1900-03-01T00:00:00Z").diff_seconds(&dt("1900-02-28T00:00:00Z")),
            Some(86_400)
        );
        // Offsets normalise before differencing.
        assert_eq!(
            dt("2026-07-31T10:00:00+01:00").diff_seconds(&dt("2026-07-31T09:00:00Z")),
            Some(0)
        );
        // Not established.
        assert_eq!(
            dt("2026-07-31T09:00:00").diff_seconds(&dt("2026-07-31T09:00:00Z")),
            None
        );
        assert_eq!(dt("2026-07-31").diff_seconds(&dt("2026-07-30")), None);
    }

    #[test]
    fn durations_round_trip_and_reject_disorder() {
        for text in ["P1Y", "P1Y2M3W4DT5H6M7.5S", "-PT30M", "PT0S"] {
            assert_eq!(text.parse::<Duration>().unwrap().to_string(), text);
        }
        for text in ["P1M1Y", "P1D1D", "1Y", "P", "PT", "P1.5D", "PY"] {
            assert!(text.parse::<Duration>().is_err(), "accepted {text}");
        }
    }

    /// `D3.10b`, `A-78`, `Duration`'s own half: `,` accepted in `PnTnSn`'s
    /// fractional seconds, the exact scanned text (separator included)
    /// still what `seconds()` and `Display` both answer, and still refused
    /// as a fractional sign on a non-seconds component either way.
    #[test]
    fn a_durations_comma_decimal_sign_is_accepted_like_a_full_stop() {
        let d: Duration = "PT1H2M7,5S".parse().unwrap();
        assert_eq!(d.seconds(), Some("7,5"));
        assert_eq!(d.to_string(), "PT1H2M7,5S");
        for bad in ["P1,5D", "PT1,5H", "PT1,5M"] {
            assert!(bad.parse::<Duration>().is_err(), "accepted {bad}");
        }
    }

    #[test]
    fn duration_minute_and_month_are_disambiguated_by_the_t() {
        let month: Duration = "P1M".parse().unwrap();
        assert_eq!((month.months(), month.minutes()), (1, 0));
        let minute: Duration = "PT1M".parse().unwrap();
        assert_eq!((minute.months(), minute.minutes()), (0, 1));
    }

    #[test]
    fn calendar_durations_are_not_ordered_against_equivalent_day_counts() {
        // P12M and P1Y have identical approximations by construction, so a
        // naive comparison reports Equal — and they are not equal, because
        // "twelve months from 31 January" and "one year from 31 January" land
        // on the same day only by the accident of that anchor.
        let twelve_months: Duration = "P12M".parse().unwrap();
        let one_year: Duration = "P1Y".parse().unwrap();
        assert_eq!(twelve_months.semantic_cmp(&one_year), None);

        // Where a calendar component is present but the approximations differ,
        // the answer is still decidable.
        let one_month: Duration = "P1M".parse().unwrap();
        let thirty_days: Duration = "P30D".parse().unwrap();
        assert_eq!(
            one_month.semantic_cmp(&thirty_days),
            Some(Ordering::Greater)
        );
    }

    /// A UTC offset renders with the sign it was parsed with.
    ///
    /// The comparison that picks `-` or `+` could be inverted, made `==`, or
    /// widened to `<=`, and no test noticed (`lib:A-09`). A flipped sign on
    /// `-05:00` is a ten-hour error in a clinical timestamp, and this crate
    /// stores the lexical form as authoritative precisely so the offset a
    /// caller wrote survives (`db:M3.28`).
    ///
    /// `Z` and `+00:00` are also distinguished here: both are UTC, and both
    /// must print back as they came, because the text *is* the stored value.
    #[test]
    fn an_offset_prints_back_with_the_sign_it_arrived_with() {
        let offset_of = |text: &str| {
            text.parse::<Time>()
                .unwrap_or_else(|e| panic!("{text}: {e}"))
                .offset()
                .unwrap_or_else(|| panic!("{text} carries no offset"))
        };

        for (text, minutes, rendered) in [
            ("12:00:00-05:00", -300, "-05:00"),
            ("12:00:00+05:30", 330, "+05:30"),
            ("12:00:00-00:30", -30, "-00:30"),
            // Zero, both ways round. `+00:00` is not `-00:00`, and neither is
            // `Z` — the `<` could become `<=` and turn `+00:00` into
            // `-00:00` with nothing failing.
            ("12:00:00+00:00", 0, "+00:00"),
            ("12:00:00Z", 0, "Z"),
        ] {
            let offset = offset_of(text);
            assert_eq!(offset.minutes(), minutes, "{text}");
            assert_eq!(offset.to_string(), rendered, "{text}");
            // The whole value round-trips too: the lexical form is what is
            // stored, so a re-rendering that differs is a rewritten record.
            assert_eq!(text.parse::<Time>().unwrap().as_str(), text);
        }
    }

    /// The civil-date-to-epoch conversion, against values computed elsewhere.
    ///
    /// Every arithmetic operation in `days_from_civil` survived mutation
    /// (`lib:A-09`): the era division, the `y - 399` correction for negative
    /// years, the day-of-year term, and the two constants at the end.
    ///
    /// **Called directly, not through `diff_seconds`.** That is the whole
    /// point. Its only caller differences two of these, and a difference
    /// cancels every constant — `+ day - 1` could become `+ day + 1` and
    /// `- 719_468` could become `+ 719_468`, shifting every date by the same
    /// amount, with no comparison able to tell. Testing a function only
    /// through the caller that cancels half of it is how five of these
    /// survived a table of nine dates.
    ///
    /// This is the conversion behind the derived UTC column (`db:M3.28`), and
    /// time-ranged queries must use that column rather than the lexical one
    /// (`db:P6.14`). A wrong day here is a query that returns the wrong
    /// encounters and says nothing.
    ///
    /// **The expected values are from Python's `datetime`, not from this
    /// code.** A table generated by running the function under test would
    /// confirm only that it still does what it did. Year 0 is not
    /// representable in `datetime`; those rows come from their year-400
    /// counterparts less one 400-year cycle of 146,097 days, which is exact by
    /// construction and was checked against a representable pair.
    #[test]
    fn days_from_the_civil_epoch_match_an_independent_calendar() {
        for (year, month, day, days) in [
            (1970, 1, 1, 0),
            (1969, 12, 31, -1),
            // A leap day in a century that is a leap year, and the day after
            // one that is not: 2000 was, 1900 was not. Dates of birth in 1900
            // are still in live records.
            (2000, 2, 29, 11_016),
            (1900, 3, 1, -25_508),
            (2026, 8, 3, 20_668),
            // Before the epoch by centuries, where the era division stops
            // cancelling.
            (1582, 10, 15, -141_427),
            (1600, 2, 29, -135_081),
            (2400, 2, 29, 157_113),
            (1, 1, 1, -719_162),
            (1, 3, 1, -719_103),
            // Year 0 and earlier is where `y` goes negative and the `y - 399`
            // correction is the only thing keeping the era division truncating
            // the right way. Nothing reached it before: `0001-01-01` gives
            // `y = 0`, which is still the non-negative branch.
            (0, 1, 1, -719_528),
            (0, 2, 29, -719_469),
            (0, 3, 1, -719_468),
            (0, 12, 31, -719_163),
        ] {
            assert_eq!(
                days_from_civil(year, month, day),
                days,
                "{year:04}-{month:02}-{day:02}"
            );
        }

        // And the caller still agrees, which is what the rest of the crate
        // uses.
        let a: DateTime = "2026-08-03T00:00:00Z".parse().unwrap();
        let epoch: DateTime = "1970-01-01T00:00:00Z".parse().unwrap();
        assert_eq!(a.diff_seconds(&epoch), Some(20_668 * 86_400));
    }

    /// A malformed date component is refused, each on its own account.
    ///
    /// Both `||`s in the parser could become `&&`, which accepts a year or a
    /// month of the right *length* made of anything at all — `20x6-01-01` and
    /// `2026-ab-01`. A date is the field openEHR stores as authoritative text
    /// (`db:M3.28`), so what is accepted here is what is stored forever.
    #[test]
    fn a_date_component_must_be_the_right_length_and_all_digits() {
        for text in [
            "20x6-01-01", // four characters, not four digits
            "202-01-01",  // three digits
            "20266-01-01",
            "2026-ab-01", // two characters, not two digits
            "2026-1-01",  // one digit
            "2026-011-01",
            "2026-01-ab",
            "2026-01-1",
        ] {
            assert!(
                text.parse::<Date>().is_err(),
                "{text} was accepted as a date"
            );
        }
        // And the well-formed partial precisions still parse.
        for text in ["2026", "2026-01", "2026-01-31"] {
            assert_eq!(text.parse::<Date>().unwrap().as_str(), text);
        }
    }

    /// A UTC offset in every form the parser accepts, and every form it must
    /// refuse.
    ///
    /// `split_offset` is where an offset becomes a number, and nineteen of its
    /// mutants survived (`lib:A-09`): the sign, the two length guards that tell
    /// `+0530` from `+05`, and both halves of the range check. It is also where
    /// `lib:A-16` lived — a multi-byte character satisfying `len() == 4` and
    /// `split_at(2)` landing inside it — so what this function refuses is a
    /// safety property, not only a correctness one.
    #[test]
    fn every_offset_form_is_read_and_every_malformed_one_refused() {
        let minutes = |text: &str| {
            text.parse::<Time>()
                .unwrap_or_else(|e| panic!("{text}: {e}"))
                .offset()
                .map(|o| o.minutes())
        };

        // Extended, basic, and hour-only — the three shapes, each with both
        // signs. The `digits.len() == 4` and `== 2` guards are what separate
        // them, and both were free.
        assert_eq!(minutes("12:00:00+05:30"), Some(330));
        assert_eq!(minutes("12:00:00+0530"), Some(330));
        assert_eq!(minutes("12:00:00+05"), Some(300));
        assert_eq!(minutes("12:00:00-05:30"), Some(-330));
        assert_eq!(minutes("12:00:00-0530"), Some(-330));
        assert_eq!(minutes("12:00:00-05"), Some(-300));
        // No offset at all is an unanchored local time, not a zero offset.
        assert_eq!(minutes("12:00:00"), None);

        // The boundaries of the range check. `+14:00` is the largest offset in
        // use (Kiribati); `59` is the largest minute. Both `>` could become
        // `>=` and reject a legal offset, or `==` and admit an absurd one.
        assert_eq!(minutes("12:00:00+14:00"), Some(840));
        assert_eq!(minutes("12:00:00+13:59"), Some(839));
        for bad in [
            "12:00:00+15:00", // hours out of range
            "12:00:00+14:60", // minutes out of range
            "12:00:00+99:00",
            "12:00:00+5:30", // one digit
            "12:00:00+05:3",
            "12:00:00+053", // three digits: neither shape
            "12:00:00+05300",
            "12:00:00+ab:cd",
            // The `lib:A-16` shape: four *bytes*, one character. A length
            // check in bytes with a split in characters panicked here.
            "12:00:00+\u{1F600}",
        ] {
            assert!(bad.parse::<Time>().is_err(), "{bad} was accepted");
        }
    }

    /// A time at each precision, and how the parser refuses a malformed one.
    ///
    /// The `[h]` and `[h, m]` arms could each be deleted — hour-only and
    /// hour-and-minute times are legal ISO 8601 and openEHR stores them — and
    /// both length-and-digit guards could be widened to accept `1x:00`.
    #[test]
    fn a_time_parses_at_each_precision_and_keeps_its_text() {
        for (text, hour, minute, second, fraction) in [
            ("09", 9u8, None, None, None),
            ("09:30", 9, Some(30u8), None, None),
            ("09:30:15", 9, Some(30), Some(15u8), None),
            ("09:30:15.250", 9, Some(30), Some(15), Some("250")),
            // A leap second is accepted, as the accessor's documentation says.
            ("23:59:60", 23, Some(59), Some(60), None),
        ] {
            let t: Time = text.parse().unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(t.hour(), hour, "{text}");
            assert_eq!(t.minute(), minute, "{text}");
            assert_eq!(t.second(), second, "{text}");
            assert_eq!(t.fraction(), fraction, "{text}");
            // The lexical form is the stored value (`db:M3.28`).
            assert_eq!(t.as_str(), text);
        }

        for bad in [
            "1x:00",
            "9:00",
            "090",
            "09:0",
            "09:000",
            "09:30:1",
            "09:30:15.",
            "09:30:15.x",
            "09:30:15:00",
        ] {
            assert!(bad.parse::<Time>().is_err(), "{bad} was accepted as a time");
        }
    }

    /// `D3.10b`, `A-78`: `,` alongside `.` as the fractional-second decimal
    /// sign — `openEHR/adl-antlr`'s own `SECOND_DEC_SEP : '.' | ',' ;`
    /// (`base_lexer.g4`), and the spelling real external systems write, found
    /// running `EHRbase`'s own reference test corpus (`tests/json_corpus.rs`):
    /// 21 of 57 real fixtures used it and none of them parsed before this.
    /// `fraction()` answers the digits either way, with no separator
    /// character in it, matching the `.`-form's own contract; the exact
    /// input text — separator included — is still what `Display` prints
    /// (`D3.10`, unaffected by which sign was used).
    #[test]
    fn a_comma_decimal_sign_is_accepted_like_a_full_stop() {
        let t: Time = "18:36:49,294".parse().unwrap();
        assert_eq!(t.fraction(), Some("294"));
        assert_eq!(t.as_str(), "18:36:49,294");

        let dt: DateTime = "2019-01-14T18:36:49,294+00:00".parse().unwrap();
        assert_eq!(dt.time().unwrap().fraction(), Some("294"));
        assert_eq!(dt.as_str(), "2019-01-14T18:36:49,294+00:00");

        // Still refused where a `.` would be: no digits after the sign, or a
        // second `.`/`,` naming two separators for one fraction.
        for bad in ["18:36:49,", "18:36:49,x", "18:36:49.5,0"] {
            assert!(bad.parse::<Time>().is_err(), "{bad} was accepted as a time");
        }
    }

    /// `D3.18`: compare each component and compare across their boundaries.
    #[test]
    fn times_order_by_the_instant_they_denote() {
        let t = |s: &str| s.parse::<Time>().unwrap();

        // Each component in isolation, so no other term can carry the result.
        assert_eq!(
            t("09:00:00").semantic_cmp(&t("10:00:00")),
            Some(Ordering::Less)
        );
        assert_eq!(
            t("09:00:00").semantic_cmp(&t("09:01:00")),
            Some(Ordering::Less)
        );
        assert_eq!(
            t("09:00:00").semantic_cmp(&t("09:00:01")),
            Some(Ordering::Less)
        );
        assert_eq!(
            t("09:00:00.100").semantic_cmp(&t("09:00:00.200")),
            Some(Ordering::Less)
        );

        // Across components, which is the only way the *scale* of each term is
        // tested. Comparing `09:00:00` with `09:01:00` cannot tell `m * 60_000`
        // from `m + 60_000` — addition is monotonic too, so the ordering comes
        // out the same. These pairs cross a boundary, so a term with the wrong
        // magnitude reverses them.
        assert_eq!(
            t("00:02:00").semantic_cmp(&t("00:00:59")),
            Some(Ordering::Greater),
            "a minute is not sixty seconds"
        );
        assert_eq!(
            t("00:00:02").semantic_cmp(&t("00:00:00.500")),
            Some(Ordering::Greater),
            "a second is not 1000ms"
        );
        assert_eq!(
            t("01:00:00").semantic_cmp(&t("00:59:59")),
            Some(Ordering::Greater),
            "an hour is not sixty minutes"
        );
        // A fraction remains within its second.
        assert_eq!(
            t("09:00:00.5").semantic_cmp(&t("09:00:01")),
            Some(Ordering::Less),
            "`.5` was read as five seconds"
        );

        // Trailing zeros preserve the value. `Eq` here is
        // lexical identity, and the two are deliberately different values that
        // denote the same instant (`lib:A-32`).
        assert_eq!(
            t("09:00:00.5").semantic_cmp(&t("09:00:00.499")),
            Some(Ordering::Greater)
        );
        let same = Some(Ordering::Equal);
        assert_eq!(t("09:00:00.5").semantic_cmp(&t("09:00:00.500")), same);
        assert_eq!(
            t("09:00:00.5009").semantic_cmp(&t("09:00:00.500")),
            Some(Ordering::Greater)
        );

        // Offsets are normalised before comparing (`D3.18`): the same instant
        // written two ways orders equal, and a later local time can be the
        // earlier instant.
        assert_eq!(t("12:00:00+01:00").semantic_cmp(&t("11:00:00Z")), same);
        assert_eq!(
            t("12:00:00+01:00").semantic_cmp(&t("12:00:00Z")),
            Some(Ordering::Less)
        );

        // Equal on what both know, but different precision: unordered. A
        // 09:00 that might be 09:00:59 is not "the same as" 09:00:00.
        assert_eq!(t("09:00").semantic_cmp(&t("09:00:00")), None);
        // One anchored and one not: unordered, whatever the components say.
        assert_eq!(t("12:00:00Z").semantic_cmp(&t("12:00:00")), None);
    }

    /// `Eq` and `semantic_cmp` answer different questions, and neither one is
    /// a stdlib trait, so there is no contract for them to violate.
    ///
    /// `Eq` is derived and therefore **lexical**: two values are equal when
    /// they were written the same way. `semantic_cmp` normalises to UTC
    /// (`D3.18`) and compares instants. So `11:00:00Z` and `12:00:00+01:00`
    /// order `Equal` under `semantic_cmp` while `==` says they differ — and
    /// that is fine, because `PartialOrd` (whose contract requires the two to
    /// agree) is not implemented for this type. `semantic_cmp` is a plain
    /// method precisely so the disagreement cannot become the bug this type
    /// used to have (`lib:A-32`, `D3.18a`): lexical equality is record
    /// identity (`db:M3.28` — the text is the stored value, `.5` and `.50` are
    /// different strings, and `Hash` must agree with `Eq`), while instant
    /// ordering is what a query needs, and neither can move without losing
    /// the other.
    ///
    /// **What this buys a caller:** `<`, `sort()`, and `dedup()` do not exist
    /// for this type at all, so there is no operator that silently means
    /// "semantically" while looking like it means "lexically". Ordering by
    /// instant is spelled `semantic_cmp` everywhere, on purpose.
    #[test]
    fn eq_is_lexical_and_semantic_cmp_is_not_the_same_question() {
        let t = |s: &str| s.parse::<Time>().unwrap();
        let (utc, plus_one) = (t("11:00:00Z"), t("12:00:00+01:00"));

        assert_eq!(utc.semantic_cmp(&plus_one), Some(Ordering::Equal));
        assert_ne!(utc, plus_one, "`Eq` is lexical, and these differ");
        // The consequence, stated so it cannot surprise anyone twice: none of
        // the three comparison operators is true for a pair that `partial_cmp`
        // calls equal. Written with `matches!` because clippy rightly objects
        // to negating `<` on a partially ordered type — the objection is the
        // point, and the operators are exactly what a caller reaches for.
        assert!(matches!(utc.semantic_cmp(&plus_one), Some(Ordering::Equal)));
        assert!(!matches!(utc.semantic_cmp(&plus_one), Some(Ordering::Less)));
        assert!(!matches!(
            utc.semantic_cmp(&plus_one),
            Some(Ordering::Greater)
        ));
        assert_ne!(utc, plus_one);

        // The same for a fraction written two ways.
        assert_eq!(
            t("09:00:00.5").semantic_cmp(&t("09:00:00.50")),
            Some(Ordering::Equal)
        );
        assert_ne!(t("09:00:00.5"), t("09:00:00.50"));

        // And identical text is equal by both notions, which is the case the
        // rest of the crate relies on.
        assert_eq!(utc, t("11:00:00Z"));
        assert_eq!(utc.semantic_cmp(&t("11:00:00Z")), Some(Ordering::Equal));
    }

    /// Every component of a duration, and the approximate length it implies.
    ///
    /// The `weeks`, `days` and `seconds` accessors could each return a
    /// constant, and four of the six additions in `approx_seconds` could be a
    /// subtraction or a multiplication, with nothing failing (`lib:A-09`).
    /// `approx_seconds` is what orders durations, and a wrong sign on the
    /// weeks term makes `P2W` shorter than `P1W`.
    ///
    /// The expected totals are computed here from the documented constants —
    /// 365.2425-day years and 30.436875-day months — rather than by running
    /// the function, so an inverted operator has nowhere to hide.
    #[test]
    fn a_duration_reports_each_component_and_an_approximate_length() {
        let d: Duration = "P1Y2M3W4DT5H6M7.5S".parse().unwrap();
        assert!(!d.is_negative());
        assert_eq!(d.years(), 1);
        assert_eq!(d.months(), 2);
        assert_eq!(d.weeks(), 3);
        assert_eq!(d.days(), 4);
        assert_eq!(d.hours(), 5);
        assert_eq!(d.minutes(), 6);
        assert_eq!(d.seconds(), Some("7.5"));
        assert_eq!(d.as_str(), "P1Y2M3W4DT5H6M7.5S");

        let want = 365.2425 * 86_400.0
            + 2.0 * 30.436_875 * 86_400.0
            + 3.0 * 7.0 * 86_400.0
            + 4.0 * 86_400.0
            + 5.0 * 3_600.0
            + 6.0 * 60.0
            + 7.5;
        assert!(
            (d.approx_seconds().unwrap() - want).abs() < 1e-6,
            "{:?} != {want}",
            d.approx_seconds()
        );

        // Each term alone, so no other can carry the result — this is what the
        // combined case above cannot show.
        for (text, seconds) in [
            ("P1Y", 365.2425 * 86_400.0),
            ("P1M", 30.436_875 * 86_400.0),
            ("P1W", 7.0 * 86_400.0),
            ("P1D", 86_400.0),
            ("PT1H", 3_600.0),
            ("PT1M", 60.0),
            ("PT1S", 1.0),
            ("PT0S", 0.0),
        ] {
            let d: Duration = text.parse().unwrap_or_else(|e| panic!("{text}: {e}"));
            assert!(
                (d.approx_seconds().unwrap() - seconds).abs() < 1e-6,
                "{text}: {:?} != {seconds}",
                d.approx_seconds()
            );
        }

        // Each is longer than one of itself, which a flipped sign breaks.
        for (more, less) in [("P2W", "P1W"), ("P2D", "P1D"), ("PT2S", "PT1S")] {
            let (a, b): (Duration, Duration) = (more.parse().unwrap(), less.parse().unwrap());
            assert!(
                a.approx_seconds().unwrap() > b.approx_seconds().unwrap(),
                "{more} is not longer than {less}"
            );
        }

        // A duration with no seconds component reports none, rather than zero:
        // "no seconds were written" and "zero seconds" are different records.
        let d: Duration = "P1D".parse().unwrap();
        assert_eq!(d.seconds(), None);
        assert_eq!(d.weeks(), 0);
        assert_eq!(d.days(), 1);
    }

    /// Ordering durations, including the pairs that must refuse to order.
    ///
    /// Seven mutants survived here (`lib:A-09`). Both halves of
    /// `d.years > 0 || d.months > 0` could be any comparison, and the guard
    /// that refuses `P1M` against `P30D` could be `true` — which makes every
    /// equal-length pair incomparable — or have its `&&`/`||` swapped.
    ///
    /// The refusal is the point of the impl, and it had no test. A month is 28
    /// to 31 days, so `P1M` and `P30D` have no order without a calendar anchor;
    /// answering `Equal` because the approximations agree would let a caller
    /// sort a medication interval into the wrong place.
    // Exact float comparison is deliberate and load-bearing here: the guard
    // under test fires only when `partial_cmp` says `Equal`, which is itself an
    // exact comparison. An epsilon would let the fixture drift until the two
    // approximations merely nearly agree, at which point the pair is ordered
    // rather than refused and the test silently stops testing the guard.
    #[test]
    #[allow(clippy::float_cmp)]
    fn durations_order_by_length_and_refuse_when_a_calendar_is_needed() {
        let d = |s: &str| s.parse::<Duration>().unwrap_or_else(|e| panic!("{s}: {e}"));

        // Plainly ordered: no calendar component on either side.
        assert_eq!(d("PT1H").semantic_cmp(&d("PT2H")), Some(Ordering::Less));
        assert_eq!(d("P1D").semantic_cmp(&d("P1W")), Some(Ordering::Less));
        assert_eq!(d("PT59S").semantic_cmp(&d("PT1M")), Some(Ordering::Less));
        // Equal and identically written: ordered, not refused.
        assert_eq!(d("P1D").semantic_cmp(&d("P1D")), Some(Ordering::Equal));
        assert_eq!(d("P1M").semantic_cmp(&d("P1M")), Some(Ordering::Equal));

        // Calendar against non-calendar, approximations equal but shapes
        // different: no order. `P1M` is 30.436875 days by the constant, so
        // this is the pair the guard exists for.
        let month = d("P1M");
        let same_days = d("PT2629746S"); // 30.436875 days in seconds
        assert_eq!(
            month.approx_seconds(),
            same_days.approx_seconds(),
            "fixture no longer pins the guard"
        );
        assert_eq!(month.semantic_cmp(&same_days), None, "P1M vs an equal span");
        assert_eq!(same_days.semantic_cmp(&month), None, "and the other way");

        // A calendar component on *either* side is enough — the `||`. And both
        // halves of `years > 0 || months > 0` matter, so a year-only duration
        // must behave the same way as a month-only one.
        let year = d("P1Y");
        let year_in_seconds = d("PT31556952S"); // 365.2425 days
        assert_eq!(year.approx_seconds(), year_in_seconds.approx_seconds());
        assert_eq!(year.semantic_cmp(&year_in_seconds), None);

        // Neither side calendarish: equal approximations *are* an order, and
        // the `&&` is what keeps this from being refused too.
        assert_eq!(
            d("P1W").semantic_cmp(&d("P7D")),
            Some(Ordering::Equal),
            "a week is exactly seven days, with no calendar involved"
        );

        // Ordered pairs stay ordered even with a calendar component: the guard
        // only fires on `Equal`.
        assert_eq!(d("P1M").semantic_cmp(&d("P2M")), Some(Ordering::Less));
        assert_eq!(d("P1M").semantic_cmp(&d("P1D")), Some(Ordering::Greater));
    }

    /// A negative duration is negative, and orders below every positive one.
    ///
    /// `if self.negative { -secs } else { secs }` could drop its sign
    /// (`lib:A-09`), which makes `-P1D` and `P1D` the same length — and then
    /// the ordering guard refuses to order them at all, because their texts
    /// differ. openEHR permits negative durations (`SPECRM-96`), and a
    /// medication interval of minus one day is not the same as one day.
    #[test]
    fn a_negative_duration_is_shorter_than_zero() {
        let d = |s: &str| s.parse::<Duration>().unwrap_or_else(|e| panic!("{s}: {e}"));

        let minus_day = d("-P1D");
        assert!(minus_day.is_negative());
        // A day is a whole number of seconds, so this is exact — but say so
        // rather than relying on it.
        assert!((minus_day.approx_seconds().unwrap() - -86_400.0).abs() < f64::EPSILON);
        assert_eq!(minus_day.as_str(), "-P1D");

        assert!(!d("P1D").is_negative());
        assert_eq!(minus_day.semantic_cmp(&d("PT0S")), Some(Ordering::Less));
        assert_eq!(minus_day.semantic_cmp(&d("P1D")), Some(Ordering::Less));
        assert_eq!(
            d("-P2D").semantic_cmp(&d("-P1D")),
            Some(Ordering::Less),
            "more negative is less"
        );
    }

    /// Seconds are added to an instant, not subtracted from it.
    ///
    /// The `+ second` term of `epoch_seconds` could be a `-`, and every
    /// existing difference used midnight, where the seconds term is zero.
    #[test]
    fn epoch_seconds_adds_each_part_of_the_time_of_day() {
        let epoch: DateTime = "1970-01-01T00:00:00Z".parse().unwrap();
        for (text, seconds) in [
            ("1970-01-01T00:00:07Z", 7),
            ("1970-01-01T00:03:00Z", 180),
            ("1970-01-01T04:00:00Z", 14_400),
            ("1970-01-01T04:03:07Z", 14_400 + 180 + 7),
            // With an offset, which is subtracted rather than added.
            ("1970-01-01T04:03:07+01:00", 14_400 + 180 + 7 - 3_600),
        ] {
            let t: DateTime = text.parse().unwrap();
            assert_eq!(t.diff_seconds(&epoch), Some(seconds), "{text}");
        }
    }

    /// RCA-FLT-2 / RCA-TEST-2: a seconds component written with a comma is read
    /// (it was once silently `0`), and one that is not a finite number makes the
    /// length unknown rather than zero or infinite.
    #[test]
    fn approx_seconds_reads_a_comma_and_refuses_a_non_finite_length() {
        let comma: Duration = "PT7,5S".parse().unwrap();
        assert_eq!(comma.approx_seconds(), Some(7.5));
        let zero_comma: Duration = "PT0,0S".parse().unwrap();
        assert!(zero_comma.is_zero());
        assert_eq!(zero_comma.approx_seconds(), Some(0.0));
        let absent: Duration = "P1D".parse().unwrap();
        assert_eq!(absent.approx_seconds(), Some(86_400.0));
        // 400 nines is the first width that overflows `f64`.
        let huge: Duration = format!("PT{}S", "9".repeat(400)).parse().unwrap();
        assert_eq!(huge.approx_seconds(), None);
        assert!(!huge.is_zero());
        assert_eq!(huge.semantic_cmp(&absent), None);
    }
}
