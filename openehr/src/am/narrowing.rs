//! Whether one constraint on a primitive value is narrower than another
//! (`K15.13`).

use crate::am::constraint::{CPrimitive, ConstraintStatus, NodeIdSyntax, is_c_string_pattern};
use crate::am::pattern;
use crate::am::terminology::ArchetypeTerminology;
use crate::base::{Interval, SemanticOrd};
use core::cmp::Ordering;

/// Whether everything a redefinition allows, its parent allows too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fit {
    Narrower,
    Wider,
    /// Neither can be shown: two regular expressions, or a terminology that is
    /// not at hand.
    Unknown,
}

impl Fit {
    const fn of(narrower: bool) -> Self {
        if narrower {
            Self::Narrower
        } else {
            Self::Wider
        }
    }

    /// Both must hold.
    pub(super) const fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Wider, _) | (_, Self::Wider) => Self::Wider,
            (Self::Unknown, _) | (_, Self::Unknown) => Self::Unknown,
            (Self::Narrower, Self::Narrower) => Self::Narrower,
        }
    }

    /// One is enough.
    pub(super) const fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::Narrower, _) | (_, Self::Narrower) => Self::Narrower,
            (Self::Unknown, _) | (_, Self::Unknown) => Self::Unknown,
            (Self::Wider, Self::Wider) => Self::Wider,
        }
    }
}

/// Compares two constraints, each with the terminology its codes are defined in.
pub(super) fn primitive(
    (child, child_terms): (&CPrimitive, &ArchetypeTerminology),
    (parent, parent_terms): (&CPrimitive, &ArchetypeTerminology),
) -> Fit {
    use CPrimitive as C;
    match (child, parent) {
        _ if child == parent => Fit::Narrower,
        (
            C::Boolean {
                allow_true,
                allow_false,
            },
            C::Boolean {
                allow_true: true_before,
                allow_false: false_before,
            },
        ) => Fit::of(allow_true <= true_before && allow_false <= false_before),
        (C::String { list }, C::String { list: before }) => strings(list, before),
        (
            C::Integer { list, range },
            C::Integer {
                list: before,
                range: range_before,
            },
        ) => numbers((list, range.as_ref()), (before, range_before.as_ref())),
        (
            C::Real { list, range },
            C::Real {
                list: before,
                range: range_before,
            },
        ) => numbers((list, range.as_ref()), (before, range_before.as_ref())),
        (
            C::Date { range, pattern },
            C::Date {
                range: before,
                pattern: pattern_before,
            },
        ) => ranges(range, before).and(date_pattern(pattern.as_deref(), pattern_before.as_deref())),
        (
            C::Time { range, pattern },
            C::Time {
                range: before,
                pattern: pattern_before,
            },
        ) => ranges(range, before).and(date_pattern(pattern.as_deref(), pattern_before.as_deref())),
        (
            C::DateTime { range, pattern },
            C::DateTime {
                range: before,
                pattern: pattern_before,
            },
        ) => ranges(range, before).and(date_pattern(pattern.as_deref(), pattern_before.as_deref())),
        (
            C::Duration { range, pattern },
            C::Duration {
                range: before,
                pattern: pattern_before,
            },
        ) => ranges(range, before).and(duration_pattern(
            pattern.as_deref(),
            pattern_before.as_deref(),
        )),
        (
            C::TerminologyCode {
                constraint,
                constraint_status,
            },
            C::TerminologyCode {
                constraint: before,
                constraint_status: status_before,
            },
        ) => {
            let (strength, strength_before) = (rank(*constraint_status), rank(*status_before));
            if strength < strength_before {
                Fit::Wider
            } else if constraint_status.is_none() && strength_before < rank(None) {
                // AOM2 says both that it is inherited and that it is `required`
                // (`spec/ambiguities.md`).
                Fit::Unknown
            } else if strength_before < rank(None) {
                // Only a required value set constrains; any other is a guide.
                Fit::Narrower
            } else {
                codes(
                    (constraint.as_deref().unwrap_or_default(), child_terms),
                    (before.as_deref().unwrap_or_default(), parent_terms),
                )
            }
        }
        (C::Unsupported { .. }, _) | (_, C::Unsupported { .. }) => Fit::Unknown,
        _ => Fit::Wider,
    }
}

/// ADL 2: `example`, `preferred`, `extensible`, `required`, weakest first. One
/// left unstated is required.
fn rank(status: Option<ConstraintStatus>) -> u8 {
    match status {
        Some(ConstraintStatus::Example) => 0,
        Some(ConstraintStatus::Preferred) => 1,
        Some(ConstraintStatus::Extensible) => 2,
        Some(ConstraintStatus::Required) | None => 3,
    }
}

fn strings(list: &[String], before: &[String]) -> Fit {
    if before.is_empty() || before.iter().any(|item| pattern::is_any(item)) {
        return Fit::Narrower;
    }
    if list.is_empty() {
        return Fit::Wider;
    }
    list.iter()
        .map(|item| {
            if before.contains(item) {
                Fit::Narrower
            } else if is_c_string_pattern(item) {
                // What two expressions both match is not worked out.
                Fit::Unknown
            } else {
                pattern::allows(before, item).map_or(Fit::Unknown, Fit::of)
            }
        })
        .fold(Fit::Narrower, Fit::and)
}

fn numbers<T: SemanticOrd>(
    (list, range): (&[T], Option<&Interval<T>>),
    (before, range_before): (&[T], Option<&Interval<T>>),
) -> Fit {
    let allowed = |value: &T| {
        (before.is_empty()
            || before
                .iter()
                .any(|one| one.semantic_cmp(value) == Some(Ordering::Equal)))
            && range_before.is_none_or(|range| range.contains(value))
    };
    match range {
        _ if !list.is_empty() => Fit::of(list.iter().all(allowed)),
        None => Fit::of(before.is_empty() && range_before.is_none()),
        // Every number of the range may be in the list.
        Some(_) if !before.is_empty() => Fit::Unknown,
        Some(range) => Fit::of(range_before.is_none_or(|outer| outer.contains_interval(range))),
    }
}

fn ranges<T: SemanticOrd>(list: &[Interval<T>], before: &[Interval<T>]) -> Fit {
    let inside = |range: &Interval<T>| before.iter().any(|outer| outer.contains_interval(range));
    if before.is_empty() || (!list.is_empty() && list.iter().all(inside)) {
        Fit::Narrower
    } else if before.len() == 1 {
        Fit::Wider
    } else {
        // Two ranges that touch may hold together what neither holds alone.
        Fit::Unknown
    }
}

/// `yyyy-??-XX`: `?` leaves a part open, and a letter requires or forbids it.
fn date_pattern(pattern: Option<&str>, before: Option<&str>) -> Fit {
    match (pattern, before) {
        (_, None) => Fit::Narrower,
        (Some(new), Some(old)) if new.len() == old.len() => Fit::of(
            new.chars()
                .zip(old.chars())
                .all(|(new, old)| old == '?' || new.eq_ignore_ascii_case(&old)),
        ),
        _ => Fit::Unknown,
    }
}

/// `PYMWDTHMS`: the units a duration may use, in order.
fn duration_pattern(pattern: Option<&str>, before: Option<&str>) -> Fit {
    match (pattern, before) {
        (_, None) => Fit::Narrower,
        (None, Some(_)) => Fit::Unknown,
        (Some(new), Some(old)) => {
            let mut old = old.chars();
            Fit::of(
                new.chars()
                    .all(|unit| old.any(|one| one.eq_ignore_ascii_case(&unit))),
            )
        }
    }
}

fn codes(
    (code, terms): (&str, &ArchetypeTerminology),
    (before, terms_before): (&str, &ArchetypeTerminology),
) -> Fit {
    if before.is_empty() || code == before {
        return Fit::Narrower;
    }
    if code.is_empty() {
        return Fit::Wider;
    }
    // A value set's members, or the one code itself.
    let members = |code: &str, terms: &ArchetypeTerminology| {
        if code.starts_with("ac") {
            terms.value_set(code).cloned()
        } else {
            Some([code.to_owned()].into())
        }
    };
    match (members(code, terms), members(before, terms_before)) {
        (Some(new), Some(old)) => Fit::of(new.iter().all(|member| {
            old.iter()
                .any(|allowed| NodeIdSyntax::is_or_redefines(member, allowed))
        })),
        // ADL 2 §9 takes a redefinition of a value set held elsewhere as valid:
        // only that terminology could show otherwise.
        (Some(_), None) => Fit::Narrower,
        (None, _) if NodeIdSyntax::is_or_redefines(code, before) => Fit::Narrower,
        (None, _) => Fit::Unknown,
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::Fit::{Narrower, Unknown, Wider};
    use super::*;
    use crate::am::{CObject, parse_definition, parse_terminology};

    /// The constraint `{values}` stands for in cADL.
    fn constraint(values: &str) -> CPrimitive {
        let source = format!("ELEMENT[id1] matches {{ value matches {{{values}}} }}");
        let definition = parse_definition(&source).unwrap();
        match &definition.attributes()[0].children()[0] {
            CObject::Primitive(primitive) => primitive.constraint().clone(),
            other => panic!("not a primitive: {other:?}"),
        }
    }

    fn terminology(sets: &[(&str, &[&str])]) -> ArchetypeTerminology {
        let mut codes: Vec<&str> = sets
            .iter()
            .flat_map(|(set, members)| members.iter().copied().chain([*set]))
            .collect();
        codes.sort_unstable();
        codes.dedup();
        let terms: Vec<_> = codes
            .iter()
            .map(|code| format!(r#"["{code}"] = <text = <"t">>"#))
            .collect();
        let value_sets: Vec<_> = sets
            .iter()
            .map(|(set, members)| {
                let members = members.join(r#"", ""#);
                format!(r#"["{set}"] = <id = <"{set}"> members = <"{members}">>"#)
            })
            .collect();
        let source = format!(
            r#"term_definitions = <["en"] = <{}>> value_sets = <{}>"#,
            terms.concat(),
            value_sets.concat()
        );
        parse_terminology(&source, "en").unwrap()
    }

    fn compare(child: &CPrimitive, parent: &CPrimitive) -> Fit {
        let terms = terminology(&[("ac9", &["at9"])]);
        primitive((child, &terms), (parent, &terms))
    }

    #[track_caller]
    fn check(rows: &[(&str, &str, Fit)]) {
        for (child, parent, expected) in rows {
            assert_eq!(
                compare(&constraint(child), &constraint(parent)),
                *expected,
                "{child} for {parent}"
            );
        }
    }

    #[test]
    fn both_needs_each_and_either_needs_one() {
        for (a, b, both, either) in [
            (Narrower, Narrower, Narrower, Narrower),
            (Narrower, Unknown, Unknown, Narrower),
            (Narrower, Wider, Wider, Narrower),
            (Unknown, Unknown, Unknown, Unknown),
            (Unknown, Wider, Wider, Unknown),
            (Wider, Wider, Wider, Wider),
        ] {
            assert_eq!((a.and(b), b.and(a)), (both, both));
            assert_eq!((a.or(b), b.or(a)), (either, either));
        }
    }

    #[test]
    fn truth_values_and_strings() {
        check(&[
            ("True", "True, False", Narrower),
            ("False", "True, False", Narrower),
            ("True, False", "True", Wider),
            ("True, False", "False", Wider),
            ("False", "True", Wider),
            (r#""a""#, r#""a", "b""#, Narrower),
            (r#""a", "c""#, r#""a", "b""#, Wider),
            (r#""a""#, r"/a|b/", Narrower),
            (r#""a", "c""#, r"/a|b/", Wider),
            (r#""a""#, r"/\w/", Unknown),
            (r"/a/", r"/a|b/", Unknown),
            (r"/a/", r"/.*/", Narrower),
            (r"/a/", r"/a/", Narrower),
            (r"/a/", r#""a""#, Unknown),
            (r#""a""#, "True", Wider),
        ]);
        let any = CPrimitive::String { list: Vec::new() };
        assert_eq!(compare(&constraint(r#""a""#), &any), Narrower);
        assert_eq!(compare(&any, &constraint(r#""a""#)), Wider);
        assert_eq!(compare(&any, &constraint("/a/")), Wider);
    }

    #[test]
    fn numbers_and_their_ranges() {
        check(&[
            ("1, 2", "1, 2, 3", Narrower),
            ("1, 4", "1, 2, 3", Wider),
            ("1, 2", "|0..5|", Narrower),
            ("1, 6", "|0..5|", Wider),
            ("|1..2|", "|0..5|", Narrower),
            ("|1..6|", "|0..5|", Wider),
            ("|1..2|", "1, 2", Unknown),
            ("1.5", "1.5, 2.5", Narrower),
            ("1.50", "|1.0..2.0|", Narrower),
            ("|1.0..3.0|", "|1.0..2.0|", Wider),
        ]);
        let any = CPrimitive::Integer {
            list: Vec::new(),
            range: None,
        };
        assert_eq!(compare(&constraint("1"), &any), Narrower);
        assert_eq!(compare(&constraint("|1..2|"), &any), Narrower);
        assert_eq!(compare(&any, &constraint("1")), Wider);
        assert_eq!(compare(&any, &constraint("|1..2|")), Wider);
    }

    #[test]
    fn times_and_their_patterns() {
        check(&[
            ("yyyy-mm-dd", "yyyy-??-??", Narrower),
            ("yyyy-mm-XX", "yyyy-??-??", Narrower),
            ("YYYY-MM-DD", "yyyy-mm-dd", Narrower),
            ("yyyy-??-??", "yyyy-mm-dd", Wider),
            ("yyyy-mm-dd", "yyyy-mm-XX", Wider),
            (
                "|2024-01-05..2024-02-01|",
                "|2024-01-01..2024-12-31|",
                Narrower,
            ),
            (
                "|2023-01-05..2024-02-01|",
                "|2024-01-01..2024-12-31|",
                Wider,
            ),
            ("|2024-01-05..2024-02-01|", "yyyy-mm-dd", Unknown),
            ("yyyy-mm-dd", "|2024-01-01..2024-12-31|", Wider),
            ("hh:mm:ss", "hh:??:??", Narrower),
            ("hh:??:??", "hh:mm:ss", Wider),
            ("|10:00:00..11:00:00|", "|09:00:00..12:00:00|", Narrower),
            ("yyyy-mm-ddThh:mm:ss", "yyyy-mm-ddThh:??:??", Narrower),
            ("yyyy-mm-ddThh:??:??", "yyyy-mm-ddThh:mm:ss", Wider),
            ("PDTH", "PYMWDTHMS", Narrower),
            ("PDTH", "PDT", Wider),
            ("PYMWDTHMS", "PDTH", Wider),
            ("|PT1H..PT2H|", "|PT0H..PT5H|", Narrower),
            ("|PT1H..PT6H|", "|PT0H..PT5H|", Wider),
            ("|PT1H..PT2H|", "PTH", Unknown),
        ]);
        let pattern = |pattern: &str| CPrimitive::Date {
            range: Vec::new(),
            pattern: Some(pattern.to_owned()),
        };
        assert_eq!(compare(&pattern("yyyy"), &pattern("yyyy-mm-dd")), Unknown);
        // One range of two may be covered by both together.
        let hours = |ranges: &[(&str, &str)]| CPrimitive::Time {
            range: ranges
                .iter()
                .map(|(a, b)| Interval::closed(a.parse().unwrap(), b.parse().unwrap()).unwrap())
                .collect(),
            pattern: None,
        };
        let two = hours(&[("09:00:00", "10:00:00"), ("10:00:00", "12:00:00")]);
        assert_eq!(compare(&hours(&[("09:30:00", "11:00:00")]), &two), Unknown);
        assert_eq!(compare(&hours(&[("10:30:00", "11:00:00")]), &two), Narrower);
    }

    #[test]
    fn codes_and_value_sets() {
        let parent = terminology(&[("ac1", &["at1", "at2"])]);
        let child = terminology(&[
            ("ac1.1", &["at1", "at2.1"]),
            ("ac0.2", &["at2"]),
            ("ac0.3", &["at1", "at0.4"]),
        ]);
        let fit = |new: &str, old: &str| {
            primitive((&constraint(new), &child), (&constraint(old), &parent))
        };
        for (new, old, expected) in [
            ("[ac1.1]", "[ac1]", Narrower),
            ("[ac0.2]", "[ac1]", Narrower),
            ("[ac0.3]", "[ac1]", Wider),
            ("[at1]", "[ac1]", Narrower),
            ("[at0.4]", "[ac1]", Wider),
            ("[at1.1]", "[at1]", Narrower),
            ("[at2]", "[at1]", Wider),
            ("[ac0.2]", "[at2]", Narrower),
            ("[ac1.1]", "[at2]", Wider),
            // Sets held in another terminology.
            ("[ac5.1]", "[ac5]", Narrower),
            ("[at1]", "[ac5]", Narrower),
            ("[ac0.2]", "[ac5]", Narrower),
            ("[ac0.9]", "[ac1]", Unknown),
            ("[ac0.9]", "[ac5]", Unknown),
            ("[ac0.9]", "[at1]", Unknown),
            // Only a required set constrains, and none may become weaker.
            ("preferred [at0.4]", "preferred [ac1]", Narrower),
            ("[ac1]", "preferred [ac1]", Unknown),
            ("required [at0.4]", "example [ac1]", Narrower),
            ("example [ac1]", "preferred [ac1]", Wider),
            ("preferred [ac1]", "extensible [ac1]", Wider),
            ("extensible [ac1]", "[ac1]", Wider),
            ("[ac1]", "required [ac1]", Narrower),
        ] {
            assert_eq!(fit(new, old), expected, "{new} for {old}");
        }
        let any = CPrimitive::TerminologyCode {
            constraint: None,
            constraint_status: None,
        };
        let one = constraint("[at1]");
        assert_eq!(primitive((&one, &child), (&any, &parent)), Narrower);
        assert_eq!(primitive((&any, &child), (&one, &parent)), Wider);
    }

    #[test]
    fn what_was_not_understood_is_only_equal_to_itself() {
        let unsupported = |source: &str| CPrimitive::Unsupported {
            rm_type_name: "X".to_owned(),
            source: source.to_owned(),
        };
        assert_eq!(compare(&unsupported("a"), &unsupported("a")), Narrower);
        assert_eq!(compare(&unsupported("a"), &unsupported("b")), Unknown);
        assert_eq!(compare(&constraint("1"), &unsupported("b")), Unknown);
        assert_eq!(compare(&unsupported("b"), &constraint("1")), Unknown);
    }
}
