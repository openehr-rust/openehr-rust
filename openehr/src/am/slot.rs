//! Which archetypes the assertions of an `ARCHETYPE_SLOT` let fill it
//! (`K15.10`, `K15.46`).
//!
//! ADL 2 §4.3 gives `include` and `exclude` their meaning, and it is not the
//! obvious one: either **alone** is a recommendation and forbids nothing. They bind
//! as a pair, where one of them is `/.*/`: then only what the other includes may
//! fill the slot, or nothing it excludes may.

use crate::am::archetype_hrid::ArchetypeHrid;
use crate::am::constraint::ArchetypeSlot;
use crate::am::pattern::{allows, is_any};

/// The rule of `slot` that keeps the archetype named `filler` out, if one does. An
/// error says why that could not be decided. Whether the slot is closed is not
/// asked here.
pub(super) fn refusal(
    slot: &ArchetypeSlot,
    filler: &str,
) -> Result<Option<&'static str>, &'static str> {
    if slot.includes().is_empty() || slot.excludes().is_empty() {
        return Ok(None);
    }
    let includes = expressions(slot.includes())?;
    let excludes = expressions(slot.excludes())?;
    let open = |all: &[String]| all.iter().any(|one| is_any(one));
    match (open(&includes), open(&excludes)) {
        (false, true) => Ok((!covers(&includes, filler)?).then_some("ARCHETYPE_SLOT.includes")),
        (true, false) => Ok(covers(&excludes, filler)?.then_some("ARCHETYPE_SLOT.excludes")),
        _ => Err(
            "one of `include` and `exclude` must match every archetype, and only one \
                  (VDSIV, VDSEV)",
        ),
    }
}

/// The expressions the assertions hold an archetype identifier to.
fn expressions(assertions: &[String]) -> Result<Vec<String>, &'static str> {
    let expression = |assertion: &String| {
        let rest = assertion.trim().strip_prefix("archetype_id/value")?;
        let (operator, rest) = rest.split_once('{')?;
        let known = matches!(operator.trim(), "matches" | "is_in" | "∈");
        let inside = rest.strip_suffix('}')?.trim();
        known.then(|| inside.to_owned())
    };
    assertions
        .iter()
        .map(|one| expression(one).ok_or("an assertion is not about `archetype_id/value`"))
        .collect()
}

/// Whether an expression covers the identifier, with the version it states or
/// with its major number alone: `…\.v1` is meant for `v1.0.3` too, as published
/// archetypes write it. A namespace is left out, since a record states none.
fn covers(expressions: &[String], filler: &str) -> Result<bool, &'static str> {
    let bare = filler.rsplit_once("::").map_or(filler, |(_, id)| id);
    let id = bare
        .parse::<ArchetypeHrid>()
        .map_err(|_| "the archetype in the slot is not named by an archetype identifier")?;
    let major = allows(expressions, &id.semantic_id());
    if major == Ok(true) {
        return major;
    }
    allows(expressions, bare)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::refusal;
    use crate::am::ArchetypeSlot;

    const PUMP: &str = "openEHR-EHR-CLUSTER.device-pump.v1.0.3";
    const ANY: &str = "archetype_id/value matches {/.*/}";
    const DEVICES: &str =
        r"archetype_id/value matches {/openEHR-EHR-CLUSTER\.device(-[a-z]+)*\.v1/}";
    const EXAMS: &str = r"archetype_id/value matches {/openEHR-EHR-CLUSTER\.exam\.v1/}";

    fn slot(includes: &[&str], excludes: &[&str]) -> ArchetypeSlot {
        let slot = ArchetypeSlot::new("CLUSTER", "id5", None).unwrap();
        let slot = includes.iter().fold(slot, |slot, one| slot.including(*one));
        excludes.iter().fold(slot, |slot, one| slot.excluding(*one))
    }

    #[test]
    fn a_pair_binds_and_one_alone_recommends() {
        for (includes, excludes, expected) in [
            (&[][..], &[][..], None),
            (&[EXAMS], &[], None),
            (&[], &[DEVICES], None),
            (&["other/path matches {/a/}"], &[], None),
            (&[DEVICES], &[ANY], None),
            (&[EXAMS, DEVICES], &[ANY], None),
            (&[EXAMS], &[ANY], Some("ARCHETYPE_SLOT.includes")),
            (&[ANY], &[EXAMS], None),
            (&[ANY], &[DEVICES], Some("ARCHETYPE_SLOT.excludes")),
            (&[ANY], &[EXAMS, DEVICES], Some("ARCHETYPE_SLOT.excludes")),
        ] {
            assert_eq!(
                refusal(&slot(includes, excludes), PUMP),
                Ok(expected),
                "{includes:?} {excludes:?}"
            );
        }
    }

    #[test]
    fn a_version_is_met_whole_or_by_its_major_number() {
        let only = |pattern: &str| {
            let one = format!("archetype_id/value ∈ {{ ^openEHR-EHR-CLUSTER.{pattern}^ }}");
            slot(&[&one], &[ANY])
        };
        let kept_out = Ok(Some("ARCHETYPE_SLOT.includes"));
        for (pattern, filler, expected) in [
            (r"x\.v1", "openEHR-EHR-CLUSTER.x.v1.0.3", Ok(None)),
            (r"x\.v1", "openEHR-EHR-CLUSTER.x.v1", Ok(None)),
            (r"x\.v1", "org.a::openEHR-EHR-CLUSTER.x.v1.2.0", Ok(None)),
            (r"x\.v1\.0\.3", "openEHR-EHR-CLUSTER.x.v1.0.3", Ok(None)),
            (r"x\.v1\.0\.3", "openEHR-EHR-CLUSTER.x.v1.0.2", kept_out),
            (r"x\.v1", "openEHR-EHR-CLUSTER.x.v2.0.0", kept_out),
        ] {
            assert_eq!(
                refusal(&only(pattern), filler),
                expected,
                "{pattern} {filler}"
            );
        }
        assert!(refusal(&only(r"x\.v1"), "x").is_err());
    }

    #[test]
    fn what_cannot_be_decided_is_said_and_not_guessed() {
        let unread = r"archetype_id/value matches {/openEHR-EHR-\w+\.x\.v1/}";
        for (includes, excludes) in [
            (&[ANY][..], &[ANY][..]),
            (&[EXAMS], &[DEVICES]),
            (&["short_concept_name matches {/x/}"], &[ANY]),
            (&["archetype_id/value = {/x/}"], &[ANY]),
            (&["archetype_id/value matches /x/"], &[ANY]),
            (&["archetype_id/value matches {/x/"], &[ANY]),
            (&[unread], &[ANY]),
            (&[ANY], &[unread]),
        ] {
            let decided = refusal(&slot(includes, excludes), PUMP);
            assert!(decided.is_err(), "{includes:?} {excludes:?}: {decided:?}");
        }
        // One that matches settles it, whatever the others are.
        assert_eq!(refusal(&slot(&[unread, DEVICES], &[ANY]), PUMP), Ok(None));
    }
}
