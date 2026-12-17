//! README.md's Rust fragments, compiled and run. `scripts/check-docs.py`
//! compares each fragment there with this file, whitespace aside
//! (`lib:A-124`), so a change to one that is not made to the other fails.

/// README.md, "As a library": the body is the fragment, verbatim.
fn print_report(text: &str) {
    use openehr_json::{Verdict, check};

    match check(text) {
        Verdict::Read(report) => {
            for violation in report.violations.violations() {
                println!("{violation}");
            }
            for loss in report.findings() {
                println!("{loss}"); // missing /favourite_colour
            }
        }
        Verdict::Refused(error) => println!("refused: {error}"),
    }
}

#[test]
fn readme_library_example() {
    let text = crate::fixture_text("ehr_status_extra_member.json");
    print_report(&text);
    assert!(!openehr_json::check(&text).is_clean());
}
