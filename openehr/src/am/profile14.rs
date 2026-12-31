//! What the constraint types of openEHR's ADL 1.4 profile say in AOM2.
//!
//! An archetype (`K15.52`) and an operational template (`K15.53`) spell
//! `C_CODE_PHRASE`, `C_DV_QUANTITY`, `C_DV_ORDINAL` and slots differently and mean
//! the same, so both readers build them here. The reader that
//! knows the place adds it to an error.

use crate::am::constraint::{
    ArchetypeSlot, CAttribute, CComplexObject, CObject, CPrimitive, CPrimitiveObject,
    is_c_string_pattern,
};
use crate::am::pattern::is_any;
use crate::base::{Interval, Real};
use crate::error::ParseError;

/// A string that AOM2 will compare, and not read as an expression.
pub(super) fn literal(value: String) -> Result<String, ParseError> {
    if is_c_string_pattern(&value) {
        return Err(ParseError::new(
            "C_STRING",
            "would read as a regular expression in AOM2 (K15.9)",
            &value,
        ));
    }
    Ok(value)
}

/// What holds a `CODE_PHRASE` to a terminology and to codes in it.
pub(super) fn code_phrase(
    terminology: Option<String>,
    codes: Vec<String>,
) -> Result<Vec<CAttribute>, ParseError> {
    let mut attributes = Vec::new();
    if let Some(terminology) = terminology {
        let mut list = vec![literal(terminology.clone())?];
        // `name(version)` is a version of the terminology a bare name means.
        if !terminology.contains('(') {
            let mut any_version = String::from("/");
            for c in terminology.chars() {
                if c.is_ascii_punctuation() {
                    any_version.push('\\');
                }
                any_version.push(c);
            }
            any_version.push_str(r"\(.*\)/");
            list.push(any_version);
        }
        let value = leaf("value", CPrimitive::String { list })?;
        let id = object("TERMINOLOGY_ID", vec![value])?;
        attributes.push(single("terminology_id", id)?);
    }
    if !codes.is_empty() {
        let list = codes.into_iter().map(literal).collect::<Result<_, _>>()?;
        attributes.push(leaf("code_string", CPrimitive::String { list })?);
    }
    Ok(attributes)
}

/// One entry of a `C_DV_QUANTITY`: units, and what they may hold.
pub(super) fn quantity(
    units: String,
    magnitude: Option<Interval<Real>>,
    precision: Option<Interval<i64>>,
) -> Result<Vec<CAttribute>, ParseError> {
    let mut attributes = Vec::new();
    if magnitude.is_some() {
        let list = Vec::new();
        let constraint = CPrimitive::Real {
            list,
            range: magnitude,
        };
        attributes.push(leaf("magnitude", constraint)?);
    }
    if precision.is_some() {
        let list = Vec::new();
        let constraint = CPrimitive::Integer {
            list,
            range: precision,
        };
        attributes.push(leaf("precision", constraint)?);
    }
    let list = vec![literal(units)?];
    attributes.push(leaf("units", CPrimitive::String { list })?);
    Ok(attributes)
}

/// A `C_DV_QUANTITY` that names only a property. Which units measure it is openEHR's
/// terminology to say, so it is carried unchecked.
pub(super) fn any_unit_of(terminology: &str, code: &str) -> Result<Vec<CAttribute>, ParseError> {
    let constraint = CPrimitive::Unsupported {
        rm_type_name: "C_DV_QUANTITY.property".to_owned(),
        source: format!("[{terminology}::{code}]"),
    };
    Ok(vec![leaf("units", constraint)?])
}

/// One entry of a `C_DV_ORDINAL` or `C_DV_SCALE`: a value and the code of its symbol.
pub(super) fn ordinal(
    value: CPrimitive,
    terminology: String,
    code: String,
) -> Result<Vec<CAttribute>, ParseError> {
    let phrase = object("CODE_PHRASE", code_phrase(Some(terminology), vec![code])?)?;
    let symbol = object("DV_CODED_TEXT", vec![single("defining_code", phrase)?])?;
    Ok(vec![leaf("value", value)?, single("symbol", symbol)?])
}

pub(super) fn object(class: &str, attributes: Vec<CAttribute>) -> Result<CObject, ParseError> {
    CComplexObject::new(class, None, None, attributes).map(CObject::Complex)
}

pub(super) fn single(name: &str, child: CObject) -> Result<CAttribute, ParseError> {
    CAttribute::single(name, None, vec![child])
}

/// An attribute that holds one primitive value.
pub(super) fn leaf(name: &str, constraint: CPrimitive) -> Result<CAttribute, ParseError> {
    let class = match constraint {
        CPrimitive::Integer { .. } => "Integer",
        CPrimitive::Real { .. } => "Real",
        _ => "String",
    };
    let value = CPrimitiveObject::new(class, None, constraint);
    single(name, CObject::Primitive(value))
}

/// The assertion that an archetype's identifier matches `pattern`, delimiters and all.
pub(super) fn identifier_matches(pattern: &str) -> String {
    format!("archetype_id/value matches {{{pattern}}}")
}

/// Fills in what the assertions of a slot mean. Every one "must be met" (ADL 1.4,
/// *Archetype Slots*), and ADL 2 binds a pair only (`K15.46`).
pub(super) fn slot(
    mut slot: ArchetypeSlot,
    mut includes: Vec<String>,
    mut excludes: Vec<String>,
    mut note: impl FnMut(&str),
) -> ArchetypeSlot {
    let any = identifier_matches("/.*/");
    let open = |all: &[String]| {
        all.iter().any(|one| {
            one.strip_prefix("archetype_id/value matches {")
                .and_then(|rest| rest.strip_suffix('}'))
                .is_some_and(is_any)
        })
    };
    if excludes.is_empty() && !includes.is_empty() && !open(&includes) {
        excludes.push(any);
        note("a slot that only includes excludes everything else (ADL 1.4)");
    } else if includes.is_empty() && open(&excludes) {
        slot = slot.closed();
        note("closed a slot that excludes every archetype");
    } else if includes.is_empty() && !excludes.is_empty() {
        includes.push(any);
        note("a slot that only excludes includes everything else (ADL 1.4)");
    }
    slot.includes = includes;
    slot.excludes = excludes;
    slot
}
