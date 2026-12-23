//! Fixtures: a throwaway key, a scratch directory, and an environment as a map.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use pasetors::{
    keys::{AsymmetricKeyPair, Generate as _},
    paserk::FormatAsPaserk as _,
    version4::V4,
};

/// A fresh PASERK `k4.public` key, made the way
/// `openehr-axa/examples/generate_test_token.rs` makes one; the secret half
/// is dropped here.
pub fn public_key() -> String {
    let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
    let mut paserk = String::new();
    pair.public.fmt(&mut paserk).expect("PASERK");
    paserk
}

/// An empty directory of this test's own, under the system's temporary
/// directory. Not removed: a failing test's files are worth keeping.
pub fn scratch(label: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("openehr-server-{label}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch directory");
    dir
}

/// An environment holding exactly `pairs`.
pub fn env(pairs: Vec<(&'static str, String)>) -> impl Fn(&str) -> Option<String> {
    move |name| {
        pairs
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.clone())
    }
}

/// [`env`], as operating-system strings.
pub fn env_os(pairs: Vec<(&'static str, OsString)>) -> impl Fn(&str) -> Option<OsString> {
    move |name| {
        pairs
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.clone())
    }
}

/// A configuration the service accepts: a key, `APP_ENV=test`, and a store
/// path in a directory that exists, with no store there yet.
pub fn good(dir: &std::path::Path) -> Vec<(&'static str, String)> {
    vec![
        ("APP_ENV", "test".to_owned()),
        ("OPENEHR_PASETO_PUBLIC_KEYS", public_key()),
        (
            "OPENEHR_SQLITE_PATH",
            dir.join("openehr.sqlite3").display().to_string(),
        ),
    ]
}
