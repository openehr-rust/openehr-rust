//! The operational templates a deployment holds its records to (`db:H5.26`).
//!
//! A [`Store`](crate::Store) does not consult these: which templates a
//! deployment holds is not in its database. A caller that commits asks
//! [`Templates::admit`] first.

use crate::{Result, StoreError};
use openehr::am::{IngestedOpt14, Opt14Error, Unchecked, parse_opt14_xml, validate_against_opt};
use openehr::path::Pathable as _;
use openehr::rm::common::{Locatable as _, Version};
use openehr::rm::ehr::Composition;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// How many violations a refusal names. The rest are counted.
const NAMED: usize = 20;

/// A set of operational templates, by `template_id`.
///
/// # Examples
///
/// ```
/// use openehr_store::{StoreError, Templates, conformance};
///
/// // The sample version names no template, so a deployment that holds its
/// // records to templates does not take it.
/// let version = conformance::sample_version(1, None, 0);
/// let refused = Templates::default().admit(&version).unwrap_err();
/// assert!(matches!(refused, StoreError::NotAdmitted { .. }));
/// ```
#[derive(Debug, Clone, Default)]
pub struct Templates {
    by_id: BTreeMap<String, IngestedOpt14>,
}

/// Why a template was not taken.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TemplateError {
    /// The source is not an OPT 1.4 template that can be read.
    #[error(transparent)]
    Unread(#[from] Opt14Error),
    /// Another template has this `template_id`. Which was meant is not known.
    #[error("a template with the id `{0}` is already held")]
    Duplicate(String),
}

impl Templates {
    /// Reads an OPT 1.4 template and holds it, returning its `template_id`.
    ///
    /// # Errors
    ///
    /// [`TemplateError`] if it cannot be read whole (`lib:K15.53`), or its id is
    /// already held. The set is then as it was.
    pub fn add_opt14(&mut self, source: &str) -> std::result::Result<String, TemplateError> {
        let read = parse_opt14_xml(source)?;
        if self.by_id.contains_key(&read.template_id) {
            return Err(TemplateError::Duplicate(read.template_id));
        }
        let id = read.template_id.clone();
        self.by_id.insert(id.clone(), read);
        Ok(id)
    }

    /// The `template_id` of each template held, in order.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.by_id.keys().map(String::as_str)
    }

    /// The template with this `template_id`, spelled exactly.
    #[must_use]
    pub fn get(&self, template_id: &str) -> Option<&IngestedOpt14> {
        self.by_id.get(template_id)
    }

    /// Whether `version` may be committed under these templates.
    ///
    /// What is returned was asked for by the template and could not be decided:
    /// an empty list is a full check. A version that records a deletion holds
    /// nothing to check.
    ///
    /// # Errors
    ///
    /// [`StoreError::NotAdmitted`] if the composition names no template, names one
    /// that is not held, or breaks the one it names.
    pub fn admit(&self, version: &Version<Composition>) -> Result<Vec<Unchecked>> {
        let refused = |reason: String| Err(StoreError::NotAdmitted { reason });
        let Some(composition) = version.data() else {
            return Ok(Vec::new());
        };
        let Some(id) = composition
            .archetype_details()
            .and_then(|details| details.template_id())
        else {
            return refused("it names no template".to_owned());
        };
        // The id is the caller's text, so it is not repeated (`X11.7`).
        let Some(template) = self.get(id.as_str()) else {
            return refused("it names a template that is not held here".to_owned());
        };
        let report = validate_against_opt(&template.opt, composition.as_node());
        let violations = report.violations();
        if violations.is_empty() {
            return Ok(report.unchecked().to_vec());
        }
        let mut reason = format!("it breaks template `{}`", template.template_id);
        for (at, violation) in violations.iter().take(NAMED).enumerate() {
            let mark = if at == 0 { ':' } else { ';' };
            let _ = write!(
                reason,
                "{mark} {} at {}",
                violation.constraint(),
                violation.archetype_path()
            );
        }
        if let Some(more @ 1..) = violations.len().checked_sub(NAMED) {
            let _ = write!(reason, "; and {more} more");
        }
        refused(reason)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::{NAMED, TemplateError, Templates};
    use crate::StoreError;
    use crate::conformance::{sample_template, sample_version};
    use openehr::rm::common::Version;
    use openehr::rm::ehr::Composition;

    /// The sample version, which is named "Encounter", naming `template`.
    fn naming(template: &str) -> Version<Composition> {
        let mut json = serde_json::to_value(sample_version(1, None, 0)).unwrap();
        json["data"]["name"]["value"] = "Encounter".into();
        json["data"]["archetype_details"]["template_id"] = serde_json::json!({"value": template});
        serde_json::from_value(json).unwrap()
    }

    fn held(source: &str) -> Templates {
        let mut templates = Templates::default();
        templates.add_opt14(source).unwrap();
        templates
    }

    fn refusal(templates: &Templates, version: &Version<Composition>) -> String {
        let error = templates.admit(version).unwrap_err();
        assert!(matches!(error, StoreError::NotAdmitted { .. }), "{error:?}");
        error.to_string()
    }

    #[test]
    fn a_composition_its_template_admits_is_admitted_in_full() {
        let templates = held(&sample_template("visit", "Encounter"));
        assert_eq!(templates.ids().collect::<Vec<_>>(), ["visit"]);
        assert_eq!(templates.get("visit").unwrap().template_id, "visit");
        assert!(templates.get("Visit").is_none());
        assert_eq!(templates.admit(&naming("visit")).unwrap(), []);
    }

    #[test]
    fn a_composition_its_template_does_not_admit_is_refused_with_the_rule() {
        let templates = held(&sample_template("visit", "Another"));
        assert_eq!(
            refusal(&templates, &naming("visit")),
            "the composition was refused: it breaks template `visit`: C_STRING at /name/value"
        );
    }

    #[test]
    fn a_composition_that_names_no_held_template_is_refused() {
        let templates = held(&sample_template("visit", "Encounter"));
        let error = refusal(&templates, &sample_version(1, None, 0));
        assert!(error.ends_with("it names no template"), "{error}");
        let error = refusal(&templates, &naming("secret"));
        assert!(error.ends_with("not held here"), "{error}");
        assert!(!error.contains("secret"), "{error}");
    }

    /// `COMPOSITION` has no `offset`, so whether it holds is not known.
    #[test]
    fn what_could_not_be_decided_is_returned() {
        let source = sample_template("visit", "Encounter").replace(">name<", ">offset<");
        let unchecked = held(&source).admit(&naming("visit")).unwrap();
        assert_eq!(unchecked.len(), 1);
    }

    #[test]
    fn a_deletion_holds_nothing_to_check() {
        let mut json = serde_json::to_value(sample_version(1, None, 0)).unwrap();
        json.as_object_mut().unwrap().remove("data");
        let version: Version<Composition> = serde_json::from_value(json).unwrap();
        assert_eq!(Templates::default().admit(&version).unwrap(), []);
    }

    #[test]
    fn a_template_is_read_whole_and_held_once() {
        let mut templates = held(&sample_template("visit", "Encounter"));
        let error = templates.add_opt14("<template/>").unwrap_err();
        assert!(matches!(error, TemplateError::Unread(_)), "{error}");
        let error = templates
            .add_opt14(&sample_template("visit", "Another"))
            .unwrap_err();
        assert_eq!(error, TemplateError::Duplicate("visit".to_owned()));
        // The first is kept.
        assert_eq!(templates.admit(&naming("visit")).unwrap(), []);
    }

    /// A refusal names the first `NAMED` violations and counts the rest.
    #[test]
    fn a_long_refusal_is_cut_short() {
        // Its one object under `content` admits no section.
        let content = "<cardinality><is_ordered>false</is_ordered><is_unique>false</is_unique>\
             <interval><lower_included>true</lower_included>\
             <lower_unbounded>false</lower_unbounded><lower>0</lower>\
             <upper_unbounded>true</upper_unbounded></interval></cardinality></attributes>\
             <archetype_id>";
        let source = sample_template("visit", "Encounter")
            .replacen("C_SINGLE_ATTRIBUTE", "C_MULTIPLE_ATTRIBUTE", 1)
            .replace(">name<", ">content<")
            .replace("</attributes><archetype_id>", content);
        let templates = held(&source);
        // The template also misses the object it asks for.
        for (count, more) in [(NAMED - 1, None), (NAMED, Some("; and 1 more"))] {
            let section = serde_json::json!({
                "_type": "SECTION", "name": {"value": "s"}, "archetype_node_id": "at0009",
            });
            let mut json = serde_json::to_value(naming("visit")).unwrap();
            json["data"]["content"] = vec![section; count].into();
            let error = refusal(&templates, &serde_json::from_value(json).unwrap());
            assert_eq!(error.matches(" at /content").count(), NAMED, "{error}");
            assert_eq!(error.matches(';').count(), NAMED - 1 + more.iter().count());
            assert_eq!(error.contains(" more"), more.is_some());
            assert!(more.is_none_or(|more| error.ends_with(more)), "{error}");
        }
    }
}
