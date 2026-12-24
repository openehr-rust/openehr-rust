//! `ARCHETYPE_TERMINOLOGY`: what the codes in an archetype mean.
//!
//! An archetype's constraint tree is written in codes — `at0004`, `id1.1`,
//! `ac0001` — and this is where each one acquires a rubric, a description, and
//! a language. It is also where AOM2 puts value sets and external bindings, so
//! it is the object that decides whether a `C_TERMINOLOGY_CODE` constraint
//! means anything at all.
//!
//! # Internal codes are checked here; external ones are not
//!
//! `at`- and `ac`-codes belong to the archetype, so they can be checked, and
//! are: every language defines the same codes (`VTLC`), and a value set and its
//! members are defined (`VTVSID`, `VTVSMD`). Whether each code is specialised to
//! the archetype's own depth (`VTSD`) and whether a binding's code or path exists
//! (`VTTBK`, `VTCBK`) are **not** checked. A binding to SNOMED
//! CT or LOINC names a terminology this crate cannot reach, and `S1.10` still
//! governs: those are carried, reported as **unchecked**, and never reported as
//! satisfied (`K15.22`).

use crate::am::NodeIdSyntax;
use crate::error::ParseError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What one code means in one language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TermDefinition {
    text: String,
    description: Option<String>,
    /// `ARCHETYPE_TERM.other_items`: "Hash of keys and corresponding values
    /// for other items in a term, e.g. provenance."
    /// (`org.openehr.am.aom2.archetype_term`). Carried, not enforced — this
    /// crate has no fixed list of recognised keys and does not invent one.
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        default,
        deserialize_with = "crate::base::serde_support::unique_map"
    )]
    other_items: BTreeMap<String, String>,
}

impl TermDefinition {
    /// Builds a term definition.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the rubric is empty. A code whose text is
    /// blank is a node a clinician cannot be shown and a form cannot label.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::am::TermDefinition;
    ///
    /// let systolic = TermDefinition::new("Systolic", Some("Peak pressure.".to_owned()))?;
    /// assert_eq!(systolic.text(), "Systolic");
    /// assert_eq!(systolic.description(), Some("Peak pressure."));
    /// // Whitespace is as blank as nothing.
    /// assert!(TermDefinition::new("  ", None).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(text: impl Into<String>, description: Option<String>) -> Result<Self, ParseError> {
        let text = text.into();
        if text.trim().is_empty() {
            return Err(ParseError::invariant("ARCHETYPE_TERM", "empty text"));
        }
        Ok(Self {
            text,
            description,
            other_items: BTreeMap::new(),
        })
    }

    /// Adds an entry to `other_items`, carried as written and never
    /// interpreted — this crate has no fixed list of recognised keys, the
    /// same position it already takes on `ArchetypeTerminology`'s external
    /// bindings.
    #[must_use]
    pub fn with_other_item(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.other_items.insert(key.into(), value.into());
        self
    }

    /// The rubric.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The longer description, if the author wrote one.
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// Other items carried alongside this term, unchecked (`other_items`).
    #[must_use]
    pub const fn other_items(&self) -> &BTreeMap<String, String> {
        &self.other_items
    }
}

/// The terminology section of an archetype.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchetypeTerminology {
    original_language: String,
    /// language → code → definition.
    #[serde(deserialize_with = "crate::base::serde_support::unique_nested_map")]
    term_definitions: BTreeMap<String, BTreeMap<String, TermDefinition>>,
    /// `ac`-code → the `at`-codes it admits.
    #[serde(deserialize_with = "crate::base::serde_support::unique_map")]
    value_sets: BTreeMap<String, BTreeSet<String>>,
    /// terminology id → code → external code string.
    #[serde(deserialize_with = "crate::base::serde_support::unique_nested_map")]
    term_bindings: BTreeMap<String, BTreeMap<String, String>>,
}

impl ArchetypeTerminology {
    /// Builds a terminology with one language and its definitions.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the language tag is empty, or if there are no
    /// definitions for it. An archetype whose original language defines nothing
    /// cannot name a single one of its own nodes.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::collections::BTreeMap;
    ///
    /// use openehr::am::{ArchetypeTerminology, TermDefinition};
    ///
    /// let terms = BTreeMap::from([("id1".to_owned(), TermDefinition::new("Device", None)?)]);
    /// let terminology = ArchetypeTerminology::new("en", terms.clone())?;
    /// assert!(terminology.defines("id1") && !terminology.defines("id2"));
    ///
    /// assert!(ArchetypeTerminology::new("en", BTreeMap::new()).is_err());
    /// assert!(ArchetypeTerminology::new("", terms).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(
        original_language: impl Into<String>,
        definitions: BTreeMap<String, TermDefinition>,
    ) -> Result<Self, ParseError> {
        let original_language = original_language.into();
        if original_language.trim().is_empty() {
            return Err(ParseError::invariant(
                "ARCHETYPE_TERMINOLOGY",
                "empty original_language",
            ));
        }
        if definitions.is_empty() {
            return Err(ParseError::invariant(
                "ARCHETYPE_TERMINOLOGY",
                "no term definitions for the original language",
            ));
        }
        let mut term_definitions = BTreeMap::new();
        term_definitions.insert(original_language.clone(), definitions);
        Ok(Self {
            original_language,
            term_definitions,
            value_sets: BTreeMap::new(),
            term_bindings: BTreeMap::new(),
        })
    }

    /// Adds the term definitions of a translation.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] naming `VTLC` if the translation does not define
    /// exactly the codes the original language does, and a refusal if
    /// `language` is the original language or was already added: replacing a
    /// language's terms without saying so would lose them.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::collections::BTreeMap;
    ///
    /// use openehr::am::{ArchetypeTerminology, TermDefinition};
    ///
    /// let term = |code: &str, text: &str| -> Result<_, openehr::error::ParseError> {
    ///     Ok(BTreeMap::from([(code.to_owned(), TermDefinition::new(text, None)?)]))
    /// };
    /// let terminology = ArchetypeTerminology::new("en", term("id1", "Device")?)?
    ///     .with_translation("de", term("id1", "Gerät")?)?;
    /// assert_eq!(terminology.languages().collect::<Vec<_>>(), ["de", "en"]);
    /// let german = terminology.definition_in("de", "id1").map(TermDefinition::text);
    /// assert_eq!(german, Some("Gerät"));
    ///
    /// // A translation of a code the original does not define is refused.
    /// assert!(terminology.with_translation("fr", term("id2", "Appareil")?).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn with_translation(
        mut self,
        language: impl Into<String>,
        definitions: BTreeMap<String, TermDefinition>,
    ) -> Result<Self, ParseError> {
        let language = language.into();
        if self.term_definitions.contains_key(&language) {
            return Err(ParseError::new(
                "ARCHETYPE_TERMINOLOGY",
                "the language is already defined",
                &language,
            ));
        }
        self.check_language(&definitions)?;
        self.term_definitions.insert(language, definitions);
        Ok(self)
    }

    /// Adds a value set: the `at`-codes an `ac`-code admits.
    ///
    /// A member defined by a parent archetype cannot be looked up here, so an
    /// undefined member whose code is less specialised than this terminology's
    /// own codes is accepted (`VTVSMD` is a rule about the flattened form).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the value set is empty, if its own `ac`-code
    /// is undefined (`VTVSID`), or if a member is undefined and could not be
    /// inherited (`VTVSMD`). A value set naming a code nobody defined offers a
    /// chooser with a blank option.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::collections::{BTreeMap, BTreeSet};
    ///
    /// use openehr::am::{ArchetypeTerminology, TermDefinition};
    ///
    /// let mut terms = BTreeMap::new();
    /// for (code, text) in [("ac1", "Position"), ("at1", "Sitting"), ("at2", "Standing")] {
    ///     terms.insert(code.to_owned(), TermDefinition::new(text, None)?);
    /// }
    /// let terminology = ArchetypeTerminology::new("en", terms)?;
    ///
    /// let positions = BTreeSet::from(["at1".to_owned(), "at2".to_owned()]);
    /// let terminology = terminology.with_value_set("ac1", positions)?;
    /// assert_eq!(terminology.value_set("ac1").map(BTreeSet::len), Some(2));
    /// assert_eq!(terminology.definition("at2").map(TermDefinition::text), Some("Standing"));
    ///
    /// // A member nobody defined is refused, not offered as a blank choice.
    /// let lying = BTreeSet::from(["at9".to_owned()]);
    /// assert!(terminology.with_value_set("ac1", lying).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn with_value_set(
        mut self,
        ac_code: impl Into<String>,
        members: BTreeSet<String>,
    ) -> Result<Self, ParseError> {
        let ac_code = ac_code.into();
        self.check_value_set(&ac_code, &members)?;
        self.value_sets.insert(ac_code, members);
        Ok(self)
    }

    /// The terminology of a flat archetype (`K15.11`): what the parent defines and
    /// what this one adds or redefines, in the languages both have. `None` where
    /// they have none in common.
    ///
    /// A value set the child redefined is left out unless `in_use` says the
    /// definition still names it (ADL 2 §9, *Terminology Section*).
    pub(super) fn merged_onto(&self, parent: &Self, in_use: &dyn Fn(&str) -> bool) -> Option<Self> {
        let term_definitions: BTreeMap<_, _> = self
            .term_definitions
            .iter()
            .filter_map(|(language, own)| {
                let mut terms = parent.term_definitions.get(language)?.clone();
                terms.extend(own.clone());
                Some((language.clone(), terms))
            })
            .collect();
        let shared = |language: &&String| term_definitions.contains_key(*language);
        let original_language = [&self.original_language, &parent.original_language]
            .into_iter()
            .find(shared)
            .or_else(|| term_definitions.keys().next())?
            .clone();

        let mut value_sets = parent.value_sets.clone();
        value_sets.retain(|code, _| {
            let redefined = self
                .value_sets
                .keys()
                .any(|own| own != code && NodeIdSyntax::is_or_redefines(own, code));
            !redefined || in_use(code)
        });
        value_sets.extend(self.value_sets.clone());

        let mut term_bindings = parent.term_bindings.clone();
        for (terminology, own) in &self.term_bindings {
            term_bindings
                .entry(terminology.clone())
                .or_default()
                .extend(own.clone());
        }
        Some(Self {
            original_language,
            term_definitions,
            value_sets,
            term_bindings,
        })
    }

    /// Re-runs every rule the builders apply, for a terminology that arrived
    /// through `Deserialize`, which calls no constructor (`L10.1a`).
    pub(super) fn check(&self) -> Result<(), ParseError> {
        if !self.term_definitions.contains_key(&self.original_language) {
            return Err(ParseError::new(
                "ARCHETYPE_TERMINOLOGY",
                "VOLT",
                &self.original_language,
            ));
        }
        for definitions in self.term_definitions.values() {
            self.check_language(definitions)?;
        }
        for (ac_code, members) in &self.value_sets {
            self.check_value_set(ac_code, members)?;
        }
        Ok(())
    }

    /// `VTLC`: "all term codes and constraint codes exist in all languages".
    fn check_language(
        &self,
        definitions: &BTreeMap<String, TermDefinition>,
    ) -> Result<(), ParseError> {
        let untranslated = self.codes().find(|code| !definitions.contains_key(*code));
        let added = definitions.keys().find(|code| !self.defines(code));
        match untranslated.or(added.map(String::as_str)) {
            Some(code) => Err(ParseError::new("ARCHETYPE_TERMINOLOGY", "VTLC", code)),
            None => Ok(()),
        }
    }

    fn check_value_set(&self, ac_code: &str, members: &BTreeSet<String>) -> Result<(), ParseError> {
        if members.is_empty() {
            return Err(ParseError::new(
                "ARCHETYPE_TERMINOLOGY",
                "a value set with no members",
                ac_code,
            ));
        }
        if !self.defines(ac_code) {
            return Err(ParseError::new("ARCHETYPE_TERMINOLOGY", "VTVSID", ac_code));
        }
        let depth = self
            .codes()
            .map(NodeIdSyntax::specialisation_depth)
            .max()
            .unwrap_or_default();
        for member in members {
            if !self.defines(member) && NodeIdSyntax::specialisation_depth(member) >= depth {
                return Err(ParseError::new("ARCHETYPE_TERMINOLOGY", "VTVSMD", member));
            }
        }
        Ok(())
    }

    /// Adds an external binding, which this crate carries and never checks
    /// (`S1.10`, `K15.22`).
    #[must_use]
    pub fn with_binding(
        mut self,
        terminology: impl Into<String>,
        code: impl Into<String>,
        external: impl Into<String>,
    ) -> Self {
        self.term_bindings
            .entry(terminology.into())
            .or_default()
            .insert(code.into(), external.into());
        self
    }

    /// The language the archetype was authored in.
    #[must_use]
    pub fn original_language(&self) -> &str {
        &self.original_language
    }

    /// Whether a code is defined in the original language.
    #[must_use]
    pub fn defines(&self, code: &str) -> bool {
        self.term_definitions
            .get(&self.original_language)
            .is_some_and(|definitions| definitions.contains_key(code))
    }

    /// The definition of a code in the original language.
    #[must_use]
    pub fn definition(&self, code: &str) -> Option<&TermDefinition> {
        self.term_definitions
            .get(&self.original_language)?
            .get(code)
    }

    /// The definition of a code in `language`.
    #[must_use]
    pub fn definition_in(&self, language: &str, code: &str) -> Option<&TermDefinition> {
        self.term_definitions.get(language)?.get(code)
    }

    /// Every language the terms are defined in, the original included, in
    /// alphabetical order.
    pub fn languages(&self) -> impl Iterator<Item = &str> {
        self.term_definitions.keys().map(String::as_str)
    }

    /// Every `ac`-code that has a value set here.
    pub fn value_set_codes(&self) -> impl Iterator<Item = &str> {
        self.value_sets.keys().map(String::as_str)
    }

    /// The `at`-codes an `ac`-code admits, if it names a value set here.
    #[must_use]
    pub fn value_set(&self, ac_code: &str) -> Option<&BTreeSet<String>> {
        self.value_sets.get(ac_code)
    }

    /// Every code defined in the original language.
    pub fn codes(&self) -> impl Iterator<Item = &str> {
        self.term_definitions
            .get(&self.original_language)
            .into_iter()
            .flat_map(|definitions| definitions.keys().map(String::as_str))
    }

    /// The external bindings, which are carried and unchecked.
    #[must_use]
    pub const fn bindings(&self) -> &BTreeMap<String, BTreeMap<String, String>> {
        &self.term_bindings
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn definitions(codes: &[(&str, &str)]) -> BTreeMap<String, TermDefinition> {
        codes
            .iter()
            .map(|(code, text)| {
                (
                    (*code).to_owned(),
                    TermDefinition::new(*text, None).unwrap(),
                )
            })
            .collect()
    }

    #[test]
    fn a_value_set_member_nobody_defined_is_refused() {
        let terminology = ArchetypeTerminology::new(
            "en",
            definitions(&[("at0001", "Systolic"), ("ac0001", "Phases")]),
        )
        .unwrap();
        let err = terminology
            .clone()
            .with_value_set("ac0001", BTreeSet::from(["at0009".to_owned()]))
            .unwrap_err();
        assert_eq!((err.reason, err.input.as_str()), ("VTVSMD", "at0009"));
        // The set's own code needs a definition as much as its members do.
        let err = terminology
            .clone()
            .with_value_set("ac0002", BTreeSet::from(["at0001".to_owned()]))
            .unwrap_err();
        assert_eq!((err.reason, err.input.as_str()), ("VTVSID", "ac0002"));

        assert!(
            terminology
                .clone()
                .with_value_set("ac0001", BTreeSet::from(["at0001".to_owned()]))
                .is_ok()
        );
        let empty = terminology.with_value_set("ac0001", BTreeSet::new());
        assert_eq!(empty.unwrap_err().reason, "a value set with no members");
    }

    /// `VTVSMD` is a rule over the flattened form: a specialised archetype's
    /// value set may name a member its parent defines, and only its parent.
    #[test]
    fn a_value_set_member_a_parent_could_define_is_accepted() {
        let terminology = ArchetypeTerminology::new(
            "en",
            definitions(&[("id1.1", "Child"), ("ac0.1", "Positions")]),
        )
        .unwrap();
        let with = |member: &str| {
            terminology
                .clone()
                .with_value_set("ac0.1", BTreeSet::from([member.to_owned()]))
        };
        assert_eq!(
            with("at4").unwrap().value_set_codes().collect::<Vec<_>>(),
            ["ac0.1"]
        );
        assert_eq!(with("at0.4").unwrap_err().reason, "VTVSMD");
        assert_eq!(with("at0.0.4").unwrap_err().reason, "VTVSMD");
    }

    /// `VTLC`, both ways round, and a language given twice.
    #[test]
    fn a_translation_defines_exactly_the_original_codes() {
        let terminology = ArchetypeTerminology::new(
            "en",
            definitions(&[("id1", "Device"), ("id2", "Serial number")]),
        )
        .unwrap();
        let reason = |language: &str, codes: &[(&str, &str)]| {
            let err = terminology
                .clone()
                .with_translation(language, definitions(codes))
                .unwrap_err();
            (err.reason, err.input)
        };
        assert_eq!(
            reason("de", &[("id1", "Gerät")]),
            ("VTLC", "id2".to_owned())
        );
        assert_eq!(
            reason("de", &[("id1", "Gerät"), ("id2", "Nummer"), ("id3", "?")]),
            ("VTLC", "id3".to_owned())
        );
        assert_eq!(
            reason("en", &[("id1", "Device"), ("id2", "Serial number")]),
            ("the language is already defined", "en".to_owned())
        );

        let both = terminology
            .with_translation("de", definitions(&[("id1", "Gerät"), ("id2", "Nummer")]))
            .unwrap();
        assert_eq!(both.languages().collect::<Vec<_>>(), ["de", "en"]);
        assert_eq!(both.definition_in("de", "id2").unwrap().text(), "Nummer");
        assert_eq!(both.definition("id2").unwrap().text(), "Serial number");
        assert!(both.definition_in("fr", "id2").is_none());
        assert!(both.definition_in("de", "id9").is_none());
    }

    /// `L10.1a`: JSON calls no constructor, so each rule is run again.
    #[test]
    fn a_terminology_from_json_is_checked_by_the_same_rules() {
        let sound = ArchetypeTerminology::new(
            "en",
            definitions(&[("id1", "Device"), ("at1", "One"), ("ac1", "Set")]),
        )
        .unwrap()
        .with_translation(
            "de",
            definitions(&[("id1", "Gerät"), ("at1", "Eins"), ("ac1", "Menge")]),
        )
        .unwrap()
        .with_value_set("ac1", BTreeSet::from(["at1".to_owned()]))
        .unwrap();
        assert!(sound.check().is_ok());

        let broken = |edit: &dyn Fn(&mut serde_json::Value)| {
            let mut json = serde_json::to_value(&sound).unwrap();
            edit(&mut json);
            let read: ArchetypeTerminology = serde_json::from_value(json).unwrap();
            read.check().unwrap_err().reason
        };
        assert_eq!(broken(&|j| j["original_language"] = "fr".into()), "VOLT");
        assert_eq!(
            broken(&|j| {
                let german = j["term_definitions"]["de"].as_object_mut().unwrap();
                german.remove("at1");
            }),
            "VTLC"
        );
        assert_eq!(
            broken(&|j| j["value_sets"] = serde_json::json!({"ac2": ["at1"]})),
            "VTVSID"
        );
        assert_eq!(
            broken(&|j| j["value_sets"] = serde_json::json!({"ac1": ["at2"]})),
            "VTVSMD"
        );
    }

    #[test]
    fn a_terminology_needs_a_language_and_definitions() {
        assert!(ArchetypeTerminology::new(" ", definitions(&[("at0001", "one")])).is_err());
        assert!(ArchetypeTerminology::new("en", BTreeMap::new()).is_err());
    }

    #[test]
    fn an_empty_rubric_is_refused() {
        assert!(TermDefinition::new("   ", None).is_err());
    }

    #[test]
    fn external_bindings_are_carried_and_not_checked() {
        let terminology = ArchetypeTerminology::new("en", definitions(&[("at0001", "Systolic")]))
            .unwrap()
            .with_binding("SNOMED-CT", "at0001", "271649006");
        // Carried…
        assert_eq!(terminology.bindings()["SNOMED-CT"]["at0001"], "271649006");
        // …and no accessor reports it as validated, because nothing validated it.
        assert!(terminology.defines("at0001"));
    }

    /// `ARCHETYPE_TERM.other_items`: absent by default, attached with the
    /// builder, carried as written — the same "carried, not enforced"
    /// position `external_bindings_are_carried_and_not_checked` above proves
    /// for `ArchetypeTerminology`'s own external bindings.
    #[test]
    fn other_items_are_absent_by_default_and_carried_once_attached() {
        let bare = TermDefinition::new("Systolic", None).unwrap();
        assert!(bare.other_items().is_empty());

        let term = bare.with_other_item("provenance", "imported from LOINC");
        assert_eq!(term.other_items()["provenance"], "imported from LOINC");
    }

    #[test]
    fn a_term_definition_round_trips_through_canonical_json_and_omits_other_items_when_absent() {
        let bare = TermDefinition::new("Systolic", None).unwrap();
        let bare_json = serde_json::to_value(&bare).unwrap();
        assert!(bare_json.get("other_items").is_none());
        assert_eq!(
            serde_json::from_value::<TermDefinition>(bare_json).unwrap(),
            bare
        );

        let with_items = bare.with_other_item("provenance", "imported from LOINC");
        let json = serde_json::to_value(&with_items).unwrap();
        assert_eq!(
            serde_json::from_value::<TermDefinition>(json).unwrap(),
            with_items
        );
    }

    #[test]
    fn a_term_definition_serialised_before_other_items_existed_still_deserialises() {
        // `#[serde(default)]`: a term definition written by an earlier
        // version of this crate, before `other_items` existed, carries no
        // such key at all — it must still read, as an empty map.
        let json = serde_json::json!({ "text": "Systolic" });
        let back: TermDefinition = serde_json::from_value(json).unwrap();
        assert!(back.other_items().is_empty());
    }
}
