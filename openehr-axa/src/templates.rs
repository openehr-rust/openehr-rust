//! The folder of templates a deployment holds its records to (`db:S1.26`).
//!
//! What a template admits is decided in [`openehr_store::Templates`]
//! (`db:H5.26`, `db:S1.19`). Here is the setting, and how the files are read.

use openehr_store::Templates;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Environment variable naming the folder. Optional: unset, compositions are not
/// checked against a template.
pub const TEMPLATES_VAR: &str = "OPENEHR_TEMPLATES";

/// The templates, shared across requests. Absent when none are configured.
pub type SharedTemplates = Arc<Templates>;

/// The configured templates, or `None` when the setting is absent.
///
/// # Errors
///
/// A message naming the setting, and the file where there is one, for each case
/// `db:S1.26` lists. The service then does not start.
///
/// # Examples
///
/// ```
/// use openehr_axa::templates::from_lookup;
/// use std::ffi::OsString;
///
/// assert!(from_lookup(&|_: &str| None)?.is_none());
/// // Set but empty is a mistake, not "off".
/// assert!(from_lookup(&|_: &str| Some(OsString::new())).is_err());
/// # Ok::<(), String>(())
/// ```
pub fn from_lookup(
    lookup: &impl Fn(&str) -> Option<OsString>,
) -> Result<Option<Templates>, String> {
    crate::settings::path(TEMPLATES_VAR, lookup)?
        .map(|folder| read(&folder).map_err(|error| format!("{TEMPLATES_VAR}: {error}")))
        .transpose()
}

/// Reads every `.opt` file directly in `folder`. Folders within it, and files of
/// any other kind, are passed over.
fn read(folder: &Path) -> Result<Templates, String> {
    let unread =
        |path: &Path, error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let mut files = std::fs::read_dir(folder)
        .and_then(|entries| {
            entries
                .map(|entry| entry.map(|entry| entry.path()))
                .collect::<Result<Vec<PathBuf>, _>>()
        })
        .map_err(|error| unread(folder, &error))?;
    files.retain(|path| {
        path.extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("opt"))
    });
    // So that the same folder is always refused for the same file.
    files.sort();
    if files.is_empty() {
        return Err(unread(folder, &"holds no .opt file"));
    }
    let mut templates = Templates::default();
    for path in files {
        let source = std::fs::read_to_string(&path).map_err(|error| unread(&path, &error))?;
        templates
            .add_opt14(&source)
            .map_err(|error| unread(&path, &error))?;
    }
    Ok(templates)
}
