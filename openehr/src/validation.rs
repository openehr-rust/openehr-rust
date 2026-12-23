//! Reference Model invariant checking.
//!
//! # Why this exists when the constructors already check
//!
//! Every builder in this crate enforces the invariants of the class it builds.
//! **Deserialization does not.** `serde` writes fields directly, so a
//! `COMPOSITION` read from JSON has never passed through `Composition::new`,
//! and an `ELEMENT` read from JSON can carry a `value` *and* a `null_flavour`
//! — a combination no constructor here will produce and every openEHR
//! implementation must be prepared to receive.
//!
//! So there are two gates, and they are not redundant:
//!
//! | Gate | Covers | Enforced by |
//! | --- | --- | --- |
//! | construction | data this program builds | `Result`-returning builders |
//! | validation | data this program **receives** | this module |
//!
//! A service that deserializes a composition and stores it without calling
//! [`Validate::validate`] has no invariant checking at all, whatever its
//! constructors do.
//!
//! # What it reports, and what it cannot
//!
//! Validation here is **RM-level**: the invariants stated in the openEHR class
//! definitions. It is not archetype validation — checking that
//! `openEHR-EHR-OBSERVATION.blood_pressure.v2` permits exactly these elements
//! at these node ids needs the archetype, and that check lives in
//! [`crate::am::validate_against_archetype`], as a separate verdict (`K15.19`),
//! not here.
//!
//! That split used to rest on a decision this crate no longer holds — `S1.4`,
//! the crate MUST NOT implement the Archetype Model, withdrawn 2026-08-26 — and
//! `K15.18`–`K15.23` are now implemented, **against an archetype already held
//! in memory**: this crate does not yet parse ADL (`K15.5`) or flatten a
//! specialised archetype (`K15.11`), so
//! [`crate::am::validate_against_archetype`] validates the definition as given,
//! and a construct it cannot check is reported unchecked rather than passed
//! (`K15.20`). `L10.2` splits the two verdicts, and this sentence stays until
//! the conformance matrix says every requirement in §15 is satisfied, not
//! merely the ones that are.
//!
//! **So a composition that passes here can still violate its archetype**, and
//! passing [`crate::am::validate_against_archetype`] too still does
//! not mean it conforms to what the *published* archetype requires unless the
//! `Archetype` in hand already carries everything an ADL parser and a
//! flattening step would otherwise have merged in. The documentation says so
//! rather than letting "valid" be read as more than it is.
//!
//! ```
//! use openehr::validation::Validate;
//! use openehr::rm::data_structures::Element;
//!
//! // An ELEMENT that serde built with both a value and a null flavour: no
//! // constructor produces it, and a sender can still send it.
//! let json = r#"{
//!   "name": {"value": "Systolic"},
//!   "archetype_node_id": "at0004",
//!   "value": {"_type": "DV_COUNT", "magnitude": 1},
//!   "null_flavour": {"value": "unknown", "defining_code":
//!     {"terminology_id": {"value": "openehr"}, "code_string": "253"}}
//! }"#;
//! let element: Element = serde_json::from_str(json).unwrap();
//! let report = element.validate();
//! assert!(!report.is_empty());
//! assert_eq!(report.violations()[0].invariant, "Inv_null_flavour_indicated");
//! ```

use crate::base::Real;
use crate::error::{ValidationReport, Violation};
use crate::rm::common::{Attestation, AuditDetails, Locatable as _, Participation, PartyProxy};
use crate::rm::data_structures::{Cluster, Element, Event, History, Item, ItemStructure};
use crate::rm::data_types::quantity::accuracy_violation;
use crate::rm::data_types::{
    DataValue, DvCodedText, DvDuration, DvEhrUri, DvOrdered, DvQuantity, DvUri, OrderedAttrs, Text,
};
use crate::rm::ehr::{Composition, ContentItem, EhrStatus, Entry, EventContext, Section};
use crate::terminology;

/// Accumulates violations while walking a structure, tracking where it is.
#[derive(Debug, Default)]
pub struct Context {
    path: Vec<String>,
    report: ValidationReport,
    rubric_language: Option<crate::rm::data_types::CodePhrase>,
}

impl Context {
    /// A fresh context rooted at the object being validated.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a violation at the current path.
    pub fn violation(
        &mut self,
        class: &'static str,
        invariant: &'static str,
        detail: &'static str,
    ) {
        self.report.push(Violation {
            path: self.path.join(""),
            class,
            invariant,
            detail,
        });
    }

    /// Runs `f` with one more path segment pushed.
    fn nested<F: FnOnce(&mut Self)>(&mut self, segment: String, f: F) {
        self.path.push(segment);
        f(self);
        self.path.pop();
    }

    /// The accumulated report.
    #[must_use]
    pub fn finish(self) -> ValidationReport {
        self.report
    }
}

/// Checks a structure's Reference Model invariants.
pub trait Validate {
    /// Walks the structure, recording every violation found.
    fn visit(&self, ctx: &mut Context);

    /// Validates the structure and returns everything that failed.
    fn validate(&self) -> ValidationReport {
        let mut ctx = Context::new();
        self.visit(&mut ctx);
        ctx.finish()
    }

    /// Validates and converts to a `Result`.
    ///
    /// # Errors
    ///
    /// Returns the [`ValidationReport`] if any invariant failed.
    fn validate_ok(&self) -> Result<(), ValidationReport> {
        self.validate().into_result()
    }
}

/// Checks the invariants shared by every `LOCATABLE`.
fn check_locatable<L: crate::rm::common::Locatable>(node: &L, ctx: &mut Context) {
    if node.archetype_node_id().is_empty() {
        ctx.violation(
            "LOCATABLE",
            "Archetype_node_id_valid",
            "archetype_node_id is empty, so the node cannot be reached by any path",
        );
    }
    // openEHR's `LOCATABLE.Name_valid` is only `name /= Void` — an *empty* name
    // breaks `DV_TEXT.Valid_value` instead, and attributing it to `Name_valid`
    // would send a reader to the wrong class definition (`L10.4`).
    check_text(node.name().as_text(), ctx);
    if node.name().value().is_empty() {
        ctx.nested("/name".to_owned(), |c| {
            c.violation("DV_TEXT", "Valid_value", "value is empty");
        });
    }
    if let Some(audit) = node.feeder_audit() {
        check_feeder_audit(audit, ctx);
    }
    // Links are checked here, on the `LOCATABLE` that carries them, so that
    // every node in every structure is covered by one call rather than by a
    // rule repeated per class. `LINK.target` is where a `DV_EHR_URI` actually
    // reaches this crate from outside (`M5.9`), and nothing validated it until
    // `A-36`.
    for (i, link) in node.links().iter().enumerate() {
        ctx.nested(format!("/links[{i}]"), |c| {
            c.nested("/meaning".to_owned(), |c| {
                check_text_value(link.meaning().as_text(), c);
            });
            c.nested("/type".to_owned(), |c| {
                check_text_value(link.link_type().as_text(), c);
            });
            c.nested("/target".to_owned(), |c| check_ehr_uri(link.target(), c));
        });
    }
    // An archetype root whose archetype id constrains a different RM class is
    // the single most common structural error in hand-built or
    // transform-produced instances: an OBSERVATION archetype id on an
    // EVALUATION node. Nothing downstream detects it, and the data looks fine.
    if let Some(details) = node.archetype_details() {
        let entity = details.archetype_id().rm_entity();
        if entity != node.rm_type_name() {
            ctx.violation(
                "ARCHETYPED",
                "Archetype_id_rm_entity_matches",
                "archetype id constrains a different RM class than the node it annotates",
            );
        }
        if details.rm_version().is_empty() {
            ctx.violation("ARCHETYPED", "Rm_version_valid", "rm_version is empty");
        }
    }
}

/// `DV_URI`, on data that arrived rather than data the program built.
///
/// The constructor is the only definition of "well formed" — this re-runs it
/// rather than restating its rules, so the two gates cannot drift into
/// disagreeing about one URI (`W0.1`). What it adds is the *reporting*: a
/// constructor returns one `ParseError` and stops, and validation has to name
/// the class, the invariant, and the path (`L10.4`), and collect rather than
/// abort (`L10.3`).
///
/// Two invariants, deliberately distinct:
///
/// * `Value_valid` is openEHR's own, and is only `not value.is_empty`.
/// * `Uri_well_formed` is a **crate-added** check (`L10.9`, `D3.30`): a scheme
///   matching RFC 3986, and no spaces or control characters. openEHR does not
///   require it, this crate's constructor always has, and until `A-36` nothing
///   required it of a document read from a wire.
fn check_uri(uri: &DvUri, ctx: &mut Context) {
    if uri.value().is_empty() {
        ctx.violation("DV_URI", "Value_valid", "value is empty");
        // Nothing further is meaningful, and `new` would report the same thing
        // under the added name as well.
        return;
    }
    if DvUri::new(uri.value()).is_err() {
        ctx.violation(
            "DV_URI",
            "Uri_well_formed",
            "no RFC 3986 scheme, or a space or control character in the value",
        );
    }
}

/// `DV_EHR_URI`, on data that arrived.
///
/// `LINK.target` is typed `DV_EHR_URI` precisely so that a link cannot point
/// out of the record without saying so (`D3.31`, `M5.9`) — and the type's own
/// doctest asserts that `"https://example.org/x"` fails to *parse*. It
/// deserialized without complaint, which made the guarantee true of links this
/// program builds and false of links it is sent. That is the whole of `A-36`.
fn check_ehr_uri(uri: &DvEhrUri, ctx: &mut Context) {
    check_uri(uri.as_uri(), ctx);
    if uri.scheme() != DvEhrUri::SCHEME {
        ctx.violation(
            "DV_EHR_URI",
            "Scheme_valid",
            "the scheme is not `ehr`, so the target is outside the record",
        );
    }
}

/// Checks a `DV_TEXT`: an empty `formatting`, its code phrases, and
/// `TERM_MAPPING.Purpose_valid` — a mapping's purpose must come from openEHR's
/// own group.
///
/// The group has shipped as `terminology::term_mapping_purpose` since the
/// terminology was written, and nothing consulted it (`lib:A-24`). That is the
/// same shape as `A-22`, which found three `DV_MULTIMEDIA` rules unenforced
/// while the crate carried exactly the code sets they needed.
///
/// Reached from [`check_locatable`] for every node name and from
/// [`check_coded_text`] for every coded text — `DV_CODED_TEXT` embeds a
/// `DV_TEXT`, so one helper covers both. A `DV_TEXT` inside a data value the
/// walk does not descend into is not reached, which is a property of the walk
/// rather than of this rule.
/// A `DV_TEXT`-typed attribute: its own checks, and `DV_TEXT.Valid_value`
/// for an empty value (`lib:A-130`). `check_text` alone does not report
/// emptiness, which is why a `LINK`'s meaning and type, a reference range's
/// meaning and an actor's languages could each be empty and pass.
fn check_text_value(text: &crate::rm::data_types::DvText, ctx: &mut Context) {
    check_text(text, ctx);
    if text.value().is_empty() {
        ctx.violation("DV_TEXT", "Valid_value", "value is empty");
    }
}

fn check_text(text: &crate::rm::data_types::DvText, ctx: &mut Context) {
    // `A-108`: `with_formatting` refuses an empty name.
    if text.formatting().is_some_and(str::is_empty) {
        ctx.violation(
            "DV_TEXT",
            "Formatting_valid",
            "formatting is present and empty",
        );
    }
    for code in [text.language(), text.encoding()].into_iter().flatten() {
        check_code_phrase(code, ctx);
    }
    for mapping in text.mappings() {
        check_code_phrase(mapping.target(), ctx);
        if let Some(purpose) = mapping.purpose()
            && !crate::terminology::term_mapping_purpose::GROUP
                .contains(purpose.defining_code().code_string())
        {
            ctx.violation(
                "TERM_MAPPING",
                "Purpose_valid",
                "a term mapping's purpose is not from the openEHR                  term_mapping_purpose group",
            );
        }
    }
}

/// `CODE_PHRASE.Code_string_valid`, which both constructors enforce (`A-108`).
fn check_code_phrase(code: &crate::rm::data_types::CodePhrase, ctx: &mut Context) {
    if code.code_string().is_empty() {
        ctx.violation("CODE_PHRASE", "Code_string_valid", "code_string is empty");
    }
}

/// Checks a `DV_CODED_TEXT` against the openEHR support terminology.
fn check_coded_text(coded: &DvCodedText, ctx: &mut Context) {
    check_text(coded.as_text(), ctx);
    check_code_phrase(coded.defining_code(), ctx);
    let language = coded.as_text().language().or(ctx.rubric_language.as_ref());
    let rubric = language.map_or_else(
        || coded.check_openehr_rubric(),
        |language| coded.check_openehr_rubric_in(language),
    );
    if rubric == Some(false) {
        ctx.violation(
            "DV_CODED_TEXT",
            "Value_is_rubric",
            "value does not match the openEHR rubric for defining_code",
        );
    }
}

fn check_accuracy(accuracy: Option<&Real>, is_percent: Option<bool>, ctx: &mut Context) {
    let broken = accuracy.and_then(|a| accuracy_violation(a.as_f64(), is_percent == Some(true)));
    if let Some((class, invariant, message)) = broken {
        ctx.violation(class, invariant, message);
    }
}

fn check_temporal_accuracy(accuracy: Option<&DvDuration>, ctx: &mut Context) {
    if let Some(d) = accuracy {
        ctx.nested("/accuracy".to_owned(), |c| {
            check_accuracy(d.accuracy_real(), d.accuracy_is_percent(), c);
        });
    }
}

/// Checks the two `DV_ORDERED` invariants that relate a value to its own
/// recorded reference range.
///
/// `position` is the value's own answer to "where am I against my normal
/// range?", `None` when no range was recorded — see
/// [`DvOrdered::range_position`]. Three states, not `is_abnormal`'s two
/// (`D3.14b`, `A-86`).
fn check_ordered(
    attrs: &OrderedAttrs,
    position: Option<crate::rm::data_types::RangePosition>,
    ctx: &mut Context,
) {
    // `REFERENCE_RANGE.Range_is_simple`: a reference range's endpoints must
    // themselves be simple — carrying no normal range and no reference ranges
    // of their own.
    //
    // The model really is this cyclic: a quantity's normal range is expressed
    // as quantities, each of which can carry its own reference ranges. Without
    // this rule a range can nest to any depth, and a renderer walking it to
    // show "normal: 4.0–6.0" either recurses forever or silently shows the
    // outermost layer.
    // `A-121`: the ranges themselves, which nothing checked.
    if let Some(normal) = attrs.normal_range() {
        ctx.nested("/normal_range".to_owned(), |c| check_dv_interval(normal, c));
    }
    for (i, range) in attrs.other_reference_ranges().iter().enumerate() {
        ctx.nested(format!("/other_reference_ranges[{i}]/range"), |c| {
            check_dv_interval(range.range(), c);
        });
        ctx.nested(format!("/other_reference_ranges[{i}]/meaning"), |c| {
            check_text_value(range.meaning(), c);
        });
    }
    for range in attrs.other_reference_ranges() {
        // `DataValue` has no single accessor for ordered attributes — only the
        // ordered variants carry them — so the check names them. Written out
        // rather than wildcarded: a new ordered variant should be a decision
        // here, not a silent pass.
        let simple = |bound: Option<&crate::rm::data_types::DataValue>| {
            use crate::rm::data_types::DataValue;
            let attrs = match bound {
                Some(DataValue::Quantity(v)) => Some(v.ordered_attrs()),
                Some(DataValue::Count(v)) => Some(v.ordered_attrs()),
                Some(DataValue::Proportion(v)) => Some(v.ordered_attrs()),
                Some(DataValue::Ordinal(v)) => Some(v.ordered_attrs()),
                Some(DataValue::Scale(v)) => Some(v.ordered_attrs()),
                Some(DataValue::Date(v)) => Some(v.ordered_attrs()),
                Some(DataValue::Time(v)) => Some(v.ordered_attrs()),
                Some(DataValue::DateTime(v)) => Some(v.ordered_attrs()),
                Some(DataValue::Duration(v)) => Some(v.ordered_attrs()),
                _ => None,
            };
            attrs
                .is_none_or(|o| o.normal_range().is_none() && o.other_reference_ranges().is_empty())
        };
        if !simple(range.range().lower()) || !simple(range.range().upper()) {
            ctx.violation(
                "REFERENCE_RANGE",
                "Range_is_simple",
                "a reference range's endpoint carries reference ranges of its own",
            );
        }
    }

    let Some(status) = attrs.normal_status() else {
        return;
    };
    // `Normal_status_validity`: the status comes from the openEHR
    // "normal statuses" code set — the HL7 abnormal-flag letters. A status
    // outside it is not comparable with anything, and a renderer will show it
    // verbatim next to a result.
    if !crate::terminology::normal_status::GROUP.contains(status.code_string()) {
        ctx.violation(
            "DV_ORDERED",
            "Normal_status_validity",
            "normal_status is not from the openEHR normal-statuses code set",
        );
    }
    // `Normal_range_and_status_consistency`: with both a range and a status
    // present, `N` and "inside the range" must agree. They disagree when a
    // result is copied from one system and its flag from another — exactly the
    // case where a clinician sees a normal flag beside an abnormal number.
    //
    // Only a decided position can contradict the flag (`D3.14b`). `< 4`
    // against 3–5 is neither in nor out, so a laboratory's `N` and its `L`
    // both stand. This check used the bare magnitude and called `< 6` beside
    // `N` a disagreement, when the value may well be normal.
    let decided = match position {
        Some(crate::rm::data_types::RangePosition::Inside) => Some(false),
        Some(crate::rm::data_types::RangePosition::Outside) => Some(true),
        Some(crate::rm::data_types::RangePosition::Indeterminate(_)) | None => None,
    };
    if let Some(abnormal) = decided {
        let says_normal = status.code_string() == crate::terminology::normal_status::NORMAL;
        if says_normal == abnormal {
            ctx.violation(
                "DV_ORDERED",
                "Normal_range_and_status_consistency",
                "normal_status and the value's position in its normal_range disagree",
            );
        }
    }
}

/// Checks a `DV_TEXT`-typed attribute that openEHR requires to come from a
/// terminology group **when it happens to be coded**.
///
/// `PARTICIPATION.function`, `PARTICIPATION.mode`, and `ATTESTATION.reason` are
/// all shaped this way: the attribute is `DV_TEXT` because the useful
/// vocabulary lives in external terminologies, and the openEHR group applies
/// only if the value is a `DV_CODED_TEXT` from openEHR's own terminology.
/// Checking unconditionally would reject a SNOMED-coded participation function,
/// which is the commonest real case.
fn check_optional_group(
    text: &Text,
    group: crate::terminology::Group,
    class: &'static str,
    invariant: &'static str,
    ctx: &mut Context,
) {
    let Text::Coded(coded) = text else {
        return;
    };
    check_coded_text(coded, ctx);
    if coded.defining_code().is_openehr() && !group.contains(coded.defining_code().code_string()) {
        ctx.violation(
            class,
            invariant,
            "coded value is not from its openEHR group",
        );
    }
}

/// Checks one `PARTICIPATION`.
fn check_participation(participation: &Participation, ctx: &mut Context) {
    check_optional_group(
        participation.function(),
        crate::terminology::participation_function::GROUP,
        "PARTICIPATION",
        "Function_valid",
        ctx,
    );
    if let Some(mode) = participation.mode() {
        check_coded_text(mode, ctx);
        if mode.defining_code().is_openehr()
            && !crate::terminology::participation_mode::GROUP
                .contains(mode.defining_code().code_string())
        {
            ctx.violation(
                "PARTICIPATION",
                "Mode_valid",
                "mode is not from the openEHR participation-mode group",
            );
        }
    }
    // `PARTICIPATION.time` is a `DV_INTERVAL<DV_DATE_TIME>`: each end is one.
    if let Some(time) = participation.time() {
        ctx.nested("/time".to_owned(), |c| check_interval(time, c));
        for (end, path) in [(time.lower(), "/time/lower"), (time.upper(), "/time/upper")] {
            if let Some(end) = end {
                check_typed_date_time(end, path, ctx);
            }
        }
    }
    check_party(participation.performer(), "/performer", ctx);
}

/// Checks an `AUDIT_DETAILS`'s own invariants: `System_id_valid`,
/// `Change_type_valid`, and (via [`check_party`]) `Committer_valid`.
///
/// [`AuditDetails::new`] checks the first two at construction, but a value
/// arriving through `Deserialize` never passed that constructor (`db:V9.8`) —
/// this is the re-check, shared by both places an `AUDIT_DETAILS` can arrive
/// as JSON: a `VERSION`'s `commit_audit` ([`Validate for Version<T>`] below)
/// and an `ATTESTATION`'s `audit` ([`check_attestation`]). Neither call site
/// had checked `System_id_valid`/`Change_type_valid` before this existed —
/// only `Committer_valid`, via a direct [`check_party`] call each repeated on
/// its own.
fn check_audit_details(audit: &AuditDetails, ctx: &mut Context) {
    if audit.system_id().is_empty() {
        ctx.violation("AUDIT_DETAILS", "System_id_valid", "system_id is empty");
    }
    check_coded_text(audit.change_type(), ctx);
    if !crate::terminology::audit_change_type::GROUP.contains(audit.change_type_code()) {
        ctx.violation(
            "AUDIT_DETAILS",
            "Change_type_valid",
            "change_type is not from the audit_change_type group",
        );
    }
    check_party(audit.committer(), "/committer", ctx);
    check_typed_date_time(audit.time_committed(), "/time_committed", ctx);
}

/// Checks a `FEEDER_AUDIT`: the time of each of its two audits, and the original
/// content it kept, which is a `DATA_VALUE` like any other and was never
/// reached from here (`lib:A-106`).
fn check_feeder_audit(audit: &crate::rm::common::FeederAudit, ctx: &mut Context) {
    ctx.nested("/feeder_audit".to_owned(), |c| {
        // `A-131`: the item ids each system gave the data.
        let ids = [
            (
                audit.originating_system_item_ids(),
                "originating_system_item_ids",
            ),
            (audit.feeder_system_item_ids(), "feeder_system_item_ids"),
        ];
        for (ids, name) in ids {
            for (i, id) in ids.iter().enumerate() {
                if id.id().is_empty() {
                    c.nested(format!("/{name}[{i}]"), |c| {
                        c.violation("DV_IDENTIFIER", "Id_valid", "id is empty");
                    });
                }
            }
        }
        // `A-122`: `FeederAuditDetails::new` refuses an empty system id, the
        // one fact a feeder audit exists to carry; a document never met it.
        let details = [
            (
                Some(audit.originating_system_audit()),
                "/originating_system_audit",
            ),
            (audit.feeder_system_audit(), "/feeder_system_audit"),
        ];
        for (details, path) in details {
            let Some(details) = details else { continue };
            c.nested(path.to_owned(), |c| {
                if details.system_id().is_empty() {
                    c.violation(
                        "FEEDER_AUDIT_DETAILS",
                        "System_id_valid",
                        "a feeder audit names no system",
                    );
                }
                // `A-135`: the parties and the details each system recorded.
                if let Some(location) = details.location() {
                    c.nested("/location".to_owned(), |c| {
                        check_party_identified(location, c);
                    });
                }
                if let Some(subject) = details.subject() {
                    check_party(subject, "/subject", c);
                }
                if let Some(provider) = details.provider() {
                    c.nested("/provider".to_owned(), |c| {
                        check_party_identified(provider, c);
                    });
                }
                if let Some(other) = details.other_details() {
                    c.nested("/other_details".to_owned(), |c| other.visit(c));
                }
            });
        }
        if let Some(time) = audit.originating_system_audit().time() {
            check_typed_date_time(time, "/originating_system_audit/time", c);
        }
        if let Some(time) = audit.feeder_system_audit().and_then(|a| a.time()) {
            check_typed_date_time(time, "/feeder_system_audit/time", c);
        }
        if let Some(content) = audit.original_content() {
            c.nested("/original_content".to_owned(), |c| {
                // `FeederAudit::with_original_content` refuses anything but a
                // `DV_ENCAPSULATED`; a document read from JSON never passed it
                // (`lib:A-107`).
                if !matches!(content, DataValue::Parsable(_) | DataValue::Multimedia(_)) {
                    c.violation(
                        "FEEDER_AUDIT",
                        "Original_content_encapsulated",
                        "original_content is not a DV_PARSABLE or DV_MULTIMEDIA",
                    );
                }
                content.visit(c);
            });
        }
    });
}

/// Checks a date-time held as a typed attribute (`EVENT.time`, `AUDIT_DETAILS.time_committed`, …)
/// the way [`DataValue::DateTime`] is checked as a data value: its accuracy
/// (`D3.21b`) and its `DV_ORDERED` attributes (`A-105`). The class `EVENT` and the
/// rest declare these attributes as `DV_DATE_TIME`, so the same rules apply,
/// and until `A-106` none was reached from there (`lib:D3.21c`).
fn check_typed_date_time(time: &crate::rm::data_types::DvDateTime, path: &str, ctx: &mut Context) {
    ctx.nested(path.to_owned(), |c| {
        check_temporal_accuracy(time.accuracy(), c);
        check_ordered(time.ordered_attrs(), time.range_position(), c);
    });
}

/// A duration held as a typed attribute (`INTERVAL_EVENT.width`,
/// `HISTORY.period` and `duration`), checked as a `DV_DURATION` data value
/// is: its accuracy and its `DV_ORDERED` attributes. `A-106` did this for
/// date-times and named durations, and none was reached (`lib:A-132`).
fn check_typed_duration(
    duration: &crate::rm::data_types::DvDuration,
    path: &str,
    ctx: &mut Context,
) {
    ctx.nested(path.to_owned(), |c| {
        check_accuracy(duration.accuracy_real(), duration.accuracy_is_percent(), c);
        check_ordered(duration.ordered_attrs(), duration.range_position(), c);
    });
}

/// Checks one `ATTESTATION`.
///
/// Not reachable from a `COMPOSITION`: attestations hang off a `VERSION`.
/// `Validate for Version` calls this for each of its attestations; until
/// `lib:A-132` nothing did, and this comment said a caller "calls it
/// directly", which no caller in this repository did. Public still, for a
/// caller holding an attestation alone.
pub fn check_attestation(attestation: &Attestation, ctx: &mut Context) {
    check_optional_group(
        attestation.reason(),
        crate::terminology::attestation_reason::GROUP,
        "ATTESTATION",
        "Reason_valid",
        ctx,
    );
    check_audit_details(attestation.audit(), ctx);
    // `A-131`: what was signed is a multimedia value like any other.
    if let Some(view) = attestation.attested_view() {
        ctx.nested("/attested_view".to_owned(), |c| check_multimedia(view, c));
    }
}

/// An interval read from a document (`lib:A-121`, `L10.15`).
///
/// Every constructor of [`crate::base::Interval`] refuses reversed or
/// unordered bounds (`DV_INTERVAL.Limits_consistent`) and an `included` flag
/// on an absent bound, but an interval is read through an infallible wire
/// conversion, and until this nothing checked either afterwards: a
/// `DV_INTERVAL` of `5..1` read and validated clean, wherever it was held.
/// Only `true` breaks the flag rule, as BASE states it (`lower_unbounded
/// implies not lower_included`); the constructors' stricter "no flag at all"
/// is a construction choice, not an invariant to report.
fn check_interval<T: crate::base::SemanticOrd>(
    interval: &crate::base::Interval<T>,
    ctx: &mut Context,
) {
    if let (Some(lower), Some(upper)) = (interval.lower(), interval.upper())
        && !matches!(
            lower.semantic_cmp(upper),
            Some(core::cmp::Ordering::Less | core::cmp::Ordering::Equal)
        )
    {
        ctx.violation(
            "DV_INTERVAL",
            "Limits_consistent",
            "the lower bound is above the upper bound, or the two have no order",
        );
    }
    if interval.lower().is_none() && interval.lower_included() == Some(true) {
        ctx.violation(
            "INTERVAL",
            "Lower_included_valid",
            "an unbounded lower end is marked included",
        );
    }
    if interval.upper().is_none() && interval.upper_included() == Some(true) {
        ctx.violation(
            "INTERVAL",
            "Upper_included_valid",
            "an unbounded upper end is marked included",
        );
    }
}

/// A `DV_INTERVAL` of data values: its own rules, and each bound checked as
/// the data value it is (`lib:A-121`). A bound reached no check before, so a
/// normal range of `DV_QUANTITY` with empty units passed.
fn check_dv_interval(interval: &crate::base::Interval<DataValue>, ctx: &mut Context) {
    check_interval(interval, ctx);
    for (bound, path) in [(interval.lower(), "/lower"), (interval.upper(), "/upper")] {
        if let Some(bound) = bound {
            ctx.nested(path.to_owned(), |c| bound.visit(c));
        }
    }
}

/// The `DV_QUANTITY` arm of [`Validate for DataValue`], apart for its length.
fn check_quantity(q: &DvQuantity, ctx: &mut Context) {
    if !q.magnitude().is_finite() {
        ctx.violation(
            "DV_QUANTITY",
            "Magnitude_finite",
            "magnitude is not a finite number",
        );
    }
    if q.units().is_empty() {
        ctx.violation("DV_QUANTITY", "Units_valid", "units is empty");
    }
    // `precision >= -1`, not `>= 0`: -1 is openEHR's stated
    // "unlimited decimal places", not an out-of-range value.
    if q.precision()
        .is_some_and(|p| p < DvQuantity::UNLIMITED_PRECISION)
    {
        ctx.violation(
            "DV_QUANTITY",
            "Precision_valid",
            "precision is below -1, the unlimited-precision sentinel",
        );
    }
    check_accuracy(q.accuracy_real(), q.accuracy_is_percent(), ctx);
    check_ordered(q.ordered_attrs(), q.range_position(), ctx);
}

/// The `DV_PROPORTION` arm of [`Validate for DataValue`], apart for its length.
fn check_proportion(p: &crate::rm::data_types::DvProportion, ctx: &mut Context) {
    if p.denominator() == 0.0 {
        ctx.violation("DV_PROPORTION", "Valid_denominator", "denominator is zero");
    }
    // `A-108`. Exact comparison, as in `DvProportion::new`: the rule
    // is that the denominator *is* 1 or 100.
    if !p.numerator().is_finite() || !p.denominator().is_finite() {
        ctx.violation(
            "DV_PROPORTION",
            "Parts_finite",
            "numerator or denominator is not a finite number",
        );
    }
    #[allow(clippy::float_cmp)]
    match p.kind() {
        crate::rm::data_types::ProportionKind::Unitary if p.denominator() != 1.0 => ctx.violation(
            "DV_PROPORTION",
            "Unitary_validity",
            "a unitary proportion's denominator is not 1",
        ),
        crate::rm::data_types::ProportionKind::Percent if p.denominator() != 100.0 => ctx
            .violation(
                "DV_PROPORTION",
                "Percent_validity",
                "a percentage's denominator is not 100",
            ),
        _ => {}
    }
    if p.kind().requires_integral() && !p.is_integral() {
        ctx.violation(
            "DV_PROPORTION",
            "Fraction_validity",
            "a fractional kind has a non-integral numerator or denominator",
        );
    }
    // `precision = 0 implies is_integral`: declaring precision zero
    // asserts the parts really are whole numbers.
    if p.precision() == Some(0) && !p.is_integral() {
        ctx.violation(
            "DV_PROPORTION",
            "Precision_validity",
            "precision is 0 but a part has a fractional component",
        );
    }
    check_accuracy(p.accuracy_real(), p.accuracy_is_percent(), ctx);
    check_ordered(p.ordered_attrs(), p.range_position(), ctx);
}

impl Validate for DataValue {
    fn visit(&self, ctx: &mut Context) {
        match self {
            Self::CodedText(t) => check_coded_text(t, ctx),
            Self::Ordinal(o) => {
                check_coded_text(o.symbol(), ctx);
                check_ordered(o.ordered_attrs(), o.range_position(), ctx);
            }
            Self::Scale(s) => {
                // `L10.12`: the rules below marked `A-108` are ones a constructor
                // enforces and a document never met.
                if !s.value().is_finite() {
                    ctx.violation("DV_SCALE", "Value_finite", "value is not a finite number");
                }
                check_coded_text(s.symbol(), ctx);
                check_ordered(s.ordered_attrs(), s.range_position(), ctx);
            }
            Self::Count(c) => {
                check_accuracy(c.accuracy_real(), c.accuracy_is_percent(), ctx);
                check_ordered(c.ordered_attrs(), c.range_position(), ctx);
            }
            // `D3.21b`: a duration is an amount, and a date's accuracy is one.
            // All four are `DV_ORDERED` too, and until `A-105` reached none of
            // its checks.
            Self::Duration(d) => {
                check_accuracy(d.accuracy_real(), d.accuracy_is_percent(), ctx);
                check_ordered(d.ordered_attrs(), d.range_position(), ctx);
            }
            Self::Date(d) => {
                check_temporal_accuracy(d.accuracy(), ctx);
                check_ordered(d.ordered_attrs(), d.range_position(), ctx);
            }
            Self::Time(t) => {
                check_temporal_accuracy(t.accuracy(), ctx);
                check_ordered(t.ordered_attrs(), t.range_position(), ctx);
            }
            Self::DateTime(t) => {
                check_temporal_accuracy(t.accuracy(), ctx);
                check_ordered(t.ordered_attrs(), t.range_position(), ctx);
            }
            Self::Quantity(q) => check_quantity(q, ctx),
            Self::Proportion(p) => check_proportion(p, ctx),
            Self::Multimedia(m) => check_multimedia(m, ctx),
            // Every text, not only an empty one: the guard this arm used to
            // carry sent a non-empty `DV_TEXT` to the `_` arm below, so its
            // mappings and formatting reached no check (`A-108`).
            Self::Text(t) => {
                if t.value().is_empty() {
                    ctx.violation("DV_TEXT", "Valid_value", "value is empty");
                }
                check_text(t, ctx);
            }
            Self::Paragraph(p) => {
                if p.items().is_empty() {
                    ctx.violation("DV_PARAGRAPH", "Items_valid", "a paragraph has no items");
                }
                for (i, item) in p.items().iter().enumerate() {
                    ctx.nested(format!("/items[{i}]"), |c| check_text(item, c));
                }
            }
            Self::Parsable(p) => check_parsable(p, ctx),
            Self::Identifier(i) if i.id().is_empty() => {
                ctx.violation("DV_IDENTIFIER", "Id_valid", "id is empty");
            }
            Self::Uri(u) => check_uri(u, ctx),
            Self::EhrUri(u) => check_ehr_uri(u, ctx),
            // `A-121`: both reached the `_` arm below, so an interval's
            // bounds and order, and a state's coded value, met no check.
            Self::Interval(i) => check_dv_interval(i, ctx),
            Self::State(s) => ctx.nested("/value".to_owned(), |c| check_coded_text(s.value(), c)),
            // `DV_BOOLEAN` has no invariant, and a non-empty `DV_IDENTIFIER`
            // meets the one it has.
            _ => {}
        }
    }
}

impl Validate for Element {
    fn visit(&self, ctx: &mut Context) {
        check_locatable(self, ctx);
        // openEHR: `is_null xor null_flavour = Void`. Both present and both
        // absent are each a violation, and they fail differently: both present
        // is a contradiction, both absent is an element that says nothing.
        match (self.value().is_some(), self.null_flavour().is_some()) {
            (true, true) => ctx.violation(
                "ELEMENT",
                "Inv_null_flavour_indicated",
                "an element has both a value and a null_flavour",
            ),
            (false, false) => ctx.violation(
                "ELEMENT",
                "Inv_null_flavour_indicated",
                "an element has neither a value nor a null_flavour",
            ),
            _ => {}
        }
        if self.null_reason().is_some() && self.value().is_some() {
            ctx.violation(
                "ELEMENT",
                "Inv_null_reason_valid",
                "a reason for absence is recorded on an element that has a value",
            );
        }
        if let Some(flavour) = self.null_flavour() {
            if !flavour.defining_code().is_openehr()
                || !crate::terminology::null_flavour::GROUP
                    .contains(flavour.defining_code().code_string())
            {
                ctx.violation(
                    "ELEMENT",
                    "Inv_null_flavour_valid",
                    "null_flavour is not one of the four openEHR null flavours",
                );
            }
            check_coded_text(flavour, ctx);
        }
        if let Some(value) = self.value() {
            ctx.nested("/value".to_owned(), |c| value.visit(c));
        }
    }
}

impl Validate for Cluster {
    fn visit(&self, ctx: &mut Context) {
        check_locatable(self, ctx);
        if self.items().is_empty() {
            ctx.violation("CLUSTER", "Items_non_empty", "a cluster has no items");
        }
        for (i, item) in self.items().iter().enumerate() {
            ctx.nested(format!("/items[{i}]"), |c| item.visit(c));
        }
    }
}

impl Validate for Item {
    fn visit(&self, ctx: &mut Context) {
        match self {
            Self::Cluster(v) => v.visit(ctx),
            Self::Element(v) => v.visit(ctx),
        }
    }
}

impl Validate for ItemStructure {
    fn visit(&self, ctx: &mut Context) {
        match self {
            Self::Single(s) => {
                check_locatable(s, ctx);
                ctx.nested("/item".to_owned(), |c| s.item().visit(c));
            }
            Self::List(s) => {
                check_locatable(s, ctx);
                for (i, e) in s.items().iter().enumerate() {
                    ctx.nested(format!("/items[{i}]"), |c| e.visit(c));
                }
            }
            Self::Table(s) => {
                check_locatable(s, ctx);
                if !s.is_regular() {
                    ctx.violation(
                        "ITEM_TABLE",
                        "Rows_regular",
                        "rows do not all have the same number of columns",
                    );
                }
                for (i, r) in s.rows().iter().enumerate() {
                    // `Valid_structure`: a table's cells are ELEMENTs. A row is
                    // a CLUSTER and a CLUSTER may hold either, so the type
                    // system permits a table cell that is itself a cluster —
                    // a nested structure in what a reader will render as one
                    // cell, and what a path expression will not find.
                    if r.items()
                        .iter()
                        .any(|item| !matches!(item, crate::rm::data_structures::Item::Element(_)))
                    {
                        ctx.nested(format!("/rows[{i}]"), |c| {
                            c.violation(
                                "ITEM_TABLE",
                                "Valid_structure",
                                "a row holds something other than ELEMENTs",
                            );
                        });
                    }
                    ctx.nested(format!("/rows[{i}]"), |c| r.visit(c));
                }
            }
            Self::Tree(s) => {
                check_locatable(s, ctx);
                for (i, item) in s.items().iter().enumerate() {
                    ctx.nested(format!("/items[{i}]"), |c| item.visit(c));
                }
            }
        }
    }
}

impl Validate for Event {
    fn visit(&self, ctx: &mut Context) {
        match self {
            Self::Point(e) => {
                check_locatable(e, ctx);
                check_typed_date_time(e.time(), "/time", ctx);
                ctx.nested("/data".to_owned(), |c| e.data().visit(c));
                if let Some(state) = e.state() {
                    ctx.nested("/state".to_owned(), |c| state.visit(c));
                }
            }
            Self::Interval(e) => {
                check_locatable(e, ctx);
                check_typed_date_time(e.time(), "/time", ctx);
                check_typed_duration(e.width(), "/width", ctx);
                if e.width().value().is_negative() {
                    ctx.violation(
                        "INTERVAL_EVENT",
                        "Width_non_negative",
                        "width is negative, so the interval ends before it starts",
                    );
                }
                check_coded_text(e.math_function(), ctx);
                // `Math_function_validity`: `math_function` must be from the
                // `event_math_function` group. `IntervalEvent::new` checks this at
                // construction, but a deserialized value never passed that
                // constructor (`db:V9.8`) — re-checked here the same way
                // `Current_state_valid` is, for the same reason.
                if !crate::terminology::event_math_function::GROUP
                    .contains(e.math_function().defining_code().code_string())
                {
                    ctx.violation(
                        "INTERVAL_EVENT",
                        "Math_function_validity",
                        "math_function is not from the event_math_function group",
                    );
                }
                ctx.nested("/data".to_owned(), |c| e.data().visit(c));
                if let Some(state) = e.state() {
                    ctx.nested("/state".to_owned(), |c| state.visit(c));
                }
            }
        }
    }
}

impl Validate for History {
    fn visit(&self, ctx: &mut Context) {
        check_locatable(self, ctx);
        check_typed_date_time(self.origin(), "/origin", ctx);
        if let Some(period) = self.period() {
            check_typed_duration(period, "/period", ctx);
        }
        if let Some(duration) = self.duration() {
            check_typed_duration(duration, "/duration", ctx);
        }
        if self.events().is_empty() && self.summary().is_none() {
            ctx.violation(
                "HISTORY",
                "Events_valid",
                "a history has neither events nor a summary",
            );
        }
        if self
            .period()
            .is_some_and(|p| p.value().is_zero() || p.value().is_negative())
        {
            ctx.violation(
                "HISTORY",
                "Periodic_validity",
                "a periodic history declares a zero or negative period",
            );
        }
        // `period_consistency`: in a periodic series every event must fall on a
        // multiple of the period. A series that says it is periodic and is not
        // will be resampled or graphed on the strength of that declaration.
        if self.is_period_consistent() == Some(false) {
            ctx.violation(
                "HISTORY",
                "Period_consistency",
                "a periodic history has an event whose offset is not a multiple of the period",
            );
        }
        for (i, event) in self.events().iter().enumerate() {
            // Every event must be at or after the history's origin: an event
            // before the zero point has a negative offset, and `EVENT.offset`
            // is defined as `time - origin` with no provision for one.
            if matches!(
                event.time().semantic_cmp(self.origin()),
                Some(core::cmp::Ordering::Less)
            ) {
                ctx.nested(format!("/events[{i}]"), |c| {
                    c.violation(
                        "EVENT",
                        "Time_after_origin",
                        "event time is before the history origin",
                    );
                });
            }
            ctx.nested(format!("/events[{i}]"), |c| event.visit(c));
        }
        if let Some(summary) = self.summary() {
            ctx.nested("/summary".to_owned(), |c| summary.visit(c));
        }
    }
}

impl Validate for EventContext {
    fn visit(&self, ctx: &mut Context) {
        check_coded_text(self.setting(), ctx);
        check_typed_date_time(self.start_time(), "/start_time", ctx);
        if let Some(end) = self.end_time() {
            check_typed_date_time(end, "/end_time", ctx);
        }
        if !self.setting().defining_code().is_openehr()
            || !crate::terminology::setting::GROUP
                .contains(self.setting().defining_code().code_string())
        {
            ctx.violation(
                "EVENT_CONTEXT",
                "Setting_valid",
                "setting is not from the openEHR setting group",
            );
        }
        if let Some(end) = self.end_time()
            && matches!(
                end.semantic_cmp(self.start_time()),
                Some(core::cmp::Ordering::Less)
            )
        {
            ctx.violation(
                "EVENT_CONTEXT",
                "End_time_valid",
                "end_time is before start_time",
            );
        }
        if self.location().is_some_and(str::is_empty) {
            ctx.violation(
                "EVENT_CONTEXT",
                "location_valid",
                "location is present and empty",
            );
        }
        for (i, participation) in self.participations().iter().enumerate() {
            ctx.nested(format!("/participations[{i}]"), |c| {
                check_participation(participation, c);
            });
        }
        if let Some(other) = self.other_context() {
            ctx.nested("/other_context".to_owned(), |c| other.visit(c));
        }
    }
}

/// `A-109`: `InstructionDetails::new` refuses an empty `activity_id`.
fn check_instruction_details(action: &crate::rm::ehr::Action, ctx: &mut Context) {
    if action
        .instruction_details()
        .is_some_and(|d| d.activity_id().is_empty())
    {
        ctx.nested("/instruction_details".to_owned(), |c| {
            c.violation(
                "INSTRUCTION_DETAILS",
                "Activity_path_valid",
                "activity_id is empty",
            );
        });
    }
    // `A-129`: the workflow details are a structure like any other.
    if let Some(wf) = action.instruction_details().and_then(|d| d.wf_details()) {
        ctx.nested("/instruction_details/wf_details".to_owned(), |c| {
            wf.visit(c);
        });
    }
}

/// An `ISM_TRANSITION`'s careflow step and reasons (`lib:A-129`). Its
/// `current_state` and `transition` were checked; these two were not, so a
/// careflow step with an empty code and an empty reason passed.
fn check_ism_details(ism: &crate::rm::ehr::IsmTransition, ctx: &mut Context) {
    if let Some(step) = ism.careflow_step() {
        ctx.nested("/ism_transition/careflow_step".to_owned(), |c| {
            check_coded_text(step, c);
        });
    }
    for (i, reason) in ism.reason().iter().enumerate() {
        ctx.nested(format!("/ism_transition/reason[{i}]"), |c| {
            check_text(reason.as_text(), c);
            if reason.value().is_empty() {
                c.violation("DV_TEXT", "Valid_value", "value is empty");
            }
        });
    }
}

impl Validate for Entry {
    fn visit(&self, ctx: &mut Context) {
        check_locatable_entry(self, ctx);
        // `A-110`: the two code phrases every entry carries.
        check_code_phrase(self.entry_attrs().language(), ctx);
        check_code_phrase(self.entry_attrs().encoding(), ctx);
        check_party(self.subject(), "/subject", ctx);
        // `Is_archetype_root`: openEHR states it as a bare assertion — every
        // ENTRY *is* the root of an entry archetype. One without
        // `archetype_details` cannot say which archetype shaped it, and nothing
        // downstream can validate it against one. Already checked for
        // COMPOSITION and EHR_STATUS; this is the third class that asserts it
        // and the one carrying the clinical statement.
        // `Subject_validity`: `subject_is_self implies subject.generating_type
        // = "PARTY_SELF"`. The BMM documents `subject_is_self` as *"True if
        // this Entry is about the subject of the EHR, in which case the subject
        // attribute is of type PARTY_SELF"* — so in openEHR the implication
        // holds by construction.
        //
        // It does not hold here. `PartyProxy::is_subject` answers true for a
        // `PARTY_RELATED` whose relationship is `self`, which is a legitimate
        // way to say "the patient" and is **not** a `PARTY_SELF`. So an entry
        // can claim to be about the record subject while naming a related
        // party, and the two readings of "who is this about" diverge silently.
        if self.subject().is_subject() && self.subject().type_name() != "PARTY_SELF" {
            ctx.violation(
                "ENTRY",
                "Subject_validity",
                "the subject is about the record subject but is not a PARTY_SELF",
            );
        }
        if let Some(provider) = self.entry_attrs().provider() {
            check_party(provider, "/provider", ctx);
        }
        for (i, participation) in self.entry_attrs().other_participations().iter().enumerate() {
            ctx.nested(format!("/other_participations[{i}]"), |c| {
                check_participation(participation, c);
            });
        }
        // `A-134`: every care entry's protocol, not only an observation's.
        // The other three carried one that no accessor reached.
        if let Some(protocol) = self.care_entry().and_then(|c| c.protocol()) {
            ctx.nested("/protocol".to_owned(), |c| protocol.visit(c));
        }
        match self {
            Self::Observation(o) => {
                ctx.nested("/data".to_owned(), |c| o.data().visit(c));
                if let Some(state) = o.state() {
                    ctx.nested("/state".to_owned(), |c| state.visit(c));
                }
            }
            Self::Evaluation(e) => ctx.nested("/data".to_owned(), |c| e.data().visit(c)),
            Self::AdminEntry(a) => ctx.nested("/data".to_owned(), |c| a.data().visit(c)),
            Self::Instruction(i) => check_instruction(i, ctx),
            Self::Action(a) => {
                check_typed_date_time(a.time(), "/time", ctx);
                check_instruction_details(a, ctx);
                check_ism_details(a.ism_transition(), ctx);
                check_coded_text(a.ism_transition().current_state(), ctx);
                if !crate::terminology::instruction_state::GROUP.contains(
                    a.ism_transition()
                        .current_state()
                        .defining_code()
                        .code_string(),
                ) {
                    ctx.violation(
                        "ISM_TRANSITION",
                        "Current_state_valid",
                        "current_state is not an Instruction State Machine state",
                    );
                }
                // `Transition_valid`: `ISM_TRANSITION.transition`, where present, must
                // come from the `instruction_transitions` group. `IsmTransition::
                // with_transition` checks this at construction, but a deserialized
                // value never passed that constructor (`db:V9.8`), so it is
                // re-checked here the same way `current_state` is, immediately above.
                if let Some(transition) = a.ism_transition().transition() {
                    check_coded_text(transition, ctx);
                    if !crate::terminology::instruction_transition::GROUP
                        .contains(transition.defining_code().code_string())
                    {
                        ctx.violation(
                            "ISM_TRANSITION",
                            "Transition_valid",
                            "transition is not from the instruction_transitions group",
                        );
                    }
                }
                ctx.nested("/description".to_owned(), |c| a.description().visit(c));
            }
        }
    }
}

/// The `INSTRUCTION` arm of [`Validate for Entry`], apart for its length.
fn check_instruction(i: &crate::rm::ehr::Instruction, ctx: &mut Context) {
    if let Some(expiry) = i.expiry_time() {
        check_typed_date_time(expiry, "/expiry_time", ctx);
    }
    if i.activities().is_empty() {
        ctx.violation(
            "INSTRUCTION",
            "Activities_valid",
            "an instruction has no activities",
        );
    }
    if let Some(definition) = i.wf_definition() {
        ctx.nested("/wf_definition".to_owned(), |c| {
            check_parsable(definition, c);
        });
    }
    if i.narrative().value().is_empty() {
        ctx.violation(
            "INSTRUCTION",
            "Narrative_valid",
            "an instruction has an empty narrative",
        );
    }
    for (n, activity) in i.activities().iter().enumerate() {
        // `A-109`: `Activity::new` refuses an empty one.
        if activity.action_archetype_id().is_empty() {
            ctx.nested(format!("/activities[{n}]"), |c| {
                c.violation(
                    "ACTIVITY",
                    "Action_archetype_id_valid",
                    "action_archetype_id is empty",
                );
            });
        }
        // `A-129`: an activity is a `LOCATABLE` in its own right.
        ctx.nested(format!("/activities[{n}]"), |c| {
            check_locatable(activity, c);
        });
        if let Some(timing) = activity.timing() {
            ctx.nested(format!("/activities[{n}]/timing"), |c| {
                check_parsable(timing, c);
            });
        }
        ctx.nested(format!("/activities[{n}]/description"), |c| {
            activity.description().visit(c);
        });
    }
}

fn check_locatable_entry(entry: &Entry, ctx: &mut Context) {
    // `ENTRY.Is_archetype_root` is checked here rather than beside the other
    // `ENTRY` rules, because `Locatable` is in scope only once the variant is
    // known. openEHR states it as a bare assertion — every ENTRY *is* the root
    // of an entry archetype — and one without `archetype_details` cannot say
    // which archetype shaped it, so nothing downstream can validate it against
    // one. Already checked for COMPOSITION and EHR_STATUS; this is the class
    // carrying the clinical statement.
    let root = |e: &dyn Fn() -> bool, ctx: &mut Context| {
        if !e() {
            ctx.violation(
                "ENTRY",
                "Is_archetype_root",
                "an entry has no archetype_details, so it is not an archetype root",
            );
        }
    };
    match entry {
        Entry::Observation(e) => {
            check_locatable(e, ctx);
            root(&|| e.is_archetype_root(), ctx);
        }
        Entry::Evaluation(e) => {
            check_locatable(e, ctx);
            root(&|| e.is_archetype_root(), ctx);
        }
        Entry::Instruction(e) => {
            check_locatable(e, ctx);
            root(&|| e.is_archetype_root(), ctx);
        }
        Entry::Action(e) => {
            check_locatable(e, ctx);
            root(&|| e.is_archetype_root(), ctx);
        }
        Entry::AdminEntry(e) => {
            check_locatable(e, ctx);
            root(&|| e.is_archetype_root(), ctx);
        }
    }
}

/// Checks the party an attribute holds, reporting at that attribute's path.
///
/// A party with no name, identifier or reference breaks
/// `PARTY_IDENTIFIED.Basic_validity`, and is reported under that name
/// (`L10.4`, `L10.5a`). Until `lib:A-113` it was reported as an invariant of
/// the class holding the party — `AUDIT_DETAILS.Committer_valid`,
/// `COMPOSITION.Composer_valid`, `ENTRY.Subject_valid` and `Provider_valid`,
/// `PARTICIPATION.Performer_valid` — none of which openEHR declares, so a reader
/// could not find the rule.
fn check_party(party: &PartyProxy, path: &str, ctx: &mut Context) {
    ctx.nested(path.to_owned(), |c| check_party_here(party, c));
}

fn check_party_here(party: &PartyProxy, ctx: &mut Context) {
    let identified = match party {
        PartyProxy::SelfParty(_) => return,
        PartyProxy::Identified(p) => p,
        PartyProxy::Related(p) => {
            check_coded_text(p.relationship(), ctx);
            // `Relationship_valid`: the relationship comes from the openEHR
            // `subject_relationship` group. This is the attribute that says
            // whom an entry is about, so an unrecognised code means a finding
            // may be attributed to the wrong person.
            let code = p.relationship().defining_code();
            if code.is_openehr()
                && !crate::terminology::subject_relationship::GROUP.contains(code.code_string())
            {
                ctx.violation(
                    "PARTY_RELATED",
                    "Relationship_valid",
                    "relationship is not from the openEHR subject-relationship group",
                );
            }
            p.as_identified()
        }
    };
    check_party_identified(identified, ctx);
}

/// The `PARTY_IDENTIFIED` rules, for one held directly (a feeder audit's
/// `location` and `provider`, `lib:A-135`) or inside a `PARTY_PROXY`.
fn check_party_identified(identified: &crate::rm::common::PartyIdentified, ctx: &mut Context) {
    // `A-109`: `PartyIdentified::new` refuses a name that is present and empty.
    if identified.name().is_some_and(str::is_empty) {
        ctx.violation(
            "PARTY_IDENTIFIED",
            "Name_valid",
            "an identified party's name is present and empty",
        );
    }
    if identified.name().is_none()
        && identified.identifiers().is_empty()
        && identified.external_ref().is_none()
    {
        ctx.violation(
            "PARTY_IDENTIFIED",
            "Basic_validity",
            "an identified party has no name, no identifiers, and no external reference",
        );
    }
}

impl Validate for Section {
    fn visit(&self, ctx: &mut Context) {
        check_locatable(self, ctx);
        for (i, item) in self.items().iter().enumerate() {
            ctx.nested(format!("/items[{i}]"), |c| item.visit(c));
        }
    }
}

impl Validate for ContentItem {
    fn visit(&self, ctx: &mut Context) {
        match self {
            Self::Section(s) => s.visit(ctx),
            Self::Entry(e) => e.visit(ctx),
        }
    }
}

impl Validate for EhrStatus {
    fn visit(&self, ctx: &mut Context) {
        check_locatable(self, ctx);
        // `Is_archetype_root`, as for `COMPOSITION`: an EHR_STATUS is a
        // versioned, archetyped object in its own right.
        if !self.is_archetype_root() {
            ctx.violation(
                "EHR_STATUS",
                "Is_archetype_root",
                "an EHR_STATUS has no archetype_details, so it is not an archetype root",
            );
        }
        if let Some(other) = self.other_details() {
            ctx.nested("/other_details".to_owned(), |c| other.visit(c));
        }
    }
}

/// A `FOLDER` read from a document (`lib:A-127`, `L10.17`). It had no
/// `Validate` implementation, so a folder's own `LOCATABLE` rules, the
/// structure in its `details` and every subfolder below it met no check, and
/// a caller had no way to ask. Its `items` are references, which their reader
/// checks (`I2.21a`). openEHR does not make a folder an archetype root, so
/// `Is_archetype_root` is not applied.
impl Validate for crate::rm::ehr::Folder {
    fn visit(&self, ctx: &mut Context) {
        check_locatable(self, ctx);
        if let Some(details) = self.details() {
            ctx.nested("/details".to_owned(), |c| details.visit(c));
        }
        for (i, folder) in self.folders().iter().enumerate() {
            ctx.nested(format!("/folders[{i}]"), |c| folder.visit(c));
        }
    }
}

impl Validate for Composition {
    fn visit(&self, ctx: &mut Context) {
        let previous_language = ctx.rubric_language.replace(self.language().clone());
        check_locatable(self, ctx);
        // `A-110`: a composition's own two code phrases.
        check_code_phrase(self.language(), ctx);
        check_code_phrase(self.territory(), ctx);
        check_coded_text(self.category(), ctx);
        if !crate::terminology::composition_category::GROUP.contains(self.category_code()) {
            ctx.violation(
                "COMPOSITION",
                "Category_validity",
                "category is not from the openEHR composition_category group",
            );
        }
        check_party(self.composer(), "/composer", ctx);
        // `Is_archetype_root`: a COMPOSITION is by definition the root of a
        // composition archetype. One without `archetype_details` cannot say
        // which archetype shaped it, and nothing downstream can validate it
        // against one.
        if !self.is_archetype_root() {
            ctx.violation(
                "COMPOSITION",
                "Is_archetype_root",
                "a composition has no archetype_details, so it is not an archetype root",
            );
        }
        // `Is_persistent_validity`: a persistent composition is a running
        // summary across many encounters, so one encounter's context would
        // assert that the whole list belongs to that visit.
        if self.is_persistent() && self.context().is_some() {
            ctx.violation(
                "COMPOSITION",
                "Is_persistent_validity",
                "a persistent composition carries an event context",
            );
        }
        if let Some(context) = self.context() {
            ctx.nested("/context".to_owned(), |c| context.visit(c));
        }
        for (i, item) in self.content().iter().enumerate() {
            ctx.nested(format!("/content[{i}]"), |c| item.visit(c));
        }
        ctx.rubric_language = previous_language;
    }
}

/// `DV_MULTIMEDIA`'s invariants.
///
/// Lifted out of `visit` because it grew past the length lint, and because
/// these are the checks most likely to be extended: three of them compare
/// against openEHR code sets, and openEHR adds to those.
/// The two code phrases every `DV_ENCAPSULATED` may carry (`lib:A-111`).
fn check_encapsulated(attrs: &crate::rm::data_types::EncapsulatedAttrs, ctx: &mut Context) {
    for code in [attrs.charset(), attrs.language()].into_iter().flatten() {
        check_code_phrase(code, ctx);
    }
}

/// A `DV_PARSABLE`, wherever it is held: a data value, an activity's
/// `timing`, an instruction's `wf_definition` (`lib:A-131`).
fn check_parsable(p: &crate::rm::data_types::DvParsable, ctx: &mut Context) {
    check_encapsulated(p.encapsulated(), ctx);
    if p.value().is_empty() {
        ctx.violation("DV_PARSABLE", "Value_valid", "value is empty");
    }
    if p.formalism().is_empty() {
        ctx.violation("DV_PARSABLE", "Formalism_valid", "formalism is empty");
    }
}

fn check_multimedia(m: &crate::rm::data_types::DvMultimedia, ctx: &mut Context) {
    check_encapsulated(m.encapsulated(), ctx);
    // `A-131`: the reference and the thumbnail are values too. A
    // `DV_MULTIMEDIA` with the uri `nocolon`, or a thumbnail of size -5,
    // passed.
    if let Some(uri) = m.uri() {
        ctx.nested("/uri".to_owned(), |c| check_uri(uri, c));
    }
    if let Some(thumbnail) = m.thumbnail() {
        ctx.nested("/thumbnail".to_owned(), |c| check_multimedia(thumbnail, c));
    }
    check_code_phrase(m.media_type(), ctx);
    if !m.has_content() {
        ctx.violation(
            "DV_MULTIMEDIA",
            "Not_empty",
            "neither inline data nor a uri is present",
        );
    }
    // A crate addition (`L10.9`), not openEHR's
    // `Integrity_check_validity` — which says only that a check
    // implies an algorithm, checked below. Reporting a digest
    // mismatch under that name sent a reader to an invariant about
    // something else (`A-22`).
    if m.verify_integrity() == crate::rm::data_types::IntegrityCheck::Failed {
        ctx.violation(
            "DV_MULTIMEDIA",
            "Integrity_check_matches",
            "the recorded digest does not match the inline data",
        );
    }
    // openEHR's actual `Integrity_check_validity`: a check with no
    // algorithm cannot be verified by anyone, so it is a claim of
    // integrity that nothing can act on.
    if m.integrity_check().is_some() && m.integrity_check_algorithm().is_none() {
        ctx.violation(
            "DV_MULTIMEDIA",
            "Integrity_check_validity",
            "an integrity check is present with no algorithm naming how it was made",
        );
    }
    if let Some(algorithm) = m.integrity_check_algorithm()
        && terminology::integrity_check_algorithm::GROUP
            .rubric(algorithm.code_string())
            .is_none()
    {
        ctx.violation(
            "DV_MULTIMEDIA",
            "Integrity_check_algorithm_validity",
            "the integrity check algorithm is not one openEHR names",
        );
    }
    if let Some(algorithm) = m.compression_algorithm()
        && terminology::compression_algorithm::GROUP
            .rubric(algorithm.code_string())
            .is_none()
    {
        ctx.violation(
            "DV_MULTIMEDIA",
            "Compression_algorithm_validity",
            "the compression algorithm is not one openEHR names",
        );
    }
    if m.size().is_some_and(|s| s < 0) {
        ctx.violation("DV_MULTIMEDIA", "Size_valid", "size is negative");
    }
}

/// Checks a `VERSION`'s own invariants — the envelope, not the content.
///
/// # Why this exists
///
/// [`crate::rm::common::OriginalVersion::new`] checks `Lifecycle_state_valid`,
/// `Data_valid`, and `Preceding_version_uid_validity`. **Deserialization
/// checked none of them**,
/// because the type carries a derived `Deserialize` that writes the fields
/// straight in, and nothing else validated a version at all — the store
/// validated the composition inside it and never the envelope around it.
///
/// So a version arriving as JSON could name a lifecycle state openEHR does not
/// define, or claim `complete` and carry no content, and be committed. That is
/// `A-23`, and this is the half of the fix that covers the path an HTTP service
/// actually takes.
///
/// Validating rather than refusing to deserialize is deliberate and matches the
/// rest of the crate: reading is lenient so that a document can be inspected,
/// repaired, or reported on (`J9.9`), and `validate()` is where a caller finds
/// out what is wrong with it. What was missing was any way to ask.
impl<T: Validate> Validate for crate::rm::common::Version<T> {
    fn visit(&self, ctx: &mut Context) {
        if !crate::terminology::version_lifecycle_state::GROUP.contains(self.lifecycle_state_code())
        {
            ctx.violation(
                "ORIGINAL_VERSION",
                "Lifecycle_state_valid",
                "lifecycle_state is not from the openEHR version_lifecycle_state group",
            );
        }
        // A version with no data and a non-deleted state claims its content is
        // finished and then does not supply it.
        if self.data().is_none()
            && self.lifecycle_state_code() != crate::terminology::version_lifecycle_state::DELETED
        {
            ctx.violation(
                "ORIGINAL_VERSION",
                "Data_valid",
                "a version with no data must carry the deleted lifecycle state",
            );
        }
        // `uid.version_tree_id.is_first xor preceding_version_uid /= Void`.
        // Both halves are wrong in their own way: a first version naming a
        // predecessor claims a history that does not exist, and a successor
        // naming none starts a second history inside one container.
        if self.uid().version_tree_id().is_first() == self.preceding_version_uid().is_some() {
            ctx.violation(
                "VERSION",
                "Preceding_version_uid_validity",
                "the first version must have no preceding_version_uid and every \
                 later version must have one",
            );
        }
        // `Attestations_valid` and `Other_input_version_uids_valid` are
        // `X /= Void implies not X.is_empty`, which cannot fail here: both are
        // `Vec`, and an empty `Vec` *is* the absent case. Named so that a
        // reader looking for them finds why they are not checked rather than
        // concluding they were missed.
        //
        // `commit_audit`'s own invariants (`System_id_valid`,
        // `Change_type_valid`, `Committer_valid`) were not checked here at
        // all before this call existed — `check_attestation` covers an
        // *attestation's* `AUDIT_DETAILS`, and nothing covered the version's
        // own, which is the one every commit actually carries.
        check_audit_details(self.commit_audit(), ctx);
        // `A-132`: each attestation, which nothing reached before.
        for (i, attestation) in self.attestations().iter().enumerate() {
            ctx.nested(format!("/attestations[{i}]"), |c| {
                check_attestation(attestation, c);
            });
        }
        if let Some(data) = self.data() {
            ctx.nested("/data".to_owned(), |c| data.visit(c));
        }
    }
}

/// Checks an `EHR`'s four reference collections and its two required
/// references.
///
/// # Why the constructor was not enough
///
/// `A-21` made `Ehr::new` check `Ehr_status_valid` and `Ehr_access_valid`. The
/// four collections are filled by infallible `with_*` builders, which a
/// constructor cannot see, and `Deserialize` is derived — so an `EHR` read from
/// JSON reached neither check. That is `A-23`'s shape again, in a second class,
/// and it is why both the constructor's rules are repeated here rather than
/// assumed.
///
/// What these catch is a reference pointing at the wrong kind of thing: an
/// `EHR` whose `compositions` list names a `CONTRIBUTION`, or whose `directory`
/// names a versioned composition. Rust's type system cannot tell them apart —
/// every one is an `OBJECT_REF` — so the type name is the only thing that can.
impl Validate for crate::rm::ehr::Ehr {
    fn visit(&self, ctx: &mut Context) {
        // Written out rather than looped, because the class and invariant must
        // be **literals** at the call site. `openehr-assets` reads these two
        // call forms to decide which invariants the crate can name, and a
        // violation raised through a variable is one it cannot see — which is
        // how the first version of this impl left all four rules counted as
        // unnamed (`lib:A-25`).
        check_typed_date_time(self.time_created(), "/time_created", ctx);
        if self.ehr_status().type_name() != "VERSIONED_EHR_STATUS" {
            ctx.violation(
                "EHR",
                "Ehr_status_valid",
                "ehr_status does not reference a VERSIONED_EHR_STATUS",
            );
        }
        if self.ehr_access().type_name() != "VERSIONED_EHR_ACCESS" {
            ctx.violation(
                "EHR",
                "Ehr_access_valid",
                "ehr_access does not reference a VERSIONED_EHR_ACCESS",
            );
        }
        if self
            .compositions()
            .iter()
            .any(|r| r.type_name() != "VERSIONED_COMPOSITION")
        {
            ctx.violation(
                "EHR",
                "Compositions_valid",
                "a composition reference does not name a VERSIONED_COMPOSITION",
            );
        }
        if self
            .contributions()
            .iter()
            .any(|r| r.type_name() != "CONTRIBUTION")
        {
            ctx.violation(
                "EHR",
                "Contributions_valid",
                "a contribution reference does not name a CONTRIBUTION",
            );
        }
        if self
            .folders()
            .iter()
            .any(|r| r.type_name() != "VERSIONED_FOLDER")
        {
            ctx.violation(
                "EHR",
                "Folders_valid",
                "a folder reference does not name a VERSIONED_FOLDER",
            );
        }
        // `A-109`: `with_folders` keeps `directory` equal to the first folder. An
        // `EHR` with a directory and no folder list is RM 1.0 data and is left
        // alone.
        if !self.folders().is_empty() && self.directory() != self.folders().first() {
            ctx.violation(
                "EHR",
                "Directory_in_folders",
                "directory is not the first of folders",
            );
        }
        if self
            .directory()
            .is_some_and(|d| d.type_name() != "VERSIONED_FOLDER")
        {
            ctx.violation(
                "EHR",
                "Directory_valid",
                "directory does not reference a VERSIONED_FOLDER",
            );
        }
    }
}

/// Checks a `VERSIONED_OBJECT`'s identity and every version it holds.
///
/// `Uid_validity` requires the container's uid to carry **no extension**. A
/// `HIER_OBJECT_ID` may have one — `root::extension` — and openEHR forbids it
/// here because the extension is what distinguishes two objects sharing a root,
/// and a version container's identity is the root. One with an extension names
/// something narrower than the thing all its versions belong to.
///
/// `All_versions_valid`, `All_version_ids_valid`, and `Latest_version_valid`
/// are not checked and cannot fail: `version_count()` returns `versions.len()`
/// and `latest_version()` returns `versions.last()`, so each is true by
/// construction.
impl<T: Validate> Validate for crate::rm::common::VersionedObject<T> {
    fn visit(&self, ctx: &mut Context) {
        if self.uid().extension().is_some() {
            ctx.violation(
                "VERSIONED_OBJECT",
                "Uid_validity",
                "the container's uid carries an extension, so it names something \
                 narrower than the object its versions belong to",
            );
        }
        check_typed_date_time(self.time_created(), "/time_created", ctx);
        for (i, version) in self.all_versions().iter().enumerate() {
            ctx.nested(format!("/versions[{i}]"), |c| version.visit(c));
        }
    }
}

/// A `CONTRIBUTION` read from a document. `Contribution::new` enforces both
/// rules; nothing did for one that arrived by `Deserialize` (`lib:A-110`).
impl Validate for crate::rm::common::Contribution {
    fn visit(&self, ctx: &mut Context) {
        if self.versions().is_empty() {
            ctx.violation(
                "CONTRIBUTION",
                "Versions_valid",
                "a contribution names no versions",
            );
        }
        if !Self::PERMITTED_CHANGE_TYPES.contains(&self.audit().change_type_code()) {
            ctx.violation(
                "CONTRIBUTION",
                "Audit_change_type_valid",
                "a contribution's change type is not creation, amendment or deleted",
            );
        }
        ctx.nested("/audit".to_owned(), |c| {
            check_audit_details(self.audit(), c);
        });
    }
}

/// An `ITEM_TAG` read from a document (`lib:V8.20`): the rules
/// [`crate::rm::common::ItemTag`]'s builders enforce.
impl Validate for crate::rm::common::ItemTag {
    fn visit(&self, ctx: &mut Context) {
        if self.key().is_empty() {
            ctx.violation("ITEM_TAG", "Inv_key_valid", "a tag has an empty key");
        }
        if self.value().is_some_and(str::is_empty) {
            ctx.violation("ITEM_TAG", "Inv_value_valid", "a tag has an empty value");
        }
        if self.target_path().is_some_and(str::is_empty) {
            ctx.violation(
                "ITEM_TAG",
                "Target_path_not_empty",
                "an empty target_path; omit it to tag the whole target",
            );
        }
    }
}

/// One version's audits, read from a document (`lib:A-110`).
impl Validate for crate::rm::common::RevisionHistoryItem {
    fn visit(&self, ctx: &mut Context) {
        if self.audits().is_empty() {
            ctx.violation(
                "REVISION_HISTORY_ITEM",
                "Audit_valid",
                "a revision history item has no audits",
            );
        }
        for (i, audit) in self.audits().iter().enumerate() {
            ctx.nested(format!("/audits[{i}]"), |c| check_audit_details(audit, c));
        }
    }
}

/// A revision history read from a document (`lib:A-110`).
impl Validate for crate::rm::common::RevisionHistory {
    fn visit(&self, ctx: &mut Context) {
        if self.items().is_empty() {
            ctx.violation(
                "REVISION_HISTORY",
                "Items_valid",
                "a revision history has no items",
            );
        }
        for (i, item) in self.items().iter().enumerate() {
            ctx.nested(format!("/items[{i}]"), |c| item.visit(c));
        }
    }
}

/// `EHR_ACCESS.Is_archetype_root`.
///
/// The fourth class to assert it, after `COMPOSITION`, `EHR_STATUS`, and
/// `ENTRY`. An `EHR_ACCESS` is a versioned, archetyped object in its own right,
/// and one without `archetype_details` cannot say which archetype shaped it.
///
/// `Scheme_valid` is **not** checked here, and the reason is a departure worth
/// naming. openEHR derives `scheme` from the concrete `settings` instance and
/// requires it non-empty, which means an `EHR_ACCESS` must always carry a
/// policy. This crate's `EhrAccess::new` deliberately builds one with **no
/// policy recorded**, because "no access policy has been set" and "the policy
/// is deny-all" are different facts and collapsing them would invent one. The
/// divergence is recorded rather than enforced away.
impl Validate for crate::security::access::EhrAccess {
    fn visit(&self, ctx: &mut Context) {
        check_locatable(self, ctx);
        if !self.is_archetype_root() {
            ctx.violation(
                "EHR_ACCESS",
                "Is_archetype_root",
                "an EHR_ACCESS has no archetype_details, so it is not an archetype root",
            );
        }
    }
}

/// `PARTY.Is_archetype_root`.
///
/// A demographic `PARTY` is the root of a party archetype, exactly as a
/// `COMPOSITION` is the root of a composition archetype.
/// The parts a party holds, each a `LOCATABLE` and most carrying an
/// `ITEM_STRUCTURE` (`lib:A-128`, `L10.18`). `Validate for Party` checked
/// the party's own rules and reached none of them, so an `ELEMENT` with
/// neither value nor null flavour in a person's details, an identity's
/// details or an address passed.
fn check_party_parts(party: &crate::rm::demographic::PartyAttrs, ctx: &mut Context) {
    if let Some(details) = party.details() {
        ctx.nested("/details".to_owned(), |c| details.visit(c));
    }
    for (i, identity) in party.identities().iter().enumerate() {
        ctx.nested(format!("/identities[{i}]"), |c| {
            check_locatable(identity, c);
            c.nested("/details".to_owned(), |c| identity.details().visit(c));
        });
    }
    for (i, contact) in party.contacts().iter().enumerate() {
        ctx.nested(format!("/contacts[{i}]"), |c| {
            check_locatable(contact, c);
            for (j, address) in contact.addresses().iter().enumerate() {
                c.nested(format!("/addresses[{j}]"), |c| {
                    check_locatable(address, c);
                    c.nested("/details".to_owned(), |c| address.details().visit(c));
                });
            }
        });
    }
    for (i, relationship) in party.relationships().iter().enumerate() {
        ctx.nested(format!("/relationships[{i}]"), |c| {
            check_locatable(relationship, c);
            if let Some(details) = relationship.details() {
                c.nested("/details".to_owned(), |c| details.visit(c));
            }
        });
    }
}

impl Validate for crate::rm::demographic::Party {
    fn visit(&self, ctx: &mut Context) {
        use crate::rm::common::Locatable;
        use crate::rm::demographic::Party;
        // Per variant, because `Locatable` is in scope only once the concrete
        // type is known — the same shape as `check_locatable_entry`.
        let check = |rooted: bool, has_uid: bool, ctx: &mut Context| {
            if !rooted {
                ctx.violation(
                    "PARTY",
                    "Is_archetype_root",
                    "a party has no archetype_details, so it is not an archetype root",
                );
            }
            if !has_uid {
                ctx.violation("PARTY", "Uid_mandatory", "a party has no uid");
            }
        };
        // `A-109`: three rules `PartyAttrs::new` and `Contact::new` enforce, and a
        // party read from a document never met.
        if self.party().identities().is_empty() {
            ctx.violation("PARTY", "Identities_valid", "a party has no identities");
        }
        for (i, contact) in self.party().contacts().iter().enumerate() {
            if contact.addresses().is_empty() {
                ctx.nested(format!("/contacts[{i}]"), |c| {
                    c.violation("CONTACT", "Addresses_valid", "a contact has no addresses");
                });
            }
            if let Some(validity) = contact.time_validity() {
                ctx.nested(format!("/contacts[{i}]/time_validity"), |c| {
                    check_interval(validity, c);
                });
            }
        }
        // `A-121`: a validity period is an interval of dates, held to the
        // same rule as any other.
        for (i, relationship) in self.party().relationships().iter().enumerate() {
            if let Some(validity) = relationship.time_validity() {
                ctx.nested(format!("/relationships[{i}]/time_validity"), |c| {
                    check_interval(validity, c);
                });
            }
        }
        check_party_parts(self.party(), ctx);
        if let Some(actor) = self.actor() {
            for (i, language) in actor.languages().iter().enumerate() {
                ctx.nested(format!("/languages[{i}]"), |c| {
                    check_text_value(language, c);
                });
            }
        }
        if let Party::Role(role) = self {
            for (i, capability) in role.capabilities().iter().enumerate() {
                ctx.nested(format!("/capabilities[{i}]"), |c| {
                    check_locatable(capability, c);
                    c.nested("/credentials".to_owned(), |c| {
                        capability.credentials().visit(c);
                    });
                });
            }
            if let Some(validity) = role.time_validity() {
                ctx.nested("/time_validity".to_owned(), |c| check_interval(validity, c));
            }
            for (i, capability) in role.capabilities().iter().enumerate() {
                if let Some(validity) = capability.time_validity() {
                    ctx.nested(format!("/capabilities[{i}]/time_validity"), |c| {
                        check_interval(validity, c);
                    });
                }
            }
        }
        match self {
            Party::Person(p) => {
                check_locatable(p, ctx);
                check(p.is_archetype_root(), Locatable::uid(p).is_some(), ctx);
            }
            Party::Organisation(p) => {
                check_locatable(p, ctx);
                check(p.is_archetype_root(), Locatable::uid(p).is_some(), ctx);
            }
            Party::Group(p) => {
                check_locatable(p, ctx);
                check(p.is_archetype_root(), Locatable::uid(p).is_some(), ctx);
            }
            Party::Agent(p) => {
                check_locatable(p, ctx);
                check(p.is_archetype_root(), Locatable::uid(p).is_some(), ctx);
            }
            // A ROLE is a PARTY too, and openEHR declares the invariant on
            // PARTY, so the violation is reported against PARTY rather than
            // against the subtype a reader happens to be holding.
            Party::Role(p) => {
                check_locatable(p, ctx);
                check(p.is_archetype_root(), Locatable::uid(p).is_some(), ctx);
            }
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::base::Interval;
    use crate::rm::common::{Archetyped, LocatableAttrs, PartyIdentified};
    use crate::rm::data_structures::{ItemSingle, PointEvent};
    use crate::rm::data_types::{CodePhrase, DvCount, DvDateTime, DvQuantity, DvText};
    use crate::rm::ehr::{EntryAttrs, Evaluation, Observation};
    use crate::terminology;

    fn entry_json(kind: &str, extra: &str) -> String {
        format!(
            r#"{{"_type":"{kind}","name":{{"value":"n"}},
              "archetype_node_id":"openEHR-EHR-{kind}.x.v1",
              "language":{{"terminology_id":{{"value":"ISO_639-1"}},"code_string":"en"}},
              "encoding":{{"terminology_id":{{"value":"IANA_character-sets"}},"code_string":"UTF-8"}},
              "subject":{{"_type":"PARTY_SELF"}}{extra}}}"#
        )
    }

    #[test]
    fn an_action_with_a_foreign_state_and_transition_is_reported() {
        let coded = |code: &str| {
            format!(
                r#"{{"value":"x","defining_code":{{"terminology_id":{{"value":"openehr"}},"code_string":"{code}"}}}}"#
            )
        };
        let action: Entry = serde_json::from_str(&entry_json(
            "ACTION",
            &format!(
                r#","time":{{"value":"2026-08-01T09:00:00Z"}},
                   "description":{{"_type":"ITEM_TREE","name":{{"value":"d"}},
                                   "archetype_node_id":"at0001","items":[]}},
                   "ism_transition":{{"current_state":{},"transition":{}}}"#,
                coded("999999"),
                coded("999999")
            ),
        ))
        .unwrap();
        let names = broken(&action);
        assert!(names.contains(&"Current_state_valid"), "{names:?}");
        assert!(names.contains(&"Transition_valid"), "{names:?}");
    }

    fn tree(items: &str) -> String {
        format!(
            r#"{{"_type":"ITEM_TREE","name":{{"value":"d"}},"archetype_node_id":"at0001","items":[{items}]}}"#
        )
    }

    #[test]
    fn histories_and_interval_events_report_their_own_invariants() {
        use crate::rm::data_structures::History;
        let history = |period: &str, events: &str| -> History {
            serde_json::from_str(&format!(
                r#"{{"name":{{"value":"h"}},"archetype_node_id":"at0001",
                    "origin":{{"value":"2026-08-01T09:00:00Z"}}{period}{events}}}"#
            ))
            .unwrap()
        };
        assert!(broken(&history("", "")).contains(&"Events_valid"));
        assert!(
            broken(&history(r#","period":{"value":"PT0S"}"#, "")).contains(&"Periodic_validity")
        );

        let interval = format!(
            r#","events":[{{"_type":"INTERVAL_EVENT","name":{{"value":"e"}},
                "archetype_node_id":"at0002","time":{{"value":"2026-08-01T09:00:00Z"}},
                "data":{},"width":{{"value":"-PT5M"}},
                "math_function":{{"value":"x","defining_code":
                    {{"terminology_id":{{"value":"openehr"}},"code_string":"999999"}}}}}}]"#,
            tree("")
        );
        let names = broken(&history("", &interval));
        assert!(names.contains(&"Width_non_negative"), "{names:?}");
        assert!(names.contains(&"Math_function_validity"), "{names:?}");
    }

    #[test]
    fn a_table_cell_that_is_a_cluster_is_reported() {
        let cluster = r#"{"_type":"CLUSTER","name":{"value":"c"},"archetype_node_id":"at0003",
                          "items":[{"_type":"ELEMENT","name":{"value":"e"},
                          "archetype_node_id":"at0004","value":{"_type":"DV_COUNT","magnitude":1}}]}"#;
        let table: ItemStructure = serde_json::from_str(&format!(
            r#"{{"_type":"ITEM_TABLE","name":{{"value":"t"}},"archetype_node_id":"at0001","rows":[
                {{"name":{{"value":"r"}},"archetype_node_id":"at0002","items":[{cluster}]}}]}}"#
        ))
        .unwrap();
        assert!(broken(&table).contains(&"Valid_structure"));
    }

    #[test]
    fn an_observation_validates_its_state_provider_and_blank_parties() {
        let history = r#"{"name":{"value":"h"},"archetype_node_id":"at0001",
            "origin":{"value":"2026-08-01T09:00:00Z"}}"#;
        let observation: Entry = serde_json::from_str(&entry_json(
            "OBSERVATION",
            &format!(
                r#","data":{history},"state":{history},
                    "provider":{{"_type":"PARTY_IDENTIFIED"}}"#
            ),
        ))
        .unwrap();
        let report = observation.validate();
        let paths: Vec<_> = report
            .violations()
            .iter()
            .map(|v| v.path.as_str())
            .collect();
        // Each nested history was visited, not skipped, and the provider with
        // no name, identifier, or reference was refused.
        assert!(paths.iter().any(|p| p.starts_with("/data")), "{paths:?}");
        assert!(paths.iter().any(|p| p.starts_with("/state")), "{paths:?}");
        assert!(
            report
                .violations()
                .iter()
                .any(|v| v.invariant == "Basic_validity" && v.path.ends_with("/provider")),
            "{paths:?}"
        );
    }

    #[test]
    fn blank_archetype_details_are_reported() {
        let blank = edited(&composition(), |j| {
            j["archetype_details"]["rm_version"] = "".into();
        });
        assert!(broken(&blank).contains(&"Rm_version_valid"));
    }

    #[test]
    fn instruction_and_action_entries_report_their_own_invariants() {
        let instruction: Entry = serde_json::from_str(&entry_json(
            "INSTRUCTION",
            r#","narrative":{"value":""},"activities":[]"#,
        ))
        .unwrap();
        let names = broken(&instruction);
        assert!(names.contains(&"Activities_valid"), "{names:?}");
        assert!(names.contains(&"Narrative_valid"), "{names:?}");
    }

    /// The names of the invariants a value breaks, in report order.
    fn broken<T: Validate>(value: &T) -> Vec<&'static str> {
        value
            .validate()
            .violations()
            .iter()
            .map(|v| v.invariant)
            .collect()
    }

    /// Serialises `value`, lets `edit` break it as JSON, and reads it back:
    /// the path a document takes when it arrives over the wire rather than
    /// through a constructor.
    fn edited<T: serde::Serialize + serde::de::DeserializeOwned>(
        value: &T,
        edit: impl FnOnce(&mut serde_json::Value),
    ) -> T {
        let mut json = serde_json::to_value(value).unwrap();
        edit(&mut json);
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn an_event_context_that_contradicts_itself_is_reported_by_name() {
        use crate::rm::ehr::EventContext;
        let context = EventContext::new(
            DvDateTime::new("2026-08-01T09:00:00Z").unwrap(),
            terminology::setting::PRIMARY_MEDICAL_CARE,
        )
        .unwrap()
        .with_end_time(DvDateTime::new("2026-08-01T09:45:00Z").unwrap())
        .unwrap();
        assert!(broken(&context).is_empty());

        let reversed = edited(&context, |j| {
            j["end_time"] = serde_json::json!({"value": "2026-08-01T08:00:00Z"});
        });
        assert_eq!(broken(&reversed), ["End_time_valid"]);

        let unplaced = edited(&context, |j| j["location"] = "".into());
        assert_eq!(broken(&unplaced), ["location_valid"]);

        let foreign = edited(&context, |j| {
            j["setting"]["defining_code"]["code_string"] = "999999".into();
        });
        assert!(broken(&foreign).contains(&"Setting_valid"));
    }

    /// A value serialised, edited as JSON, and read back keeps whatever the
    /// edit broke: the only way past the constructors, and so the only way
    /// to reach these arms.
    #[test]
    fn json_edits_that_break_invariants_are_reported_by_name() {
        let mut v = serde_json::to_value(composition()).unwrap();
        v["category"]["defining_code"]["code_string"] = "999".into();
        let broken: Composition = serde_json::from_value(v).unwrap();
        assert!(
            broken
                .validate()
                .violations()
                .iter()
                .any(|x| x.invariant == "Category_validity")
        );

        let element: Element = serde_json::from_str(
            r#"{"name":{"value":"x"},"archetype_node_id":"at0001",
                "value":{"_type":"DV_COUNT","magnitude":1},
                "null_reason":{"value":"why"}}"#,
        )
        .unwrap();
        assert!(
            element
                .validate()
                .violations()
                .iter()
                .any(|x| x.invariant == "Inv_null_reason_valid")
        );
    }

    /// Constructors refuse these, so only `Deserialize` can produce them;
    /// `validate()` is then the only thing standing between the value and
    /// the store (`lib:A-23`).
    #[test]
    fn deserialized_structures_that_constructors_refuse_are_reported() {
        let cluster: Cluster = serde_json::from_str(
            r#"{"name":{"value":"c"},"archetype_node_id":"at0001","items":[]}"#,
        )
        .unwrap();
        assert_eq!(
            cluster.validate().violations()[0].invariant,
            "Items_non_empty"
        );

        let history: crate::rm::data_structures::History = serde_json::from_str(
            r#"{"name":{"value":"h"},"archetype_node_id":"at0001",
                "origin":{"value":"2024-01-01T00:00:00Z"}}"#,
        )
        .unwrap();
        assert!(
            history
                .validate()
                .violations()
                .iter()
                .any(|v| v.invariant == "Events_valid")
        );
    }

    fn attrs(name: &str, node: &str) -> LocatableAttrs {
        LocatableAttrs::named(name, node).unwrap()
    }

    fn structure() -> ItemStructure {
        ItemSingle::new(
            attrs("d", "at0001"),
            Element::new(attrs("v", "at0002"), DataValue::Count(DvCount::new(1))),
        )
        .into()
    }

    fn entry_attrs() -> EntryAttrs {
        EntryAttrs::about_subject(
            CodePhrase::new("ISO_639-1", "en").unwrap(),
            CodePhrase::new("IANA_character-sets", "UTF-8").unwrap(),
        )
    }

    fn composition() -> Composition {
        Composition::new(
            attrs("Encounter", "openEHR-EHR-COMPOSITION.encounter.v1").with_archetype_details(
                Archetyped::new("openEHR-EHR-COMPOSITION.encounter.v1", "1.1.0").unwrap(),
            ),
            terminology::composition_category::EVENT,
            PartyIdentified::named("Dr A Nurse").unwrap().into(),
            CodePhrase::new("ISO_639-1", "en").unwrap(),
            CodePhrase::new("ISO_3166-1", "GB").unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn a_well_formed_composition_has_no_violations() {
        let c = composition().with_content(
            Evaluation::new(
                attrs("Problem", "openEHR-EHR-EVALUATION.problem.v1").with_archetype_details(
                    Archetyped::new("openEHR-EHR-EVALUATION.problem.v1", "1.1.0").unwrap(),
                ),
                entry_attrs(),
                structure(),
            )
            .into(),
        );
        let report = c.validate();
        assert!(report.is_empty(), "{report}");
    }

    #[test]
    fn deserialization_bypasses_constructors_and_validation_catches_it() {
        // The mutation check for this whole module: if `visit` stopped
        // checking the null invariant, this element would validate clean.
        let json = r#"{
          "name": {"value": "Systolic"},
          "archetype_node_id": "at0004",
          "value": {"_type": "DV_COUNT", "magnitude": 1},
          "null_flavour": {"value": "unknown", "defining_code":
            {"terminology_id": {"value": "openehr"}, "code_string": "253"}}
        }"#;
        let element: Element = serde_json::from_str(json).unwrap();
        let report = element.validate();
        assert_eq!(report.len(), 1);
        assert_eq!(
            report.violations()[0].invariant,
            "Inv_null_flavour_indicated"
        );
    }

    #[test]
    fn an_element_with_nothing_at_all_is_also_a_violation() {
        let json = r#"{"name": {"value": "Systolic"}, "archetype_node_id": "at0004"}"#;
        let element: Element = serde_json::from_str(json).unwrap();
        assert_eq!(element.validate().len(), 1);
    }

    #[test]
    fn an_archetype_id_on_the_wrong_class_is_reported() {
        let wrong = Evaluation::new(
            attrs("Problem", "openEHR-EHR-OBSERVATION.blood_pressure.v2").with_archetype_details(
                Archetyped::new("openEHR-EHR-OBSERVATION.blood_pressure.v2", "1.1.0").unwrap(),
            ),
            entry_attrs(),
            structure(),
        );
        let report = Entry::from(wrong).validate();
        assert_eq!(report.len(), 1);
        assert_eq!(
            report.violations()[0].invariant,
            "Archetype_id_rm_entity_matches"
        );
    }

    #[test]
    fn a_coded_text_that_contradicts_its_own_code_is_reported() {
        let json = r#"{
          "name": {"value": "Category"},
          "archetype_node_id": "at0001",
          "value": {"_type": "DV_CODED_TEXT", "value": "deletion",
            "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": "249"}}
        }"#;
        let element: Element = serde_json::from_str(json).unwrap();
        let report = element.validate();
        assert_eq!(report.len(), 1);
        assert_eq!(report.violations()[0].invariant, "Value_is_rubric");
        // The path locates the offending node without repeating its content.
        assert_eq!(report.violations()[0].path, "/value");
    }

    #[test]
    fn a_composition_checks_rubrics_only_in_the_language_the_table_carries() {
        let composition = |language: &str, coded_language: Option<&str>| {
            let coded_language = coded_language.map_or_else(String::new, |code| {
                format!(
                    r#", "language":{{"terminology_id":{{"value":"ISO_639-1"}},"code_string":"{code}"}}"#
                )
            });
            serde_json::from_str::<Composition>(&format!(
                r#"{{
                  "_type":"COMPOSITION",
                  "name":{{"value":"Encounter"}},
                  "archetype_node_id":"openEHR-EHR-COMPOSITION.encounter.v1",
                  "archetype_details":{{"archetype_id":{{"value":"openEHR-EHR-COMPOSITION.encounter.v1"}},"rm_version":"1.1.0"}},
                  "language":{{"terminology_id":{{"value":"ISO_639-1"}},"code_string":"{language}"}},
                  "territory":{{"terminology_id":{{"value":"ISO_3166-1"}},"code_string":"ES"}},
                  "category":{{"value":"evento","defining_code":{{"terminology_id":{{"value":"openehr"}},"code_string":"433"}}{coded_language}}},
                  "composer":{{"_type":"PARTY_IDENTIFIED","name":"Dra Ejemplo"}}
                }}"#
            ))
            .expect("fixture")
        };
        let rubric_violations = |language, coded_language| {
            composition(language, coded_language)
                .validate()
                .violations()
                .iter()
                .filter(|violation| violation.invariant == "Value_is_rubric")
                .count()
        };

        assert_eq!(
            rubric_violations("es", None),
            0,
            "Spanish must be unchecked"
        );
        assert_eq!(
            rubric_violations("zz", None),
            0,
            "unknown must be unchecked"
        );
        assert_eq!(
            rubric_violations("en", None),
            1,
            "English must still be checked"
        );
        assert_eq!(
            rubric_violations("en", Some("es")),
            0,
            "the coded text's own Spanish declaration must override its composition"
        );
    }

    #[test]
    fn violation_paths_locate_the_node_and_never_the_value() {
        let marker = "ZZ-DISTINCTIVE-9999";
        let bad_element: Element = serde_json::from_str(&format!(
            r#"{{"name": {{"value": "{marker}"}}, "archetype_node_id": "at0004"}}"#
        ))
        .unwrap();
        let structure: ItemStructure = ItemSingle::new(attrs("d", "at0001"), bad_element).into();
        let report = structure.validate();
        assert_eq!(report.violations()[0].path, "/item");
        assert!(!report.to_string().contains(marker), "{report}");
    }

    #[test]
    fn an_event_before_its_history_origin_is_reported() {
        let event = PointEvent::new(
            attrs("early", "at0006"),
            DvDateTime::new("2026-07-31T08:00:00Z").unwrap(),
            structure(),
        );
        let history = History::new(
            attrs("Event Series", "at0001"),
            DvDateTime::new("2026-07-31T09:00:00Z").unwrap(),
            vec![event.into()],
            None,
        )
        .unwrap();
        let observation = Observation::new(
            attrs("Obs", "openEHR-EHR-OBSERVATION.blood_pressure.v2").with_archetype_details(
                Archetyped::new("openEHR-EHR-OBSERVATION.blood_pressure.v2", "1.1.0").unwrap(),
            ),
            entry_attrs(),
            history,
        );
        let report = Entry::from(observation).validate();
        assert_eq!(report.len(), 1);
        assert_eq!(report.violations()[0].invariant, "Time_after_origin");
        assert_eq!(report.violations()[0].path, "/data/events[0]");
    }

    #[test]
    fn every_violation_is_reported_not_just_the_first() {
        let json = r#"{
          "name": {"value": ""},
          "archetype_node_id": "",
          "value": {"_type": "DV_QUANTITY", "magnitude": 1.0, "units": "", "precision": -3}
        }"#;
        let element: Element = serde_json::from_str(json).unwrap();
        let report = element.validate();
        // empty node id, empty name, empty units, negative precision.
        assert_eq!(report.len(), 4, "{report}");
    }

    #[test]
    fn a_normal_flag_beside_an_abnormal_number_is_reported() {
        // `DV_ORDERED.Normal_range_and_status_consistency`. This is the
        // real-world shape of the defect: a result arrives from one system and
        // its abnormal flag from another, and the clinician sees "N" next to a
        // potassium of 9.9.
        let range = Interval::closed(
            DataValue::Quantity(DvQuantity::new(3.5, "mmol/l").unwrap()),
            DataValue::Quantity(DvQuantity::new(5.5, "mmol/l").unwrap()),
        )
        .unwrap();
        let lying = DvQuantity::new(9.9, "mmol/l")
            .unwrap()
            .with_normal_range(range.clone())
            .with_normal_status(CodePhrase::openehr(terminology::normal_status::NORMAL).unwrap());
        let report = Element::new(attrs("K", "at0004"), DataValue::Quantity(lying)).validate();
        assert_eq!(report.len(), 1, "{report}");
        assert_eq!(
            report.violations()[0].invariant,
            "Normal_range_and_status_consistency"
        );

        // The same value flagged `HHH` is consistent, and so is an in-range
        // value flagged `N`.
        let truthful = DvQuantity::new(9.9, "mmol/l")
            .unwrap()
            .with_normal_range(range.clone())
            .with_normal_status(
                CodePhrase::openehr(terminology::normal_status::VERY_HIGH).unwrap(),
            );
        assert!(
            Element::new(attrs("K", "at0004"), DataValue::Quantity(truthful))
                .validate()
                .is_empty()
        );
        let in_range = DvQuantity::new(4.2, "mmol/l")
            .unwrap()
            .with_normal_range(range)
            .with_normal_status(CodePhrase::openehr(terminology::normal_status::NORMAL).unwrap());
        assert!(
            Element::new(attrs("K", "at0004"), DataValue::Quantity(in_range))
                .validate()
                .is_empty()
        );
    }

    #[test]
    fn a_normal_status_outside_the_code_set_is_reported() {
        // `DV_ORDERED.Normal_status_validity`. A renderer shows this letter
        // verbatim beside a result, so an invented one reaches a clinician.
        let odd = DvQuantity::new(4.2, "mmol/l")
            .unwrap()
            .with_normal_status(CodePhrase::openehr("VERY-HIGH-INDEED").unwrap());
        let report = Element::new(attrs("K", "at0004"), DataValue::Quantity(odd)).validate();
        assert_eq!(report.len(), 1, "{report}");
        assert_eq!(report.violations()[0].invariant, "Normal_status_validity");
    }

    #[test]
    fn the_unlimited_precision_sentinel_validates() {
        // The mutation check for the A-01 fix: a validator requiring
        // `precision >= 0` reports a violation here, and the data is
        // conformant.
        let unlimited = DvQuantity::new(1.5, "mg")
            .unwrap()
            .with_precision(-1)
            .unwrap();
        assert!(
            Element::new(attrs("q", "at0004"), DataValue::Quantity(unlimited))
                .validate()
                .is_empty()
        );
    }

    #[test]
    fn a_valid_quantity_with_a_normal_range_still_validates() {
        let q = DvQuantity::new(4.2, "mmol/l").unwrap();
        let element = Element::new(attrs("Glucose", "at0004"), DataValue::Quantity(q));
        assert!(element.validate().is_empty());
        let _ = DvText::new("unused");
    }

    #[test]
    fn an_ehr_reference_pointing_at_the_wrong_kind_of_thing_is_a_violation() {
        use crate::base::{HierObjectId, ObjectId, ObjectRef};
        use crate::rm::data_types::DvDateTime;
        use crate::rm::ehr::Ehr;

        let uid = HierObjectId::from_uid_str("87284370-2D4B-4E3D-A3F3-F303D2F4F34B").unwrap();
        let reference =
            |ty: &str| ObjectRef::new("local", ty, ObjectId::HierObjectId(uid.clone())).unwrap();
        let ehr = || {
            Ehr::new(
                HierObjectId::from_uid_str("11111111-2222-3333-4444-555555555555").unwrap(),
                uid.clone(),
                reference("VERSIONED_EHR_STATUS"),
                reference("VERSIONED_EHR_ACCESS"),
                DvDateTime::new("2026-08-01T09:00:00Z").unwrap(),
            )
            .unwrap()
        };

        assert!(ehr().validate().is_empty());

        // Every one of these is an OBJECT_REF, so nothing but the type name can
        // tell them apart. The builders are infallible, which is why the
        // constructor could never have caught them.
        let cases = [
            (
                ehr().with_composition(reference("CONTRIBUTION")),
                "Compositions_valid",
            ),
            (
                ehr().with_contribution(reference("VERSIONED_COMPOSITION")),
                "Contributions_valid",
            ),
            // `with_folders` sets `directory` to the first folder, so one bad
            // folder reference trips both rules — which is the model's own
            // doing (`Directory_in_folders`) and worth seeing.
            (
                ehr()
                    .with_folders(vec![reference("VERSIONED_COMPOSITION")])
                    .unwrap(),
                "Folders_valid",
            ),
            (
                ehr()
                    .with_folders(vec![reference("VERSIONED_COMPOSITION")])
                    .unwrap(),
                "Directory_valid",
            ),
        ];
        for (subject, invariant) in cases {
            let report = subject.validate();
            assert!(
                report.violations().iter().any(|v| v.invariant == invariant),
                "{invariant} not reported: {report:?}"
            );
        }
    }

    #[test]
    fn an_ehr_that_never_went_through_the_constructor_is_still_checked() {
        use crate::rm::ehr::Ehr;

        // `A-21` made `Ehr::new` refuse these two. Deserialization does not call
        // it, so until `Validate for Ehr` existed an EHR read from JSON was
        // checked by nothing at all — the same hole as `A-23`, one class along.
        let json = r#"{
          "system_id": {"_type":"HIER_OBJECT_ID","value":"11111111-2222-3333-4444-555555555555"},
          "ehr_id": {"_type":"HIER_OBJECT_ID","value":"87284370-2D4B-4E3D-A3F3-F303D2F4F34B"},
          "ehr_status": {"_type":"OBJECT_REF","namespace":"local","type":"EHR",
            "id":{"_type":"HIER_OBJECT_ID","value":"87284370-2D4B-4E3D-A3F3-F303D2F4F34B"}},
          "ehr_access": {"_type":"OBJECT_REF","namespace":"local","type":"EHR",
            "id":{"_type":"HIER_OBJECT_ID","value":"87284370-2D4B-4E3D-A3F3-F303D2F4F34B"}},
          "time_created": {"_type":"DV_DATE_TIME","value":"2026-08-01T09:00:00Z"}
        }"#;
        let ehr: Ehr = serde_json::from_str(json).expect("deserialization is lenient (J9.9)");
        let report = ehr.validate();
        assert!(
            report
                .violations()
                .iter()
                .any(|v| v.invariant == "Ehr_status_valid"),
            "{report:?}"
        );
        assert!(
            report
                .violations()
                .iter()
                .any(|v| v.invariant == "Ehr_access_valid"),
            "{report:?}"
        );
    }

    #[test]
    fn an_interval_reports_openehrs_own_name_for_its_bounds_rule() {
        use crate::base::Interval;

        // `lib:A-24`: enforced all along, reported as `INTERVAL` with prose, so
        // a reader could not find the rule in any class definition (`L10.4`).
        let err = Interval::closed(10i64, 1i64).unwrap_err().to_string();
        assert!(err.contains("DV_INTERVAL"), "{err}");
        assert!(err.contains("Limits_consistent"), "{err}");
    }

    #[test]
    fn a_term_mapping_purpose_outside_openehrs_group_is_a_violation() {
        use crate::rm::common::LocatableAttrs;
        use crate::rm::data_structures::Element;
        use crate::rm::data_types::{
            CodePhrase, DataValue, DvCodedText, DvText, MappingMatch, TermMapping,
        };

        let mapped = |purpose_code: &str| {
            let mapping = TermMapping::new(
                CodePhrase::new("SNOMED-CT", "73211009").unwrap(),
                MappingMatch::Equivalent,
            )
            .with_purpose(
                DvCodedText::new("purpose", CodePhrase::new("openehr", purpose_code).unwrap())
                    .unwrap(),
            );
            // Carried on the node's *name*, which is where `check_locatable`
            // reaches a text.
            let name = DvText::new("Diabetes").unwrap().with_mapping(mapping);
            Element::new(
                LocatableAttrs::new(name.into(), "at0004").unwrap(),
                DataValue::Text(DvText::new("present").unwrap()),
            )
        };

        // `669` is `public health` — a real member of the group that has
        // shipped all along while nothing consulted it (`A-24`).
        let ok = mapped("669");
        assert!(ok.validate().is_empty(), "{:?}", ok.validate());

        let bad = mapped("9999");
        let report = bad.validate();
        assert!(
            report
                .violations()
                .iter()
                .any(|v| v.invariant == "Purpose_valid"),
            "{report:?}"
        );
    }

    #[test]
    fn a_versioned_object_uid_may_not_carry_an_extension() {
        use crate::base::{HierObjectId, ObjectId, ObjectRef};
        use crate::rm::common::VersionedObject;
        use crate::rm::data_types::DvDateTime;

        let owner = ObjectRef::new(
            "local",
            "EHR",
            ObjectId::HierObjectId(
                HierObjectId::from_uid_str("87284370-2D4B-4E3D-A3F3-F303D2F4F34B").unwrap(),
            ),
        )
        .unwrap();
        let at = DvDateTime::new("2026-08-01T09:00:00Z").unwrap();

        // `Composition` rather than `String`: the impl requires `T: Validate`,
        // because a container that checked its own uid and not its versions
        // would be a walk that stops at the interesting part.
        let plain: VersionedObject<crate::rm::ehr::Composition> = VersionedObject::new(
            HierObjectId::from_uid_str("87284370-2D4B-4E3D-A3F3-F303D2F4F34B").unwrap(),
            owner.clone(),
            at.clone(),
        );
        assert!(plain.validate().is_empty());

        // The extension distinguishes two objects sharing a root, and a version
        // container's identity is the root.
        let extended: VersionedObject<crate::rm::ehr::Composition> = VersionedObject::new(
            "87284370-2D4B-4E3D-A3F3-F303D2F4F34B::narrower"
                .parse()
                .unwrap(),
            owner,
            at,
        );
        let report = extended.validate();
        assert!(
            report
                .violations()
                .iter()
                .any(|v| v.invariant == "Uid_validity"),
            "{report:?}"
        );
    }

    #[test]
    fn an_entry_that_is_not_an_archetype_root_is_reported() {
        // openEHR states `ENTRY.Is_archetype_root` as a bare assertion: an
        // ENTRY *is* the root of an entry archetype. Enforcing it found seven
        // fixtures that were not, including the README's example of "a
        // composition another implementation wrote" — the `A-21` shape again.
        let entry = Entry::from(Evaluation::new(
            attrs("Problem", "at0000"),
            entry_attrs(),
            structure(),
        ));
        let report = entry.validate();
        assert!(
            report
                .violations()
                .iter()
                .any(|v| v.invariant == "Is_archetype_root"),
            "{report:?}"
        );
    }

    #[test]
    fn an_entry_about_the_record_subject_must_name_a_party_self() {
        use crate::rm::common::{PartyRelated, PartySelf};

        let rooted = || {
            attrs("Problem", "openEHR-EHR-EVALUATION.problem.v1").with_archetype_details(
                Archetyped::new("openEHR-EHR-EVALUATION.problem.v1", "1.1.0").unwrap(),
            )
        };
        let about = |subject: crate::rm::common::PartyProxy| {
            Entry::from(Evaluation::new(
                rooted(),
                crate::rm::ehr::EntryAttrs::about(
                    CodePhrase::new("ISO_639-1", "en").unwrap(),
                    CodePhrase::new("IANA_character-sets", "UTF-8").unwrap(),
                    subject,
                ),
                structure(),
            ))
        };

        // A PARTY_SELF subject is the ordinary case and says nothing.
        assert!(
            !about(PartySelf::anonymous().into())
                .validate()
                .violations()
                .iter()
                .any(|v| v.invariant == "Subject_validity")
        );

        // `PARTY_RELATED` with a `self` relationship answers true to
        // `is_subject` and is not a `PARTY_SELF`. openEHR's BMM documents
        // `subject_is_self` as implying the type, so in openEHR the two agree
        // by construction; here they can diverge, and an entry can claim to be
        // about the patient while naming a related party.
        let related = PartyRelated::new(
            PartyIdentified::named("The patient").unwrap(),
            crate::terminology::subject_relationship::SELF,
        )
        .unwrap();
        let report = about(related.into()).validate();
        assert!(
            report
                .violations()
                .iter()
                .any(|v| v.invariant == "Subject_validity"),
            "{report:?}"
        );
    }

    #[test]
    fn a_reference_range_endpoint_may_not_carry_reference_ranges_of_its_own() {
        use crate::base::Interval;
        use crate::rm::data_types::{DataValue, DvQuantity, ReferenceRange};

        // The model is genuinely this cyclic: a quantity's reference range is
        // expressed as quantities, each of which can carry reference ranges.
        // Without `Range_is_simple` a range nests to any depth, and a renderer
        // showing "normal: 4.0–6.0" either recurses forever or shows only the
        // outermost layer.
        let plain = |v: f64| DvQuantity::new(v, "mmol/l").unwrap();
        let nested = plain(4.0).with_other_reference_range(ReferenceRange::new(
            DvText::new("inner").unwrap(),
            Interval::closed(
                DataValue::Quantity(plain(1.0)),
                DataValue::Quantity(plain(2.0)),
            )
            .unwrap(),
        ));

        let subject = plain(5.0).with_other_reference_range(ReferenceRange::new(
            DvText::new("normal").unwrap(),
            Interval::closed(DataValue::Quantity(nested), DataValue::Quantity(plain(6.0))).unwrap(),
        ));
        let report = DataValue::Quantity(subject).validate();
        assert!(
            report
                .violations()
                .iter()
                .any(|v| v.invariant == "Range_is_simple"),
            "{report:?}"
        );

        // A simple range says nothing.
        let ok = plain(5.0).with_other_reference_range(ReferenceRange::new(
            DvText::new("normal").unwrap(),
            Interval::closed(
                DataValue::Quantity(plain(4.0)),
                DataValue::Quantity(plain(6.0)),
            )
            .unwrap(),
        ));
        assert!(
            !DataValue::Quantity(ok)
                .validate()
                .violations()
                .iter()
                .any(|v| v.invariant == "Range_is_simple")
        );
    }

    #[test]
    fn range_is_simple_names_every_ordered_kind_an_endpoint_can_be() {
        // The quantity case above alone left the other four arms of the
        // endpoint match deletable without a test failing: `cargo mutants`
        // found all four surviving (`lib:A-86`'s note, 2026-11-26).
        use crate::base::Interval;
        use crate::rm::data_types::{
            DataValue, DvOrdinal, DvProportion, DvScale, ProportionKind, ReferenceRange,
        };

        let code = |c: &str| DvCodedText::new(c, CodePhrase::new("local", c).unwrap()).unwrap();
        // For each kind: (a plain value, the same kind nested, a subject).
        let nested_range = |lo: DataValue, hi: DataValue| Interval::closed(lo, hi).unwrap();
        let cases: Vec<(&str, DataValue, DataValue)> = vec![
            (
                "count",
                DataValue::Count(DvCount::new(1).with_normal_range(nested_range(
                    DataValue::Count(DvCount::new(0)),
                    DataValue::Count(DvCount::new(2)),
                ))),
                DataValue::Count(DvCount::new(9)),
            ),
            (
                "ordinal",
                DataValue::Ordinal(
                    DvOrdinal::new(1, code("at1")).with_normal_range(nested_range(
                        DataValue::Ordinal(DvOrdinal::new(0, code("at0"))),
                        DataValue::Ordinal(DvOrdinal::new(2, code("at2"))),
                    )),
                ),
                DataValue::Ordinal(DvOrdinal::new(9, code("at9"))),
            ),
            (
                "scale",
                DataValue::Scale(DvScale::new(1.0, code("at1")).unwrap().with_normal_range(
                    nested_range(
                        DataValue::Scale(DvScale::new(0.0, code("at0")).unwrap()),
                        DataValue::Scale(DvScale::new(2.0, code("at2")).unwrap()),
                    ),
                )),
                DataValue::Scale(DvScale::new(9.0, code("at9")).unwrap()),
            ),
            (
                "proportion",
                DataValue::Proportion(
                    DvProportion::new(1.0, 10.0, ProportionKind::Ratio)
                        .unwrap()
                        .with_normal_range(nested_range(
                            DataValue::Proportion(
                                DvProportion::new(0.0, 10.0, ProportionKind::Ratio).unwrap(),
                            ),
                            DataValue::Proportion(
                                DvProportion::new(2.0, 10.0, ProportionKind::Ratio).unwrap(),
                            ),
                        )),
                ),
                DataValue::Proportion(DvProportion::new(9.0, 10.0, ProportionKind::Ratio).unwrap()),
            ),
        ];
        for (kind, nested, high) in cases {
            let range = ReferenceRange::new(
                DvText::new("normal").unwrap(),
                Interval::closed(nested, high).unwrap(),
            );
            let report =
                DataValue::Count(DvCount::new(5).with_other_reference_range(range)).validate();
            assert!(
                report
                    .violations()
                    .iter()
                    .any(|v| v.invariant == "Range_is_simple"),
                "{kind}: a nested endpoint must be reported: {report:?}"
            );
        }
    }

    /// The version envelope, checked here rather than only from the crates
    /// that call it.
    ///
    /// `A-23` added this impl and its tests live in `openehr-axa` and
    /// `openehr-sqlite`. `cargo mutants` runs the tests of the crate it
    /// mutates, so replacing the whole `visit` body with `()` left `openehr`
    /// green — the fix for a High finding, removable without this crate
    /// noticing (`lib:A-09`).
    #[test]
    fn a_version_envelope_is_checked_on_data_that_arrived_as_json() {
        // Deserialization never calls a constructor, which is the whole of
        // `A-23`. Each of these is well-formed JSON and an impossible version.
        let base_with_audit = |lifecycle: &str, extra: &str, system_id: &str, change_type: &str| {
            format!(
                r#"{{
                  "_type": "ORIGINAL_VERSION",
                  "uid": {{"_type":"OBJECT_VERSION_ID","value":"87284370-2D4B-4E3D-A3F3-F303D2F4F34B::s::1"}},
                  "lifecycle_state": {{"_type":"DV_CODED_TEXT","value":"x",
                    "defining_code":{{"_type":"CODE_PHRASE","terminology_id":{{"value":"openehr"}},"code_string":"{lifecycle}"}}}},
                  "commit_audit": {{"_type":"AUDIT_DETAILS","system_id":"{system_id}",
                    "time_committed":{{"_type":"DV_DATE_TIME","value":"2026-08-01T09:00:00Z"}},
                    "change_type":{{"_type":"DV_CODED_TEXT","value":"creation",
                      "defining_code":{{"_type":"CODE_PHRASE","terminology_id":{{"value":"openehr"}},"code_string":"{change_type}"}}}},
                    "committer":{{"_type":"PARTY_IDENTIFIED","name":"N"}}}},
                  "contribution": {{"_type":"OBJECT_REF","namespace":"local","type":"EHR",
                    "id":{{"_type":"HIER_OBJECT_ID","value":"87284370-2D4B-4E3D-A3F3-F303D2F4F34B"}}}}
                  {extra}
                }}"#
            )
        };
        let base = |lifecycle: &str, extra: &str| base_with_audit(lifecycle, extra, "s", "249");
        let parse = |json: &str| {
            serde_json::from_str::<crate::rm::common::Version<crate::rm::ehr::Composition>>(json)
                .expect("deserialization is lenient by design (J9.9)")
        };
        let reports = |json: &str| parse(json).validate();

        // `Lifecycle_state_valid`: a code openEHR does not define.
        assert!(
            reports(&base("9999", ""))
                .violations()
                .iter()
                .any(|v| v.invariant == "Lifecycle_state_valid")
        );

        // `Data_valid`: `complete` with no data. 532 is `complete`.
        assert!(
            reports(&base("532", ""))
                .violations()
                .iter()
                .any(|v| v.invariant == "Data_valid")
        );

        // `Preceding_version_uid_validity`: version 1 naming a predecessor.
        let with_predecessor = base(
            "532",
            r#", "preceding_version_uid": {"_type":"OBJECT_VERSION_ID","value":"87284370-2D4B-4E3D-A3F3-F303D2F4F34B::s::9"}"#,
        );
        assert!(
            reports(&with_predecessor)
                .violations()
                .iter()
                .any(|v| v.invariant == "Preceding_version_uid_validity")
        );

        // `validate_ok` must actually return `Err`, which nothing asserted —
        // it could have returned `Ok(())` unconditionally.
        assert!(parse(&base("9999", "")).validate_ok().is_err());

        // And a deleted version with no data is the one legal absence. 523 is
        // `deleted`; this is the case `Data_valid` exists to permit, so it must
        // not be reported.
        let deleted = parse(&base("523", ""));
        assert!(
            !deleted
                .validate()
                .violations()
                .iter()
                .any(|v| v.invariant == "Data_valid"),
            "a deleted version may carry no data"
        );

        // `commit_audit`'s own invariants, added alongside `ISM_TRANSITION.
        // Transition_valid` and `INTERVAL_EVENT.Math_function_validity` — three
        // more instances of `A-23`'s shape found by re-reading the canonical
        // spec's invariants against what `Validate` actually walks, not by a
        // fuzzer or a bug report. `AuditDetails::new` checks both at
        // construction; nothing had re-checked either on data that arrived as
        // JSON before `check_audit_details` existed.
        assert!(
            reports(&base_with_audit("523", "", "", "249"))
                .violations()
                .iter()
                .any(|v| v.invariant == "System_id_valid"),
            "an empty commit_audit.system_id must be reported"
        );
        assert!(
            reports(&base_with_audit("523", "", "s", "9999"))
                .violations()
                .iter()
                .any(|v| v.invariant == "Change_type_valid"),
            "a change_type outside audit_change_type must be reported"
        );
    }

    /// `EHR_ACCESS` and `PARTY` archetype-root checks.
    ///
    /// Both impls were added in the same sitting as this comment **with no
    /// test at all** — the whole of each `visit` could be replaced with `()`
    /// and nothing failed. Mutation testing found it; reading the diff had
    /// not, including by the person who wrote it.
    #[test]
    fn an_ehr_access_and_a_party_must_be_archetype_roots() {
        use crate::rm::demographic::{Party, PartyAttrs, PartyIdentity, Person};
        use crate::security::access::EhrAccess;

        let rooted = |archetype: &str| {
            attrs("subject", archetype)
                .with_archetype_details(Archetyped::new(archetype, "1.1.0").expect("literal"))
        };

        let bare = EhrAccess::new(attrs("access", "at0000"));
        assert!(
            bare.validate()
                .violations()
                .iter()
                .any(|v| v.invariant == "Is_archetype_root" && v.class == "EHR_ACCESS")
        );
        assert!(
            EhrAccess::new(rooted("openEHR-EHR-EHR_ACCESS.generic.v1"))
                .validate()
                .is_empty()
        );

        let identity = PartyIdentity::new(
            attrs("legal name", "at0001"),
            crate::rm::data_structures::ItemStructure::Single(
                crate::rm::data_structures::ItemSingle::new(
                    attrs("name", "at0002"),
                    Element::new(
                        attrs("full name", "at0003"),
                        DataValue::Text(DvText::new("A Patient").expect("literal")),
                    ),
                ),
            ),
        );
        // A `PARTY` must carry a uid (`PARTY.Uid_mandatory`), which is a
        // separate rule from being an archetype root and is already enforced
        // in the constructor.
        let person = |locatable: crate::rm::common::LocatableAttrs| {
            let with_uid = locatable.with_uid(crate::base::UidBasedId::HierObjectId(
                crate::base::HierObjectId::from_uid_str("6BA7B810-9DAD-11D1-80B4-00C04FD430C8")
                    .expect("literal"),
            ));
            Party::Person(Person::new(
                PartyAttrs::new(with_uid, vec![identity.clone()]).expect("literal"),
            ))
        };
        assert!(
            person(attrs("patient", "at0000"))
                .validate()
                .violations()
                .iter()
                .any(|v| v.invariant == "Is_archetype_root" && v.class == "PARTY")
        );
        assert!(
            person(rooted("openEHR-DEMOGRAPHIC-PERSON.person.v1"))
                .validate()
                .is_empty()
        );
    }

    /// Every kind of `PARTY` is held to `Is_archetype_root`, reported against
    /// `PARTY` and not against the subtype in hand.
    ///
    /// Re-tagging a person's JSON is how the other kinds are reached: they
    /// share the party fields, and a `ROLE` adds only a performer.
    #[test]
    fn every_kind_of_party_must_be_an_archetype_root() {
        use crate::rm::demographic::{Party, PartyAttrs, PartyIdentity, Person};

        let identity = PartyIdentity::new(
            attrs("legal name", "at0001"),
            crate::rm::data_structures::ItemStructure::Single(
                crate::rm::data_structures::ItemSingle::new(
                    attrs("name", "at0002"),
                    Element::new(
                        attrs("full name", "at0003"),
                        DataValue::Text(DvText::new("A Patient").expect("literal")),
                    ),
                ),
            ),
        );
        let locatable = attrs("subject", "at0000").with_uid(crate::base::UidBasedId::HierObjectId(
            crate::base::HierObjectId::from_uid_str("6BA7B810-9DAD-11D1-80B4-00C04FD430C8")
                .expect("literal"),
        ));
        let person = Party::Person(Person::new(
            PartyAttrs::new(locatable, vec![identity]).expect("literal"),
        ));
        for class in ["ORGANISATION", "GROUP", "AGENT", "ROLE"] {
            let party: Party = edited(&person, |json| {
                json["_type"] = class.into();
                if class == "ROLE" {
                    json["performer"] = serde_json::json!({
                        "namespace": "demographic",
                        "type": "PERSON",
                        "id": {"_type": "HIER_OBJECT_ID", "value": "11111111-2222-3333-4444-555555555555"}
                    });
                }
            });
            assert!(
                party
                    .validate()
                    .violations()
                    .iter()
                    .any(|v| v.invariant == "Is_archetype_root" && v.class == "PARTY"),
                "{class} was not held to Is_archetype_root"
            );
        }
    }

    /// Validation descends through a `SECTION` and through a `HISTORY`'s
    /// events.
    ///
    /// `Section::visit`, `ContentItem::visit` and `Event::visit` could each be
    /// replaced with `()` and nothing failed: every existing test puts its
    /// entry directly in `content` and its element directly in a tree, so the
    /// two nesting paths a real composition uses were never walked
    /// (`lib:A-09`).
    ///
    /// A composition organised into sections is the ordinary case, not an edge
    /// one, and an unreported violation inside a section is a document that
    /// validates and is wrong.
    #[test]
    fn a_violation_nested_in_a_section_or_an_event_is_still_reported() {
        use crate::rm::data_structures::{History, PointEvent};
        use crate::rm::ehr::{ContentItem, Evaluation, Observation, Section};

        // An element whose name is empty — `DV_TEXT.Valid_value`, the same
        // violation the flat tests use, so only the *path* to it is new.
        // Violations that a *constructor* permits, since the point is the path
        // the walk takes and not the rule. An `ITEM_TABLE` whose rows have
        // different widths breaks `Rows_regular`, and it is checked by
        // validation rather than refused at construction.
        let irregular = || -> crate::rm::data_structures::ItemStructure {
            let cell = |node: &str| {
                Element::new(attrs("cell", node), DataValue::Count(DvCount::new(1))).into()
            };
            crate::rm::data_structures::ItemTable::new(
                attrs("table", "at0009"),
                vec![
                    Cluster::new(attrs("row 1", "at0010"), vec![cell("at0011")]).expect("literal"),
                    Cluster::new(
                        attrs("row 2", "at0012"),
                        vec![cell("at0013"), cell("at0014")],
                    )
                    .expect("literal"),
                ],
            )
            .into()
        };
        let entry_root = |archetype: &str| {
            attrs("nested", archetype)
                .with_archetype_details(Archetyped::new(archetype, "1.1.0").expect("literal"))
        };

        // Through a SECTION: composition -> section -> entry -> element.
        let sectioned = composition().with_content(
            Section::new(
                attrs("Findings", "at0002"),
                vec![ContentItem::Entry(
                    Evaluation::new(
                        entry_root("openEHR-EHR-EVALUATION.problem.v1"),
                        entry_attrs(),
                        irregular(),
                    )
                    .into(),
                )],
            )
            .into(),
        );
        let report = sectioned.validate();
        assert!(
            report
                .violations()
                .iter()
                .any(|v| v.path.contains("/items")),
            "nothing inside the section was walked: {report}"
        );

        // Through an EVENT: observation -> history -> event -> element.
        let observed = Observation::new(
            entry_root("openEHR-EHR-OBSERVATION.blood_pressure.v2"),
            entry_attrs(),
            History::new(
                attrs("Event Series", "at0001"),
                DvDateTime::new("2026-07-31T09:00:00Z").expect("literal"),
                vec![
                    PointEvent::new(
                        attrs("any event", "at0006"),
                        DvDateTime::new("2026-07-31T09:15:00Z").expect("literal"),
                        irregular(),
                    )
                    .into(),
                ],
                None,
            )
            .expect("literal"),
        );
        let report = Entry::from(observed).validate();
        assert!(
            report
                .violations()
                .iter()
                .any(|v| v.path.contains("/events")),
            "nothing inside the event was walked: {report}"
        );
    }

    /// Every ordered data value has its `normal_status` checked, not just
    /// `DV_QUANTITY`.
    ///
    /// `check_ordered` is reached through a `match` with one arm per ordered
    /// variant, and deleting the `Count`, `Proportion`, `Ordinal` or `Scale`
    /// arm changed nothing: every existing test used a quantity. A count with
    /// a normal status outside openEHR's code set is a result a renderer shows
    /// verbatim beside a number, and nothing was checking it (`lib:A-09`).
    #[test]
    fn a_bad_normal_status_is_reported_for_every_ordered_type() {
        use crate::rm::data_types::{DvOrdinal, DvProportion, DvScale, ProportionKind};

        // Not in the openEHR normal-statuses code set.
        let bogus = || CodePhrase::new("openehr", "ZZ").expect("literal");
        let symbol = || {
            DvCodedText::new(
                "symbol",
                CodePhrase::new("local", "at0001").expect("literal"),
            )
            .expect("literal")
        };

        let values = [
            DataValue::Count(DvCount::new(1).with_normal_status(bogus())),
            DataValue::Proportion(
                DvProportion::new(1.0, 2.0, ProportionKind::Ratio)
                    .expect("literal")
                    .with_normal_status(bogus()),
            ),
            DataValue::Ordinal(DvOrdinal::new(1, symbol()).with_normal_status(bogus())),
            DataValue::Scale(
                DvScale::new(1.0, symbol())
                    .expect("literal")
                    .with_normal_status(bogus()),
            ),
            DataValue::Quantity(
                DvQuantity::new(1.0, "mm[Hg]")
                    .expect("literal")
                    .with_normal_status(bogus()),
            ),
        ];

        for value in values {
            let kind = value.type_name();
            let report = value.validate();
            assert!(
                report
                    .violations()
                    .iter()
                    .any(|v| v.invariant == "Normal_status_validity"),
                "{kind} did not have its normal_status checked: {report}"
            );
        }
    }

    /// A digest naming an algorithm outside openEHR's integrity-check set is
    /// reported, and one naming SHA-256 is not.
    ///
    /// The check is `Integrity_check_algorithm_validity`: a verifier handed an
    /// algorithm it has never heard of cannot say the data is intact, and a
    /// record that says "checked with ZZ-9" reads as checked. The value is
    /// built through JSON because no constructor accepts an arbitrary
    /// algorithm, which is what a document arriving over HTTP can carry.
    #[test]
    fn an_unknown_integrity_algorithm_is_reported_and_sha256_is_not() {
        use crate::rm::data_types::DvMultimedia;

        let good = DvMultimedia::inline(
            CodePhrase::new("IANA_media-types", "image/png").expect("literal"),
            b"abc".to_vec(),
        )
        .with_sha256_integrity();
        let violations = |m: &DvMultimedia| {
            let mut ctx = Context::default();
            check_multimedia(m, &mut ctx);
            ctx.finish()
        };
        assert!(violations(&good).is_empty(), "SHA-256 was refused");

        let mut json = serde_json::to_value(&good).expect("serialises");
        json["integrity_check_algorithm"]["code_string"] = serde_json::json!("ZZ-9");
        let bad: DvMultimedia = serde_json::from_value(json).expect("reads");
        let report = violations(&bad);
        assert_eq!(report.len(), 1, "{report}");
        assert_eq!(
            report.violations()[0].invariant,
            "Integrity_check_algorithm_validity"
        );

        let mut tampered_json = serde_json::to_value(&good).expect("serialises");
        tampered_json["data"] = serde_json::json!("YWJk");
        let tampered: DvMultimedia = serde_json::from_value(tampered_json).expect("reads");
        let report = violations(&tampered);
        assert!(
            report
                .violations()
                .iter()
                .any(|v| v.invariant == "Integrity_check_matches"),
            "tampered inline bytes were not flagged: {report}"
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn nested_optional_structures_and_version_containers_are_validated() {
        use crate::base::{HierObjectId, ObjectId, ObjectRef, ObjectVersionId};
        use crate::rm::common::{
            AuditDetails, OriginalVersion, Participation, PartySelf, Version, VersionedObject,
        };
        use crate::rm::data_structures::{Element, History, IntervalEvent, ItemStructure};
        use crate::rm::data_types::{DataValue, DvDuration, Text};
        use crate::rm::ehr::{CareEntryAttrs, Composition, ContentItem, EhrStatus, EventContext};

        let invalid_structure = || -> ItemStructure {
            let bad_qty: DvQuantity =
                serde_json::from_str(r#"{"magnitude":1.0,"units":""}"#).expect("qty");
            ItemStructure::Single(ItemSingle::new(
                LocatableAttrs::named("Bad", "at0009").expect("attrs"),
                Element::new(
                    LocatableAttrs::named("Item", "at0010").expect("attrs"),
                    DataValue::Quantity(bad_qty),
                ),
            ))
        };

        let ok_structure = || -> ItemStructure {
            ItemStructure::Single(ItemSingle::new(
                LocatableAttrs::named("Good", "at0003").expect("attrs"),
                Element::new(
                    LocatableAttrs::named("Item", "at0004").expect("attrs"),
                    DataValue::Count(DvCount::new(1)),
                ),
            ))
        };

        let en = CodePhrase::new("ISO_639-1", "en").expect("en");
        let utf8 = CodePhrase::new("IANA_character-sets", "UTF-8").expect("utf8");

        // IntervalEvent.state + Observation.protocol + Entry.other_participations
        let base_interval = IntervalEvent::new(
            LocatableAttrs::named("Interval", "at0002").expect("attrs"),
            DvDateTime::new("2026-08-01T09:05:00Z").expect("time"),
            ok_structure(),
            DvDuration::new("PT5M").expect("width"),
            terminology::event_math_function::MEAN,
        )
        .expect("event");
        let mut interval_json = serde_json::to_value(&base_interval).expect("json");
        interval_json["state"] = serde_json::to_value(invalid_structure()).expect("state json");
        let interval_event: IntervalEvent =
            serde_json::from_value(interval_json).expect("interval with state");

        let history = History::new(
            LocatableAttrs::named("History", "at0001").expect("attrs"),
            DvDateTime::new("2026-08-01T09:00:00Z").expect("origin"),
            vec![Event::Interval(interval_event)],
            None,
        )
        .expect("history");
        let bad_participation = Participation::new(
            Text::plain("assistant").expect("fn"),
            PartyIdentified::new(Some("Dr B".to_owned()), vec![], None)
                .expect("party")
                .into(),
        );
        let entry_attrs = EntryAttrs::about_subject(en.clone(), utf8.clone())
            .with_participation(bad_participation);
        let obs = Observation::new(
            LocatableAttrs::named("Obs", "openEHR-EHR-OBSERVATION.bp.v1")
                .expect("attrs")
                .with_archetype_details(
                    Archetyped::new("openEHR-EHR-OBSERVATION.bp.v1", "1.1.0").expect("arch"),
                ),
            entry_attrs,
            history,
        )
        .with_care_entry(CareEntryAttrs::default().with_protocol(invalid_structure()));
        let entry = Entry::Observation(obs);
        let entry_report = entry.validate();
        assert!(
            entry_report
                .violations()
                .iter()
                .any(|v| v.path.contains("/state") && v.invariant == "Units_valid"),
            "{entry_report}"
        );
        assert!(
            entry_report
                .violations()
                .iter()
                .any(|v| v.path.contains("/protocol") && v.invariant == "Units_valid"),
            "{entry_report}"
        );

        // EventContext.other_context
        let context = EventContext::new(
            DvDateTime::new("2026-08-01T09:00:00Z").expect("start"),
            terminology::setting::OTHER_CARE,
        )
        .expect("ctx")
        .with_other_context(invalid_structure());
        let ctx_report = context.validate();
        assert!(
            ctx_report
                .violations()
                .iter()
                .any(|v| v.path.contains("/other_context") && v.invariant == "Units_valid"),
            "{ctx_report}"
        );

        // EhrStatus.other_details
        let status = EhrStatus::new(
            LocatableAttrs::named("EHR Status", "openEHR-EHR-EHR_STATUS.generic.v1")
                .expect("attrs")
                .with_archetype_details(
                    Archetyped::new("openEHR-EHR-EHR_STATUS.generic.v1", "1.1.0").expect("arch"),
                ),
            PartySelf::anonymous(),
            true,
            true,
        )
        .with_other_details(invalid_structure());
        let status_report = status.validate();
        assert!(
            status_report
                .violations()
                .iter()
                .any(|v| v.path.contains("/other_details") && v.invariant == "Units_valid"),
            "{status_report}"
        );

        // OriginalVersion<Composition>.data + VersionedObject<Composition>.versions
        let comp = Composition::new(
            LocatableAttrs::named("Encounter", "openEHR-EHR-COMPOSITION.encounter.v1")
                .expect("attrs")
                .with_archetype_details(
                    Archetyped::new("openEHR-EHR-COMPOSITION.encounter.v1", "1.1.0").expect("arch"),
                ),
            terminology::composition_category::EVENT,
            PartyIdentified::named("Dr A").expect("dr").into(),
            en,
            CodePhrase::new("ISO_3166-1", "GB").expect("gb"),
        )
        .expect("comp")
        .with_context(context)
        .expect("event comp context")
        .with_content(ContentItem::Entry(entry));

        let container_id: HierObjectId = "87284370-2D4B-4E3D-A3F3-F303D2F4F34B".parse().unwrap();
        let version_uid: ObjectVersionId =
            "87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::1"
                .parse()
                .unwrap();
        let audit = AuditDetails::new(
            "ehr1.example.org",
            DvDateTime::new("2026-08-01T09:00:00Z").expect("time"),
            terminology::audit_change_type::CREATION,
            PartyIdentified::named("Dr A").expect("dr").into(),
        )
        .expect("audit");
        let contribution = ObjectRef::new(
            "local",
            "CONTRIBUTION",
            ObjectId::HierObjectId(container_id.clone()),
        )
        .expect("ref");
        let version: Version<Composition> = OriginalVersion::new(
            version_uid,
            None,
            terminology::version_lifecycle_state::COMPLETE,
            Some(comp),
            audit,
            contribution,
        )
        .expect("version")
        .into();
        let version_report = version.validate();
        assert!(
            version_report
                .violations()
                .iter()
                .any(|v| v.path.starts_with("/data") && v.invariant == "Units_valid"),
            "{version_report}"
        );

        let mut container = VersionedObject::new(
            container_id.clone(),
            ObjectRef::new("local", "EHR", ObjectId::HierObjectId(container_id)).expect("owner"),
            DvDateTime::new("2026-08-01T09:00:00Z").expect("created"),
        );
        container.commit(version).expect("commit");
        let container_report = container.validate();
        assert!(
            container_report
                .violations()
                .iter()
                .any(|v| v.path.starts_with("/versions[0]/data") && v.invariant == "Units_valid"),
            "{container_report}"
        );

        // Valid DV_EHR_URI scheme, half-bounded ReferenceRange (None bound), and valid ISM transition.
        let valid_uri = crate::rm::data_types::DvEhrUri::new("ehr://123/456").unwrap();
        let mut uri_ctx = Context::default();
        check_ehr_uri(&valid_uri, &mut uri_ctx);
        assert!(uri_ctx.finish().is_empty());

        let half_bounded_count =
            DvCount::new(5).with_other_reference_range(crate::rm::data_types::ReferenceRange::new(
                DvText::new("upper only").unwrap(),
                Interval::at_most(DataValue::Count(DvCount::new(10))).unwrap(),
            ));
        assert!(DataValue::Count(half_bounded_count).validate().is_empty());

        let valid_action: Entry = serde_json::from_str(&entry_json(
            "ACTION",
            r#","time":{"value":"2026-08-01T09:00:00Z"},
               "description":{"_type":"ITEM_TREE","name":{"value":"d"},"archetype_node_id":"at0001","items":[]},
               "ism_transition":{
                 "current_state":{"value":"active","defining_code":{"terminology_id":{"value":"openehr"},"code_string":"245"}},
                 "transition":{"value":"initiate","defining_code":{"terminology_id":{"value":"openehr"},"code_string":"535"}}
               }"#,
        ))
        .unwrap();
        assert!(!broken(&valid_action).contains(&"Transition_valid"));

        let action_without_transition: Entry = serde_json::from_str(&entry_json(
            "ACTION",
            r#","time":{"value":"2026-08-01T09:00:00Z"},
               "description":{"_type":"ITEM_TREE","name":{"value":"d"},"archetype_node_id":"at0001","items":[]},
               "ism_transition":{
                 "current_state":{"value":"active","defining_code":{"terminology_id":{"value":"openehr"},"code_string":"245"}}
               }"#,
        ))
        .unwrap();
        assert!(!broken(&action_without_transition).contains(&"Transition_valid"));
    }

    /// `D3.21b`, `A-102`: the accuracy rules reach a value read from a document.
    #[test]
    fn a_document_breaking_an_accuracy_rule_is_reported() {
        let read = |json: &str| serde_json::from_str::<DataValue>(json).unwrap().validate();
        let amounts = [
            r#""_type":"DV_QUANTITY","magnitude":5,"units":"mg""#,
            r#""_type":"DV_COUNT","magnitude":5"#,
            r#""_type":"DV_PROPORTION","numerator":5,"denominator":100,"type":2"#,
            r#""_type":"DV_DURATION","value":"P1D""#,
        ];
        let names = |report: &ValidationReport| -> Vec<(String, String)> {
            report
                .violations()
                .iter()
                .map(|v| (v.invariant.to_string(), v.path.clone()))
                .collect()
        };
        for amount in amounts {
            for (accuracy, invariant) in [
                (
                    r#""accuracy":500,"accuracy_is_percent":true"#,
                    "Accuracy_validity",
                ),
                (
                    r#""accuracy":0,"accuracy_is_percent":true"#,
                    "Accuracy_is_percent_validity",
                ),
                (r#""accuracy":1e999"#, "Accuracy_finite"),
            ] {
                let report = read(&format!("{{{amount},{accuracy}}}"));
                assert_eq!(
                    report.violations().len(),
                    1,
                    "{amount} {accuracy}: {report:?}"
                );
                assert_eq!(names(&report)[0].0, invariant, "{amount} {accuracy}");
            }
            // An absolute accuracy is not bounded by 100, and an absent flag
            // is not a percentage.
            for fine in [
                r#""accuracy":500,"accuracy_is_percent":false"#,
                r#""accuracy":500"#,
            ] {
                assert_eq!(
                    names(&read(&format!("{{{amount},{fine}}}"))),
                    [],
                    "{amount} {fine}"
                );
            }
        }
        for (class, value) in [
            ("DV_DATE", "2026-07-31"),
            ("DV_TIME", "09:15:00Z"),
            ("DV_DATE_TIME", "2026-07-31T09:15:00Z"),
        ] {
            let report = read(&format!(
                r#"{{"_type":"{class}","value":"{value}","accuracy":{{"value":"P1D","accuracy":500,"accuracy_is_percent":true}}}}"#
            ));
            let found = names(&report);
            assert_eq!(found.len(), 1, "{class}: {report:?}");
            assert!(found[0].1.ends_with("/accuracy"), "{found:?}");
        }
    }

    /// `D3.21b`, `A-105`, `A-106`: a date-time held as a typed attribute is
    /// checked like the same class as a data value. The declaration is
    /// `DV_DATE_TIME` for each of these, and none of them was reached.
    #[test]
    fn a_date_time_held_as_a_typed_attribute_gets_the_accuracy_checks() {
        let read = |value: &str| -> DvDateTime {
            serde_json::from_value(serde_json::json!({
                "_type": "DV_DATE_TIME",
                "value": value,
                "accuracy": {"value": "P1D", "accuracy": 500, "accuracy_is_percent": true},
            }))
            .unwrap()
        };
        let paths = |report: &ValidationReport| -> Vec<String> {
            report.violations().iter().map(|v| v.path.clone()).collect()
        };
        let good = |value: &str| DvDateTime::new(value).unwrap();

        // EVENT.time
        let event = PointEvent::new(
            attrs("e", "at0006"),
            read("2026-07-31T09:15:00Z"),
            structure(),
        );
        let history = History::new(
            attrs("Event Series", "at0001"),
            good("2026-07-31T09:00:00Z"),
            vec![event.into()],
            None,
        )
        .unwrap();
        assert_eq!(
            paths(&history.validate()),
            ["/events[0]/time/accuracy"],
            "EVENT.time"
        );

        // HISTORY.origin
        let event = PointEvent::new(
            attrs("e", "at0006"),
            good("2026-07-31T09:15:00Z"),
            structure(),
        );
        let history = History::new(
            attrs("Event Series", "at0001"),
            read("2026-07-31T09:00:00Z"),
            vec![event.into()],
            None,
        )
        .unwrap();
        assert_eq!(
            paths(&history.validate()),
            ["/origin/accuracy"],
            "HISTORY.origin"
        );

        // EVENT_CONTEXT.start_time and .end_time
        let context = EventContext::new(read("2026-07-31T09:00:00Z"), "238")
            .unwrap()
            .with_end_time(read("2026-07-31T10:00:00Z"))
            .unwrap();
        assert_eq!(
            paths(&context.validate()),
            ["/start_time/accuracy", "/end_time/accuracy"],
            "EVENT_CONTEXT"
        );

        // AUDIT_DETAILS.time_committed
        let audit = AuditDetails::new(
            "ehr1.example.org",
            read("2026-08-01T09:00:00Z"),
            terminology::audit_change_type::CREATION,
            PartyIdentified::named("Dr A").unwrap().into(),
        )
        .unwrap();
        let mut report = Context::default();
        check_audit_details(&audit, &mut report);
        assert_eq!(
            paths(&report.finish()),
            ["/time_committed/accuracy"],
            "AUDIT_DETAILS"
        );

        // A typed attribute with a bad `DV_ORDERED` flag is reported too.
        let flagged: DvDateTime = serde_json::from_value(serde_json::json!({
            "_type": "DV_DATE_TIME",
            "value": "2026-07-31T09:00:00Z",
            "normal_status": {
                "terminology_id": {"value": "openehr_normal_statuses"},
                "code_string": "INVENTED",
            },
        }))
        .unwrap();
        let context = EventContext::new(flagged, "238").unwrap();
        assert_eq!(context.validate().violations().len(), 1, "an invented flag");

        // INSTRUCTION.expiry_time
        let activity =
            crate::rm::ehr::Activity::new(attrs("a", "at0002"), structure(), "/.*/").unwrap();
        let instruction = crate::rm::ehr::Instruction::new(
            attrs("Order", "at0001"),
            entry_attrs(),
            DvText::new("order").unwrap().into(),
            vec![activity],
        )
        .unwrap()
        .with_expiry_time(read("2026-09-01T00:00:00Z"));
        let report = crate::rm::ehr::Entry::from(instruction).validate();
        assert!(
            paths(&report).contains(&"/expiry_time/accuracy".to_owned()),
            "INSTRUCTION.expiry_time: {report:?}"
        );
    }

    /// `A-106`, `D3.21c`: the times of a feeder audit and of a participation, and
    /// the original content a feeder audit kept, are checked too.
    #[test]
    fn feeder_audit_and_participation_times_are_checked() {
        let bad = |value: &str| -> DvDateTime {
            serde_json::from_value(serde_json::json!({
                "_type": "DV_DATE_TIME",
                "value": value,
                "accuracy": {"value": "P1D", "accuracy": 500, "accuracy_is_percent": true},
            }))
            .unwrap()
        };
        let paths = |report: &ValidationReport| -> Vec<String> {
            report.violations().iter().map(|v| v.path.clone()).collect()
        };

        // PARTICIPATION.time, both ends.
        let participation = crate::rm::common::Participation::new(
            DvText::new("performer").unwrap().into(),
            PartyIdentified::named("Dr A").unwrap().into(),
        )
        .with_time(
            Interval::closed(bad("2026-07-31T09:00:00Z"), bad("2026-07-31T10:00:00Z")).unwrap(),
        );
        let context = EventContext::new(DvDateTime::new("2026-07-31T09:00:00Z").unwrap(), "238")
            .unwrap()
            .with_participation(participation);
        assert_eq!(
            paths(&context.validate()),
            [
                "/participations[0]/time/lower/accuracy",
                "/participations[0]/time/upper/accuracy"
            ],
            "PARTICIPATION.time"
        );

        // An interval open at one end has one time to check, and a feeder
        // audit that kept no content has none of that to check.
        let open_ended = crate::rm::common::Participation::new(
            DvText::new("performer").unwrap().into(),
            PartyIdentified::named("Dr A").unwrap().into(),
        )
        .with_time(Interval::at_least(bad("2026-07-31T09:00:00Z")).unwrap());
        let context = EventContext::new(DvDateTime::new("2026-07-31T09:00:00Z").unwrap(), "238")
            .unwrap()
            .with_participation(open_ended);
        assert_eq!(
            paths(&context.validate()),
            ["/participations[0]/time/lower/accuracy"],
            "an open-ended PARTICIPATION.time"
        );
        let plain: Element = serde_json::from_value(serde_json::json!({
            "name": {"value": "x"},
            "archetype_node_id": "at0004",
            "value": {"_type": "DV_COUNT", "magnitude": 1},
            "feeder_audit": {"originating_system_audit": {"system_id": "a"}},
        }))
        .unwrap();
        assert_eq!(
            paths(&plain.validate()),
            [] as [&str; 0],
            "a bare feeder audit"
        );

        // FEEDER_AUDIT: both audits' times, and the content it kept.
        let element: Element = serde_json::from_value(serde_json::json!({
            "name": {"value": "x"},
            "archetype_node_id": "at0004",
            "value": {"_type": "DV_COUNT", "magnitude": 1},
            "feeder_audit": {
                "originating_system_audit": {
                    "system_id": "a",
                    "time": serde_json::to_value(bad("2026-07-31T09:00:00Z")).unwrap(),
                },
                "feeder_system_audit": {
                    "system_id": "b",
                    "time": serde_json::to_value(bad("2026-07-31T09:00:00Z")).unwrap(),
                },
                "original_content": {
                    "_type": "DV_COUNT", "magnitude": 1,
                    "accuracy": 500, "accuracy_is_percent": true
                },
            },
        }))
        .unwrap();
        let report = element.validate();
        assert_eq!(
            paths(&report),
            [
                "/feeder_audit/originating_system_audit/time/accuracy",
                "/feeder_audit/feeder_system_audit/time/accuracy",
                "/feeder_audit/original_content",
                "/feeder_audit/original_content"
            ],
            "FEEDER_AUDIT"
        );
        // `A-107`: the content kept is a count, which the constructor refuses
        // and a document could carry; then its own accuracy.
        let names: Vec<&str> = report.violations().iter().map(|v| v.invariant).collect();
        assert_eq!(
            names[2..],
            ["Original_content_encapsulated", "Accuracy_validity"]
        );
    }

    /// `A-107`: content of the kind `with_original_content` accepts is not
    /// reported; the test above reports the other kind.
    #[test]
    fn encapsulated_original_content_passes() {
        // Content of the right kind is not reported.
        let kept: Element = serde_json::from_value(serde_json::json!({
            "name": {"value": "x"},
            "archetype_node_id": "at0004",
            "value": {"_type": "DV_COUNT", "magnitude": 1},
            "feeder_audit": {
                "originating_system_audit": {"system_id": "a"},
                "original_content": {
                    "_type": "DV_PARSABLE", "value": "PID|1", "formalism": "hl7v2"
                },
            },
        }))
        .unwrap();
        assert!(kept.validate().is_empty(), "encapsulated content");
    }

    /// `A-106`, `D3.21c`: the three typed date-times the first test left to
    /// other tests' side effects: `EHR.time_created`,
    /// `VERSIONED_OBJECT.time_created` and `ACTION.time`.
    #[test]
    fn creation_and_action_times_are_checked() {
        use crate::base::{HierObjectId, ObjectId, ObjectRef};
        use crate::rm::common::VersionedObject;
        use crate::rm::ehr::Ehr;

        let bad: DvDateTime = serde_json::from_value(serde_json::json!({
            "_type": "DV_DATE_TIME",
            "value": "2026-08-01T09:00:00Z",
            "accuracy": {"value": "P1D", "accuracy": 500, "accuracy_is_percent": true},
        }))
        .unwrap();
        let paths = |report: &ValidationReport| -> Vec<String> {
            report.violations().iter().map(|v| v.path.clone()).collect()
        };
        let uid = HierObjectId::from_uid_str("87284370-2D4B-4E3D-A3F3-F303D2F4F34B").unwrap();
        let reference =
            |ty: &str| ObjectRef::new("local", ty, ObjectId::HierObjectId(uid.clone())).unwrap();

        let ehr = Ehr::new(
            HierObjectId::from_uid_str("11111111-2222-3333-4444-555555555555").unwrap(),
            uid.clone(),
            reference("VERSIONED_EHR_STATUS"),
            reference("VERSIONED_EHR_ACCESS"),
            bad.clone(),
        )
        .unwrap();
        assert_eq!(paths(&ehr.validate()), ["/time_created/accuracy"], "EHR");

        let container: VersionedObject<crate::rm::ehr::Composition> =
            VersionedObject::new(uid.clone(), reference("EHR"), bad.clone());
        assert_eq!(
            paths(&container.validate()),
            ["/time_created/accuracy"],
            "VERSIONED_OBJECT"
        );

        let time = serde_json::to_string(&bad).unwrap();
        let action: Entry = serde_json::from_str(&entry_json(
            "ACTION",
            &format!(
                r#","time":{time},
               "description":{{"_type":"ITEM_TREE","name":{{"value":"d"}},"archetype_node_id":"at0001","items":[]}},
               "ism_transition":{{
                 "current_state":{{"value":"active","defining_code":{{"terminology_id":{{"value":"openehr"}},"code_string":"245"}}}}
               }}"#
            ),
        ))
        .unwrap();
        assert!(
            paths(&action.validate()).contains(&"/time/accuracy".to_owned()),
            "ACTION: {:?}",
            action.validate()
        );
    }

    /// `A-108`, `L10.12`: rules a data value's constructor enforces reach a value
    /// read from a document, which never met the constructor.
    #[test]
    fn constructor_rules_of_a_data_value_reach_a_document() {
        let code = r#"{"terminology_id":{"value":"local"},"code_string":"at1"}"#;
        let empty_code = r#"{"terminology_id":{"value":"local"},"code_string":""}"#;
        let cases = [
            (
                r#"{"_type":"DV_PROPORTION","numerator":1,"denominator":2,"type":1}"#.to_owned(),
                "Unitary_validity",
            ),
            (
                r#"{"_type":"DV_PROPORTION","numerator":1,"denominator":50,"type":2}"#.to_owned(),
                "Percent_validity",
            ),
            (
                r#"{"_type":"DV_PROPORTION","numerator":1e999,"denominator":2,"type":0}"#
                    .to_owned(),
                "Parts_finite",
            ),
            (
                r#"{"_type":"DV_PARSABLE","value":"x","formalism":""}"#.to_owned(),
                "Formalism_valid",
            ),
            (
                r#"{"_type":"DV_PARSABLE","value":"","formalism":"hl7v2"}"#.to_owned(),
                "Value_valid",
            ),
            (
                r#"{"_type":"DV_IDENTIFIER","id":""}"#.to_owned(),
                "Id_valid",
            ),
            (
                format!(
                    r#"{{"_type":"DV_SCALE","value":1e999,"symbol":{{"value":"x","defining_code":{code}}}}}"#
                ),
                "Value_finite",
            ),
            (
                format!(r#"{{"_type":"DV_CODED_TEXT","value":"x","defining_code":{empty_code}}}"#),
                "Code_string_valid",
            ),
            (
                r#"{"_type":"DV_PARAGRAPH","items":[]}"#.to_owned(),
                "Items_valid",
            ),
            (
                r#"{"_type":"DV_TEXT","value":"x","formatting":""}"#.to_owned(),
                "Formatting_valid",
            ),
            (
                r#"{"_type":"DV_PARAGRAPH","items":[{"value":"x","formatting":""}]}"#.to_owned(),
                "Formatting_valid",
            ),
            (
                format!(
                    r#"{{"_type":"DV_TEXT","value":"x","mappings":[{{"match":"=","target":{empty_code}}}]}}"#
                ),
                "Code_string_valid",
            ),
        ];
        for (json, invariant) in &cases {
            let report = serde_json::from_str::<DataValue>(json).unwrap().validate();
            let found: Vec<&str> = report.violations().iter().map(|v| v.invariant).collect();
            assert_eq!(found, [*invariant], "{json}");
        }
        // The same shapes, well formed, are not reported.
        for json in [
            r#"{"_type":"DV_PROPORTION","numerator":1,"denominator":1,"type":1}"#.to_owned(),
            r#"{"_type":"DV_PROPORTION","numerator":1,"denominator":100,"type":2}"#.to_owned(),
            r#"{"_type":"DV_PROPORTION","numerator":1,"denominator":2,"type":0}"#.to_owned(),
            r#"{"_type":"DV_PARSABLE","value":"x","formalism":"hl7v2"}"#.to_owned(),
            r#"{"_type":"DV_IDENTIFIER","id":"7"}"#.to_owned(),
            format!(
                r#"{{"_type":"DV_SCALE","value":1.5,"symbol":{{"value":"x","defining_code":{code}}}}}"#
            ),
            r#"{"_type":"DV_PARAGRAPH","items":[{"value":"x"}]}"#.to_owned(),
            r#"{"_type":"DV_TEXT","value":"x","formatting":"plain"}"#.to_owned(),
            format!(
                r#"{{"_type":"DV_TEXT","value":"x","mappings":[{{"match":"=","target":{code}}}]}}"#
            ),
        ] {
            let report = serde_json::from_str::<DataValue>(&json).unwrap().validate();
            assert!(report.is_empty(), "{json}: {report:?}");
        }
    }

    /// `A-109`, `L10.13`: rules the constructors of an `EHR`, a party, an
    /// instruction and an action enforce reach a value read from a document.
    #[test]
    #[allow(clippy::too_many_lines)]
    fn constructor_rules_of_a_structure_reach_a_document() {
        use crate::base::{HierObjectId, LocatableRef, ObjectId, ObjectRef, UidBasedId};
        use crate::rm::demographic::{Address, Contact, Party, PartyAttrs, PartyIdentity, Person};
        use crate::rm::ehr::{Action, Activity, Ehr, InstructionDetails, IsmTransition};

        let names = |report: &ValidationReport| -> Vec<(&str, String)> {
            report
                .violations()
                .iter()
                .map(|v| (v.invariant, v.path.clone()))
                .collect()
        };
        let uid = HierObjectId::from_uid_str("87284370-2D4B-4E3D-A3F3-F303D2F4F34B").unwrap();
        let other = HierObjectId::from_uid_str("11111111-2222-3333-4444-555555555555").unwrap();
        let reference = |ty: &str, id: &HierObjectId| {
            ObjectRef::new("local", ty, ObjectId::HierObjectId(id.clone())).unwrap()
        };

        // EHR.Directory_in_folders
        let ehr = Ehr::new(
            other.clone(),
            uid.clone(),
            reference("VERSIONED_EHR_STATUS", &uid),
            reference("VERSIONED_EHR_ACCESS", &uid),
            DvDateTime::new("2026-08-01T09:00:00Z").unwrap(),
        )
        .unwrap()
        .with_folders(vec![
            reference("VERSIONED_FOLDER", &uid),
            reference("VERSIONED_FOLDER", &other),
        ])
        .unwrap();
        assert!(ehr.validate().is_empty());
        let second: Ehr = edited(&ehr, |json| json["directory"] = json["folders"][1].clone());
        assert_eq!(
            names(&second.validate()),
            [("Directory_in_folders", String::new())]
        );
        // A directory with no folder list is RM 1.0 data, and is left alone.
        let older: Ehr = edited(&ehr, |json| {
            json.as_object_mut().unwrap().remove("folders");
        });
        assert!(older.validate().is_empty());

        // PARTY.Identities_valid, PARTY.Uid_mandatory, CONTACT.Addresses_valid
        let details = crate::rm::data_structures::ItemStructure::Single(
            crate::rm::data_structures::ItemSingle::new(
                attrs("name", "at0002"),
                Element::new(
                    attrs("full name", "at0003"),
                    DataValue::Text(DvText::new("A Patient").unwrap()),
                ),
            ),
        );
        let identity = PartyIdentity::new(attrs("legal name", "at0001"), details.clone());
        let contact = Contact::new(
            attrs("home", "at0004"),
            vec![Address::new(attrs("home address", "at0005"), details)],
        )
        .unwrap();
        let locatable = attrs("subject", "at0000")
            .with_uid(UidBasedId::HierObjectId(uid.clone()))
            .with_archetype_details(
                Archetyped::new("openEHR-DEMOGRAPHIC-PERSON.person.v1", "1.1.0").unwrap(),
            );
        let person = Party::Person(Person::new(
            PartyAttrs::new(locatable, vec![identity])
                .unwrap()
                .with_contact(contact),
        ));
        assert!(person.validate().is_empty(), "{:?}", person.validate());
        let nameless: Party = edited(&person, |json| json["identities"] = serde_json::json!([]));
        assert_eq!(
            names(&nameless.validate()),
            [("Identities_valid", String::new())]
        );
        let anonymous: Party = edited(&person, |json| {
            json.as_object_mut().unwrap().remove("uid");
        });
        assert_eq!(
            names(&anonymous.validate()),
            [("Uid_mandatory", String::new())]
        );
        let unreachable: Party = edited(&person, |json| {
            json["contacts"][0]["addresses"] = serde_json::json!([]);
        });
        assert_eq!(
            names(&unreachable.validate()),
            [("Addresses_valid", "/contacts[0]".to_owned())]
        );

        // `A-121`: every validity period a party holds is an interval.
        let backwards = serde_json::json!({
            "lower": {"_type": "DV_DATE", "value": "2025-01-01"},
            "upper": {"_type": "DV_DATE", "value": "2024-01-01"},
            "lower_unbounded": false, "upper_unbounded": false,
        });
        let someone = serde_json::json!({"namespace": "demographic", "type": "PERSON",
            "id": {"_type": "HIER_OBJECT_ID", "value": uid.to_string()}});
        let misdated: Party = edited(&person, |json| {
            json["contacts"][0]["time_validity"] = backwards.clone();
            json["relationships"] = serde_json::json!([{
                "name": {"value": "carer"}, "archetype_node_id": "at0009",
                "source": someone, "target": someone, "time_validity": backwards,
            }, {
                // Undated: a relationship with no validity period is fine.
                "name": {"value": "next of kin"}, "archetype_node_id": "at0011",
                "source": someone, "target": someone,
            }]);
        });
        assert_eq!(
            names(&misdated.validate()),
            [
                ("Limits_consistent", "/contacts[0]/time_validity".to_owned()),
                (
                    "Limits_consistent",
                    "/relationships[0]/time_validity".to_owned()
                )
            ]
        );
        let role: Party = edited(&person, |json| {
            json["_type"] = "ROLE".into();
            let id = &mut json["archetype_details"]["archetype_id"];
            let role_id = "openEHR-DEMOGRAPHIC-ROLE.role.v1";
            if id.is_object() {
                id["value"] = role_id.into();
            } else {
                *id = role_id.into();
            }
            json["performer"] = someone.clone();
            json["time_validity"] = backwards.clone();
            let credentials = json["identities"][0]["details"].clone();
            json["capabilities"] = serde_json::json!([{
                "name": {"value": "licence"}, "archetype_node_id": "at0010",
                "credentials": credentials, "time_validity": backwards,
            }, {
                // Undated, and fine.
                "name": {"value": "first aid"}, "archetype_node_id": "at0012",
                "credentials": credentials,
            }]);
        });
        assert_eq!(
            names(&role.validate()),
            [
                ("Limits_consistent", "/time_validity".to_owned()),
                (
                    "Limits_consistent",
                    "/capabilities[0]/time_validity".to_owned()
                )
            ]
        );

        // ACTIVITY.Action_archetype_id_valid
        let instruction: Entry = crate::rm::ehr::Instruction::new(
            attrs("Order", "openEHR-EHR-INSTRUCTION.order.v1").with_archetype_details(
                Archetyped::new("openEHR-EHR-INSTRUCTION.order.v1", "1.1.0").unwrap(),
            ),
            entry_attrs(),
            DvText::new("order").unwrap().into(),
            vec![Activity::new(attrs("a", "at0002"), structure(), "/.*/").unwrap()],
        )
        .unwrap()
        .into();
        assert!(
            instruction.validate().is_empty(),
            "{:?}",
            instruction.validate()
        );
        let vague: Entry = edited(&instruction, |json| {
            json["activities"][0]["action_archetype_id"] = "".into();
        });
        assert_eq!(
            names(&vague.validate()),
            [("Action_archetype_id_valid", "/activities[0]".to_owned())]
        );

        // INSTRUCTION_DETAILS.Activity_path_valid
        let action: Entry = Action::new(
            attrs("Given", "openEHR-EHR-ACTION.medication.v1").with_archetype_details(
                Archetyped::new("openEHR-EHR-ACTION.medication.v1", "1.1.0").unwrap(),
            ),
            entry_attrs(),
            DvDateTime::new("2026-08-03T10:00:00Z").unwrap(),
            structure(),
            IsmTransition::new(terminology::instruction_state::ACTIVE).unwrap(),
        )
        .with_instruction_details(
            InstructionDetails::new(
                LocatableRef::new(
                    "local",
                    "VERSIONED_COMPOSITION",
                    UidBasedId::from(uid.clone()),
                    Some("/content[at0001]".to_owned()),
                )
                .unwrap(),
                "activity1",
            )
            .unwrap(),
        )
        .into();
        assert!(action.validate().is_empty(), "{:?}", action.validate());
        let unlinked: Entry = edited(&action, |json| {
            json["instruction_details"]["activity_id"] = "".into();
        });
        assert_eq!(
            names(&unlinked.validate()),
            [("Activity_path_valid", "/instruction_details".to_owned())]
        );

        // PARTY_IDENTIFIED.Name_valid
        let taking_part = crate::rm::common::Participation::new(
            DvText::new("performer").unwrap().into(),
            PartyIdentified::named("Dr A").unwrap().into(),
        );
        let blank: crate::rm::common::Participation =
            edited(&taking_part, |json| json["performer"]["name"] = "".into());
        let mut ctx = Context::default();
        check_participation(&blank, &mut ctx);
        assert_eq!(
            names(&ctx.finish()),
            [("Name_valid", "/performer".to_owned())]
        );
    }

    /// `A-121`, `L10.15`: an interval read from a document is held to
    /// `Limits_consistent` and the included-flag rules wherever it is, and a
    /// `DV_INTERVAL`'s bounds and a `DV_STATE`'s value are checked as values.
    #[test]
    fn intervals_and_states_read_from_a_document_are_checked() {
        let found = |json: &str| -> Vec<(&'static str, String)> {
            let value: DataValue = serde_json::from_str(json).unwrap();
            value
                .validate()
                .violations()
                .iter()
                .map(|v| (v.invariant, v.path.clone()))
                .collect()
        };
        let interval = |lower: &str, upper: &str| {
            format!(
                r#"{{"_type":"DV_INTERVAL","lower":{lower},"upper":{upper},
                   "lower_unbounded":false,"upper_unbounded":false}}"#
            )
        };
        let count = |n: i64| format!(r#"{{"_type":"DV_COUNT","magnitude":{n}}}"#);

        assert!(found(&interval(&count(1), &count(5))).is_empty());
        assert!(
            found(&interval(&count(5), &count(5))).is_empty(),
            "a point is ordered"
        );
        assert_eq!(
            found(&interval(&count(5), &count(1))),
            [("Limits_consistent", String::new())]
        );
        // Bounds of two classes have no order.
        let mg = r#"{"_type":"DV_QUANTITY","magnitude":2.0,"units":"mg"}"#;
        assert_eq!(
            found(&interval(&count(1), mg)),
            [("Limits_consistent", String::new())]
        );
        // A bound is a data value, and is checked as one.
        // (Both without units, so the two still compare.)
        let unitless =
            |m: f64| format!(r#"{{"_type":"DV_QUANTITY","magnitude":{m:?},"units":""}}"#);
        assert_eq!(
            found(&interval(&unitless(1.0), &unitless(2.0))),
            [
                ("Units_valid", "/lower".to_owned()),
                ("Units_valid", "/upper".to_owned())
            ]
        );
        // An absent end cannot be included; `false` is not a contradiction.
        let open = |flag: bool| {
            format!(
                r#"{{"_type":"DV_INTERVAL","upper":{},"lower_included":{flag},
                   "lower_unbounded":true,"upper_unbounded":false}}"#,
                count(5)
            )
        };
        assert_eq!(
            found(&open(true)),
            [("Lower_included_valid", String::new())]
        );
        assert!(found(&open(false)).is_empty());
        let open_above = format!(
            r#"{{"_type":"DV_INTERVAL","lower":{},"upper_included":true,
               "lower_unbounded":false,"upper_unbounded":true}}"#,
            count(1)
        );
        assert_eq!(
            found(&open_above),
            [("Upper_included_valid", String::new())]
        );
        // A bounded end may be included: the rule is about absent ends only.
        let closed = format!(
            r#"{{"_type":"DV_INTERVAL","lower":{},"upper":{},"lower_included":true,
               "upper_included":true,"lower_unbounded":false,"upper_unbounded":false}}"#,
            count(1),
            count(5)
        );
        assert!(found(&closed).is_empty());

        // A normal range is an interval too.
        let ranged = format!(
            r#"{{"_type":"DV_COUNT","magnitude":3,"normal_range":{}}}"#,
            interval(&count(5), &count(1))
        );
        assert_eq!(
            found(&ranged),
            [("Limits_consistent", "/normal_range".to_owned())]
        );

        // A state's value is a coded text.
        let state = r#"{"_type":"DV_STATE","is_terminal":false,
            "value":{"value":"active","defining_code":{"terminology_id":{"value":"local"},"code_string":""}}}"#;
        assert_eq!(found(state), [("Code_string_valid", "/value".to_owned())]);
    }

    /// `A-122`: a feeder audit's two system ids, required by
    /// `FeederAuditDetails::new`, are required of a document; and `A-123`:
    /// the constructor and `validate()` name the fraction rule alike.
    #[test]
    fn feeder_system_ids_and_the_fraction_rule_reach_a_document() {
        let element = |originating: &str, feeder: Option<&str>| -> Element {
            let mut audit =
                serde_json::json!({"originating_system_audit": {"system_id": originating}});
            if let Some(feeder) = feeder {
                audit["feeder_system_audit"] = serde_json::json!({"system_id": feeder});
            }
            serde_json::from_value(serde_json::json!({
                "name": {"value": "x"}, "archetype_node_id": "at0004",
                "value": {"_type": "DV_COUNT", "magnitude": 1},
                "feeder_audit": audit,
            }))
            .unwrap()
        };
        let found = |e: &Element| -> Vec<(&'static str, String)> {
            e.validate()
                .violations()
                .iter()
                .map(|v| (v.invariant, v.path.clone()))
                .collect()
        };
        assert!(found(&element("lab.example.org", None)).is_empty());
        assert!(found(&element("lab.example.org", Some("hub.example.org"))).is_empty());
        assert_eq!(
            found(&element("", Some(""))),
            [
                (
                    "System_id_valid",
                    "/feeder_audit/originating_system_audit".to_owned()
                ),
                (
                    "System_id_valid",
                    "/feeder_audit/feeder_system_audit".to_owned()
                )
            ]
        );

        let fraction = crate::rm::data_types::DvProportion::new(
            1.5,
            4.0,
            crate::rm::data_types::ProportionKind::Fraction,
        )
        .unwrap_err()
        .to_string();
        assert!(fraction.contains("Fraction_validity"), "{fraction}");
    }

    /// `A-127`, `L10.17`: a folder, its details and its subfolders are
    /// checked.
    #[test]
    fn a_folder_its_details_and_its_subfolders_are_checked() {
        use crate::rm::ehr::Folder;

        let folder: Folder = serde_json::from_value(serde_json::json!({
            "_type": "FOLDER",
            "name": {"value": "Episodes"},
            "archetype_node_id": "openEHR-EHR-FOLDER.episodes.v1",
            "details": {"_type": "ITEM_TREE", "name": {"value": "d"},
                        "archetype_node_id": "at0001", "items": []},
            "folders": [{"_type": "FOLDER", "name": {"value": "2024"},
                         "archetype_node_id": "at0002"}],
        }))
        .unwrap();
        assert!(folder.validate().is_empty(), "{:?}", folder.validate());

        let broken: Folder = edited(&folder, |json| {
            json["details"]["items"] = serde_json::json!([{
                "_type": "ELEMENT", "name": {"value": "x"}, "archetype_node_id": "at0003",
            }]);
            json["folders"][0]["archetype_node_id"] = "".into();
            json["folders"][0]["folders"] = serde_json::json!([{
                "_type": "FOLDER", "name": {"value": ""}, "archetype_node_id": "at0004",
            }]);
        });
        let names: Vec<(&str, String)> = broken
            .validate()
            .violations()
            .iter()
            .map(|v| (v.invariant, v.path.clone()))
            .collect();
        assert!(
            names.iter().any(|(_, p)| p.starts_with("/details")),
            "the details structure was not checked: {names:?}"
        );
        assert!(
            names.contains(&("Archetype_node_id_valid", "/folders[0]".to_owned())),
            "{names:?}"
        );
        assert!(
            names
                .iter()
                .any(|(_, p)| p.starts_with("/folders[0]/folders[0]")),
            "a nested folder was not checked: {names:?}"
        );
    }

    /// `A-128`, `L10.18`: every part a party holds is checked, and the
    /// structure each part carries.
    #[test]
    fn the_parts_of_a_party_and_their_structures_are_checked() {
        use crate::rm::demographic::Party;

        // An ELEMENT with neither a value nor a null flavour.
        let bad = serde_json::json!({"_type": "ITEM_TREE", "name": {"value": "d"},
            "archetype_node_id": "at0001",
            "items": [{"_type": "ELEMENT", "name": {"value": "x"}, "archetype_node_id": "at0002"}]});
        let someone = serde_json::json!({"namespace": "demographic", "type": "PERSON",
            "id": {"_type": "HIER_OBJECT_ID", "value": "6ba7b810-9dad-11d1-80b4-00c04fd430c8"}});
        let role: Party = serde_json::from_value(serde_json::json!({
            "_type": "ROLE", "name": {"value": "carer"},
            "archetype_node_id": "openEHR-DEMOGRAPHIC-ROLE.role.v1",
            "uid": {"_type": "HIER_OBJECT_ID", "value": "6ba7b810-9dad-11d1-80b4-00c04fd430c8"},
            "archetype_details": {"archetype_id": {"value": "openEHR-DEMOGRAPHIC-ROLE.role.v1"},
                                  "rm_version": "1.1.0"},
            "performer": someone,
            "details": bad,
            "identities": [{"name": {"value": "legal"}, "archetype_node_id": "at0003",
                            "details": bad}],
            "contacts": [{"name": {"value": "home"}, "archetype_node_id": "at0004",
                "addresses": [{"name": {"value": "a"}, "archetype_node_id": "", "details": bad}]}],
            "relationships": [{"name": {"value": "r"}, "archetype_node_id": "at0006",
                "source": someone, "target": someone, "details": bad}],
            "capabilities": [{"name": {"value": "c"}, "archetype_node_id": "at0007",
                "credentials": bad}],
        }))
        .unwrap();
        let paths: Vec<String> = role
            .validate()
            .violations()
            .iter()
            .map(|v| format!("{} {}", v.invariant, v.path))
            .collect();
        for want in [
            "/details/items[0]",
            "/identities[0]/details/items[0]",
            "/contacts[0]/addresses[0]/details/items[0]",
            "/relationships[0]/details/items[0]",
            "/capabilities[0]/credentials/items[0]",
        ] {
            assert!(
                paths.iter().any(|p| p.ends_with(want)),
                "nothing reported at {want}: {paths:?}"
            );
        }
        assert!(
            paths.contains(&"Archetype_node_id_valid /contacts[0]/addresses[0]".to_owned()),
            "{paths:?}"
        );
    }

    /// `A-129`, `L10.19`: an activity's own `LOCATABLE` rules, an
    /// `ISM_TRANSITION`'s careflow step and reasons, and
    /// `INSTRUCTION_DETAILS.wf_details` are checked.
    #[test]
    fn activities_transitions_and_workflow_details_are_checked() {
        let entry = |json: serde_json::Value| -> Entry { serde_json::from_value(json).unwrap() };
        let header = |kind: &str, id: &str| {
            serde_json::json!({
                "_type": kind, "name": {"value": "n"}, "archetype_node_id": id,
                "archetype_details": {"archetype_id": {"value": id}, "rm_version": "1.1.0"},
                "language": {"terminology_id": {"value": "ISO_639-1"}, "code_string": "en"},
                "encoding": {"terminology_id": {"value": "IANA_character-sets"},
                             "code_string": "UTF-8"},
                "subject": {"_type": "PARTY_SELF"},
            })
        };
        let tree = |items: serde_json::Value| {
            serde_json::json!({"_type": "ITEM_TREE", "name": {"value": "t"},
                               "archetype_node_id": "at0001", "items": items})
        };
        let found = |e: &Entry| -> Vec<(&'static str, String)> {
            e.validate()
                .violations()
                .iter()
                .map(|v| (v.invariant, v.path.clone()))
                .collect()
        };

        let mut instruction = header("INSTRUCTION", "openEHR-EHR-INSTRUCTION.order.v1");
        instruction["narrative"] = serde_json::json!({"value": "order"});
        instruction["activities"] = serde_json::json!([{
            "name": {"value": "dose"}, "archetype_node_id": "", "action_archetype_id": "/.*/",
            "description": tree(serde_json::json!([])),
        }]);
        assert_eq!(
            found(&entry(instruction)),
            [("Archetype_node_id_valid", "/activities[0]".to_owned())]
        );

        let mut action = header("ACTION", "openEHR-EHR-ACTION.procedure.v1");
        action["time"] = serde_json::json!({"value": "2026-08-01T09:00:00Z"});
        action["description"] = tree(serde_json::json!([]));
        action["ism_transition"] = serde_json::json!({
            "current_state": {"value": "completed", "defining_code":
                {"terminology_id": {"value": "openehr"}, "code_string": "532"}},
            "careflow_step": {"value": "x", "defining_code":
                {"terminology_id": {"value": "local"}, "code_string": ""}},
            "reason": [{"value": ""}],
        });
        action["instruction_details"] = serde_json::json!({
            "instruction_id": {"namespace": "local", "type": "INSTRUCTION",
                "id": {"_type": "HIER_OBJECT_ID", "value": "6ba7b810-9dad-11d1-80b4-00c04fd430c8"}},
            "activity_id": "activities[at0001]",
            "wf_details": tree(serde_json::json!([
                {"_type": "ELEMENT", "name": {"value": "x"}, "archetype_node_id": "at0003"}
            ])),
        });
        let paths: Vec<String> = found(&entry(action)).into_iter().map(|(_, p)| p).collect();
        for want in [
            "/ism_transition/careflow_step",
            "/ism_transition/reason[0]",
            "/instruction_details/wf_details/items[0]",
        ] {
            assert!(
                paths.iter().any(|p| p.starts_with(want)),
                "nothing reported at {want}: {paths:?}"
            );
        }

        // The accessor and its builder agree.
        let details = crate::rm::ehr::InstructionDetails::new(
            crate::base::LocatableRef::new(
                "local",
                "INSTRUCTION",
                "6ba7b810-9dad-11d1-80b4-00c04fd430c8".parse().unwrap(),
                None,
            )
            .unwrap(),
            "activities[at0001]",
        )
        .unwrap();
        assert!(details.wf_details().is_none());
        let structure: ItemStructure = serde_json::from_value(tree(serde_json::json!([]))).unwrap();
        assert_eq!(
            details.with_wf_details(structure.clone()).wf_details(),
            Some(&structure)
        );
    }

    /// `A-130`, `L10.20`: a `DV_TEXT`-typed attribute with an empty value is
    /// reported wherever it is held — a link's meaning and type, a reference
    /// range's meaning, an actor's languages.
    #[test]
    fn empty_texts_in_links_ranges_and_languages_are_reported() {
        let element = |meaning: &str| -> Element {
            serde_json::from_value(serde_json::json!({
                "name": {"value": "x"}, "archetype_node_id": "at0004",
                "links": [{"meaning": {"value": meaning}, "type": {"value": meaning},
                           "target": {"value": "ehr://6ba7b810-9dad-11d1-80b4-00c04fd430c8/"}}],
                "value": {"_type": "DV_COUNT", "magnitude": 3,
                    "other_reference_ranges": [{"meaning": {"value": meaning},
                        "range": {"lower": {"_type": "DV_COUNT", "magnitude": 1},
                                  "upper": {"_type": "DV_COUNT", "magnitude": 5},
                                  "lower_unbounded": false, "upper_unbounded": false}}]},
            }))
            .unwrap()
        };
        let found = |report: &ValidationReport| -> Vec<(&'static str, String)> {
            report
                .violations()
                .iter()
                .map(|v| (v.invariant, v.path.clone()))
                .collect()
        };
        assert!(element("follow-up").validate().is_empty());
        assert_eq!(
            found(&element("").validate()),
            [
                ("Valid_value", "/links[0]/meaning".to_owned()),
                ("Valid_value", "/links[0]/type".to_owned()),
                (
                    "Valid_value",
                    "/value/other_reference_ranges[0]/meaning".to_owned()
                )
            ]
        );

        let person = |language: &str| -> crate::rm::demographic::Party {
            serde_json::from_value(serde_json::json!({
                "_type": "PERSON", "name": {"value": "p"},
                "archetype_node_id": "openEHR-DEMOGRAPHIC-PERSON.person.v1",
                "uid": {"_type": "HIER_OBJECT_ID", "value": "6ba7b810-9dad-11d1-80b4-00c04fd430c8"},
                "archetype_details": {"archetype_id": {"value": "openEHR-DEMOGRAPHIC-PERSON.person.v1"},
                                      "rm_version": "1.1.0"},
                "identities": [{"name": {"value": "legal"}, "archetype_node_id": "at0003",
                    "details": {"_type": "ITEM_TREE", "name": {"value": "d"},
                                "archetype_node_id": "at0001", "items": []}}],
                "languages": [{"value": language}],
            }))
            .unwrap()
        };
        assert!(person("en").validate().is_empty());
        assert_eq!(
            found(&person("").validate()),
            [("Valid_value", "/languages[0]".to_owned())]
        );
    }

    /// `A-131`, `L10.21`: a parsable, multimedia or identifier value held
    /// outside `ELEMENT.value` is checked as one.
    #[test]
    fn values_held_outside_an_element_are_checked() {
        let found = |report: &ValidationReport| -> Vec<String> {
            report
                .violations()
                .iter()
                .map(|v| format!("{} {}", v.invariant, v.path))
                .collect()
        };
        let empty_parsable = serde_json::json!({"value": "", "formalism": ""});
        let instruction: Entry = serde_json::from_value(serde_json::json!({
            "_type": "INSTRUCTION", "name": {"value": "Order"},
            "archetype_node_id": "openEHR-EHR-INSTRUCTION.order.v1",
            "archetype_details": {"archetype_id": {"value": "openEHR-EHR-INSTRUCTION.order.v1"},
                                  "rm_version": "1.1.0"},
            "language": {"terminology_id": {"value": "ISO_639-1"}, "code_string": "en"},
            "encoding": {"terminology_id": {"value": "IANA_character-sets"}, "code_string": "UTF-8"},
            "subject": {"_type": "PARTY_SELF"}, "narrative": {"value": "order"},
            "wf_definition": empty_parsable,
            "activities": [{"name": {"value": "a"}, "archetype_node_id": "at0001",
                "action_archetype_id": "/.*/", "timing": empty_parsable,
                "description": {"_type": "ITEM_TREE", "name": {"value": "d"},
                                "archetype_node_id": "at0002", "items": []}}],
        }))
        .unwrap();
        let paths = found(&instruction.validate());
        for want in [
            "Value_valid /wf_definition",
            "Formalism_valid /wf_definition",
            "Value_valid /activities[0]/timing",
        ] {
            assert!(paths.contains(&want.to_owned()), "{want}: {paths:?}");
        }

        let png = serde_json::json!({"terminology_id": {"value": "IANA_media-types"},
                                     "code_string": "image/png"});
        let element: Element = serde_json::from_value(serde_json::json!({
            "name": {"value": "x"}, "archetype_node_id": "at0004",
            "value": {"_type": "DV_MULTIMEDIA", "media_type": png, "uri": {"value": "nocolon"},
                      "thumbnail": {"_type": "DV_MULTIMEDIA", "media_type": png,
                                    "uri": {"value": "https://example.org/t.png"}, "size": -5}},
            "feeder_audit": {"originating_system_audit": {"system_id": "a"},
                             "originating_system_item_ids": [{"id": ""}],
                             "feeder_system_item_ids": [{"id": "lab-1"}, {"id": ""}]},
        }))
        .unwrap();
        assert_eq!(
            found(&element.validate()),
            [
                "Id_valid /feeder_audit/originating_system_item_ids[0]",
                "Id_valid /feeder_audit/feeder_system_item_ids[1]",
                "Uri_well_formed /value/uri",
                "Size_valid /value/thumbnail"
            ]
        );

        // An attestation's view is a multimedia value too.
        let attestation: crate::rm::common::Attestation =
            serde_json::from_value(serde_json::json!({
                "system_id": "ehr1.example.org",
                "time_committed": {"value": "2026-08-01T09:00:00Z"},
                "change_type": {"value": "attestation", "defining_code":
                    {"terminology_id": {"value": "openehr"}, "code_string": "666"}},
                "committer": {"_type": "PARTY_IDENTIFIED", "name": "Dr A"},
                "reason": {"value": "signed"}, "is_pending": false,
                "attested_view": {"media_type": png, "uri": {"value": "nocolon"}},
            }))
            .unwrap();
        let mut ctx = Context::default();
        check_attestation(&attestation, &mut ctx);
        let paths = found(&ctx.finish());
        assert!(
            paths.contains(&"Uri_well_formed /attested_view/uri".to_owned()),
            "{paths:?}"
        );

        // The workflow definition's accessor and builder agree.
        let Entry::Instruction(order) = instruction else {
            unreachable!("an INSTRUCTION")
        };
        let defined = crate::rm::data_types::DvParsable::new("start", "local:wf").unwrap();
        assert_eq!(
            order.with_wf_definition(defined.clone()).wf_definition(),
            Some(&defined)
        );
    }

    /// `A-132`, `L10.22`: a version's attestations are checked, and so are the
    /// durations a history and an interval event hold as typed attributes.
    #[test]
    fn attestations_and_typed_durations_are_checked() {
        use crate::base::{HierObjectId, ObjectId, ObjectRef};
        use crate::rm::common::{OriginalVersion, Version};

        let audit = || {
            AuditDetails::new(
                "ehr1.example.org",
                DvDateTime::new("2026-08-01T09:00:00Z").unwrap(),
                terminology::audit_change_type::DELETED,
                PartyIdentified::named("Dr A").unwrap().into(),
            )
            .unwrap()
        };
        let container = HierObjectId::from_uid_str("6ba7b810-9dad-11d1-80b4-00c04fd430c8").unwrap();
        let version: Version<Composition> = OriginalVersion::new(
            "6ba7b810-9dad-11d1-80b4-00c04fd430c8::ehr1.example.org::1"
                .parse()
                .unwrap(),
            None,
            terminology::version_lifecycle_state::DELETED,
            None,
            audit(),
            ObjectRef::new("local", "CONTRIBUTION", ObjectId::HierObjectId(container)).unwrap(),
        )
        .unwrap()
        .into();
        assert!(version.validate().is_empty(), "{}", version.validate());
        let attested: Version<Composition> = edited(&version, |json| {
            json["attestations"] = serde_json::json!([{
                "system_id": "",
                "time_committed": {"value": "2026-08-01T09:30:00Z"},
                "change_type": {"value": "attestation", "defining_code":
                    {"terminology_id": {"value": "openehr"}, "code_string": "666"}},
                "committer": {"_type": "PARTY_IDENTIFIED", "name": "Dr B"},
                "reason": {"value": "signed"}, "is_pending": false,
            }]);
        });
        let paths: Vec<String> = attested
            .validate()
            .violations()
            .iter()
            .map(|v| format!("{} {}", v.invariant, v.path))
            .collect();
        assert_eq!(paths, ["System_id_valid /attestations[0]"]);

        // A duration claiming a 500% accuracy, as each typed attribute.
        let imprecise = |value: &str| serde_json::json!({"value": value, "accuracy": 500.0, "accuracy_is_percent": true});
        let history: History = serde_json::from_value(serde_json::json!({
            "name": {"value": "h"}, "archetype_node_id": "at0001",
            "origin": {"value": "2026-08-01T09:00:00Z"},
            "period": imprecise("PT1H"), "duration": imprecise("PT2H"),
            "events": [{"_type": "INTERVAL_EVENT", "name": {"value": "e"},
                "archetype_node_id": "at0002", "time": {"value": "2026-08-01T10:00:00Z"},
                "width": imprecise("PT1H"),
                "math_function": {"value": "mean", "defining_code":
                    {"terminology_id": {"value": "openehr"}, "code_string": "146"}},
                "data": {"_type": "ITEM_TREE", "name": {"value": "d"},
                         "archetype_node_id": "at0003", "items": []}}],
        }))
        .unwrap();
        let paths: Vec<String> = history
            .validate()
            .violations()
            .iter()
            .map(|v| v.path.clone())
            .collect();
        for want in ["/period", "/duration", "/events[0]/width"] {
            assert!(paths.iter().any(|p| p == want), "{want}: {paths:?}");
        }
    }

    /// `V8.20`: an `ITEM_TAG` read from a document meets its builders' rules.
    #[test]
    fn an_item_tag_read_from_a_document_is_checked() {
        use crate::rm::common::ItemTag;

        let tag = |key: &str, value: &str, path: &str| -> ItemTag {
            serde_json::from_value(serde_json::json!({
                "_type": "ITEM_TAG", "key": key, "value": value, "target_path": path,
                "target": {"_type": "HIER_OBJECT_ID", "value": "87284370-2d4b-4e3d-a3f3-f303d2f4f34b"},
                "owner_id": {"namespace": "local", "type": "EHR",
                    "id": {"_type": "HIER_OBJECT_ID", "value": "6ba7b810-9dad-11d1-80b4-00c04fd430c8"}},
            }))
            .unwrap()
        };
        assert!(
            tag("review", "pending", "/content[at0001]")
                .validate()
                .is_empty()
        );
        let names: Vec<&str> = tag("", "", "")
            .validate()
            .violations()
            .iter()
            .map(|v| v.invariant)
            .collect();
        assert_eq!(
            names,
            ["Inv_key_valid", "Inv_value_valid", "Target_path_not_empty"]
        );
        // A tag round-trips, absent value and path included.
        let bare = ItemTag::new(
            "review",
            "87284370-2d4b-4e3d-a3f3-f303d2f4f34b".parse().unwrap(),
            tag("k", "v", "/p").owner_id().clone(),
        )
        .unwrap();
        let back: ItemTag = serde_json::from_value(serde_json::to_value(&bare).unwrap()).unwrap();
        assert_eq!(back, bare);
        assert_eq!((back.value(), back.target_path()), (None, None));
        assert_eq!(
            back.target().to_string(),
            "87284370-2d4b-4e3d-a3f3-f303d2f4f34b"
        );
    }

    /// `A-134`, `L10.23`: every care entry's protocol is checked, not only an
    /// observation's.
    #[test]
    fn every_care_entrys_protocol_is_checked() {
        let bad = serde_json::json!({"_type": "ITEM_TREE", "name": {"value": "p"},
            "archetype_node_id": "at0032",
            "items": [{"_type": "ELEMENT", "name": {"value": "x"}, "archetype_node_id": "at0033"}]});
        for (kind, extra) in [
            (
                "EVALUATION",
                serde_json::json!({"data": {"_type": "ITEM_TREE", "name": {"value": "d"},
                "archetype_node_id": "at0001", "items": []}}),
            ),
            (
                "INSTRUCTION",
                serde_json::json!({"narrative": {"value": "order"},
                "activities": [{"name": {"value": "a"}, "archetype_node_id": "at0001",
                    "action_archetype_id": "/.*/", "description": {"_type": "ITEM_TREE",
                    "name": {"value": "d"}, "archetype_node_id": "at0002", "items": []}}]}),
            ),
            (
                "ACTION",
                serde_json::json!({"time": {"value": "2026-08-01T09:00:00Z"},
                "description": {"_type": "ITEM_TREE", "name": {"value": "d"},
                    "archetype_node_id": "at0002", "items": []},
                "ism_transition": {"current_state": {"value": "completed", "defining_code":
                    {"terminology_id": {"value": "openehr"}, "code_string": "532"}}}}),
            ),
        ] {
            let id = format!("openEHR-EHR-{kind}.x.v1");
            let mut json = serde_json::json!({
                "_type": kind, "name": {"value": "n"}, "archetype_node_id": id,
                "archetype_details": {"archetype_id": {"value": id}, "rm_version": "1.1.0"},
                "language": {"terminology_id": {"value": "ISO_639-1"}, "code_string": "en"},
                "encoding": {"terminology_id": {"value": "IANA_character-sets"},
                             "code_string": "UTF-8"},
                "subject": {"_type": "PARTY_SELF"}, "protocol": bad,
            });
            for (k, v) in extra.as_object().unwrap() {
                json[k] = v.clone();
            }
            let entry: Entry = serde_json::from_value(json).unwrap();
            let paths: Vec<String> = entry
                .validate()
                .violations()
                .iter()
                .map(|v| v.path.clone())
                .collect();
            assert!(
                paths.iter().any(|p| p.starts_with("/protocol/items[0]")),
                "{kind}: the protocol was not checked: {paths:?}"
            );
            assert!(
                entry.care_entry().and_then(|c| c.protocol()).is_some(),
                "{kind}"
            );
        }
    }

    /// `A-135`, `L10.24`: a feeder audit's parties and other details are
    /// checked, and the builders and accessors that made them reachable agree.
    #[test]
    fn feeder_audit_parties_and_details_are_checked() {
        use crate::rm::common::{FeederAuditDetails, PartyIdentified, PartySelf};

        let nameless = serde_json::json!({"name": ""});
        let element: Element = serde_json::from_value(serde_json::json!({
            "name": {"value": "x"}, "archetype_node_id": "at0004",
            "value": {"_type": "DV_COUNT", "magnitude": 1},
            "feeder_audit": {"originating_system_audit": {
                "system_id": "lab.example.org",
                "location": nameless, "provider": nameless,
                "subject": {"_type": "PARTY_IDENTIFIED"},
                "other_details": {"_type": "ITEM_TREE", "name": {"value": "d"},
                    "archetype_node_id": "at0001",
                    "items": [{"_type": "ELEMENT", "name": {"value": "x"}, "archetype_node_id": "at0002"}]}
            }},
        }))
        .unwrap();
        let found: Vec<String> = element
            .validate()
            .violations()
            .iter()
            .map(|v| format!("{} {}", v.invariant, v.path))
            .collect();
        let base = "/feeder_audit/originating_system_audit";
        for want in [
            format!("Name_valid {base}/location"),
            format!("Name_valid {base}/provider"),
            format!("Basic_validity {base}/subject"),
        ] {
            assert!(found.contains(&want), "{want}: {found:?}");
        }
        assert!(
            found
                .iter()
                .any(|f| f.contains(&format!("{base}/other_details/items[0]"))),
            "{found:?}"
        );

        let lab = PartyIdentified::named("Lab").unwrap();
        let details = FeederAuditDetails::new("lab.example.org")
            .unwrap()
            .with_location(lab.clone())
            .with_provider(lab.clone())
            .with_subject(PartySelf::anonymous().into());
        assert_eq!(details.location(), Some(&lab));
        assert_eq!(details.provider(), Some(&lab));
        assert!(matches!(details.subject(), Some(PartyProxy::SelfParty(_))));

        let workflow = crate::base::ObjectRef::new(
            "local",
            "WORKFLOW",
            crate::base::ObjectId::HierObjectId(
                crate::base::HierObjectId::from_uid_str("6ba7b810-9dad-11d1-80b4-00c04fd430c8")
                    .unwrap(),
            ),
        )
        .unwrap();
        let attrs = EntryAttrs::about_subject(
            CodePhrase::new("ISO_639-1", "en").unwrap(),
            CodePhrase::new("IANA_character-sets", "UTF-8").unwrap(),
        );
        assert_eq!(attrs.workflow_id(), None);
        assert_eq!(
            attrs.with_workflow_id(workflow.clone()).workflow_id(),
            Some(&workflow)
        );
    }

    /// `A-121`, `L10.15`: `PARTICIPATION.time` is an interval too.
    #[test]
    fn a_reversed_participation_time_is_reported() {
        let at = |t: &str| DvDateTime::new(t).unwrap();
        let participation = crate::rm::common::Participation::new(
            DvText::new("performer").unwrap().into(),
            PartyIdentified::named("Dr A").unwrap().into(),
        )
        .with_time(
            Interval::closed(at("2026-07-31T09:00:00Z"), at("2026-07-31T10:00:00Z")).unwrap(),
        );
        let context = EventContext::new(at("2026-07-31T09:00:00Z"), "238")
            .unwrap()
            .with_participation(participation);
        assert!(context.validate().is_empty());
        let reversed: EventContext = edited(&context, |json| {
            let time = &mut json["participations"][0]["time"];
            let lower = time["lower"].take();
            time["lower"] = time["upper"].take();
            time["upper"] = lower;
        });
        let report = reversed.validate();
        let names: Vec<(&str, &str)> = report
            .violations()
            .iter()
            .map(|v| (v.invariant, v.path.as_str()))
            .collect();
        assert_eq!(names, [("Limits_consistent", "/participations[0]/time")]);
    }

    /// `A-110`, `L10.14`: a contribution and a revision history read from a
    /// document are checked, and so is a code phrase wherever it is held.
    #[test]
    fn contributions_histories_and_code_phrases_are_checked() {
        use crate::base::{HierObjectId, ObjectVersionId};
        use crate::rm::common::{Contribution, RevisionHistory, RevisionHistoryItem};

        let names = |report: &ValidationReport| -> Vec<(&str, String)> {
            report
                .violations()
                .iter()
                .map(|v| (v.invariant, v.path.clone()))
                .collect()
        };
        let audit = || {
            AuditDetails::new(
                "ehr1.example.org",
                DvDateTime::new("2026-08-01T09:00:00Z").unwrap(),
                terminology::audit_change_type::CREATION,
                PartyIdentified::named("Dr A").unwrap().into(),
            )
            .unwrap()
        };
        let version: ObjectVersionId = "87284370-2D4B-4E3D-A3F3-F303D2F4F34B::ehr1.example.org::1"
            .parse()
            .unwrap();

        let contribution = Contribution::from_version_ids(
            HierObjectId::from_uid_str("87284370-2D4B-4E3D-A3F3-F303D2F4F34B").unwrap(),
            vec![version.clone()],
            audit(),
        )
        .unwrap();
        assert!(contribution.validate().is_empty());
        let empty: Contribution = edited(&contribution, |json| {
            json["versions"] = serde_json::json!([]);
        });
        assert_eq!(
            names(&empty.validate()),
            [("Versions_valid", String::new())]
        );
        // "attestation" (code 666) is an audit change type and not one a
        // contribution may carry.
        let attested: Contribution = edited(&contribution, |json| {
            json["audit"]["change_type"]["value"] = "attestation".into();
            json["audit"]["change_type"]["defining_code"]["code_string"] = "666".into();
        });
        assert_eq!(
            names(&attested.validate()),
            [("Audit_change_type_valid", String::new())]
        );
        let unsigned: Contribution =
            edited(&contribution, |json| json["audit"]["system_id"] = "".into());
        assert_eq!(
            names(&unsigned.validate()),
            [("System_id_valid", "/audit".to_owned())]
        );

        let history = RevisionHistory::new(vec![
            RevisionHistoryItem::new(version, vec![audit()]).unwrap(),
        ])
        .unwrap();
        assert!(history.validate().is_empty());
        let blank: RevisionHistory = edited(&history, |json| json["items"] = serde_json::json!([]));
        assert_eq!(names(&blank.validate()), [("Items_valid", String::new())]);
        let unaudited: RevisionHistory = edited(&history, |json| {
            json["items"][0]["audits"] = serde_json::json!([]);
        });
        assert_eq!(
            names(&unaudited.validate()),
            [("Audit_valid", "/items[0]".to_owned())]
        );
        let unsigned: RevisionHistory = edited(&history, |json| {
            json["items"][0]["audits"][0]["system_id"] = "".into();
        });
        assert_eq!(
            names(&unsigned.validate()),
            [("System_id_valid", "/items[0]/audits[0]".to_owned())]
        );
    }

    /// `A-110`, `L10.14`: a code phrase held by a composition, an entry or a
    /// text.
    #[test]
    fn code_phrases_are_checked_where_they_are_held() {
        let names = |report: &ValidationReport| -> Vec<(&str, String)> {
            report
                .violations()
                .iter()
                .map(|v| (v.invariant, v.path.clone()))
                .collect()
        };
        let comp = composition();
        let before = comp.validate().len();
        for member in ["language", "territory"] {
            let broken: Composition = edited(&comp, |json| json[member]["code_string"] = "".into());
            let report = broken.validate();
            assert!(
                report.len() > before
                    && report
                        .violations()
                        .iter()
                        .any(|v| v.invariant == "Code_string_valid"),
                "COMPOSITION.{member}: {report:?}"
            );
        }
        let entry: Entry = serde_json::from_str(&entry_json(
            "EVALUATION",
            r#","data":{"_type":"ITEM_TREE","name":{"value":"d"},"archetype_node_id":"at0001","items":[]}"#,
        ))
        .unwrap();
        for member in ["language", "encoding"] {
            let broken: Entry = edited(&entry, |json| json[member]["code_string"] = "".into());
            assert!(
                broken
                    .validate()
                    .violations()
                    .iter()
                    .any(|v| v.invariant == "Code_string_valid"),
                "ENTRY.{member}"
            );
        }
        assert!(
            !entry
                .validate()
                .violations()
                .iter()
                .any(|v| v.invariant == "Code_string_valid")
        );
        for member in ["language", "encoding"] {
            let text: DataValue = serde_json::from_value(serde_json::json!({
                "_type": "DV_TEXT",
                "value": "x",
                member: {"terminology_id": {"value": "local"}, "code_string": ""},
            }))
            .unwrap();
            assert_eq!(
                names(&text.validate()),
                [("Code_string_valid", String::new())],
                "DV_TEXT.{member}"
            );
        }
    }

    /// `A-111`, `L10.14`: the code phrases of an encapsulated value.
    #[test]
    fn code_phrases_of_an_encapsulated_value_are_checked() {
        let empty = serde_json::json!({"terminology_id": {"value": "local"}, "code_string": ""});
        let full = serde_json::json!({"terminology_id": {"value": "local"}, "code_string": "x"});
        let parsable = serde_json::json!({"_type": "DV_PARSABLE", "value": "x", "formalism": "f"});
        let media = serde_json::json!({
            "_type": "DV_MULTIMEDIA",
            "uri": {"value": "https://example.org/x"},
            "size": 1,
            "media_type": {"terminology_id": {"value": "IANA_media-types"}, "code_string": "text/plain"},
        });
        let count = |json: &serde_json::Value| -> usize {
            serde_json::from_value::<DataValue>(json.clone())
                .unwrap()
                .validate()
                .violations()
                .iter()
                .filter(|v| v.invariant == "Code_string_valid")
                .count()
        };
        assert_eq!(count(&parsable), 0);
        assert_eq!(count(&media), 0, "{media}");
        for (base, members) in [
            (&parsable, &["charset", "language"][..]),
            (&media, &["charset", "language", "media_type"][..]),
        ] {
            for member in members {
                let mut broken = base.clone();
                broken[*member] = empty.clone();
                assert_eq!(count(&broken), 1, "{member} of {base}");
                let mut fine = base.clone();
                fine[*member] = full.clone();
                assert_eq!(count(&fine), 0, "{member} of {base}");
            }
        }
    }

    /// `A-113`, `L10.4`, `L10.5a`: an empty party is reported under openEHR's
    /// own name, at the attribute that holds it.
    #[test]
    fn an_empty_party_is_reported_as_party_identified_basic_validity() {
        let comp = composition();
        let before = comp.validate().len();
        let nobody: Composition = edited(&comp, |json| {
            json["composer"] = serde_json::json!({"_type": "PARTY_IDENTIFIED"});
        });
        let report = nobody.validate();
        assert_eq!(report.len(), before + 1, "{report:?}");
        assert!(
            report
                .violations()
                .iter()
                .any(|v| v.class == "PARTY_IDENTIFIED"
                    && v.invariant == "Basic_validity"
                    && v.path == "/composer"),
            "{report:?}"
        );
    }

    /// `D3.24a`, `D3.24b`, `Range_is_simple`, `A-105`: the `DV_ORDERED` checks reach dates, times and
    /// durations, as values and as the endpoints of a reference range.
    #[test]
    fn temporal_values_get_the_ordered_checks() {
        let flag = serde_json::json!({
            "terminology_id": {"value": "openehr_normal_statuses"},
            "code_string": "INVENTED",
        });
        for (class, value) in [
            ("DV_DATE", "2026-07-31"),
            ("DV_TIME", "09:15:00Z"),
            ("DV_DATE_TIME", "2026-07-31T09:15:00Z"),
            ("DV_DURATION", "P1D"),
        ] {
            let plain = serde_json::json!({"_type": class, "value": value});
            let mut flagged = plain.clone();
            flagged["normal_status"] = flag.clone();
            let report = serde_json::from_value::<DataValue>(flagged)
                .unwrap()
                .validate();
            assert!(
                report
                    .violations()
                    .iter()
                    .any(|v| v.invariant == "Normal_status_validity"),
                "{class}: {report:?}"
            );

            let range = |lower: &serde_json::Value| {
                serde_json::json!({
                    "lower": lower, "upper": plain.clone(),
                    "lower_included": true, "upper_included": true,
                    "lower_unbounded": false, "upper_unbounded": false,
                })
            };
            let mut nested = plain.clone();
            nested["normal_range"] = range(&plain);
            let mut outer = plain.clone();
            outer["other_reference_ranges"] =
                serde_json::json!([{"meaning": {"value": "x"}, "range": range(&nested)}]);
            let report = serde_json::from_value::<DataValue>(outer)
                .unwrap()
                .validate();
            assert!(
                report
                    .violations()
                    .iter()
                    .any(|v| v.invariant == "Range_is_simple"),
                "{class}: {report:?}"
            );
        }
    }

    /// A valid JSON number beyond `f64` keeps its text (`D3.18g`) and has no
    /// finite magnitude, which is what `Magnitude_finite` reports.
    #[test]
    fn a_magnitude_beyond_f64_is_reported() {
        let value: DataValue =
            serde_json::from_str(r#"{"_type":"DV_QUANTITY","magnitude":1e999,"units":"mg"}"#)
                .unwrap();
        assert!(
            value
                .validate()
                .violations()
                .iter()
                .any(|v| v.invariant == "Magnitude_finite")
        );
    }
}
