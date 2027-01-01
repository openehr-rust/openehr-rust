//! The folder of templates a deployment holds its records to (`db:S1.26`).
//!
//! What a template admits is decided in [`openehr_store::Templates`]
//! (`db:H5.26`, `db:S1.19`). Here is the setting, how the files are read, what a
//! client that asks for one is given (`db:S1.27`), and how one it sends is kept
//! (`db:S1.28`).

use openehr::am::parse_opt14_xml;
use openehr_store::{TemplateError, Templates};
use sha2::{Digest as _, Sha256};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use time::OffsetDateTime;

/// Environment variable naming the folder. Optional: unset, compositions are not
/// checked against a template.
pub const TEMPLATES_VAR: &str = "OPENEHR_TEMPLATES";

/// The templates, shared across requests. Absent when none are configured.
pub type SharedTemplates = Arc<RwLock<HeldTemplates>>;

/// Why a template a client sent was not kept (`db:S1.28`).
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum AddError {
    /// It cannot be read.
    #[error(transparent)]
    Unread(TemplateError),
    /// Its `template_id` is taken.
    #[error("a template with this template_id is already held")]
    Held,
    /// These templates came from no folder, so one could not be kept.
    #[error("no folder of templates is configured")]
    NoFolder,
    /// The file could not be written.
    #[error("the template could not be written: {0}")]
    Write(std::io::Error),
}

/// The file a template was read from.
#[derive(Debug, Clone)]
pub struct TemplateFile {
    /// Its text, as read.
    pub source: String,
    /// When it was last changed.
    pub modified: OffsetDateTime,
}

/// Templates, each with the file it came from.
#[derive(Debug, Clone, Default)]
pub struct HeldTemplates {
    templates: Templates,
    files: BTreeMap<String, TemplateFile>,
    folder: Option<PathBuf>,
}

impl HeldTemplates {
    /// Reads `file` and holds it.
    ///
    /// # Errors
    ///
    /// As [`Templates::add_opt14`].
    pub fn add(&mut self, file: TemplateFile) -> Result<(), TemplateError> {
        let id = self.templates.add_opt14(&file.source)?;
        self.files.insert(id, file);
        Ok(())
    }

    /// Reads `source`, writes it into the folder these templates came from, and
    /// holds it, returning its `template_id`. `record` is asked after the
    /// template is found acceptable and before it is written (`db:PR12.28`).
    ///
    /// # Errors
    ///
    /// [`AddError`], or what `record` returns. The folder and the set are then as
    /// they were.
    pub fn keep<E: From<AddError>>(
        &mut self,
        source: String,
        record: impl FnOnce(&str) -> Result<(), E>,
    ) -> Result<String, E> {
        let folder = self.folder.clone().ok_or(AddError::NoFolder)?;
        let read = parse_opt14_xml(&source)
            .map_err(|error| AddError::Unread(TemplateError::from(error)))?;
        let id = read.template_id;
        if self.files.contains_key(&id) {
            return Err(AddError::Held.into());
        }
        record(&id)?;
        write_new(&folder, &file_name(&id), &source)?;
        let modified = OffsetDateTime::now_utc();
        self.add(TemplateFile { source, modified })
            .map_err(AddError::Unread)?;
        Ok(id)
    }

    /// The templates themselves.
    #[must_use]
    pub const fn templates(&self) -> &Templates {
        &self.templates
    }

    /// Each template's file, by `template_id`, in order.
    #[must_use]
    pub const fn files(&self) -> &BTreeMap<String, TemplateFile> {
        &self.files
    }
}

/// The file a template a client sent is kept in. The id is the caller's text, so
/// it names no path; and two processes keeping one id name one file.
fn file_name(template_id: &str) -> String {
    let mut name = String::with_capacity(68);
    for byte in Sha256::digest(template_id.as_bytes()) {
        let _ = write!(name, "{byte:02x}");
    }
    name.push_str(".opt");
    name
}

/// Writes a file that was not there, whole or not at all.
fn write_new(folder: &Path, name: &str, text: &str) -> Result<(), AddError> {
    // Not `.opt`, so a start never reads half of one.
    let partial = folder.join(format!(".{name}.{}.partial", std::process::id()));
    let written = std::fs::File::create(&partial)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })
        // A link, unlike a rename, does not replace what is there.
        .and_then(|()| std::fs::hard_link(&partial, folder.join(name)));
    // It has done its work, or there is nothing more to do about it.
    let _ = std::fs::remove_file(&partial);
    written.map_err(|error| match error.kind() {
        std::io::ErrorKind::AlreadyExists => AddError::Held,
        _ => AddError::Write(error),
    })
}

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
) -> Result<Option<HeldTemplates>, String> {
    crate::settings::path(TEMPLATES_VAR, lookup)?
        .map(|folder| read(&folder).map_err(|error| format!("{TEMPLATES_VAR}: {error}")))
        .transpose()
}

/// Reads every `.opt` file directly in `folder`. Folders within it, and files of
/// any other kind, are passed over.
fn read(folder: &Path) -> Result<HeldTemplates, String> {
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
    let mut templates = HeldTemplates {
        folder: Some(folder.to_owned()),
        ..HeldTemplates::default()
    };
    for path in files {
        let file = std::fs::read_to_string(&path)
            .and_then(|source| {
                let modified = std::fs::metadata(&path)?.modified()?.into();
                Ok(TemplateFile { source, modified })
            })
            .map_err(|error| unread(&path, &error))?;
        templates.add(file).map_err(|error| unread(&path, &error))?;
    }
    Ok(templates)
}
