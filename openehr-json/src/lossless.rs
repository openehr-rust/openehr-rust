//! What writing a document back does not reproduce, by JSON pointer (`FC5a`).
//!
//! # Why
//!
//! `lib:A-101`: reading a document dropped attributes, and every test passed,
//! because each test compared `openehr`'s reader against its own writer. serde
//! ignores a member no field names, so a reader that lacks a field loses it
//! silently, and a round trip *through the same types* cannot see that. The
//! comparison here is against the **input**: every member the input has, the
//! written form must have, with the same value.
//!
//! # What counts as the same
//!
//! - **Objects** compare member by member, by name; member order is not data.
//! - **Arrays** compare position by position, because order is data in openEHR
//!   (`content`, `events`, `items`). An element removed from the middle therefore
//!   reports every later position as changed — loud, and correct.
//! - **Numbers** compare by their written text, not their value. With
//!   `serde_json`'s `arbitrary_precision` (on in this crate and in `openehr`), a
//!   number in a `Value` is the digits as written, and equality is equality of
//!   those digits. So `1.50` written back as `1.5`, or `120` as `120.0`, is
//!   reported: a magnitude's written digits carry its measured precision, and
//!   losing them is the clinical precision loss of `db:D-08`. Both sides go
//!   through the same parser, so a spelling the parser itself normalises (an
//!   exponent's sign) normalises on both and is not a difference.
//! - **`null`** as an object member is the same as the member being absent:
//!   in canonical JSON both mean the attribute is `Void`, and `openehr` writes an
//!   absent optional attribute by leaving it out. A `null` written back as
//!   something else, or something written back as `null`, is still a change.
//! - **A `_type` the written form leaves out** is reported as its own kind,
//!   [`LossKind::ImplicitType`], and is not a finding. `openehr` writes `_type`
//!   where the declared type is abstract and omits it where it is concrete, as
//!   canonical JSON permits (`openehr/src/rm/mod.rs`, `rm_type_tag!`); most
//!   senders write it everywhere. Counted as a finding, it buried the real
//!   ones: over the 29 `openEHR_SDK` compositions that read, all but five of
//!   about thirteen hundred losses were such a `_type`. Leaving it out loses
//!   nothing `openehr` did not read as that type anyway, and a `_type` naming
//!   a different class from the one read shows up elsewhere — as a `_type`
//!   written back with another value ([`LossKind::Changed`]), or as the
//!   members only that class has ([`LossKind::Missing`]). The one case it
//!   cannot show is a subclass that adds no member at all.
//!
//! Only what the input has is compared. A member the written form *adds* — a
//! `_type` the sender left implicit, say — is not a loss and is not reported.
//! A missing subtree is reported once, at its root, not once per descendant.

use serde_json::Value;

/// How a member of the input fails to come back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LossKind {
    /// Absent from the written form.
    Missing,
    /// Present, with a different value (or a different kind of value).
    Changed,
    /// The document could not be written at all, so nothing came back.
    Unwritten,
    /// A string `_type` the written form leaves implicit. Reported, and not
    /// a finding: see the module documentation.
    ImplicitType,
}

impl LossKind {
    /// Whether this kind is a finding. Every kind is, except
    /// [`LossKind::ImplicitType`].
    #[must_use]
    pub fn is_finding(self) -> bool {
        self != Self::ImplicitType
    }
}

impl LossKind {
    /// The word used for it in reports: `missing`, `changed`, `unwritten`,
    /// `implicit-type`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Changed => "changed",
            Self::Unwritten => "unwritten",
            Self::ImplicitType => "implicit-type",
        }
    }
}

/// One member of the input that the written form does not reproduce.
///
/// It carries the pointer and never the value: the value is clinical data,
/// and a report is the kind of text that is pasted into a ticket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loss {
    /// RFC 6901 JSON pointer into the input; empty for the whole document.
    pub pointer: String,
    /// What happened to it.
    pub kind: LossKind,
}

impl std::fmt::Display for Loss {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let pointer = if self.pointer.is_empty() {
            "/"
        } else {
            &self.pointer
        };
        write!(f, "{} {pointer}", self.kind.as_str())
    }
}

/// The one loss of a document that could not be written: all of it.
pub(crate) fn unwritten(_: crate::WriteError) -> Vec<Loss> {
    vec![Loss {
        pointer: String::new(),
        kind: LossKind::Unwritten,
    }]
}

/// Every member of `input` that `output` does not reproduce, in document order.
///
/// # Examples
///
/// ```
/// use openehr_json::{compare, LossKind};
/// use serde_json::json;
///
/// let input = json!({"a": {"b": 1, "c": [1, 2]}, "unknown": true, "void": null});
/// let output = json!({"a": {"b": 2, "c": [1]}, "_type": "X"});
/// let losses: Vec<String> = compare(&input, &output).iter().map(ToString::to_string).collect();
/// assert_eq!(losses, ["changed /a/b", "missing /a/c/1", "missing /unknown"]);
/// assert_eq!(compare(&input, &input), []);
/// ```
#[must_use]
pub fn compare(input: &Value, output: &Value) -> Vec<Loss> {
    let mut losses = Vec::new();
    walk(input, output, &mut String::new(), &mut losses);
    losses
}

fn walk(input: &Value, output: &Value, pointer: &mut String, losses: &mut Vec<Loss>) {
    match (input, output) {
        (Value::Object(a), Value::Object(b)) => {
            for (name, value) in a {
                let len = pointer.len();
                push_token(pointer, name);
                match b.get(name) {
                    Some(written) => walk(value, written, pointer, losses),
                    // `null` and absent are the same attribute: see the module docs.
                    None if value.is_null() => {}
                    None => losses.push(Loss {
                        pointer: pointer.clone(),
                        kind: if name == "_type" && value.is_string() {
                            LossKind::ImplicitType
                        } else {
                            LossKind::Missing
                        },
                    }),
                }
                pointer.truncate(len);
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            for (index, value) in a.iter().enumerate() {
                let len = pointer.len();
                pointer.push('/');
                pointer.push_str(&index.to_string());
                match b.get(index) {
                    Some(written) => walk(value, written, pointer, losses),
                    None => losses.push(Loss {
                        pointer: pointer.clone(),
                        kind: LossKind::Missing,
                    }),
                }
                pointer.truncate(len);
            }
        }
        (a, b) => {
            if a != b {
                losses.push(Loss {
                    pointer: pointer.clone(),
                    kind: LossKind::Changed,
                });
            }
        }
    }
}

/// Appends one reference token, escaped as RFC 6901 §3 requires: `~` first,
/// then `/`, so that a member named `a/b` is not read back as two.
fn push_token(pointer: &mut String, name: &str) {
    pointer.push('/');
    for c in name.chars() {
        match c {
            '~' => pointer.push_str("~0"),
            '/' => pointer.push_str("~1"),
            c => pointer.push(c),
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use serde_json::json;

    fn shown(input: &Value, output: &Value) -> Vec<String> {
        compare(input, output)
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn identical_values_lose_nothing() {
        let v = json!({"a": [1, {"b": "c"}], "d": 1.50});
        assert!(compare(&v, &v).is_empty());
    }

    #[test]
    fn a_member_the_output_lacks_is_missing_and_reported_once() {
        assert_eq!(
            shown(&json!({"x": {"deep": {"deeper": 1}}}), &json!({})),
            ["missing /x"]
        );
    }

    #[test]
    fn a_null_member_and_an_absent_one_are_the_same() {
        assert!(compare(&json!({"x": null}), &json!({})).is_empty());
        // But not when the output says something else, nor in an array.
        assert_eq!(shown(&json!({"x": null}), &json!({"x": 1})), ["changed /x"]);
        assert_eq!(shown(&json!({"x": 1}), &json!({"x": null})), ["changed /x"]);
        assert_eq!(shown(&json!([null]), &json!([])), ["missing /0"]);
    }

    #[test]
    fn numbers_compare_by_their_written_digits() {
        let parse = |s: &str| serde_json::from_str::<Value>(s).unwrap();
        assert_eq!(shown(&parse("[1.50]"), &parse("[1.5]")), ["changed /0"]);
        assert_eq!(shown(&parse("[120]"), &parse("[120.0]")), ["changed /0"]);
        assert!(compare(&parse("[1.50]"), &parse("[1.50]")).is_empty());
    }

    #[test]
    fn arrays_compare_by_position_and_extra_output_is_not_a_loss() {
        assert_eq!(
            shown(&json!([1, 2, 3]), &json!([1, 3])),
            ["changed /1", "missing /2"]
        );
        assert!(compare(&json!([1]), &json!([1, 2])).is_empty());
        assert!(compare(&json!({"a": 1}), &json!({"a": 1, "b": 2})).is_empty());
    }

    #[test]
    fn a_kind_change_is_a_change_at_that_pointer() {
        assert_eq!(
            shown(&json!({"a": {"b": 1}}), &json!({"a": "s"})),
            ["changed /a"]
        );
        assert_eq!(
            shown(&json!({"a": [1]}), &json!({"a": {"0": 1}})),
            ["changed /a"]
        );
        assert_eq!(shown(&json!(1), &json!(2)), ["changed /"]);
    }

    #[test]
    fn tokens_are_escaped_as_rfc_6901_says() {
        assert_eq!(
            shown(&json!({"a/b": 1, "c~d": 1, "~/": 1}), &json!({})),
            ["missing /a~1b", "missing /c~0d", "missing /~0~1"]
        );
        // And the pointer is the one `Value::pointer` resolves.
        let input = json!({"a/b": {"c~d": 7}});
        let loss = &compare(&input, &json!({"a/b": {}}))[0];
        assert_eq!(input.pointer(&loss.pointer), Some(&json!(7)));
    }

    #[test]
    fn a_type_left_implicit_is_its_own_kind_and_not_a_finding() {
        assert_eq!(
            shown(
                &json!({"a": {"_type": "DV_TEXT", "value": "x"}}),
                &json!({"a": {"value": "x"}})
            ),
            ["implicit-type /a/_type"]
        );
        assert!(!LossKind::ImplicitType.is_finding());
        // Not a string: then it was never a class name, and it is missing.
        assert_eq!(shown(&json!({"_type": 1}), &json!({})), ["missing /_type"]);
        // Written back as another class: a change, and a finding.
        assert_eq!(
            shown(&json!({"_type": "A"}), &json!({"_type": "B"})),
            ["changed /_type"]
        );
        assert!(LossKind::Changed.is_finding() && LossKind::Missing.is_finding());
        assert!(LossKind::Unwritten.is_finding());
    }

    #[test]
    fn an_unwritten_document_loses_everything() {
        let error = crate::document::to_value_of(&std::collections::BTreeMap::from([((1, 2), 3)]))
            .unwrap_err();
        let losses = unwritten(error);
        assert_eq!(losses.len(), 1);
        assert_eq!(losses[0].to_string(), "unwritten /");
        assert_eq!(LossKind::Unwritten.as_str(), "unwritten");
    }
}
