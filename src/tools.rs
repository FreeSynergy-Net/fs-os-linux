//! The tools of Linux that may run elevated: a CLOSED list of exact paths (data of the family, advisor row M3). A package kind asks the
//! kernel (`fs_kernel_os::trust_system_tool`) for ITS tool by one of these paths; a shell, an interpreter or a launcher is refused by the
//! kernel even when somebody adds it here. `/usr/bin` only (on a usr-merged system `/bin` and `/sbin` are links, which the proof refuses).
//!
//! Pattern: Closed list (exact paths as data, never a pattern).

use std::path::PathBuf;

/// The exact paths of the elevatable tools of this family: the rpm family and the deb family (`dnf5`, `rpm`, `apt-get`, `dpkg`).
/// The entries are REAL files: `/usr/bin/dnf` is a link (to `dnf5`, to `dnf-3` on Fedora 40 and older) and the kernel walk refuses links, so the
/// real file is listed (`dnf-3` only when dnf4 is supported: a row of its own then). Adding a path is a security decision: it needs a row of the security pairs.
#[must_use]
pub fn elevatable() -> Vec<PathBuf> {
    [
        "/usr/bin/dnf5",
        "/usr/bin/rpm",
        "/usr/bin/apt-get",
        "/usr/bin/dpkg",
    ]
    .into_iter()
    .map(PathBuf::from)
    .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_list_is_absolute_exact_paths_under_usr_bin_and_names_no_launcher() {
        let list = super::elevatable();
        assert_ne!(list.len(), 0);
        for path in list {
            assert!(path.starts_with("/usr/bin"), "{}", path.display());
            let name = path.file_name().and_then(|n| n.to_str()).expect("a name");
            for launcher in [
                "sh", "bash", "env", "perl", "sudo", "su", "busybox", "pkexec",
            ] {
                assert_ne!(name, launcher);
            }
            assert!(!name.starts_with("python"));
        }
    }

    /// Card K5: every entry of the list has its OWN row (a new entry needs a new row and a security row, never a silent addition).
    fn on_the_list(path: &str) {
        assert!(
            super::elevatable().contains(&std::path::PathBuf::from(path)),
            "{path} is on the list"
        );
    }

    #[test]
    fn dnf5_is_listed() {
        on_the_list("/usr/bin/dnf5");
    }

    #[test]
    fn rpm_is_listed() {
        on_the_list("/usr/bin/rpm");
    }

    #[test]
    fn apt_get_is_listed() {
        on_the_list("/usr/bin/apt-get");
    }

    #[test]
    fn dpkg_is_listed() {
        on_the_list("/usr/bin/dpkg");
    }

    /// M1 (Advisor3): every listed path that exists on this system is a REGULAR FILE and no link, so the proof can succeed.
    #[test]
    fn every_listed_path_that_exists_is_a_regular_file_and_no_link() {
        for path in super::elevatable() {
            if let Ok(meta) = std::fs::symlink_metadata(&path) {
                assert!(
                    meta.file_type().is_file(),
                    "{} is a link or no file",
                    path.display()
                );
            }
        }
    }

    #[test]
    fn nothing_else_is_listed() {
        assert_eq!(
            super::elevatable().len(),
            4,
            "a new entry needs its own row above and a security row"
        );
    }
}
