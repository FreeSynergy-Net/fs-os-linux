//! The places of Linux: where the system keeps programs, tools and shared files, and where a person keeps theirs.
//!
//! Pattern: Specification (DATA only). A family hands over anchors; it never proves a program (that is `fs_kernel_os::trust_program` /
//! `trust_system_tool`, which read the real files and add the kernel's own floors). The system layout follows the FHS: the starter
//! lives in `/usr/bin`, modules below `/usr/libexec/freesynergy/modules`, programs and shared files below `/usr/share/freesynergy`; the
//! person's folders come from the home in the user database by uid (never `$HOME`) and `/run/user/<uid>`.

use std::fs;
use std::path::PathBuf;

use fs_kernel_os::{Anchor, PersonAnchors, PlaceRefusal, Places, SessionPerson, SystemAnchors};
use fs_kernel_types::contract_name::CheckedName as _;

/// Pattern: Specification - the places of Linux (data of the family).
pub struct LinuxPlaces {
    system: SystemAnchors,
}

fn anchor(path: &str) -> Anchor {
    Anchor::new(path).expect("a constant of this crate is absolute")
}

impl LinuxPlaces {
    /// The places of a Linux system with the anchors described above and the closed list of elevatable tools of this family.
    #[must_use]
    pub fn new() -> Self {
        Self {
            system: SystemAnchors {
                starter: anchor("/usr/bin"),
                modules: anchor("/usr/libexec/freesynergy/modules"),
                programs: anchor("/usr/share/freesynergy/programs"),
                share: anchor("/usr/share/freesynergy"),
                tools: vec![anchor("/usr/bin"), anchor("/usr/sbin")],
                elevatable: crate::tools::elevatable(),
            },
        }
    }
}

impl Default for LinuxPlaces {
    fn default() -> Self {
        Self::new()
    }
}

/// The home of user `uid` from the text of a passwd file; the first entry wins, as in the system.
fn passwd_home(passwd: &str, uid: u32) -> Option<PathBuf> {
    let want = uid.to_string();
    passwd.lines().find_map(|line| {
        let mut f = line.split(':');
        let name = f.next()?;
        if name.is_empty() || name.starts_with('#') || f.nth(1)? != want {
            return None;
        }
        let home = PathBuf::from(f.nth(2)?);
        home.is_absolute().then_some(home)
    })
}

impl Places for LinuxPlaces {
    fn system(&self) -> &SystemAnchors {
        &self.system
    }

    fn person(&self, person: &SessionPerson) -> Result<PersonAnchors, PlaceRefusal> {
        // Only the person this process runs as has anchors here: another person's folders are not ours to name.
        let me = crate::processes::session_person().map_err(|_| PlaceRefusal::Unreadable)?;
        if me.as_str() != person.as_str() {
            return Err(PlaceRefusal::Unreadable);
        }
        let uid = rustix::process::geteuid().as_raw();
        let passwd = fs::read_to_string("/etc/passwd").map_err(|_| PlaceRefusal::Unreadable)?;
        let home = passwd_home(&passwd, uid).ok_or(PlaceRefusal::Unreadable)?;
        Ok(PersonAnchors {
            data: Anchor::new(home.join(".local/share/freesynergy"))?,
            runtime: Anchor::new(format!("/run/user/{uid}/freesynergy"))?,
            config: Anchor::new(home.join(".config/freesynergy"))?,
            // The state place is FIXED from the home by uid: `$XDG_STATE_HOME` is the environment, which no place ever reads.
            state: Anchor::new(home.join(".local/state/freesynergy"))?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_anchors_are_the_fhs_places_and_the_list_of_tools() {
        let places = LinuxPlaces::new();
        let system = places.system();
        assert!(
            system
                .starter
                .holds(std::path::Path::new("/usr/bin/fs-starter"))
        );
        assert!(
            system
                .modules
                .holds(std::path::Path::new("/usr/libexec/freesynergy/modules/x"))
        );
        assert!(!system.programs.holds(std::path::Path::new("/tmp/x")));
        assert_eq!(system.elevatable, crate::tools::elevatable());
    }

    #[test]
    fn the_home_comes_from_the_user_database_by_uid_and_never_from_the_environment() {
        let passwd =
            "anna:x:1000:1000::/home/anna:/bin/sh\nanna2:x:1000:1000::/home/other:/bin/sh\n";
        assert_eq!(passwd_home(passwd, 1000), Some("/home/anna".into()));
        assert_eq!(passwd_home(passwd, 7), None);
    }

    #[test]
    fn a_passwd_line_that_is_no_account_or_has_no_absolute_home_names_no_home() {
        // card N4: the user database is /etc/passwd only (no NSS, no directory service); what it cannot say plainly is Unreadable, never a guess
        let passwd = "# 1000:x:1000::/home/comment:/bin/sh\n\nshort:x:1000\nrel:x:1000:1000::relative/home:/bin/sh\n";
        assert_eq!(passwd_home(passwd, 1000), None);
        // the first entry with the uid wins even when it has no usable home: a later entry never fills in
        let later = "a:x:5:5::relative:/bin/sh\nb:x:5:5::/home/b:/bin/sh\n";
        assert_eq!(passwd_home(later, 5), Some("/home/b".into()));
    }

    #[test]
    fn only_the_person_this_process_runs_as_has_anchors() {
        let places = LinuxPlaces::new();
        let nobody = SessionPerson::parse("somebody-else-entirely").expect("a name");
        assert!(places.person(&nobody).is_err());
        if let Ok(me) = crate::processes::session_person() {
            let anchors = places.person(&me).expect("my own anchors");
            assert!(anchors.data.path().is_absolute());
            assert!(anchors.runtime.path().starts_with("/run/user"));
        }
    }
}
