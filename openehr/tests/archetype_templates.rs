//! Integration tests for OPT2 template expansion and offline validation
//! (`K15.14`, `K15.15`, `K15.17`, `K15.51`).

use core::fmt::Write as _;
use openehr::am::{
    Archetype, ArchetypeRepository, CArchetypeRoot, CAttribute, CComplexObject, CObject,
    OperationalTemplate, Provenance, RepositoryError, RepositoryOptions, Resolved, TemplateError,
    expand_template, parse_definition, parse_rules, parse_terminology, validate_against_opt,
};
use openehr::base::ArchetypeId;
use openehr::path::Pathable;
use openehr::rm::data_structures::Cluster;
use std::collections::BTreeMap;
use std::error::Error as _;

struct MapRepo {
    entries: BTreeMap<String, Resolved>,
}

impl MapRepo {
    fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    fn insert_verified(&mut self, archetype: Archetype) {
        let id = archetype.archetype_id().to_string();
        let prov = Provenance::new("test-repo", "1", "2026-12-30T00:00:00Z", "sha256:test");
        self.entries.insert(id, Resolved::new(archetype, prov));
    }

    fn insert_unverified(&mut self, archetype: Archetype) {
        let id = archetype.archetype_id().to_string();
        self.entries
            .insert(id, Resolved::without_provenance(archetype));
    }
}

impl ArchetypeRepository for MapRepo {
    fn resolve(&self, id: &ArchetypeId) -> Result<Resolved, RepositoryError> {
        let wanted = id.to_string();
        if let Some(found) = self.entries.get(&wanted) {
            return Ok(found.clone());
        }
        let prefix = format!("{wanted}.");
        for (key, value) in &self.entries {
            if key.starts_with(&prefix) {
                return Ok(value.clone());
            }
        }
        Err(RepositoryError::NotFound { id: id.clone() })
    }
}

fn build_archetype(id: &str, codes: &[(&str, &str)], definition: &str) -> Archetype {
    let mut entries = String::new();
    for (code, text) in codes {
        let _ = write!(entries, r#"["{code}"] = <text = <"{text}">>"#);
    }
    let terms = format!(r#"term_definitions = <["en"] = <{entries}>>"#);
    Archetype::new(
        id.parse().unwrap(),
        parse_definition(definition).unwrap(),
        parse_terminology(&terms, "en").unwrap(),
    )
    .unwrap()
}

fn exam_opt() -> OperationalTemplate {
    let mut repo = MapRepo::new();
    let device = build_archetype(
        "openEHR-EHR-CLUSTER.device.v1.0.0",
        &[("id1", "Device"), ("id2", "Model"), ("id3", "Serial")],
        r#"CLUSTER[id1] matches {
            items cardinality matches {1..*; unordered} matches {
                ELEMENT[id2] occurrences matches {1} matches {
                    value matches {
                        DV_TEXT[id4] matches {
                            value matches {"ACME"}
                        }
                    }
                }
                ELEMENT[id3] occurrences matches {0}
            }
        }"#,
    );
    repo.insert_verified(device);

    let parent = build_archetype(
        "openEHR-EHR-CLUSTER.exam.v1.0.0",
        &[
            ("id1", "Exam"),
            ("id2", "Note"),
            ("id3", "Removed"),
            ("id4", "Closed slot"),
            ("id5", "Device slot"),
            ("id6", "Copy note"),
            ("id7", "Open slot"),
        ],
        r"CLUSTER[id1] matches {
            items cardinality matches {0..*; unordered} matches {
                ELEMENT[id2] occurrences matches {0..1} matches {
                    value matches { DV_TEXT[id8] }
                }
                ELEMENT[id3] occurrences matches {0..1}
                allow_archetype CLUSTER[id4] closed
                allow_archetype CLUSTER[id5] occurrences matches {0..1}
                use_node ELEMENT[id6] occurrences matches {0..1} /items[id2]
                allow_archetype CLUSTER[id7] occurrences matches {0..1}
            }
        }",
    );
    repo.insert_verified(parent);

    let template = build_archetype(
        "openEHR-EHR-CLUSTER.exam-local.v1.0.0",
        &[("id1.1", "Local exam"), ("id5.1", "Filled device")],
        r"CLUSTER[id1.1] matches {
            /items matches {
                ELEMENT[id2] occurrences matches {1}
                ELEMENT[id3] occurrences matches {0}
                use_archetype CLUSTER[id5.1, openEHR-EHR-CLUSTER.device.v1] occurrences matches {1}
            }
        }",
    )
    .specialising("openEHR-EHR-CLUSTER.exam.v1".parse().unwrap())
    .as_template();

    expand_template(&template, &repo, RepositoryOptions::default()).unwrap()
}

#[test]
fn template_expansion_flattens_strips_expands_proxies_and_validates_offline() {
    let opt = exam_opt();
    assert!(opt.archetype().is_flat());
    assert!(opt.unverified_provenance().is_empty());
    assert!(
        opt.component_terminology("openEHR-EHR-CLUSTER.device.v1.0.0")
            .is_some()
    );
    assert_eq!(opt.component_terminologies().len(), 1);

    let items = &opt.archetype().definition().attributes()[0];
    let child_ids: Vec<_> = items
        .children()
        .iter()
        .filter_map(CObject::node_id)
        .collect();
    assert!(child_ids.contains(&"id2"));
    // A prohibition is kept, or the template would allow what it forbids
    // (`A-190`).
    assert!(child_ids.contains(&"id3"));
    assert!(child_ids.contains(&"id4"));
    assert!(child_ids.contains(&"id5.1"));
    assert!(child_ids.contains(&"id6"));
    assert!(child_ids.contains(&"id7"));
    assert!(
        items
            .children()
            .iter()
            .all(|c| !matches!(c, CObject::Proxy(_))),
        "proxies must be expanded inline"
    );

    let json = serde_json::to_string(&opt).unwrap();
    let round_tripped: OperationalTemplate = serde_json::from_str(&json).unwrap();
    assert_eq!(round_tripped, opt);

    let make_cluster = |model: &str| -> Cluster {
        serde_json::from_str(&format!(
            r#"{{
                "name": {{"value": "Local exam"}},
                "archetype_node_id": "openEHR-EHR-CLUSTER.exam-local.v1.0.0",
                "items": [
                    {{
                        "_type": "ELEMENT",
                        "name": {{"value": "Note"}},
                        "archetype_node_id": "id2",
                        "value": {{"_type": "DV_TEXT", "value": "Normal"}}
                    }},
                    {{
                        "_type": "CLUSTER",
                        "name": {{"value": "Device"}},
                        "archetype_node_id": "openEHR-EHR-CLUSTER.device.v1.0.0",
                        "archetype_details": {{
                            "archetype_id": {{"value": "openEHR-EHR-CLUSTER.device.v1.0.0"}},
                            "rm_version": "1.1.0"
                        }},
                        "items": [
                            {{
                                "_type": "ELEMENT",
                                "name": {{"value": "Model"}},
                                "archetype_node_id": "id2",
                                "value": {{"_type": "DV_TEXT", "value": "{model}"}}
                            }}
                        ]
                    }}
                ]
            }}"#
        ))
        .unwrap()
    };

    let good = make_cluster("ACME");
    let report = validate_against_opt(&round_tripped, good.as_node());
    assert!(
        report.is_conformant(),
        "violations={:?} unchecked={:?}",
        report.violations(),
        report.unchecked()
    );

    let bad = make_cluster("WRONG");
    let bad_report = validate_against_opt(&round_tripped, bad.as_node());
    assert!(!bad_report.is_conformant());
    assert!(
        bad_report
            .violations()
            .iter()
            .any(|v| v.archetype_id().to_string() == "openEHR-EHR-CLUSTER.device.v1.0.0"),
        "violation must cite the filler archetype id: {:?}",
        bad_report.violations()
    );
}

#[test]
fn template_expansion_refuses_widening_and_records_unverified_provenance() {
    let mut repo = MapRepo::new();
    let parent = build_archetype(
        "openEHR-EHR-CLUSTER.base.v1.0.0",
        &[("id1", "Base"), ("id2", "Item")],
        r"CLUSTER[id1] matches {
            items cardinality matches {1..1; unordered} matches {
                ELEMENT[id2] occurrences matches {1}
            }
        }",
    );
    repo.insert_unverified(parent);

    let widening = build_archetype(
        "openEHR-EHR-CLUSTER.base-wide.v1.0.0",
        &[("id1.1", "Wide")],
        r"CLUSTER[id1.1] matches {
            /items matches {
                ELEMENT[id2] occurrences matches {0..1}
            }
        }",
    )
    .specialising("openEHR-EHR-CLUSTER.base.v1".parse().unwrap());

    let opts = RepositoryOptions::default().allow_unestablished_provenance();
    let err = expand_template(&widening, &repo, opts).unwrap_err();
    assert!(matches!(err, TemplateError::Lineage(_)));
    assert!(err.source().is_some());
    assert!(!err.to_string().is_empty());

    let filler_parent = build_archetype(
        "openEHR-EHR-CLUSTER.part.v1.0.0",
        &[("id1", "Part")],
        "CLUSTER[id1]",
    );
    repo.insert_unverified(filler_parent);
    let filler = build_archetype(
        "openEHR-EHR-CLUSTER.part-sub.v1.0.0",
        &[("id1.1", "Sub part")],
        "CLUSTER[id1.1]",
    )
    .specialising("openEHR-EHR-CLUSTER.part.v1".parse().unwrap());
    repo.insert_unverified(filler);

    let narrowing = build_archetype(
        "openEHR-EHR-CLUSTER.base-narrow.v1.0.0",
        &[
            ("id1.1", "Narrow"),
            ("id0.1", "Part slot"),
            ("id0.2", "Second part slot"),
        ],
        r"CLUSTER[id1.1] matches {
            /items matches {
                ELEMENT[id2] occurrences matches {1}
                use_archetype CLUSTER[id0.1, openEHR-EHR-CLUSTER.part-sub.v1] occurrences matches {0..1}
                use_archetype CLUSTER[id0.2, openEHR-EHR-CLUSTER.part-sub.v1] occurrences matches {0..1}
            }
        }",
    )
    .specialising("openEHR-EHR-CLUSTER.base.v1".parse().unwrap());

    assert!(expand_template(&narrowing, &repo, RepositoryOptions::default()).is_err());

    let opt = expand_template(&narrowing, &repo, opts).unwrap();
    assert_eq!(opt.unverified_provenance().len(), 3);
    assert!(
        opt.unverified_provenance()
            .contains(&"openEHR-EHR-CLUSTER.base.v1.0.0".to_owned())
    );
}

#[test]
fn template_expansion_refuses_cycles_type_mismatches_and_unsupported_fillers() {
    let mut repo = MapRepo::new();

    let cyclic = build_archetype(
        "openEHR-EHR-CLUSTER.loop.v1.0.0",
        &[("id1", "Loop"), ("id2", "Self")],
        r"CLUSTER[id1] matches {
            items matches {
                use_archetype CLUSTER[id2, openEHR-EHR-CLUSTER.loop.v1]
            }
        }",
    );
    repo.insert_verified(cyclic.clone());
    let err = expand_template(&cyclic, &repo, RepositoryOptions::default()).unwrap_err();
    assert!(matches!(err, TemplateError::Cycle { .. }));
    assert!(err.source().is_none());
    assert!(err.to_string().contains("cyclic slot filler"));

    let cluster_filler = build_archetype(
        "openEHR-EHR-CLUSTER.wrong_type.v1.0.0",
        &[("id1", "Wrong")],
        "CLUSTER[id1]",
    );
    repo.insert_verified(cluster_filler);
    let host_mismatch = build_archetype(
        "openEHR-EHR-CLUSTER.host_mismatch.v1.0.0",
        &[("id1", "Host"), ("id2", "Slot")],
        r"CLUSTER[id1] matches {
            items matches {
                use_archetype ELEMENT[id2, openEHR-EHR-CLUSTER.wrong_type.v1]
            }
        }",
    );
    let err = expand_template(&host_mismatch, &repo, RepositoryOptions::default()).unwrap_err();
    assert!(matches!(err, TemplateError::TypeMismatch { .. }));
    assert!(err.to_string().contains("does not conform"));

    let rules_filler = build_archetype(
        "openEHR-EHR-CLUSTER.with_rules.v1.0.0",
        &[("id1", "Rules")],
        "CLUSTER[id1]",
    )
    .with_rules(parse_rules("true").unwrap());
    repo.insert_verified(rules_filler);
    let host_rules = build_archetype(
        "openEHR-EHR-CLUSTER.host_rules.v1.0.0",
        &[("id1", "Host"), ("id2", "Slot")],
        r"CLUSTER[id1] matches {
            items matches {
                use_archetype CLUSTER[id2, openEHR-EHR-CLUSTER.with_rules.v1]
            }
        }",
    );
    let err = expand_template(&host_rules, &repo, RepositoryOptions::default()).unwrap_err();
    assert!(matches!(err, TemplateError::Unsupported { .. }));
    assert!(err.to_string().contains("rules"));

    let tuple_filler = build_archetype(
        "openEHR-EHR-DV_QUANTITY.with_tuple.v1.0.0",
        &[("id1", "Quantity")],
        r#"DV_QUANTITY[id1] matches {
            [magnitude, units] matches {
                [{|0.0..100.0|}, {"kg"}]
            }
        }"#,
    );
    repo.insert_verified(tuple_filler);
    let host_tuple = build_archetype(
        "openEHR-EHR-ELEMENT.host_tuple.v1.0.0",
        &[("id1", "Host"), ("id2", "Slot")],
        r"ELEMENT[id1] matches {
            value matches {
                use_archetype DV_QUANTITY[id2, openEHR-EHR-DV_QUANTITY.with_tuple.v1]
            }
        }",
    );
    let err = expand_template(&host_tuple, &repo, RepositoryOptions::default()).unwrap_err();
    assert!(matches!(err, TemplateError::Unsupported { .. }));
    assert!(err.to_string().contains("attribute_tuples"));
}

#[test]
fn template_expansion_refuses_bad_proxies_and_inline_slot_overlays() {
    let repo = MapRepo::new();

    let bad_proxy = build_archetype(
        "openEHR-EHR-CLUSTER.bad_proxy.v1.0.0",
        &[("id1", "Host"), ("id2", "Proxy")],
        r"CLUSTER[id1] matches {
            items matches {
                use_node ELEMENT[id2] /items[id99]
            }
        }",
    );
    let err = expand_template(&bad_proxy, &repo, RepositoryOptions::default()).unwrap_err();
    assert!(matches!(err, TemplateError::Unsupported { .. }));
    assert!(err.to_string().contains("unresolvable use_node"));

    let cyclic_proxy = build_archetype(
        "openEHR-EHR-CLUSTER.cyclic_proxy.v1.0.0",
        &[("id1", "Host"), ("id2", "Wrap"), ("id3", "Self")],
        r"CLUSTER[id1] matches {
            items matches {
                CLUSTER[id2] matches {
                    items matches {
                        use_node CLUSTER[id3] /items[id2]
                    }
                }
            }
        }",
    );
    let err = expand_template(&cyclic_proxy, &repo, RepositoryOptions::default()).unwrap_err();
    assert!(matches!(err, TemplateError::Unsupported { .. }));
    assert!(err.to_string().contains("cyclic use_node"));

    let raw_root = CArchetypeRoot::new("CLUSTER", "openEHR-EHR-CLUSTER.wrong_type.v1", None)
        .unwrap()
        .with_node_id("id2")
        .unwrap();
    let mut root_json = serde_json::to_value(&raw_root).unwrap();
    root_json["attributes"] =
        serde_json::to_value(vec![CAttribute::single("items", None, Vec::new()).unwrap()]).unwrap();
    let inline_root: CArchetypeRoot = serde_json::from_value(root_json).unwrap();
    let host_inline = Archetype::new(
        "openEHR-EHR-CLUSTER.host_inline.v1.0.0".parse().unwrap(),
        CComplexObject::new(
            "CLUSTER",
            Some("id1".to_owned()),
            None,
            vec![
                CAttribute::multiple("items", None, vec![CObject::ArchetypeRoot(inline_root)])
                    .unwrap(),
            ],
        )
        .unwrap(),
        parse_terminology(
            r#"term_definitions = <["en"] = <["id1"] = <text = <"H">> ["id2"] = <text = <"S">>>>"#,
            "en",
        )
        .unwrap(),
    )
    .unwrap();
    let err = expand_template(&host_inline, &repo, RepositoryOptions::default()).unwrap_err();
    assert!(matches!(err, TemplateError::Unsupported { .. }));
    let err = err.to_string();
    assert!(err.contains("inline attribute overlays"), "{err}");
    assert!(err.ends_with(" at /items[id2]"), "{err}");
}

#[test]
fn operational_template_new_and_nested_fillers_and_prohibited_attributes() {
    let mut repo = MapRepo::new();
    let leaf = build_archetype(
        "openEHR-EHR-CLUSTER.leaf.v1.0.0",
        &[("id1", "Leaf"), ("id2", "Excluded")],
        r"CLUSTER[id1] matches {
            items existence matches {0} matches {
                ELEMENT[id2] occurrences matches {0}
            }
        }",
    );
    repo.insert_verified(leaf);

    let host = build_archetype(
        "openEHR-EHR-CLUSTER.nested_host.v1.0.0",
        &[
            ("id1", "Host"),
            ("id2", "Inner"),
            ("id3", "Ref"),
            ("id4", "LeafSlot"),
            ("id5", "LeafItem"),
        ],
        r#"CLUSTER[id1] matches {
            items matches {
                CLUSTER[id2] matches {
                    items matches {
                        ELEMENT[id5] matches {
                            value matches {
                                DV_TEXT[id6] matches {
                                    value matches {"ok"}
                                }
                            }
                        }
                    }
                }
                use_node CLUSTER[id3] /items[id2]
                use_archetype CLUSTER[id4, openEHR-EHR-CLUSTER.leaf.v1]
            }
        }"#,
    );
    let opt = expand_template(&host, &repo, RepositoryOptions::default()).unwrap();
    let items = &opt.archetype().definition().attributes()[0];
    let leaf_slot = items
        .children()
        .iter()
        .find(|c| c.node_id() == Some("id4"))
        .unwrap();
    assert!(leaf_slot.attributes()[0].children().is_empty());

    let uncoded_host = Archetype::new(
        "openEHR-EHR-CLUSTER.uncoded.v1.0.0".parse().unwrap(),
        CComplexObject::new(
            "CLUSTER",
            Some("id1".to_owned()),
            None,
            vec![
                CAttribute::single(
                    "items",
                    None,
                    vec![CObject::ArchetypeRoot(
                        CArchetypeRoot::new("CLUSTER", "openEHR-EHR-CLUSTER.leaf.v1", None)
                            .unwrap(),
                    )],
                )
                .unwrap(),
            ],
        )
        .unwrap(),
        parse_terminology(
            r#"term_definitions = <["en"] = <["id1"] = <text = <"U">>>>"#,
            "en",
        )
        .unwrap(),
    )
    .unwrap();
    let uncoded_opt = expand_template(&uncoded_host, &repo, RepositoryOptions::default()).unwrap();
    assert!(
        uncoded_opt
            .component_terminology("openEHR-EHR-CLUSTER.leaf.v1.0.0")
            .is_some()
    );

    let bare_opt = OperationalTemplate::new(host.as_flat(), BTreeMap::new());
    let sample: Cluster = serde_json::from_str(
        r#"{
            "name": {"value": "Host"},
            "archetype_node_id": "openEHR-EHR-CLUSTER.nested_host.v1.0.0",
            "items": [{
                "_type": "CLUSTER",
                "name": {"value": "Leaf"},
                "archetype_node_id": "openEHR-EHR-CLUSTER.leaf.v1.0.0",
                "archetype_details": {
                    "archetype_id": {"value": "openEHR-EHR-CLUSTER.leaf.v1.0.0"},
                    "rm_version": "1.1.0"
                },
                "items": []
            }]
        }"#,
    )
    .unwrap();
    let report = validate_against_opt(&bare_opt, sample.as_node());
    assert!(!report.is_conformant());
    assert!(!report.unchecked().is_empty());
}
