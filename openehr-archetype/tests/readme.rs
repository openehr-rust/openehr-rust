//! README.md's Rust fragments, compiled and run here (`lib:A-124`): each one
//! appears below verbatim, whitespace aside.

#[test]
fn the_library_example_reads_a_file() -> Result<(), Box<dyn std::error::Error>> {
    let source = "archetype (adl_version=2.0.6)
    openEHR-EHR-CLUSTER.device.v1.0.0

definition
    CLUSTER[id1] matches {
        items matches {
            ELEMENT[id2]
        }
    }

terminology
";
    let file = openehr_archetype::read(source)?;
    assert_eq!(
        file.archetype_id.to_string(),
        "openEHR-EHR-CLUSTER.device.v1.0.0"
    );
    assert_eq!(file.definition.rm_type_name(), "CLUSTER");

    let summary = openehr_archetype::check_paths(&["no/such/directory"]);
    assert_eq!(summary.totals().unreadable, 1);
    Ok(())
}
