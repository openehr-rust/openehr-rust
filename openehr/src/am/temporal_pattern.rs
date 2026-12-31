//! The constraint patterns of `C_DATE`, `C_TIME`, `C_DATE_TIME` and
//! `C_DURATION`: how each is spelled, and which values it allows (`K15.55`).
//!
//! ADL 2 *Constraints on Dates, Times and Durations* says what they mean. In
//! `yyyy-mm-??` a letter is a part the value must have, `??` one it may have
//! and `XX` one it must not. In `PWD` the letters are the units a duration may
//! use, none of which it must.

use crate::base::{Date, DateTime, Duration, Time};

/// What a pattern says of one part of a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Required,
    Optional,
    Forbidden,
}

impl Part {
    /// One field: its letter twice, in either case, or `??`, `XX` or `xx`
    /// (`base_lexer.g4`). A month and a minute share a letter there.
    fn read(field: &str, letters: &str) -> Option<Self> {
        match field {
            "??" => Some(Self::Optional),
            "XX" | "xx" => Some(Self::Forbidden),
            _ if field == letters || field == letters.to_ascii_uppercase() => Some(Self::Required),
            _ => None,
        }
    }

    const fn allows(self, present: bool) -> bool {
        match self {
            Self::Required => present,
            Self::Optional => true,
            Self::Forbidden => !present,
        }
    }
}

/// `YEAR_PATTERN '-' MONTH_PATTERN '-' DAY_PATTERN`: the month and the day. A
/// value always has a year.
fn date_parts(pattern: &str) -> Option<[Part; 2]> {
    let mut fields = pattern.split('-');
    let year = fields.next()?;
    let parts = [
        Part::read(fields.next()?, "mm")?,
        Part::read(fields.next()?, "dd")?,
    ];
    let read = matches!(year, "yyyy" | "YYYY" | "yyy" | "YYY") && fields.next().is_none();
    read.then_some(parts)
}

/// `HOUR_PATTERN ':' MINUTE_PATTERN ':' SECOND_PATTERN TZ_PATTERN?`: the parts,
/// and whether `Z` is required. `TZ_PATTERN`'s `±hh` forms are not read.
fn time_parts(pattern: &str) -> Option<([Part; 3], bool)> {
    let (fields, utc) = match pattern.strip_suffix('Z') {
        Some(fields) => (fields, true),
        None => (pattern, false),
    };
    let mut fields = fields.split(':');
    let parts = [
        Part::read(fields.next()?, "hh")?,
        Part::read(fields.next()?, "mm")?,
        Part::read(fields.next()?, "ss")?,
    ];
    fields.next().is_none().then_some((parts, utc))
}

/// The letters of `DURATION_CONSTRAINT_PATTERN`, before and after its `T`: each
/// at most once, in the order the grammar gives them.
///
/// A bare `P` is refused though the grammar allows it. No archetype means it,
/// and it is what a type name such as `PARTICIPATION` looks like to the lexer.
fn duration_parts(pattern: &str) -> Option<(&str, &str)> {
    let letters = pattern.strip_prefix('P')?;
    let (date, time) = letters.split_once('T').unwrap_or((letters, ""));
    let read = !letters.is_empty() && in_order(date, "ymwd") && in_order(time, "hms");
    read.then_some((date, time))
}

/// Whether the letters of `text`, in either case, are among `letters`, in order
/// and none twice.
fn in_order(text: &str, letters: &str) -> bool {
    let mut letters = letters.chars();
    text.chars()
        .all(|c| letters.any(|letter| letter == c.to_ascii_lowercase()))
}

/// Whether each part is as its pattern says. `None` if the pattern breaks ADL 2's
/// rule that nothing follows a part it leaves open but one as open or forbidden:
/// it then has no meaning to apply.
fn follow<const N: usize>(parts: [Part; N], present: [bool; N]) -> Option<bool> {
    let ordered = parts.windows(2).all(|pair| {
        matches!(
            pair,
            [Part::Required, _]
                | [Part::Optional, Part::Optional | Part::Forbidden]
                | [_, Part::Forbidden]
        )
    });
    ordered.then(|| {
        parts
            .iter()
            .zip(present)
            .all(|(part, present)| part.allows(present))
    })
}

/// A value that a pattern can constrain.
pub(super) trait Patterned {
    /// Whether `text` is a pattern for this type.
    fn is_pattern(text: &str) -> bool;

    /// Whether the value is one `pattern` allows, or `None` if `pattern` is
    /// not one this module can apply.
    fn follows(&self, pattern: &str) -> Option<bool>;
}

fn month_and_day(date: &Date) -> [bool; 2] {
    [date.month().is_some(), date.day().is_some()]
}

fn minute_and_second(time: &Time) -> [bool; 2] {
    [time.minute().is_some(), time.second().is_some()]
}

impl Patterned for Date {
    fn is_pattern(text: &str) -> bool {
        date_parts(text).is_some()
    }

    fn follows(&self, pattern: &str) -> Option<bool> {
        follow(date_parts(pattern)?, month_and_day(self))
    }
}

impl Patterned for Time {
    fn is_pattern(text: &str) -> bool {
        time_parts(text).is_some()
    }

    fn follows(&self, pattern: &str) -> Option<bool> {
        let (parts, utc) = time_parts(pattern)?;
        let [minute, second] = minute_and_second(self);
        let followed = follow(parts, [true, minute, second])?;
        Some(followed && (!utc || self.as_str().ends_with('Z')))
    }
}

impl Patterned for DateTime {
    fn is_pattern(text: &str) -> bool {
        text.split_once('T')
            .is_some_and(|(date, time)| Date::is_pattern(date) && Time::is_pattern(time))
    }

    fn follows(&self, pattern: &str) -> Option<bool> {
        let (date, time) = pattern.split_once('T')?;
        let [month, day] = date_parts(date)?;
        let ([hour, minute, second], utc) = time_parts(time)?;
        let [has_month, has_day] = month_and_day(self.date());
        let [has_minute, has_second] = self.time().map_or([false; 2], minute_and_second);
        let followed = follow(
            [month, day, hour, minute, second],
            [
                has_month,
                has_day,
                self.time().is_some(),
                has_minute,
                has_second,
            ],
        )?;
        Some(followed && (!utc || self.as_str().ends_with('Z')))
    }
}

impl Patterned for Duration {
    fn is_pattern(text: &str) -> bool {
        duration_parts(text).is_some()
    }

    fn follows(&self, pattern: &str) -> Option<bool> {
        let (date, time) = duration_parts(pattern)?;
        // The text says which units were written: `P0Y` has years, and no
        // component of it does.
        let text = self.as_str();
        let (own_date, own_time) = text.split_once(['T', 't']).unwrap_or((text, ""));
        let units = |text: &str, letters: &str| {
            text.chars()
                .filter(|c| c.is_ascii_alphabetic() && !c.eq_ignore_ascii_case(&'p'))
                .all(|unit| letters.chars().any(|one| one.eq_ignore_ascii_case(&unit)))
        };
        Some(units(own_date, date) && units(own_time, time))
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::Patterned;
    use crate::base::{Date, DateTime, Duration, Time};
    use core::fmt::Debug;
    use core::str::FromStr;

    fn spelled<T: Patterned>(good: &[&str], bad: &[&str]) {
        for text in good {
            assert!(T::is_pattern(text), "{text}");
        }
        for text in bad {
            assert!(!T::is_pattern(text), "{text}");
        }
    }

    #[test]
    fn each_pattern_is_known_by_its_own_shape() {
        spelled::<Date>(
            &[
                "yyyy-mm-dd",
                "YYYY-MM-DD",
                "yyyy-??-??",
                "yyy-XX-xx",
                "YYY-mm-DD",
            ],
            &[
                "2024-01-01",
                "yyyy-mm",
                "yyyy",
                "yy-mm-dd",
                "yyyy-mm-dd-dd",
                "",
                "yyyy-Mm-dd",
            ],
        );
        spelled::<Time>(
            &["hh:mm:ss", "HH:MM:SS", "??:??:??", "hh:mm:ssZ"],
            &[
                "10:30:00",
                "hh:mm",
                "hh",
                "hh:mm:ss:ss",
                "",
                "hh:30:ss",
                "10:mm:ss",
                "hh:mm:ss+hh",
            ],
        );
        // One side a pattern and the other not is not a pattern.
        spelled::<DateTime>(
            &["yyyy-??-??T??:??:??", "yyyy-mm-ddTHH:MM:SSZ"],
            &[
                "2024-01-01T10:00:00",
                "yyyy-mm-dd",
                "yyyy-mm-ddT10:30:00",
                "2024-01-01T??:??:??",
            ],
        );
        spelled::<Duration>(
            &[
                "PY",
                "PYM",
                "PYMWD",
                "PTH",
                "PTHMS",
                "PYMWDTHMS",
                "Pw",
                "PTs",
                "PD",
            ],
            &[
                "PT0S", "P1Y", "P", "PDY", "PYY", "PTSM", "PTT", "YM", "PH", "PTD",
            ],
        );
    }

    fn check<T>(pattern: &str, allowed: &[&str], refused: &[&str])
    where
        T: Patterned + FromStr,
        T::Err: Debug,
    {
        for (values, expected) in [(allowed, true), (refused, false)] {
            for value in values {
                let answer = value.parse::<T>().unwrap().follows(pattern);
                assert_eq!(answer, Some(expected), "{pattern} {value}");
            }
        }
    }

    /// The table of ADL 2 *Constraints on Dates, Times and Durations*.
    #[test]
    fn a_date_or_time_has_the_parts_its_pattern_asks_for() {
        let (day, month, year) = ("2024-06-15", "2024-06", "2024");
        check::<Date>("yyyy-mm-dd", &[day], &[month, year]);
        check::<Date>("yyyy-mm-??", &[day, month], &[year]);
        check::<Date>("yyyy-??-??", &[day, month, year], &[]);
        check::<Date>("yyyy-mm-XX", &[month], &[day, year]);
        check::<Date>("yyyy-??-XX", &[month, year], &[day]);
        check::<Date>("yyyy-xx-xx", &[year], &[day, month]);

        let (second, minute, hour) = ("10:30:00", "10:30", "10");
        check::<Time>("hh:mm:ss", &[second, "10:30:00.5"], &[minute, hour]);
        check::<Time>("hh:mm:XX", &[minute], &[second, hour]);
        check::<Time>("hh:??:XX", &[minute, hour], &[second]);
        check::<Time>("hh:??:??", &[second, minute, hour], &[]);
        check::<Time>("hh:mm:ssZ", &["10:30:00Z"], &[second, "10:30:00+02:00"]);

        check::<DateTime>(
            "yyyy-mm-ddTHH:MM:SS",
            &["2024-06-15T10:30:00", "2024-06-15T10:30:00+02:00"],
            &["2024-06-15T10:30", "2024-06-15T10", day, month],
        );
        check::<DateTime>(
            "yyyy-mm-ddThh:mm:XX",
            &["2024-06-15T10:30"],
            &["2024-06-15T10:30:00"],
        );
        check::<DateTime>(
            "yyyy-mm-ddThh:??:XX",
            &["2024-06-15T10:30", "2024-06-15T10"],
            &[day],
        );
        check::<DateTime>(
            "yyyy-mm-??T??:??:??",
            &[day, month, "2024-06-15T10"],
            &[year],
        );
        check::<DateTime>(
            "yyyy-??-??T??:??:??",
            &[day, month, year, "2024-06-15T10:30:00Z"],
            &[],
        );
        check::<DateTime>(
            "yyyy-mm-ddThh:mm:ssZ",
            &["2024-06-15T10:30:00Z"],
            &[
                "2024-06-15T10:30:00",
                "2024-06-15T10:30:00+00:00",
                "2024-06-15T10:30Z",
            ],
        );
    }

    #[test]
    fn a_duration_uses_only_the_units_its_pattern_names() {
        check::<Duration>(
            "PD",
            &["P5D", "-P5D", "P0D"],
            &["P1W", "PT5H", "P1M", "P1Y5D"],
        );
        check::<Duration>("Pwd", &["P4W", "P4W3D"], &["P0Y"]);
        check::<Duration>("PM", &["P5M"], &["PT5M", "P5MT5M"]);
        check::<Duration>("PTM", &["PT5M"], &["P5M", "PT5M1S"]);
        check::<Duration>("PTHMS", &["PT2H30M", "PT0.5S"], &["P1DT2H"]);
        check::<Duration>("PYMWDTHMS", &["P1Y2M3W4DT5H6M7S"], &[]);
    }

    /// Nothing follows an open part but one as open, or a forbidden one.
    #[test]
    fn a_pattern_that_breaks_the_order_of_parts_has_no_meaning() {
        let day: Date = "2024-06-15".parse().unwrap();
        for pattern in ["yyyy-??-dd", "yyyy-XX-??", "yyyy-XX-dd", "2024-mm-dd", ""] {
            assert_eq!(day.follows(pattern), None, "{pattern}");
        }
        let time: Time = "10:30:00".parse().unwrap();
        for pattern in ["hh:??:ss", "??:mm:ss", "hh:mm", ""] {
            assert_eq!(time.follows(pattern), None, "{pattern}");
        }
        let both: DateTime = "2024-06-15T10:30:00".parse().unwrap();
        for pattern in [
            "yyyy-mm-??Thh:mm:ss",
            "yyyy-mm-dd",
            "yyyyThh:mm:ss",
            "yyyy-mm-ddThh",
        ] {
            assert_eq!(both.follows(pattern), None, "{pattern}");
        }
        let duration: Duration = "P5D".parse().unwrap();
        assert_eq!(duration.follows("P"), None);
    }
}
