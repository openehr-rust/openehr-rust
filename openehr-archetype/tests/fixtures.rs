//! Small archetypes written for these tests, and a scratch directory.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A minimal ADL 2 archetype that both readers accept.
pub const ADL2_OK: &str = "archetype (adl_version=2.0.6; rm_release=1.1.0)
    openEHR-EHR-CLUSTER.device.v1.0.0

language
    original_language = <[ISO_639-1::en]>

description
    lifecycle_state = <\"unmanaged\">

definition
    CLUSTER[id1] matches {
        items matches {
            ELEMENT[id2]
        }
    }

terminology
    term_definitions = <>
";

/// An ADL 2 archetype that builds. `id3` has no term, which AOM2 allows, and
/// `rules` has no reader.
pub const ADL2_BUILDS: &str = "archetype (adl_version=2.0.6; rm_release=1.1.0)
    openEHR-EHR-CLUSTER.device.v1.0.0

language
    original_language = <[ISO_639-1::en]>

description
    original_author = <[\"name\"] = <\"A. Author\">>
    lifecycle_state = <\"unmanaged\">

definition
    CLUSTER[id1] matches {
        items cardinality matches {0..*; unordered} matches {
            ELEMENT[id2] matches { value matches { DV_TEXT[id3] } }
        }
    }

rules
    x

terminology
    term_definitions = <
        [\"en\"] = <
            [\"id1\"] = <text = <\"Device\">>
            [\"id2\"] = <text = <\"Serial number\">>
        >
    >
";

/// A minimal ADL 1.4 archetype: header, concept, and an at-coded definition.
pub const ADL14_OK: &str = "archetype (adl_version=1.4)
    openEHR-EHR-CLUSTER.device-usb.v1
specialize
    openEHR-EHR-CLUSTER.device.v1
concept
    [at0000.1]  -- a comment the header reader skips
language
    original_language = <[ISO_639-1::en]>
definition
    CLUSTER[at0000.1] matches {
        items cardinality matches {0..*; unordered} matches {
            ELEMENT[at0001] occurrences matches {0..1}
        }
    }
ontology
    terminologies_available = <>
";

/// [`ADL2_OK`] with a `default_value`, which `parse_definition` refuses by
/// name.
pub fn adl2_default_value() -> String {
    ADL2_OK.replace("ELEMENT[id2]", "ELEMENT[id2] matches {_default = <1>}")
}

/// A template header, which the ADL 2 header reader refuses.
pub const TEMPLATE: &str = "template (adl_version=2.0.6)
    openEHR-EHR-COMPOSITION.t.v1.0.0

definition
    COMPOSITION[id1]
";

/// A header and nothing else: no `definition` section.
pub const HEADER_ONLY: &str = "archetype (adl_version=2.0.6)
    openEHR-EHR-CLUSTER.device.v1.0.0

language
    original_language = <[ISO_639-1::en]>
";

/// A scratch directory under the system temporary directory, removed on drop.
pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "openehr-archetype-{}-{name}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Writes `text` to `relative`, creating directories, and returns the path.
    pub fn file(&self, relative: &str, text: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }

    pub fn dir(&self, relative: &str) -> PathBuf {
        let path = self.0.join(relative);
        std::fs::create_dir_all(&path).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // Restore permissions a test removed, or the directory cannot be
        // deleted.
        #[cfg(unix)]
        restore(&self.0);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(unix)]
fn restore(dir: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755));
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if let Ok(meta) = std::fs::symlink_metadata(&path) {
                if meta.is_dir() {
                    restore(&path);
                } else if meta.is_file() {
                    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644));
                }
            }
        }
    }
}
