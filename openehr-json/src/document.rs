//! Reading a document by its top-level `_type` (`FC5`), validating it, and
//! writing it back.

use openehr::ValidationReport;
use openehr::rm::common::Contribution;
use openehr::rm::common::Version;
use openehr::rm::demographic::Party;
use openehr::rm::ehr::{Composition, Ehr, EhrStatus, Folder};
use openehr::security::access::EhrAccess;
use openehr::validation::{Context, Validate};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

/// Every top-level `_type` [`read()`] accepts.
///
/// Each one is a class that `openehr` both deserializes and validates. A class
/// it deserializes and does not validate would be a document this crate could
/// only ever call clean by not looking (`FC5`), so none is here: `VERSIONED_OBJECT`
/// is left out because canonical JSON does not exchange it as a document.
pub const CLASSES: [&str; 13] = [
    "COMPOSITION",
    "EHR_STATUS",
    "FOLDER",
    "EHR",
    "CONTRIBUTION",
    "EHR_ACCESS",
    "PERSON",
    "ORGANISATION",
    "GROUP",
    "AGENT",
    "ROLE",
    "ORIGINAL_VERSION",
    "IMPORTED_VERSION",
];

/// Why a text was not read as a document.
///
/// No variant carries a value taken from the document except
/// [`ReadError::UnknownType`]'s class name, and that is cut to 64 characters:
/// the documents are clinical records, and an error message is the place
/// protected health information leaks from first (the same commitment
/// `openehr::error` makes). A `serde_json` message that quotes the input has
/// every quoted span replaced by `…`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReadError {
    /// The bytes are not UTF-8, which JSON requires (RFC 8259 §8.1).
    #[error("not UTF-8, so not JSON (the first invalid byte is at offset {valid_up_to})")]
    NotUtf8 {
        /// How many leading bytes were valid UTF-8.
        valid_up_to: usize,
    },
    /// The text does not parse as JSON.
    #[error("not JSON: {reason} (line {line}, column {column})")]
    NotJson {
        /// What the parser objected to, quoted spans removed.
        reason: String,
        /// 1-based line of the failure.
        line: usize,
        /// 1-based column of the failure.
        column: usize,
    },
    /// The text is JSON but not an object, so it cannot be an RM document.
    #[error("not a JSON object: the document is {found}")]
    NotAnObject {
        /// What it is instead: `an array`, `a string`, ….
        found: &'static str,
    },
    /// An object that must name its class has no `_type` member.
    #[error("no _type at {}", where_(pointer))]
    NoType {
        /// JSON pointer of the object (empty for the document itself).
        pointer: String,
    },
    /// `_type` is present and is not a string.
    #[error("_type at {} is not a string", where_(pointer))]
    TypeNotString {
        /// JSON pointer of the object carrying it.
        pointer: String,
    },
    /// `_type` names a class this crate does not read there.
    #[error(
        "_type {name:?} at {} is not a class this reads (it reads {})",
        where_(pointer),
        expected
    )]
    UnknownType {
        /// JSON pointer of the object carrying it.
        pointer: String,
        /// The class named, cut to 64 characters.
        name: String,
        /// The classes that would have been read there.
        expected: &'static str,
    },
    /// The class was recognised, and `openehr`'s reader for it refused the
    /// document.
    #[error("not a readable {class}: {reason} (line {line}, column {column})")]
    Unreadable {
        /// The class it was read as.
        class: &'static str,
        /// `openehr`'s reason, quoted spans removed.
        reason: String,
        /// 1-based line of the failure.
        line: usize,
        /// 1-based column of the failure.
        column: usize,
    },
}

/// The pointer as a reader would want it: the root has the empty pointer,
/// which prints as nothing at all.
fn where_(pointer: &str) -> &str {
    if pointer.is_empty() {
        "the document root"
    } else {
        pointer
    }
}

/// Writing a document failed: `serde_json` could not serialise a value.
///
/// No RM type `openehr` defines does this today, but the signature says it
/// can, and a library that turned it into a panic would be trading an error a
/// caller can handle for one it cannot.
#[derive(Debug, thiserror::Error)]
#[error("the document could not be written: {0}")]
pub struct WriteError(#[from] serde_json::Error);

/// What `serde_json` said, with every quoted or backticked span — which is where
/// it echoes the input — replaced by `…`, and the position, which callers
/// get separately, removed. The same collapsing `openehr/tests/json_corpus.rs`
/// applies to categorise a corpus run.
pub(crate) fn redact(error: &serde_json::Error) -> String {
    redact_text(&error.to_string())
}

/// [`redact`] on the text. The marker goes in where a quotation *opens*, so a
/// quotation that never closes is still marked rather than silently cut off.
fn redact_text(text: &str) -> String {
    let head = text.split(" at line ").next().unwrap_or(text);
    let mut out = String::new();
    let mut quoted = false;
    for c in head.chars() {
        if c == '`' || c == '"' {
            quoted = !quoted;
            if quoted {
                out.push('…');
            }
        } else if !quoted {
            out.push(c);
        }
    }
    out
}

/// The data of a version that carries none.
///
/// A deleted version has no `data`, and so nothing says what class it would
/// have held. Reading it as a `VERSION<COMPOSITION>` would invent that; this type
/// is the honest `T` for "no data". It is never constructed by [`read()`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoData;

impl Serialize for NoData {
    /// Writes `null`; unreachable through [`read()`], which never holds one.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_unit()
    }
}

impl<'de> Deserialize<'de> for NoData {
    /// Always refuses: [`read()`] chooses this type only when `data` is absent or
    /// `null`, and serde never asks for it then.
    fn deserialize<D: Deserializer<'de>>(_: D) -> Result<Self, D::Error> {
        Err(serde::de::Error::custom(
            "a version read as carrying no data has data",
        ))
    }
}

impl Validate for NoData {
    /// Adds nothing, because there is nothing: a version without data has
    /// every invariant it has checked by `openehr`'s `Validate for Version<T>`,
    /// which never reaches its `data` when there is none. This crate adds no
    /// rule (`FC1`).
    fn visit(&self, _: &mut Context) {}
}

/// A `VERSION` read as a document, by the class of the data it holds.
#[derive(Debug, Clone, PartialEq)]
pub enum VersionDocument {
    /// A version of a `COMPOSITION`.
    Composition(Box<Version<Composition>>),
    /// A version of an `EHR_STATUS`.
    EhrStatus(Box<Version<EhrStatus>>),
    /// A version of a `FOLDER`.
    Folder(Box<Version<Folder>>),
    /// A version of an `EHR_ACCESS`.
    EhrAccess(Box<Version<EhrAccess>>),
    /// A version of a demographic `PARTY`.
    Party(Box<Version<Party>>),
    /// A version with no data — a deleted one, typically.
    NoData(Box<Version<NoData>>),
}

/// The classes a version's `data` may name.
const VERSION_DATA: &str =
    "COMPOSITION, EHR_STATUS, FOLDER, EHR_ACCESS, PERSON, ORGANISATION, GROUP, AGENT, ROLE";

/// A canonical openEHR JSON document, read as the class its `_type` names.
#[derive(Debug, Clone, PartialEq)]
pub enum Document {
    /// `COMPOSITION`.
    Composition(Box<Composition>),
    /// `EHR_STATUS`.
    EhrStatus(Box<EhrStatus>),
    /// `FOLDER`.
    Folder(Box<Folder>),
    /// `EHR`.
    Ehr(Box<Ehr>),
    /// `CONTRIBUTION`.
    Contribution(Box<Contribution>),
    /// `EHR_ACCESS`.
    EhrAccess(Box<EhrAccess>),
    /// `PERSON`, `ORGANISATION`, `GROUP`, `AGENT` or `ROLE`.
    Party(Box<Party>),
    /// `ORIGINAL_VERSION` or `IMPORTED_VERSION`.
    Version(VersionDocument),
}

impl Document {
    /// The class of the document, as its `_type` names it.
    #[must_use]
    pub fn class(&self) -> &'static str {
        match self {
            Self::Composition(_) => "COMPOSITION",
            Self::EhrStatus(_) => "EHR_STATUS",
            Self::Folder(_) => "FOLDER",
            Self::Ehr(_) => "EHR",
            Self::Contribution(_) => "CONTRIBUTION",
            Self::EhrAccess(_) => "EHR_ACCESS",
            Self::Party(p) => p.type_name(),
            Self::Version(v) => v.class(),
        }
    }

    /// For a version, the class of the data it holds; `None` for a version
    /// with no data and for every other document.
    #[must_use]
    pub fn data_class(&self) -> Option<&'static str> {
        match self {
            Self::Version(v) => v.data_class(),
            _ => None,
        }
    }

    /// Checks the Reference Model's invariants, with `openehr`'s [`Validate`]
    /// and nothing else (`FC1`).
    ///
    /// A document read from JSON was built by serde, which calls no
    /// constructor, so this is the only check it has had (`lib:A-23`).
    #[must_use]
    pub fn validate(&self) -> ValidationReport {
        match self {
            Self::Composition(d) => d.validate(),
            Self::EhrStatus(d) => d.validate(),
            Self::Folder(d) => d.validate(),
            Self::Ehr(d) => d.validate(),
            Self::Contribution(d) => d.validate(),
            Self::EhrAccess(d) => d.validate(),
            Self::Party(d) => d.validate(),
            Self::Version(v) => v.validate(),
        }
    }

    /// The document as the JSON value [`write()`] prints.
    ///
    /// This is `openehr`'s serialisation, with one addition: a `_type` where
    /// `openehr` writes none and canonical JSON needs one. `openehr` writes no
    /// `_type` on an `EHR`, a `CONTRIBUTION` or an `EHR_ACCESS` (their declared
    /// type is concrete wherever they are nested), and a document is only read
    /// here because its `_type` said what it was, so writing it without one
    /// would make a document this crate could not read back. The same holds for
    /// a version's `data`, whose declared type `T` is abstract.
    ///
    /// # Errors
    ///
    /// [`WriteError`] if `serde_json` cannot serialise a value.
    pub fn to_value(&self) -> Result<Value, WriteError> {
        let class = self.class();
        match self {
            Self::Composition(d) => to_value_typed(d, class),
            Self::EhrStatus(d) => to_value_typed(d, class),
            Self::Folder(d) => to_value_typed(d, class),
            Self::Ehr(d) => to_value_typed(d, class),
            Self::Contribution(d) => to_value_typed(d, class),
            Self::EhrAccess(d) => to_value_typed(d, class),
            Self::Party(d) => to_value_typed(d, class),
            Self::Version(v) => v.to_value(),
        }
    }
}

impl VersionDocument {
    fn class(&self) -> &'static str {
        let original = match self {
            Self::Composition(v) => matches!(**v, Version::Original(_)),
            Self::EhrStatus(v) => matches!(**v, Version::Original(_)),
            Self::Folder(v) => matches!(**v, Version::Original(_)),
            Self::EhrAccess(v) => matches!(**v, Version::Original(_)),
            Self::Party(v) => matches!(**v, Version::Original(_)),
            Self::NoData(v) => matches!(**v, Version::Original(_)),
        };
        if original {
            "ORIGINAL_VERSION"
        } else {
            "IMPORTED_VERSION"
        }
    }

    fn data_class(&self) -> Option<&'static str> {
        match self {
            Self::Composition(_) => Some("COMPOSITION"),
            Self::EhrStatus(_) => Some("EHR_STATUS"),
            Self::Folder(_) => Some("FOLDER"),
            Self::EhrAccess(_) => Some("EHR_ACCESS"),
            Self::Party(v) => v.data().map(Party::type_name),
            Self::NoData(_) => None,
        }
    }

    fn validate(&self) -> ValidationReport {
        match self {
            Self::Composition(v) => v.validate(),
            Self::EhrStatus(v) => v.validate(),
            Self::Folder(v) => v.validate(),
            Self::EhrAccess(v) => v.validate(),
            Self::Party(v) => v.validate(),
            Self::NoData(v) => v.validate(),
        }
    }

    fn to_value(&self) -> Result<Value, WriteError> {
        let mut value = match self {
            Self::Composition(v) => to_value_of(v)?,
            Self::EhrStatus(v) => to_value_of(v)?,
            Self::Folder(v) => to_value_of(v)?,
            Self::EhrAccess(v) => to_value_of(v)?,
            Self::Party(v) => to_value_of(v)?,
            Self::NoData(v) => to_value_of(v)?,
        };
        // The data's own `_type`: see `Document::to_value`. `Version` is
        // internally tagged, so the version's `_type` is already there.
        if let (Some(class), Some(data)) =
            (self.data_class(), value.pointer_mut(self.data_pointer()))
        {
            with_type(data, class);
        }
        Ok(value)
    }

    /// Where the data sits: an imported version wraps the original in `item`.
    fn data_pointer(&self) -> &'static str {
        if self.class() == "ORIGINAL_VERSION" {
            "/data"
        } else {
            "/item/data"
        }
    }
}

/// Serialises a value, mapping `serde_json`'s error to [`WriteError`].
pub(crate) fn to_value_of<T: Serialize>(value: &T) -> Result<Value, WriteError> {
    Ok(serde_json::to_value(value)?)
}

/// Serialises a document and makes sure its root names its class.
fn to_value_typed<T: Serialize>(value: &T, class: &'static str) -> Result<Value, WriteError> {
    let mut value = to_value_of(value)?;
    with_type(&mut value, class);
    Ok(value)
}

/// Puts `_type` first in an object that has none. An object that has one
/// keeps it, even if it disagreed — but none can, since [`read()`] dispatched on it.
fn with_type(value: &mut Value, class: &'static str) {
    if let Value::Object(map) = value
        && !map.contains_key("_type")
    {
        let mut typed = Map::new();
        typed.insert("_type".to_owned(), Value::String(class.to_owned()));
        typed.append(map);
        *map = typed;
    }
}

/// What kind of JSON value this is, for [`ReadError::NotAnObject`].
fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

/// The `_type` of the object at `pointer`.
fn type_at<'a>(object: &'a Map<String, Value>, pointer: &str) -> Result<&'a str, ReadError> {
    match object.get("_type") {
        None => Err(ReadError::NoType {
            pointer: pointer.to_owned(),
        }),
        Some(Value::String(name)) => Ok(name),
        Some(_) => Err(ReadError::TypeNotString {
            pointer: pointer.to_owned(),
        }),
    }
}

fn unknown(pointer: &str, name: &str, expected: &'static str) -> ReadError {
    ReadError::UnknownType {
        pointer: pointer.to_owned(),
        name: name.chars().take(64).collect(),
        expected,
    }
}

/// Reads `text` as `T` with `openehr`'s own reader. Read from the text, not
/// from the parsed `Value`, so that what `openehr` sees is exactly what any
/// caller of `serde_json::from_str` would give it.
fn typed<T: DeserializeOwned>(text: &str, class: &'static str) -> Result<T, ReadError> {
    serde_json::from_str(text).map_err(|e| ReadError::Unreadable {
        class,
        reason: redact(&e),
        line: e.line(),
        column: e.column(),
    })
}

/// Reads a document, keeping the parsed input beside it for the lossless
/// check (`FC5a`).
pub(crate) fn read_with_input(text: &str) -> Result<(Value, Document), ReadError> {
    let input: Value = serde_json::from_str(text).map_err(|e| ReadError::NotJson {
        reason: redact(&e),
        line: e.line(),
        column: e.column(),
    })?;
    let Value::Object(object) = &input else {
        return Err(ReadError::NotAnObject {
            found: kind(&input),
        });
    };
    let class = type_at(object, "")?;
    let document = match class {
        "COMPOSITION" => Document::Composition(typed(text, "COMPOSITION")?),
        "EHR_STATUS" => Document::EhrStatus(typed(text, "EHR_STATUS")?),
        "FOLDER" => Document::Folder(typed(text, "FOLDER")?),
        "EHR" => Document::Ehr(typed(text, "EHR")?),
        "CONTRIBUTION" => Document::Contribution(typed(text, "CONTRIBUTION")?),
        "EHR_ACCESS" => Document::EhrAccess(typed(text, "EHR_ACCESS")?),
        "PERSON" | "ORGANISATION" | "GROUP" | "AGENT" | "ROLE" => {
            Document::Party(typed(text, "PARTY")?)
        }
        "ORIGINAL_VERSION" => Document::Version(read_version(text, &input, "/data")?),
        "IMPORTED_VERSION" => Document::Version(read_version(text, &input, "/item/data")?),
        other => {
            return Err(unknown(
                "",
                other,
                "COMPOSITION, EHR_STATUS, FOLDER, EHR, CONTRIBUTION, EHR_ACCESS, PERSON, \
                 ORGANISATION, GROUP, AGENT, ROLE, ORIGINAL_VERSION, IMPORTED_VERSION",
            ));
        }
    };
    Ok((input, document))
}

/// Reads a version by the class of its data, found at `pointer`.
fn read_version(text: &str, input: &Value, pointer: &str) -> Result<VersionDocument, ReadError> {
    let data = match input.pointer(pointer) {
        // Absent or `null`: nothing says what class the data would have been.
        None | Some(Value::Null) => return Ok(VersionDocument::NoData(typed(text, "VERSION")?)),
        Some(Value::Object(data)) => data,
        // A string or a number where the data should be carries no `_type`,
        // and naming that is more use than a reader's type error.
        Some(_) => {
            return Err(ReadError::NoType {
                pointer: pointer.to_owned(),
            });
        }
    };
    Ok(match type_at(data, pointer)? {
        "COMPOSITION" => VersionDocument::Composition(typed(text, "VERSION<COMPOSITION>")?),
        "EHR_STATUS" => VersionDocument::EhrStatus(typed(text, "VERSION<EHR_STATUS>")?),
        "FOLDER" => VersionDocument::Folder(typed(text, "VERSION<FOLDER>")?),
        "EHR_ACCESS" => VersionDocument::EhrAccess(typed(text, "VERSION<EHR_ACCESS>")?),
        "PERSON" | "ORGANISATION" | "GROUP" | "AGENT" | "ROLE" => {
            VersionDocument::Party(typed(text, "VERSION<PARTY>")?)
        }
        other => return Err(unknown(pointer, other, VERSION_DATA)),
    })
}

/// Reads a canonical openEHR JSON document as the class its top-level
/// `_type` names (`FC5`).
///
/// The reader is `openehr`'s: this function only chooses which one. For a
/// version, it chooses by the `_type` of the version's `data` (of `item.data`
/// for an `IMPORTED_VERSION`); a version with no data is read with [`NoData`].
///
/// Reading does not validate. Call [`Document::validate`], or use [`crate::check`],
/// which does both and the lossless comparison too.
///
/// # Errors
///
/// [`ReadError`], naming why: not JSON, not an object, no `_type`, a `_type` that
/// is not a string or not a class read here, or `openehr`'s refusal.
///
/// # Examples
///
/// ```
/// use openehr_json::{read, ReadError};
///
/// let error = read(r#"{"name": {"value": "x"}}"#).unwrap_err();
/// assert_eq!(error, ReadError::NoType { pointer: String::new() });
/// assert_eq!(error.to_string(), "no _type at the document root");
/// ```
pub fn read(text: &str) -> Result<Document, ReadError> {
    read_with_input(text).map(|(_, document)| document)
}

/// Writes a document as canonical openEHR JSON, **pretty-printed** with
/// two-space indentation, members in the order `openehr` declares them.
///
/// Pretty, because this is the form a person reads and a `diff` compares: the
/// command line's `canonical` prints it. It is deterministic — one document,
/// one text — but it is not the digest form. The bytes a digest is taken over
/// are `openehr::security::canonical`'s (sorted keys, no whitespace), and this
/// crate does not offer a second definition of them.
///
/// # Errors
///
/// [`WriteError`] if `serde_json` cannot serialise a value.
pub fn write(document: &Document) -> Result<String, WriteError> {
    document.to_value().map(|value| format!("{value:#}"))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// A map keyed by pairs has no JSON form, so it is the one way to make
    /// `serde_json` refuse to serialise.
    fn unserialisable() -> BTreeMap<(u8, u8), u8> {
        BTreeMap::from([((1, 2), 3)])
    }

    #[test]
    fn a_value_serde_json_cannot_write_is_a_write_error() {
        let error = to_value_of(&unserialisable()).unwrap_err();
        assert!(
            error
                .to_string()
                .starts_with("the document could not be written: ")
        );
        assert!(to_value_typed(&unserialisable(), "X").is_err());
    }

    #[test]
    fn no_data_writes_null_and_never_reads() {
        assert_eq!(serde_json::to_value(NoData).unwrap(), Value::Null);
        let error = serde_json::from_value::<NoData>(Value::Null).unwrap_err();
        assert!(error.to_string().contains("has data"));
        assert!(NoData.validate().is_empty());
    }

    #[test]
    fn redaction_removes_every_quoted_span_and_the_position() {
        let error = serde_json::from_str::<u8>(r#""secret""#).unwrap_err();
        assert_eq!(redact(&error), "invalid type: string …, expected u8");
        let error = serde_json::from_str::<Value>("{").unwrap_err();
        assert_eq!(redact(&error), "EOF while parsing an object");
        // A quotation that never closes is marked where it opens.
        assert_eq!(redact_text("got `secret"), "got …");
        assert_eq!(redact_text("a `b` c \"d\" e"), "a … c … e");
    }

    #[test]
    fn with_type_puts_the_class_first_and_keeps_one_already_there() {
        let mut value = serde_json::json!({"a": 1});
        with_type(&mut value, "X");
        assert_eq!(value.to_string(), r#"{"_type":"X","a":1}"#);
        let mut value = serde_json::json!({"a": 1, "_type": "Y"});
        with_type(&mut value, "X");
        assert_eq!(value.to_string(), r#"{"a":1,"_type":"Y"}"#);
        let mut value = serde_json::json!([1]);
        with_type(&mut value, "X");
        assert_eq!(value.to_string(), "[1]");
    }

    #[test]
    fn every_kind_of_value_is_named() {
        let names: Vec<&str> = [
            serde_json::json!(null),
            serde_json::json!(true),
            serde_json::json!(1),
            serde_json::json!("s"),
            serde_json::json!([]),
            serde_json::json!({}),
        ]
        .iter()
        .map(kind)
        .collect();
        assert_eq!(
            names,
            [
                "null",
                "a boolean",
                "a number",
                "a string",
                "an array",
                "an object"
            ]
        );
    }

    #[test]
    fn the_root_is_named_in_words() {
        assert_eq!(where_(""), "the document root");
        assert_eq!(where_("/data"), "/data");
    }
}
