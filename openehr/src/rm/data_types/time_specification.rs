//! Time specifications: `DV_PERIODIC_TIME_SPECIFICATION` and
//! `DV_GENERAL_TIME_SPECIFICATION`.
//!
//! These are the "twice daily with meals" of the reference model. openEHR does
//! not define their syntax — it defers to HL7's `PIVL` and `GTS`, carried
//! inside a [`DvParsable`].
//!
//! # This crate does not interpret them
//!
//! It validates the wrapper — that the value is a `DV_PARSABLE` and that its
//! formalism is one of the two openEHR names — and stops. Computing the next
//! administration time from a `GTS` expression requires an HL7 `GTS` engine,
//! and a partial one would produce a dosing schedule that is right most of the
//! time. [`DvGeneralTimeSpecification::calendar_alignment`] and its siblings
//! therefore return `Err(Error::Unsupported)` rather than a guess.

use super::encapsulated::DvParsable;
use crate::error::{Error, ParseError};
use serde::{Deserialize, Serialize};

/// The formalism name openEHR gives for periodic specifications.
pub const FORMALISM_PIVL: &str = "HL7:PIVL";
/// The formalism name openEHR gives for general specifications.
pub const FORMALISM_GTS: &str = "HL7:GTS";
/// The formalism name openEHR gives for event-related specifications.
pub const FORMALISM_EIVL: &str = "HL7:EIVL";

/// A repeating schedule, expressed as an HL7 `PIVL`.
///
/// ```
/// use openehr::rm::data_types::{DvParsable, DvPeriodicTimeSpecification};
///
/// let twice_daily = DvPeriodicTimeSpecification::new(
///     DvParsable::new("[200001010800;200001010900]/(12 h)", "HL7:PIVL").unwrap(),
/// ).unwrap();
/// assert_eq!(twice_daily.value().formalism(), "HL7:PIVL");
///
/// // A GTS expression is not a PIVL, and mislabelling it means whatever reads
/// // it next applies the wrong grammar.
/// let gts = DvParsable::new("[200001010800]", "HL7:GTS").unwrap();
/// assert!(DvPeriodicTimeSpecification::new(gts).is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DvPeriodicTimeSpecification {
    value: DvParsable,
}

impl DvPeriodicTimeSpecification {
    /// Builds a periodic time specification.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the formalism is not [`FORMALISM_PIVL`]
    /// (`Value_valid`).
    pub fn new(value: DvParsable) -> Result<Self, ParseError> {
        if value.formalism() != FORMALISM_PIVL {
            return Err(ParseError::invariant(
                "DV_PERIODIC_TIME_SPECIFICATION",
                "Value_valid",
            ));
        }
        Ok(Self { value })
    }

    /// The underlying expression.
    #[must_use]
    pub fn value(&self) -> &DvParsable {
        &self.value
    }

    /// The repetition period.
    ///
    /// # Errors
    ///
    /// Always [`Error::Unsupported`]. Extracting the period means parsing
    /// `PIVL`, which this crate does not do; see the module header.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::data_types::{DvParsable, DvPeriodicTimeSpecification};
    ///
    /// let twice_daily = DvPeriodicTimeSpecification::new(DvParsable::new(
    ///     "[200001010800;200001010900]/(12 h)",
    ///     "HL7:PIVL",
    /// )?)?;
    /// // Refused rather than guessed: there is no PIVL parser here.
    /// assert!(twice_daily.period().is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn period(&self) -> Result<super::DvDuration, Error> {
        Err(Error::Unsupported {
            what: "DV_PERIODIC_TIME_SPECIFICATION.period (HL7 PIVL parsing)",
            spec_ref: "spec/01-scope.md S1.8",
        })
    }
}

/// A schedule expressed as an HL7 `GTS` or `EIVL`.
///
/// ```
/// use openehr::rm::data_types::{DvGeneralTimeSpecification, DvParsable};
///
/// let with_meals = DvParsable::new("ACM", "HL7:EIVL")?;
/// let schedule = DvGeneralTimeSpecification::new(with_meals)?;
/// // Carried, not interpreted: no HL7 engine here, so no guessed schedule.
/// assert!(schedule.calendar_alignment().is_err());
///
/// let pivl = DvParsable::new("[200001010800;200001010900]/(12 h)", "HL7:PIVL")?;
/// assert!(DvGeneralTimeSpecification::new(pivl).is_err());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DvGeneralTimeSpecification {
    value: DvParsable,
}

impl DvGeneralTimeSpecification {
    /// Builds a general time specification.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the formalism is neither [`FORMALISM_GTS`] nor
    /// [`FORMALISM_EIVL`].
    pub fn new(value: DvParsable) -> Result<Self, ParseError> {
        if value.formalism() != FORMALISM_GTS && value.formalism() != FORMALISM_EIVL {
            return Err(ParseError::invariant(
                "DV_GENERAL_TIME_SPECIFICATION",
                "Value_valid",
            ));
        }
        Ok(Self { value })
    }

    /// The underlying expression.
    #[must_use]
    pub fn value(&self) -> &DvParsable {
        &self.value
    }

    /// Which calendar unit the schedule aligns to.
    ///
    /// # Errors
    ///
    /// Always [`Error::Unsupported`]; see the module header.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::Error;
    /// use openehr::rm::data_types::{DvGeneralTimeSpecification, DvParsable};
    ///
    /// let with_meals = DvGeneralTimeSpecification::new(DvParsable::new("ACM", "HL7:EIVL")?)?;
    /// assert!(matches!(with_meals.calendar_alignment(), Err(Error::Unsupported { .. })));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn calendar_alignment(&self) -> Result<String, Error> {
        Err(Error::Unsupported {
            what: "DV_GENERAL_TIME_SPECIFICATION.calendar_alignment (HL7 GTS parsing)",
            spec_ref: "spec/01-scope.md S1.8",
        })
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn formalism_is_checked_against_the_class() {
        let pivl = DvParsable::new("[x]/(12 h)", FORMALISM_PIVL).unwrap();
        let gts = DvParsable::new("[x]", FORMALISM_GTS).unwrap();
        let periodic = DvPeriodicTimeSpecification::new(pivl.clone()).unwrap();
        assert_eq!(periodic.value(), &pivl);
        assert!(DvPeriodicTimeSpecification::new(gts.clone()).is_err());
        let general = DvGeneralTimeSpecification::new(gts.clone()).unwrap();
        assert_eq!(general.value(), &gts);
        assert!(DvGeneralTimeSpecification::new(pivl).is_err());
    }

    #[test]
    fn unimplemented_accessors_refuse_rather_than_guess() {
        let spec = DvPeriodicTimeSpecification::new(
            DvParsable::new("[x]/(12 h)", FORMALISM_PIVL).unwrap(),
        )
        .unwrap();
        let err = spec.period().unwrap_err();
        assert!(matches!(err, Error::Unsupported { .. }));
        // And the refusal names where the exclusion is recorded, so it is
        // traceable rather than merely unimplemented.
        assert!(err.to_string().contains("spec/01-scope.md"));

        let general =
            DvGeneralTimeSpecification::new(DvParsable::new("[x]", FORMALISM_EIVL).unwrap())
                .unwrap();
        let err = general.calendar_alignment().unwrap_err();
        assert!(matches!(err, Error::Unsupported { .. }));
        assert!(err.to_string().contains("spec/01-scope.md"));
    }
}
