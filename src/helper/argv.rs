//! The root command of ONE step, built from compiled words and typed values. A plan has no argument list; this is the only place a root
//! command line is made.
//!
//! Pattern: Builder (a typed step becomes one command line from compiled words).

use std::ffi::OsString;
use std::path::Path;

use fs_core_os::PlanStep;

/// The package tool of the system, by its absolute path (a constant of the helper, never from data).
pub const DNF5: &str = "/usr/bin/dnf5";

/// What makes `-y` unable to import a key: every package must verify against a key the rpm database already trusts (measured 21.12.2026).
const KEY_GUARDS: [&str; 3] = [
    "--setopt=*.gpgkey=",
    "--setopt=*.gpgcheck=1",
    "--setopt=localpkg_gpgcheck=1",
];

/// The command line (program first) of `step`. An install takes the path of the helper's own COPY of the staged file (never the person's path);
/// a remove takes none.
///
/// # Panics
/// Never for a plan made by the parser: an install step is always given its copy by the caller; this is checked by `None` becoming `None`.
#[must_use]
pub fn command_for(step: &PlanStep, copy: Option<&Path>) -> Option<Vec<OsString>> {
    let mut line: Vec<OsString> = vec![DNF5.into()];
    match step {
        PlanStep::Install { .. } => {
            let copy = copy.filter(|path| path.is_absolute())?;
            line.extend(["install", "-y", "--setopt=metadata_expire=never"].map(OsString::from));
            line.extend(KEY_GUARDS.map(OsString::from));
            line.push("--".into());
            line.push(copy.as_os_str().to_owned());
        }
        PlanStep::Remove { name, .. } => {
            line.extend(["remove", "-y", "--"].map(OsString::from));
            line.push(name.to_string().into());
        }
        _ => return None,
    }
    Some(line)
}
