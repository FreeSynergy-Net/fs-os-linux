//! Pattern: Memento with a staged commit - the install of one version: unpack beside the target, rename into place, record the list,
//! move the `current` link; every failure or withdrawal puts back what it changed, so a refused or cancelled install leaves no
//! half-installed tree.

use std::fs;
use std::io;
use std::path::Path;

use fs_core_os::OsRefusal as Refusal;
use fs_core_value::CheckedName as _;
use fs_core_value::{PackageName, Version};

use super::files::collect;
use super::judge::stray;
use super::ledger::Ledger;
use super::object::{TarGz, told};
use super::write::{stopped, unpack_into};

/// A folder of this version is already there. It is trusted only when it is exactly what the archive holds (the same files with
/// the same checksums and permission bits, and nothing else). The same: `fresh` goes away and the folder stays. Not the same: the
/// new tree takes the place of the folder in two renames, and the changed one is removed after.
fn replace_if_changed(stop: &dyn Fn() -> bool, fresh: &Path, destination: &Path) -> io::Result<()> {
    let wanted = collect(fresh)?;
    let same = collect(destination).is_ok_and(|have| have == wanted)
        && stray(destination, &wanted).is_ok_and(|strangers| strangers.is_empty());
    if same {
        return fs::remove_dir_all(fresh);
    }
    stopped(stop)?;
    let old = destination.with_extension(format!("old{}", std::process::id()));
    let _ = fs::remove_dir_all(&old);
    fs::rename(destination, &old)?;
    if let Err(error) = fs::rename(fresh, destination) {
        // put the old folder back: the version is never left without a tree
        let _ = fs::rename(&old, destination);
        return Err(error);
    }
    let _ = fs::remove_dir_all(&old);
    Ok(())
}

impl TarGz {
    /// Installs `bytes` as `name` `version`: unpacked from this buffer, which the caller has measured. `stop` is asked between the
    /// entries, before the unpacked folder takes its name and before the `current` link moves: a stop leaves the active version, its
    /// list and the folders as they were.
    ///
    /// # Errors
    /// The refusal: `Cancelled` when `stop` said so, otherwise `failed` with the word of the archive or the disk. Nothing of a refused
    /// install stays: the folder beside the target is removed and a new version folder is taken away again.
    pub(crate) fn unpack_and_switch(
        &self,
        name: &PackageName,
        version: &Version,
        signer: &str,
        bytes: &[u8],
        source: &str,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Refusal> {
        stopped(stop).map_err(|error| told(&error))?;
        let name = name.as_str();
        let destination = self.dir(name, version);
        let new = !destination.is_dir();
        // Unpack beside the target and rename: a half-unpacked version never exists under its name.
        let beside = destination.with_extension(format!("tmp{}", std::process::id()));
        let _ = fs::remove_dir_all(&beside);
        let unpacked = unpack_into(bytes, name, &beside, stop)
            .and_then(|()| stopped(stop))
            .and_then(|()| {
                if new {
                    fs::rename(&beside, &destination)
                } else {
                    replace_if_changed(stop, &beside, &destination)
                }
            });
        if let Err(error) = unpacked {
            let _ = fs::remove_dir_all(&beside);
            return Err(told(&error));
        }
        let ledger = Ledger::new(&self.root, name);
        let before = ledger.snapshot();
        let replaces = self.replaces(name);
        let switched = ledger
            .record(&version.to_string(), source, signer, replaces)
            .and_then(|()| {
                stopped(stop)
                    .and_then(|()| self.point_current(name, &destination))
                    .map_err(|error| told(&error))
            });
        if switched.is_err() {
            ledger.put_back(&before);
            if new {
                let _ = fs::remove_dir_all(&destination);
            }
        }
        switched
    }
}
