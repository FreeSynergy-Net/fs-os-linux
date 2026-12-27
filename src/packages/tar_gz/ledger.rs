//! Pattern: Memento - what one package keeps for the way back: the list of its files and the list it replaced
//! (`manifests/previous/`), so a version that is put back keeps the list it was installed with; and the fact what the last
//! switch of the `current` link replaced (`replaced/<name>`), which alone says where a way back may go.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use fs_core_os::OsRefusal as Refusal;
use fs_core_value::Version;

use super::files::record_install;
use super::manifest::{Manifest, ManifestStore, StoreError};

/// What a switch of the `current` link replaced: a version, or (`None`) nothing.
pub(crate) type Replaced = Option<Version>;

/// How the fact "nothing was there before" is written; an empty or damaged file is no fact at all.
const NOTHING: &str = "nothing";

/// The list and the fact as they were before an install.
pub(crate) struct Snapshot {
    list: Option<Manifest>,
    replaced: Option<Replaced>,
}

/// The memory of one package under `root`: its list, the list it replaced and the fact what the last switch replaced.
pub(crate) struct Ledger<'a> {
    root: &'a Path,
    name: &'a str,
    now: ManifestStore,
    before: ManifestStore,
}

/// A list that could not be read or written, as a refusal.
fn told(e: &StoreError) -> Refusal {
    Refusal::failed(&format!("list: {e:?}"))
}

/// A fact that could not be written, as a refusal.
fn unkept(e: &io::Error) -> Refusal {
    Refusal::failed(&format!("replaced: {e}"))
}

impl<'a> Ledger<'a> {
    /// The ledger of `name` in the tree under `root`.
    pub(crate) fn new(root: &'a Path, name: &'a str) -> Self {
        Self {
            root,
            name,
            now: ManifestStore::new(root),
            before: ManifestStore::previous(root),
        }
    }

    /// The list as it is; one that cannot be read counts as none (it is about to be replaced).
    pub(crate) fn current(&self) -> Option<Manifest> {
        self.now.load(self.name).ok().flatten()
    }

    /// The file that holds the fact what the last switch replaced.
    fn fact(&self) -> PathBuf {
        self.root.join("replaced").join(self.name)
    }

    /// What the last switch replaced; `None`: no fact is kept, so there is no way back.
    pub(crate) fn replaced(&self) -> Option<Replaced> {
        let text = fs::read_to_string(self.fact()).ok()?;
        if text == NOTHING {
            return Some(None);
        }
        Version::parse(&text)
            .ok()
            .filter(|v| v.to_string() == text)
            .map(Some)
    }

    /// What the last switch replaced, told apart from damage: no file is `Ok(None)` (no fact, no way back); a file that cannot be
    /// read as a fact is an error, never a guess.
    pub(crate) fn recorded(&self) -> Result<Option<Replaced>, Refusal> {
        let text = match fs::read_to_string(self.fact()) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(Refusal::cannot_prove("ledger-damaged")),
        };
        if text == NOTHING {
            return Ok(Some(None));
        }
        Version::parse(&text)
            .ok()
            .filter(|v| v.to_string() == text)
            .map(|v| Some(Some(v)))
            .ok_or_else(|| Refusal::cannot_prove("ledger-damaged"))
    }

    /// Keeps the fact; `None` drops it.
    pub(crate) fn keep(&self, replaced: Option<Replaced>) -> Result<(), Refusal> {
        self.write_fact(replaced).map_err(|e| unkept(&e))
    }

    /// Written beside and renamed.
    fn write_fact(&self, replaced: Option<Replaced>) -> io::Result<()> {
        let fact = self.fact();
        let Some(replaced) = replaced else {
            return match fs::remove_file(fact) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        };
        let folder = self.root.join("replaced");
        fs::create_dir_all(&folder)?;
        let tmp = folder.join(format!(".{}.new.{}", self.name, std::process::id()));
        let text = replaced.map_or_else(|| NOTHING.to_owned(), |v| v.to_string());
        fs::write(&tmp, text)?;
        fs::rename(tmp, fact)
    }

    /// The list and the fact as they are now, to put them back if a later step fails.
    pub(crate) fn snapshot(&self) -> Snapshot {
        Snapshot {
            list: self.current(),
            replaced: self.replaced(),
        }
    }

    /// Writes the list of the version just unpacked (the list of another version is kept aside) and what the coming switch
    /// replaces; `None`: the link points somewhere that is no version of this package, so nothing may be gone back to.
    pub(crate) fn record(
        &self,
        version: &str,
        source: &str,
        signer: &str,
        replaces: Option<Replaced>,
    ) -> Result<(), Refusal> {
        self.keep(replaces)?;
        if let Some(old) = self.current().filter(|m| m.version != version) {
            self.before.save(&old).map_err(|e| told(&e))?;
        }
        record_install(self.root, self.name, version, source, signer)
            .map_err(|text| Refusal::failed(&text))
    }

    /// Undoes [`Ledger::record`] after a later step failed (best effort: the first error is the one told).
    pub(crate) fn put_back(&self, old: &Snapshot) {
        let _ = self.keep(old.replaced.clone());
        let _ = match &old.list {
            Some(m) => self.now.save(m),
            None => self.now.forget(self.name),
        };
    }

    /// The list kept aside for `version` (what it was installed with); `None`: none is kept.
    pub(crate) fn previous_list(&self, version: &str) -> Option<Manifest> {
        self.before
            .load(self.name)
            .ok()
            .flatten()
            .filter(|m| m.version == version)
    }

    /// The list that belongs to `version`, which is active again. Without a kept one the list is dropped, and `verify`
    /// makes one that says it was made afterwards.
    pub(crate) fn go_back(&self, version: &str) -> Result<(), Refusal> {
        if self.current().is_some_and(|m| m.version == version) {
            return Ok(());
        }
        let kept = self.before.load(self.name).ok().flatten();
        match kept.filter(|m| m.version == version) {
            Some(m) => {
                self.now.save(&m).map_err(|e| told(&e))?;
                self.before.forget(self.name).map_err(|e| told(&e))
            }
            None => self.now.forget(self.name).map_err(|e| told(&e)),
        }
    }

    /// No version is left, so no list is.
    pub(crate) fn forget_lists(&self) -> Result<(), Refusal> {
        self.now.forget(self.name).map_err(|e| told(&e))?;
        self.before.forget(self.name).map_err(|e| told(&e))
    }
}
