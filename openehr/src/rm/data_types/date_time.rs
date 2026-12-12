//! Temporal data values: `DV_DATE`, `DV_TIME`, `DV_DATE_TIME`, `DV_DURATION`.
//!
//! Each wraps the corresponding parsed type from [`crate::base::iso8601`], so
//! the partial-precision and partial-order semantics described there apply
//! unchanged. What this module adds is the reference model's framing: these are
//! `DV_ORDERED` descendants, so they carry reference ranges, and they
//! serialize as `{"value": "…"}` rather than as bare strings.

use super::DataValue;
use super::quantity::{DvOrdered, MagnitudeStatus, OrderedAttrs, amount_accuracy};
use crate::base::Real;
use crate::base::iso8601;
use crate::error::ParseError;
use core::cmp::Ordering;
use core::fmt;
use serde::{Deserialize, Serialize};

macro_rules! temporal {
    (
        $(#[$attr:meta])*
        $ty:ident, $inner:ty, $class:literal, $variant:ident,
        // One text this type accepts and one it refuses, for the compiled
        // example on `new`: a macro-generated constructor otherwise shows
        // its refusals in prose only, four times over.
        accepts $ok:literal, refuses $bad:literal,
        { $($(#[$field_attr:meta])* $field:ident: $field_ty:ty),+ }
    ) => {
        $(#[$attr])*
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        pub struct $ty {
            value: $inner,
            #[serde(skip_serializing_if = "Option::is_none", default)]
            magnitude_status: Option<MagnitudeStatus>,
            $($(#[$field_attr])* $field: $field_ty,)+
            #[serde(flatten)]
            ordered: OrderedAttrs,
        }

        impl $ty {
            /// Builds the value from its ISO 8601 text.
            ///
            /// # Errors
            ///
            /// Returns [`ParseError`] if the text is not a valid value of this
            /// type. See [`crate::base::iso8601`] for the accepted forms.
            ///
            /// # Examples
            ///
            /// ```
            #[doc = concat!("use openehr::rm::data_types::", stringify!($ty), ";")]
            ///
            #[doc = concat!("let v = ", stringify!($ty), "::new(\"", $ok, "\")?;")]
            #[doc = concat!("assert_eq!(v.as_str(), \"", $ok, "\");")]
            #[doc = concat!("assert!(", stringify!($ty), "::new(\"", $bad, "\").is_err());")]
            #[doc = concat!("assert!(", stringify!($ty), "::new(\"\").is_err());")]
            /// # Ok::<(), Box<dyn std::error::Error>>(())
            /// ```
            pub fn new(value: &str) -> Result<Self, ParseError> {
                Ok(Self {
                    value: value.parse()?,
                    magnitude_status: None,
                    $($field: None,)+
                    ordered: OrderedAttrs::default(),
                })
            }

            /// The parsed value.
            #[must_use]
            pub fn value(&self) -> &$inner {
                &self.value
            }

            /// The value's original text.
            #[must_use]
            pub fn as_str(&self) -> &str {
                self.value.as_str()
            }

            /// Whether the value is exact, bounded, or approximate.
            ///
            /// `~` on a date is how openEHR records "around 2019" without
            /// pretending to a precision the record does not have.
            #[must_use]
            pub fn magnitude_status(&self) -> Option<MagnitudeStatus> {
                self.magnitude_status
            }

            /// Records that the value is a bound or an approximation.
            #[must_use]
            pub fn with_magnitude_status(mut self, status: MagnitudeStatus) -> Self {
                self.magnitude_status = Some(status);
                self
            }
        }

        impl fmt::Display for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(&self.value, f)
            }
        }

        impl core::str::FromStr for $ty {
            type Err = ParseError;

            /// # Errors
            ///
            /// See the type's `new`.
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::new(s)
            }
        }

        impl DvOrdered for $ty {
            fn ordered_attrs(&self) -> &OrderedAttrs {
                &self.ordered
            }

            /// Inherits the partial order of the underlying ISO 8601 type: two
            /// values of different precision whose known components agree are
            /// **not** ordered.
            ///
            /// This is a named method and not `PartialOrd`, for the reason
            /// `D3.18a` gives about the inner type and `D3.18b` extends to
            /// this one: the derived `PartialEq` is lexical *and* covers the
            /// `OrderedAttrs`, while this compares only the instant. The two
            /// disagree by design, and Rust's `PartialOrd` contract does not
            /// permit that.
            fn semantic_cmp(&self, other: &Self) -> Option<Ordering> {
                self.value.semantic_cmp(&other.value)
            }

            fn is_abnormal(&self) -> Option<bool> {
                self.range_position()
                    .map(|position| position != super::quantity::RangePosition::Inside)
            }

            /// `~2019` against a range is undecided, and `< 2019-03` is
            /// decided over every date it admits (`D3.14b`).
            fn range_position(&self) -> Option<super::quantity::RangePosition> {
                let range = self.ordered.normal_range()?;
                Some(super::quantity::position_in(
                    range,
                    &DataValue::$variant(self.clone()),
                    self.magnitude_status,
                ))
            }
        }
    };
}

temporal! {
    /// A date, to year, month, or day precision.
    ///
    /// ```
    /// use openehr::rm::data_types::{DvDate, DvOrdered as _};
    ///
    /// let dob = DvDate::new("1953-11-02").unwrap();
    /// assert_eq!(dob.as_str(), "1953-11-02");
    ///
    /// // A date known only to the month stays that way.
    /// let partial = DvDate::new("1953-11").unwrap();
    /// assert_eq!(partial.as_str(), "1953-11");
    /// assert_eq!(partial.semantic_cmp(&dob), None);
    /// ```
    DvDate, iso8601::Date, "DV_DATE", Date,
    accepts "2024-02-29", refuses "2023-02-29",
    {
        // `DV_TEMPORAL.accuracy` is itself a duration (`D3.22a`, `A-101`).
        #[serde(skip_serializing_if = "Option::is_none", default)]
        accuracy: Option<Box<DvDuration>>
    }
}

temporal! {
    /// A time of day, with optional UTC offset.
    ///
    /// ```
    /// use openehr::rm::data_types::DvTime;
    ///
    /// let t = DvTime::new("09:15:00Z").unwrap();
    /// assert_eq!(t.value().hour(), 9);
    /// ```
    DvTime, iso8601::Time, "DV_TIME", Time,
    accepts "23:59:59", refuses "24:00:01",
    {
        // `DV_TEMPORAL.accuracy` is itself a duration (`D3.22a`, `A-101`).
        #[serde(skip_serializing_if = "Option::is_none", default)]
        accuracy: Option<Box<DvDuration>>
    }
}

temporal! {
    /// A date and time.
    ///
    /// ```
    /// use openehr::rm::data_types::DvDateTime;
    ///
    /// let t = DvDateTime::new("2026-07-31T09:15:00Z").unwrap();
    /// assert_eq!(t.value().date().year(), 2026);
    /// assert!(t.value().offset().is_some());
    /// ```
    DvDateTime, iso8601::DateTime, "DV_DATE_TIME", DateTime,
    accepts "2026-07-31T09:15:00+01:00", refuses "2026-07-31 09:15:00",
    {
        // `DV_TEMPORAL.accuracy` is itself a duration (`D3.22a`, `A-101`).
        #[serde(skip_serializing_if = "Option::is_none", default)]
        accuracy: Option<Box<DvDuration>>
    }
}

temporal! {
    /// A length of time.
    ///
    /// ```
    /// use openehr::rm::data_types::DvDuration;
    ///
    /// let d = DvDuration::new("PT8H").unwrap();
    /// assert_eq!(d.value().hours(), 8);
    ///
    /// // openEHR permits negative durations; plain ISO 8601 does not.
    /// assert!(DvDuration::new("-PT30M").unwrap().value().is_negative());
    /// ```
    DvDuration, iso8601::Duration, "DV_DURATION", Duration,
    accepts "P1Y2M10DT2H30M", refuses "8H",
    {
        // A duration is a `DV_AMOUNT`, not a `DV_TEMPORAL` (`D3.22a`, `A-101`).
        #[serde(skip_serializing_if = "Option::is_none", default)]
        accuracy: Option<Real>,
        #[serde(skip_serializing_if = "Option::is_none", default)]
        accuracy_is_percent: Option<bool>
    }
}

macro_rules! temporal_accuracy {
    ($($ty:ident),+) => {$(
        impl $ty {
            /// The accuracy, if recorded: how far either side of the value.
            #[must_use]
            pub fn accuracy(&self) -> Option<&DvDuration> {
                self.accuracy.as_deref()
            }

            /// Records the accuracy.
            #[must_use]
            pub fn with_accuracy(mut self, accuracy: DvDuration) -> Self {
                self.accuracy = Some(Box::new(accuracy));
                self
            }
        }
    )+};
}

temporal_accuracy!(DvDate, DvTime, DvDateTime);

impl DvDuration {
    /// The accuracy as written, if recorded.
    #[must_use]
    pub fn accuracy_real(&self) -> Option<&Real> {
        self.accuracy.as_ref()
    }

    /// Whether the accuracy is a percentage.
    #[must_use]
    pub fn accuracy_is_percent(&self) -> Option<bool> {
        self.accuracy_is_percent
    }

    /// Records the accuracy, as a number or a percentage, under the
    /// `DV_AMOUNT` rules.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the accuracy is not finite or breaks a rule.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::data_types::DvDuration;
    ///
    /// let gestation = || DvDuration::new("P38W");
    /// assert!(gestation()?.with_accuracy(1.0, false).is_ok());
    /// assert!(gestation()?.with_accuracy(5.0, true).is_ok()); // ±5%
    /// assert!(gestation()?.with_accuracy(101.0, true).is_err());
    /// assert!(gestation()?.with_accuracy(f64::NAN, false).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn with_accuracy(mut self, accuracy: f64, is_percent: bool) -> Result<Self, ParseError> {
        self.accuracy = Some(amount_accuracy(accuracy, is_percent)?);
        self.accuracy_is_percent = Some(is_percent);
        Ok(self)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::base::Interval;

    #[test]
    fn temporals_serialize_as_a_value_object_not_a_bare_string() {
        let d = DvDate::new("2026-07-31").unwrap();
        assert_eq!(
            serde_json::to_string(&d).unwrap(),
            r#"{"value":"2026-07-31"}"#
        );
        let back: DvDate = serde_json::from_str(r#"{"value":"2026-07-31"}"#).unwrap();
        assert_eq!(back, d);
    }

    #[test]
    fn precision_survives_a_round_trip() {
        for text in ["2026", "2026-07", "2026-07-31"] {
            let d = DvDate::new(text).unwrap();
            let json = serde_json::to_string(&d).unwrap();
            let back: DvDate = serde_json::from_str(&json).unwrap();
            assert_eq!(back.as_str(), text);
        }
    }

    #[test]
    fn an_invalid_date_is_refused_at_construction() {
        assert!(DvDate::new("2026-02-30").is_err());
        assert!(DvDateTime::new("2026-07-31T25:00:00").is_err());
        assert!(DvDuration::new("8 hours").is_err());
    }

    #[test]
    fn a_temporal_reports_its_status_display_and_normal_range_result() {
        let date = DvDate::new("2026-07-31")
            .unwrap()
            .with_magnitude_status(MagnitudeStatus::Approximate);
        assert_eq!(date.magnitude_status(), Some(MagnitudeStatus::Approximate));
        assert_eq!(date.to_string(), "2026-07-31");

        let low = DataValue::Date(DvDate::new("2026-01-01").unwrap());
        let high = DataValue::Date(DvDate::new("2026-12-31").unwrap());
        let mut json = serde_json::to_value(date).unwrap();
        json["normal_range"] = serde_json::to_value(Interval::closed(low, high).unwrap()).unwrap();
        let ranged: DvDate = serde_json::from_value(json).unwrap();
        // `~` states no width, so even a mid-year date against the whole year
        // is undecided (`D3.14b`). The boolean fails closed; the three-state
        // answer says why. This asserted `Some(false)` until `A-86`.
        assert_eq!(
            ranged.range_position(),
            Some(crate::rm::data_types::RangePosition::Indeterminate(
                crate::rm::data_types::Indeterminate::Approximate
            ))
        );
        assert_eq!(ranged.is_abnormal(), Some(true));
        let exact: DvDate = serde_json::from_value({
            let mut json = serde_json::to_value(DvDate::new("2026-07-31").unwrap()).unwrap();
            json["normal_range"] = serde_json::to_value(
                Interval::closed(
                    DataValue::Date(DvDate::new("2026-01-01").unwrap()),
                    DataValue::Date(DvDate::new("2026-12-31").unwrap()),
                )
                .unwrap(),
            )
            .unwrap();
            json
        })
        .unwrap();
        assert_eq!(exact.is_abnormal(), Some(false));
    }

    /// `D3.22a`, `A-101`: a date's accuracy is a duration, a duration's a number.
    #[test]
    fn temporal_values_keep_their_accuracy() {
        let day = DvDuration::new("P1D").unwrap();
        macro_rules! check {
            ($value:expr) => {{
                let plain = $value;
                assert_eq!(plain.accuracy(), None);
                let known = plain.with_accuracy(day.clone());
                assert_eq!(known.accuracy(), Some(&day));
                let json = serde_json::to_value(&known).unwrap();
                assert_eq!(json["accuracy"]["value"], "P1D");
            }};
        }
        check!(DvDate::new("2026-07-31").unwrap());
        check!(DvTime::new("09:15:00Z").unwrap());
        check!(DvDateTime::new("2026-07-31T09:15:00Z").unwrap());

        assert_eq!(day.accuracy_real(), None);
        assert_eq!(day.accuracy_is_percent(), None);
        for is_percent in [true, false] {
            let known = day.clone().with_accuracy(2.0, is_percent).unwrap();
            assert_eq!(
                known.accuracy_real().map(crate::base::Real::as_f64),
                Some(2.0)
            );
            assert_eq!(known.accuracy_is_percent(), Some(is_percent));
        }
        assert!(day.clone().with_accuracy(0.0, true).is_err());
    }
}
