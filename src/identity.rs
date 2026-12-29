//! The file that was checked is the file that runs: the proof of a program keeps the device and the inode it read (row M2); every
//! executor of this crate (the starter, the elevation) compares them with the file it is about to run and refuses a proof without an
//! identity.
//!
//! Pattern: Value Object (the identity of one file: device and inode, compared and never guessed).

use std::fs;
use std::os::unix::fs::MetadataExt as _;

use fs_core_os::{OsRefusal, ToolIdentity};

/// The file `opened` is the file the proof read: the same device and inode. No identity (a program made up) is refused too.
///
/// # Errors
/// The file is not the one that was checked, or the proof has no file.
pub(crate) fn same_file(wanted: &ToolIdentity, opened: &fs::Metadata) -> Result<(), OsRefusal> {
    if wanted.device() == opened.dev() && wanted.inode() == opened.ino() {
        Ok(())
    } else {
        Err(OsRefusal::forbidden(
            "the program is not the file that was checked",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_checked_file_is_the_file_that_runs() {
        let meta = fs::metadata("/usr/bin/true").expect("a real file");
        let path = std::path::PathBuf::from("/usr/bin/true");
        let identity = |device: u64, inode: u64| ToolIdentity::new(path.clone(), device, inode);
        assert!(same_file(&identity(meta.dev(), meta.ino()), &meta).is_ok());
        assert!(
            same_file(&identity(meta.dev(), meta.ino() + 1), &meta).is_err(),
            "a file swapped after the check"
        );
        assert!(
            same_file(&identity(meta.dev() + 1, meta.ino()), &meta).is_err(),
            "another device"
        );
    }
}
