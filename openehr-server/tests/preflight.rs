//! The preflight over good and bad configurations, through the library.

use openehr_server::{Report, Status, preflight, preflight_os};

use crate::common::{env, env_os, good, public_key, scratch};

fn item<'a>(report: &'a Report, setting: &str) -> &'a openehr_server::Item {
    report
        .items()
        .iter()
        .find(|item| item.setting == setting)
        .unwrap_or_else(|| panic!("{setting} was not checked: {report:#?}"))
}

const EVERY_SETTING: [&str; 12] = [
    "APP_ENV",
    "axa",
    "OPENEHR_PASETO_PUBLIC_KEYS",
    "OPENEHR_PASETO_ISSUER",
    "OPENEHR_PASETO_AUDIENCE",
    "OPENEHR_PASETO_IMPLICIT_ASSERTION",
    "OPENEHR_ACCESS_LOG",
    "OPENEHR_SYSTEM_ID",
    "OPENEHR_TEMPLATES",
    "OPENEHR_RATE_LIMIT_BURST",
    "OPENEHR_RATE_LIMIT_PER_SECOND",
    "OPENEHR_SQLITE_PATH",
];

#[test]
fn a_good_configuration_is_clean_lists_every_setting_and_creates_nothing() {
    let dir = scratch("good");
    let report = preflight(env(good(&dir)));
    assert!(report.is_clean(), "{}", report.to_text());
    let read: Vec<&str> = report.items().iter().map(|i| i.setting.as_str()).collect();
    assert_eq!(read, EVERY_SETTING, "every setting, in boot order");
    assert_eq!(report.checked(), 12);
    assert_eq!(report.findings(), 0);
    assert_eq!(item(&report, "APP_ENV").detail, "test (from APP_ENV)");
    let axa = item(&report, "axa");
    assert!(axa.values.iter().any(|v| v == "PORT=5150"), "{axa:?}");
    assert!(
        item(&report, "OPENEHR_PASETO_AUDIENCE")
            .detail
            .starts_with("unset: a token minted")
    );
    assert_eq!(
        item(&report, "OPENEHR_SYSTEM_ID").detail,
        "openehr-axa.local"
    );
    assert_eq!(
        item(&report, "OPENEHR_RATE_LIMIT_BURST").detail,
        "50 (unset: the default)"
    );
    assert_eq!(
        item(&report, "OPENEHR_RATE_LIMIT_PER_SECOND").detail,
        "25 (unset: the default)"
    );
    assert!(
        item(&report, "OPENEHR_ACCESS_LOG")
            .detail
            .starts_with("unset")
    );
    let store = item(&report, "OPENEHR_SQLITE_PATH");
    assert!(store.detail.contains("does not exist yet"), "{store:?}");
    // `FC7`: nothing was written. The store is still absent.
    assert_eq!(std::fs::read_dir(&dir).expect("dir").count(), 0);
}

#[test]
fn every_problem_is_reported_at_once() {
    let dir = scratch("bad");
    let report = preflight(env(vec![
        ("APP_ENV", "test".to_owned()),
        (
            "OPENEHR_PASETO_PUBLIC_KEYS",
            "k4.public.not-a-key".to_owned(),
        ),
        ("OPENEHR_ACCESS_LOG", String::new()),
        ("OPENEHR_SYSTEM_ID", "ehr::example".to_owned()),
        ("OPENEHR_TEMPLATES", String::new()),
        ("OPENEHR_RATE_LIMIT_BURST", "0".to_owned()),
        ("OPENEHR_RATE_LIMIT_PER_SECOND", "lots".to_owned()),
        ("OPENEHR_SQLITE_PATH", ":memory:".to_owned()),
    ]));
    drop(dir);
    assert!(!report.is_clean());
    for setting in [
        "OPENEHR_PASETO_PUBLIC_KEYS",
        "OPENEHR_ACCESS_LOG",
        "OPENEHR_SYSTEM_ID",
        "OPENEHR_TEMPLATES",
        "OPENEHR_RATE_LIMIT_BURST",
        "OPENEHR_RATE_LIMIT_PER_SECOND",
        "OPENEHR_SQLITE_PATH",
    ] {
        assert_eq!(
            item(&report, setting).status,
            Status::Finding,
            "{setting}: {}",
            report.to_text()
        );
    }
    assert_eq!(report.findings(), 7, "{}", report.to_text());
    // The messages are the service's own (`FC1`), and quote no value.
    let keys = &item(&report, "OPENEHR_PASETO_PUBLIC_KEYS").detail;
    assert!(keys.contains("entry 0 is not a PASERK"), "{keys}");
    assert!(!keys.contains("not-a-key"), "{keys}");
}

#[test]
fn configured_templates_are_read_and_counted() {
    let dir = scratch("templates");
    // A file rather than `openehr_store::conformance::sample_template`, which would
    // need a dev-dependency by path: `cargo mutants` cannot build a copy with one.
    let sample = include_str!("sample.opt");
    for id in ["a", "b"] {
        let source = sample.replace("TEMPLATE_ID", id);
        std::fs::write(dir.join(format!("{id}.opt")), source).expect("template");
    }
    let folder = dir.to_str().expect("Unicode").to_owned();
    let report = preflight(env(vec![("OPENEHR_TEMPLATES", folder)]));
    let templates = item(&report, "OPENEHR_TEMPLATES");
    assert_eq!(templates.status, Status::Ok);
    assert_eq!(templates.detail, "2 templates read");
}

#[test]
fn no_key_is_a_finding_and_the_claims_are_read_beside_it() {
    let report = preflight(env(vec![
        ("OPENEHR_PASETO_ISSUER", "https://issuer.example".to_owned()),
        ("OPENEHR_PASETO_AUDIENCE", "records".to_owned()),
        ("OPENEHR_PASETO_IMPLICIT_ASSERTION", "production".to_owned()),
        ("OPENEHR_RATE_LIMIT_BURST", "100".to_owned()),
        ("OPENEHR_RATE_LIMIT_PER_SECOND", "40".to_owned()),
        ("OPENEHR_SYSTEM_ID", "ehr.example.org".to_owned()),
    ]));
    let keys = item(&report, "OPENEHR_PASETO_PUBLIC_KEYS");
    assert_eq!(keys.status, Status::Finding);
    assert!(keys.detail.contains("is not set"), "{keys:?}");
    for claim in [
        "OPENEHR_PASETO_ISSUER",
        "OPENEHR_PASETO_AUDIENCE",
        "OPENEHR_PASETO_IMPLICIT_ASSERTION",
    ] {
        assert_eq!(item(&report, claim).detail, "set");
    }
    assert_eq!(item(&report, "OPENEHR_RATE_LIMIT_BURST").detail, "100");
    assert_eq!(item(&report, "OPENEHR_RATE_LIMIT_PER_SECOND").detail, "40");
    assert_eq!(item(&report, "OPENEHR_SYSTEM_ID").detail, "ehr.example.org");
    assert!(item(&report, "APP_ENV").detail.contains("APP_ENV unset"));
}

#[test]
fn an_existing_access_log_is_opened_and_left_as_it_was() {
    let dir = scratch("log");
    let log = dir.join("reads.log");
    std::fs::write(&log, "earlier\n").expect("log");
    let mut pairs = good(&dir);
    pairs.push(("OPENEHR_ACCESS_LOG", log.display().to_string()));
    let report = preflight(env(pairs));
    let item = item(&report, "OPENEHR_ACCESS_LOG");
    assert_eq!(item.status, Status::Ok, "{item:?}");
    assert!(item.detail.contains("opens for appending"), "{item:?}");
    assert_eq!(std::fs::read_to_string(&log).expect("log"), "earlier\n");
}

#[test]
fn an_access_log_that_cannot_be_opened_or_created_is_a_finding() {
    let dir = scratch("log-bad");
    // A directory exists at the path, so appending to it fails.
    let mut pairs = good(&dir);
    pairs.push(("OPENEHR_ACCESS_LOG", dir.display().to_string()));
    let report = preflight(env(pairs));
    let found = item(&report, "OPENEHR_ACCESS_LOG");
    assert_eq!(found.status, Status::Finding, "{found:?}");
    assert!(found.detail.contains("cannot be appended to"), "{found:?}");

    // Its directory does not exist, so the service could not create it.
    let mut pairs = good(&dir);
    let missing = dir.join("no-such-dir").join("reads.log");
    pairs.push(("OPENEHR_ACCESS_LOG", missing.display().to_string()));
    let report = preflight(env(pairs));
    let found = item(&report, "OPENEHR_ACCESS_LOG");
    assert_eq!(found.status, Status::Finding, "{found:?}");
    assert!(
        found.detail.contains("neither does its directory"),
        "{found:?}"
    );
    assert!(
        !missing.parent().expect("parent").exists(),
        "check created a directory"
    );

    // A bare file name is in the working directory, which exists.
    let mut pairs = good(&dir);
    pairs.push((
        "OPENEHR_ACCESS_LOG",
        "openehr-server-no-such-log.log".to_owned(),
    ));
    let report = preflight(env(pairs));
    assert_eq!(item(&report, "OPENEHR_ACCESS_LOG").status, Status::Ok);
    assert!(!std::path::Path::new("openehr-server-no-such-log.log").exists());
}

#[test]
fn an_existing_store_is_opened_read_only_and_a_foreign_file_is_refused() {
    let dir = scratch("store");
    let path = dir.join("openehr.sqlite3");
    // Made by the service's own opener, as a first boot makes it.
    drop(openehr_axa::app::open_store_at(&path).expect("store"));
    let report = preflight(env(good(&dir)));
    let store = item(&report, "OPENEHR_SQLITE_PATH");
    assert_eq!(store.status, Status::Ok, "{store:?}");
    assert!(store.detail.contains("opens read-only"), "{store:?}");

    std::fs::write(&path, b"not a database").expect("junk");
    let report = preflight(env(good(&dir)));
    let store = item(&report, "OPENEHR_SQLITE_PATH");
    assert_eq!(store.status, Status::Finding, "{store:?}");
    assert_eq!(std::fs::read(&path).expect("junk"), b"not a database");

    let mut pairs = good(&dir);
    pairs.retain(|(name, _)| *name != "OPENEHR_SQLITE_PATH");
    pairs.push((
        "OPENEHR_SQLITE_PATH",
        dir.join("a/b.sqlite3").display().to_string(),
    ));
    let report = preflight(env(pairs));
    assert_eq!(item(&report, "OPENEHR_SQLITE_PATH").status, Status::Finding);
}

#[test]
fn axa_refusing_its_own_settings_is_a_finding() {
    let dir = scratch("axa");
    let mut pairs = good(&dir);
    pairs.push(("HTTP_HSTS", "tru".to_owned()));
    pairs.retain(|(name, _)| *name != "APP_ENV");
    pairs.push(("APP_ENV", "production".to_owned()));
    let report = preflight(env(pairs));
    let axa = item(&report, "axa");
    assert_eq!(axa.status, Status::Finding, "{}", report.to_text());
    assert!(axa.detail.contains("HTTP_HSTS"), "{axa:?}");
}

#[cfg(unix)]
#[test]
fn a_setting_that_is_not_unicode_is_a_finding_not_absent() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt as _;
    let bad = || OsString::from_vec(vec![0x66, 0xff, 0x6f]);
    let report = preflight_os(env_os(vec![
        ("OPENEHR_PASETO_PUBLIC_KEYS", OsString::from(public_key())),
        ("OPENEHR_PASETO_AUDIENCE", bad()),
        ("OPENEHR_PASETO_ISSUER", bad()),
        ("OPENEHR_PASETO_IMPLICIT_ASSERTION", bad()),
        ("OPENEHR_SQLITE_PATH", bad()),
        ("OPENEHR_SYSTEM_ID", bad()),
    ]));
    for setting in [
        "OPENEHR_PASETO_AUDIENCE",
        "OPENEHR_PASETO_ISSUER",
        "OPENEHR_PASETO_IMPLICIT_ASSERTION",
        "OPENEHR_SQLITE_PATH",
        "OPENEHR_SYSTEM_ID",
    ] {
        let item = item(&report, setting);
        assert_eq!(item.status, Status::Finding, "{item:?}");
        assert!(item.detail.contains("not valid Unicode"), "{item:?}");
    }
    assert_eq!(
        item(&report, "OPENEHR_PASETO_PUBLIC_KEYS").status,
        Status::Ok
    );
}

#[test]
fn the_report_serialises_with_its_counts() {
    let report = preflight(env(vec![]));
    let json: serde_json::Value =
        serde_json::from_str(&openehr_server::cli::render_json(&report).expect("json"))
            .expect("parses");
    assert_eq!(json["clean"], false);
    assert_eq!(json["checked"], 12);
    assert_eq!(json["findings"], report.findings());
    assert_eq!(json["items"][2]["setting"], "OPENEHR_PASETO_PUBLIC_KEYS");
    assert_eq!(json["items"][2]["status"], "finding");
    assert_eq!(json["items"][0]["status"], "ok");
    assert!(
        json["items"][0].get("values").is_none(),
        "empty values are omitted"
    );
    assert!(json["items"][1]["values"].is_array());
}
