//! Bounds on what a small definition may cost once it is read (`K15.34`).
//!
//! A `use_node` stands for what it refers to. Written out, two references to a node
//! that itself has two double at every step, so thirty short lines are more than
//! memory holds (`A-200`). Archetype text can come from outside.

use crate::am::cadl::MAX_NESTING;

/// The most objects one expansion writes. The largest of 75 real operational
/// templates has fewer than 1,200.
const MAX_OBJECTS: usize = 100_000;

/// Counts what one expansion writes.
#[derive(Default)]
pub(super) struct Expansion {
    written: usize,
}

impl Expansion {
    /// Counts one more object, `depth` objects below the root of what is written.
    ///
    /// # Errors
    ///
    /// The reason it is one too many.
    pub(super) const fn admit(&mut self, depth: usize) -> Result<(), &'static str> {
        self.written += 1;
        if depth > MAX_NESTING {
            return Err("references that nest more than 64 objects deep");
        }
        if self.written > MAX_OBJECTS {
            return Err("references that stand for more than 100,000 objects");
        }
        Ok(())
    }
}

/// The most objects checked inside a choice within a choice.
const MAX_TRIED: usize = 200_000;

/// Counts what validation checks inside a choice between alternatives that is
/// itself inside another. Each such choice multiplies the work, so a small
/// archetype that refers to itself and a deep record could take days (`A-200`). A
/// choice that is not inside another is not counted.
#[derive(Default)]
pub(super) struct Trials {
    depth: usize,
    tried: usize,
}

impl Trials {
    pub(super) const fn enter(&mut self) {
        self.depth += 1;
    }

    pub(super) const fn leave(&mut self) {
        self.depth -= 1;
    }

    /// Whether one more object may be checked.
    pub(super) const fn admit(&mut self) -> bool {
        if self.depth < 2 {
            return true;
        }
        self.tried += 1;
        self.tried <= MAX_TRIED
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn an_expansion_ends_at_its_bounds() {
        let mut size = Expansion::default();
        assert!(size.admit(MAX_NESTING).is_ok());
        assert!(size.admit(MAX_NESTING + 1).unwrap_err().contains("deep"));
        assert_eq!(size.written, 2);
        size.written = MAX_OBJECTS - 1;
        assert!(size.admit(1).is_ok());
        for _ in 0..2 {
            assert!(size.admit(1).unwrap_err().contains("100,000"));
        }
    }

    #[test]
    fn only_a_choice_within_a_choice_is_counted() {
        let mut trials = Trials::default();
        assert!(trials.admit());
        trials.enter();
        assert!(trials.admit());
        assert_eq!(trials.tried, 0);
        trials.enter();
        assert!(trials.admit());
        assert_eq!(trials.tried, 1);
        trials.tried = MAX_TRIED - 1;
        assert!(trials.admit());
        assert!(!trials.admit() && !trials.admit());
        // Outside it, what is left is still checked.
        trials.leave();
        assert!(trials.admit());
        trials.leave();
        assert_eq!(trials.depth, 0);
    }
}
