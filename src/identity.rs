//! The file that was checked is the file that runs: the proof of a program keeps the device and the inode it read (advisor row M2); every
//! executor of this crate (the starter, the elevation) compares them with the file it is about to run and refuses a proof without an
//! identity.
//!
//! Pattern: Value Object (the identity of one file: device and inode, compared and never guessed).

use std::fs;
use std::os::unix::fs::MetadataExt as _;

use fs_kernel_os::{FileIdentity, OsRefusal};

/// The file `opened` is the file the proof read: the same device and inode. No identity (a program made up) is refused too.
///
/// # Errors
/// The file is not the one that was checked, or the proof has no file.
pub(crate) fn same_file(
    wanted: Option<FileIdentity>,
    opened: &fs::Metadata,
) -> Result<(), OsRefusal> {
    match wanted {
        Some(w) if w.device == opened.dev() && w.inode == opened.ino() => Ok(()),
        Some(_) => Err(OsRefusal::forbidden(
            "the program is not the file that was checked",
        )),
        None => Err(OsRefusal::forbidden("the program has no proof of its file")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_checked_file_is_the_file_that_runs() {
        let meta = fs::metadata("/usr/bin/true").expect("a real file");
        let same = FileIdentity {
            device: meta.dev(),
            inode: meta.ino(),
        };
        assert!(same_file(Some(same), &meta).is_ok());
        let swapped = FileIdentity {
            inode: same.inode + 1,
            ..same
        };
        assert!(
            same_file(Some(swapped), &meta).is_err(),
            "a file swapped after the check"
        );
        let other_device = FileIdentity {
            device: same.device + 1,
            ..same
        };
        assert!(same_file(Some(other_device), &meta).is_err());
        assert!(
            same_file(None, &meta).is_err(),
            "a proof without a file never starts"
        );
    }
}
