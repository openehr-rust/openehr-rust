//! Shared input handling for the external corpus suites (`W0.45`).

use std::fs;
use std::path::{Path, PathBuf};

/// A partial directory listing can make a regression disappear. Reject
/// symlinks too, so a corpus cannot lead the walk outside its checkout.
pub(super) fn files(root: &Path, extension: &str) -> Vec<PathBuf> {
    let mut dirs = vec![root.to_path_buf()];
    let mut matches = Vec::new();
    while let Some(dir) = dirs.pop() {
        let entries =
            fs::read_dir(&dir).unwrap_or_else(|e| panic!("cannot list {}: {e}", dir.display()));
        for entry in entries {
            let entry = entry.unwrap_or_else(|e| panic!("cannot list {}: {e}", dir.display()));
            let path = entry.path();
            let kind = entry
                .file_type()
                .unwrap_or_else(|e| panic!("cannot inspect {}: {e}", path.display()));
            if kind.is_dir() {
                dirs.push(path);
            } else {
                assert!(
                    kind.is_file(),
                    "unexpected corpus entry: {}",
                    path.display()
                );
                if path.extension().is_some_and(|ext| ext == extension) {
                    matches.push(path);
                }
            }
        }
    }
    matches.sort();
    matches
}

/// Keep ADL's separate UTF-8 verdict even when the bytes need lossy decoding.
pub(super) fn read(path: &Path) -> Vec<u8> {
    fs::read(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

#[test]
#[should_panic(expected = "cannot list")]
fn a_failed_listing_is_not_an_empty_subtree() {
    files(Path::new(file!()), "adl");
}

#[test]
#[should_panic(expected = "cannot read")]
fn a_failed_read_is_not_an_empty_definition() {
    read(&Path::new(file!()).join("missing.adls"));
}
