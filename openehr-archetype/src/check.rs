//! [`check_paths`]: every file under a set of paths, each with a verdict
//! (`FC6a`).

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use openehr::am::ArchetypeHrid;

use crate::read::{Dialect, Position, ReadError, Stage, position, read};

/// The extensions a directory walk collects: ADL 2's `.adls` and ADL 1.4's
/// `.adl`, matched exactly, as `openehr/tests/adl_corpus.rs` matches them, so
/// a run here and a corpus run count the same files.
const EXTENSIONS: &[&str] = &["adls", "adl"];

/// One file's verdict.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// The header and the `definition` section were read (and nothing else:
    /// see the crate documentation).
    Parsed {
        /// The dialect the header was read as.
        dialect: Dialect,
        /// The archetype's identifier.
        archetype_id: ArchetypeHrid,
    },
    /// An `openehr` reader refused, naming what it refused (`lib:K15.6`).
    Refused {
        /// The refusal, with the stage and the reader's own error.
        error: ReadError,
        /// Where in the file, when the offset can be placed.
        position: Option<Position>,
    },
    /// No reader was reached: the bytes are not UTF-8, or there is no
    /// `definition` section to give one.
    Failed {
        /// [`Stage::Encoding`] or [`Stage::DefinitionSection`].
        stage: Stage,
        /// What was wrong.
        reason: String,
    },
    /// The file, or a directory to be walked, could not be read; or a
    /// directory named on the command line held no ADL file. Never counted as
    /// clean (`FC3`).
    Unreadable {
        /// The I/O error, or why nothing was read.
        reason: String,
    },
}

/// A [`Verdict`] without its detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VerdictKind {
    /// [`Verdict::Parsed`].
    Parsed,
    /// [`Verdict::Refused`].
    Refused,
    /// [`Verdict::Failed`].
    Failed,
    /// [`Verdict::Unreadable`].
    Unreadable,
}

impl VerdictKind {
    /// The kind's name in the CLI's output.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Parsed => "parsed",
            Self::Refused => "refused",
            Self::Failed => "failed",
            Self::Unreadable => "unreadable",
        }
    }
}

impl Verdict {
    /// The verdict without its detail.
    #[must_use]
    pub const fn kind(&self) -> VerdictKind {
        match self {
            Self::Parsed { .. } => VerdictKind::Parsed,
            Self::Refused { .. } => VerdictKind::Refused,
            Self::Failed { .. } => VerdictKind::Failed,
            Self::Unreadable { .. } => VerdictKind::Unreadable,
        }
    }
}

/// The verdict for one file's text: [`read`], sorted into parsed, refused by
/// name, or failed by [`ReadError::is_refusal_by_name`].
///
/// # Examples
///
/// ```
/// use openehr_archetype::{VerdictKind, check_source};
///
/// let header_only = "archetype\n    openEHR-EHR-CLUSTER.device.v1.0.0\n";
/// assert_eq!(check_source(header_only).kind(), VerdictKind::Failed);
/// assert_eq!(check_source("template\n    x\n").kind(), VerdictKind::Refused);
/// ```
#[must_use]
pub fn check_source(source: &str) -> Verdict {
    match read(source) {
        Ok(file) => Verdict::Parsed {
            dialect: file.dialect,
            archetype_id: file.archetype_id,
        },
        Err(error) if error.is_refusal_by_name() => {
            let position = error.offset().and_then(|offset| position(source, offset));
            Verdict::Refused { error, position }
        }
        Err(error) => Verdict::Failed {
            stage: error.stage(),
            reason: error.reason().to_owned(),
        },
    }
}

/// The verdict for one file's bytes.
///
/// ADL 2 is UTF-8 by specification, so bytes that are not are a failure at
/// [`Stage::Encoding`]. They are not decoded lossily: a replaced character
/// would mean the readers parsed text the file does not contain.
///
/// A leading UTF-8 byte-order mark (`EF BB BF`) is removed before the text is
/// read. It is an encoding signature, not text (Unicode §23.8), so removing it
/// is decoding, not a rule about the archetype (`FC1`). Without this, 587 of
/// the 1,972 files of the `openEHR/adl-archetypes` corpus were refused by the
/// header readers, which read the mark as the first character of `archetype`
/// (run 2026-12-17). Offsets and positions in a refusal then count from the
/// first character after the mark. [`crate::read()`] takes text, not bytes,
/// and removes nothing.
///
/// # Examples
///
/// ```
/// use openehr_archetype::{Stage, Verdict, check_bytes};
///
/// let latin1 = b"archetype\n    x\n-- \xa9 2026\n";
/// assert!(matches!(check_bytes(latin1), Verdict::Failed { stage: Stage::Encoding, .. }));
/// ```
#[must_use]
pub fn check_bytes(bytes: &[u8]) -> Verdict {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match core::str::from_utf8(bytes) {
        Ok(source) => check_source(source),
        Err(error) => Verdict::Failed {
            stage: Stage::Encoding,
            reason: format!("not UTF-8: {error}"),
        },
    }
}

/// One file and its verdict.
#[derive(Debug, Clone, PartialEq)]
pub struct FileReport {
    /// The path, as given or as found under a path given.
    pub path: PathBuf,
    /// Its verdict.
    pub verdict: Verdict,
}

/// How many files had each verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Totals {
    /// Every file with a verdict.
    pub files: usize,
    /// [`VerdictKind::Parsed`].
    pub parsed: usize,
    /// [`VerdictKind::Refused`].
    pub refused: usize,
    /// [`VerdictKind::Failed`].
    pub failed: usize,
    /// [`VerdictKind::Unreadable`].
    pub unreadable: usize,
}

/// Every file's verdict, sorted by path.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Summary {
    /// One report per file, sorted by path, no path twice (`FC6a`).
    pub files: Vec<FileReport>,
}

impl Summary {
    /// The count of each verdict. Counted, not summed, so no arithmetic can
    /// overflow (`RCA-AGG-1`).
    #[must_use]
    pub fn totals(&self) -> Totals {
        let count = |kind| {
            self.files
                .iter()
                .filter(|f| f.verdict.kind() == kind)
                .count()
        };
        Totals {
            files: self.files.len(),
            parsed: count(VerdictKind::Parsed),
            refused: count(VerdictKind::Refused),
            failed: count(VerdictKind::Failed),
            unreadable: count(VerdictKind::Unreadable),
        }
    }
}

/// What the walk found at one path, before any file is read.
enum Found {
    File,
    Unreadable(String),
}

fn has_adl_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e))
}

/// Lists a directory, once. `visited` holds canonical paths, so a symbolic
/// link back up the tree is walked no second time rather than forever;
/// `Ok(None)` is such a revisit.
fn list(dir: &Path, visited: &mut BTreeSet<PathBuf>) -> io::Result<Option<Vec<PathBuf>>> {
    // One chain, so a failure at any step is the one error the caller
    // reports. An entry that cannot be read makes the whole directory
    // unreadable: its files would otherwise be missing from the totals
    // unannounced (`FC3`).
    fs::canonicalize(dir).and_then(|key| {
        if !visited.insert(key) {
            return Ok(None);
        }
        let mut paths: Vec<PathBuf> = fs::read_dir(dir)
            .and_then(|entries| entries.map(|entry| entry.map(|e| e.path())).collect())?;
        paths.sort();
        Ok(Some(paths))
    })
}

/// Walks `dir`, recording every `.adls` and `.adl` file under it, and any
/// directory or entry it could not read as unreadable (`FC3`): a directory
/// that could not be listed is files that were not checked, and saying so is
/// the only honest total.
///
/// Returns whether anything was found: a report recorded, or a directory
/// already walked through another path (whose files are reported there). A
/// directory named on the command line for which this is `false` held
/// nothing to check, and is reported as such rather than vanishing.
fn walk(dir: &Path, visited: &mut BTreeSet<PathBuf>, out: &mut Vec<(PathBuf, Found)>) -> bool {
    let paths = match list(dir, visited) {
        Ok(Some(paths)) => paths,
        Ok(None) => return true,
        Err(error) => {
            out.push((
                dir.to_path_buf(),
                Found::Unreadable(format!("cannot list directory: {error}")),
            ));
            return true;
        }
    };
    let mut any = false;
    for path in paths {
        // `fs::metadata` follows symbolic links, so a linked file is checked
        // and a linked directory walked (once, by `visited`).
        let here = match fs::metadata(&path) {
            Ok(meta) if meta.is_dir() => walk(&path, visited, out),
            Ok(_) if has_adl_extension(&path) => {
                out.push((path, Found::File));
                true
            }
            Err(error) if has_adl_extension(&path) => {
                out.push((path, Found::Unreadable(error.to_string())));
                true
            }
            Ok(_) | Err(_) => false,
        };
        any |= here;
    }
    any
}

/// Checks every file named, and every `.adls` and `.adl` file under every
/// directory named, giving each a [`Verdict`] (`FC6a`).
///
/// A file named directly is read whatever its extension; a directory is walked
/// for the two ADL extensions. A path that cannot be read, and a directory
/// holding no ADL file, are [`Verdict::Unreadable`] rather than absent from
/// the totals (`FC3`). The reports are sorted by path with no path twice, so
/// two runs over the same tree compare line by line.
///
/// # Examples
///
/// ```
/// use openehr_archetype::{VerdictKind, check_paths};
///
/// let summary = check_paths(&["no/such/file.adls"]);
/// assert_eq!(summary.files[0].verdict.kind(), VerdictKind::Unreadable);
/// assert_eq!(summary.totals().unreadable, 1);
/// ```
#[must_use]
pub fn check_paths<P: AsRef<Path>>(paths: &[P]) -> Summary {
    let mut found = Vec::new();
    let mut visited = BTreeSet::new();
    for path in paths {
        let path = path.as_ref();
        match fs::metadata(path) {
            Ok(meta) if meta.is_dir() => {
                if !walk(path, &mut visited, &mut found) {
                    found.push((
                        path.to_path_buf(),
                        Found::Unreadable("no .adls or .adl file under this directory".to_owned()),
                    ));
                }
            }
            Ok(_) => found.push((path.to_path_buf(), Found::File)),
            Err(error) => found.push((path.to_path_buf(), Found::Unreadable(error.to_string()))),
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.dedup_by(|a, b| a.0 == b.0);
    let files = found
        .into_iter()
        .map(|(path, found)| {
            let verdict = match found {
                Found::Unreadable(reason) => Verdict::Unreadable { reason },
                Found::File => match fs::read(&path) {
                    Ok(bytes) => check_bytes(&bytes),
                    Err(error) => Verdict::Unreadable {
                        reason: error.to_string(),
                    },
                },
            };
            FileReport { path, verdict }
        })
        .collect();
    Summary { files }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn extensions_match_exactly() {
        assert!(has_adl_extension(Path::new("a/b.adls")));
        assert!(has_adl_extension(Path::new("b.adl")));
        assert!(!has_adl_extension(Path::new("b.ADL")));
        assert!(!has_adl_extension(Path::new("b.adlx")));
        assert!(!has_adl_extension(Path::new("adl")));
    }

    #[test]
    fn kinds_have_stable_names() {
        let names: Vec<_> = [
            VerdictKind::Parsed,
            VerdictKind::Refused,
            VerdictKind::Failed,
            VerdictKind::Unreadable,
        ]
        .iter()
        .map(|k| k.as_str())
        .collect();
        assert_eq!(names, ["parsed", "refused", "failed", "unreadable"]);
    }
}
