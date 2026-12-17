//! README.md's Rust, compiled and run here, byte for byte (`lib:A-124`).

#[test]
fn the_readme_example_runs() {
    use openehr_server::preflight;

    // The environment as a function, so nothing global is read or changed.
    let report = preflight(|name| match name {
        "OPENEHR_PASETO_PUBLIC_KEYS" => Some("k4.public.not-a-key".to_owned()),
        _ => None,
    });
    assert!(!report.is_clean());
}
