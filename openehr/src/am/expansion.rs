//! A bound on what a small definition may be written out into (`K15.34`).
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
