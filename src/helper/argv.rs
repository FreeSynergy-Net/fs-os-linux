//! The root command of ONE step, built from compiled words and typed values. A plan has no argument list; this is the only place a root
//! command line is made.
//!
//! Pattern: Builder (a typed step becomes one command line from compiled words).

use std::ffi::OsString;
use std::path::Path;

use fs_core_os::PlanStep;

/// The package tool of the system, by its absolute path (a constant of the helper, never from data).
pub const DNF5: &str = "/usr/bin/dnf5";

/// The package database tool of the system, by its absolute path: a remove goes through it (see [`command_for`]).
pub const RPM: &str = "/usr/bin/rpm";

/// What keeps an install to what the plan names: no weak dependency (a recommended package the plan never named) and no repository (the
/// package comes from the helper's own copy; every dependency is another package of the same plan, which goes in the same transaction).
const INSTALL_ONLY_NAMED: [&str; 2] = ["--setopt=install_weak_deps=False", "--disablerepo=*"];

/// The command line that asks the package database tool for the NAME inside the package file `copy` (the header of the file, not the
/// name the plan claims). `None` for a path that is not absolute.
#[must_use]
pub fn name_query_command(copy: &Path) -> Option<Vec<OsString>> {
    if !copy.is_absolute() {
        return None;
    }
    let mut line: Vec<OsString> = [RPM, "-qp", "--nomanifest", "--qf", "%{NAME}", "--"]
        .map(OsString::from)
        .to_vec();
    line.push(copy.as_os_str().to_owned());
    Some(line)
}

/// What makes `-y` unable to import a key: every package must verify against a key the rpm database already trusts (measured 21.12.2026).
const KEY_GUARDS: [&str; 3] = [
    "--setopt=*.gpgkey=",
    "--setopt=*.gpgcheck=1",
    "--setopt=localpkg_gpgcheck=1",
];

/// The command line (program first) of ONE transaction that installs every copy in `copies`: the packages of one plan depend on each other
/// (a program needs its module, a module the filesystem package), so they go to the tool together and it orders them itself. `None` for
/// no copy or a path that is not absolute.
#[must_use]
pub fn installs_command(copies: &[&Path]) -> Option<Vec<OsString>> {
    if copies.is_empty() || copies.iter().any(|path| !path.is_absolute()) {
        return None;
    }
    let mut line: Vec<OsString> = vec![DNF5.into()];
    line.extend(["install", "-y", "--setopt=metadata_expire=never"].map(OsString::from));
    line.extend(KEY_GUARDS.map(OsString::from));
    line.extend(INSTALL_ONLY_NAMED.map(OsString::from));
    line.push("--".into());
    line.extend(copies.iter().map(|path| path.as_os_str().to_owned()));
    Some(line)
}

/// The command line (program first) of `step`. An install takes the path of the helper's own COPY of the staged file (never the person's path);
/// a remove takes none and is `rpm -e` of the one named package.
///
/// # Panics
/// Never for a plan made by the parser: an install step is always given its copy by the caller; this is checked by `None` becoming `None`.
#[must_use]
pub fn command_for(step: &PlanStep, copy: Option<&Path>) -> Option<Vec<OsString>> {
    match step {
        PlanStep::Install { .. } => installs_command(&[copy?]),
        // `rpm -e` takes out the ONE named package and refuses when another package needs it; `dnf5 remove` would also take the packages
        // that require it and the dependencies nothing else needs, which no plan named and no ledger holds
        PlanStep::Remove { name, .. } => Some(
            [RPM, "-e", "--", &name.to_string()]
                .map(OsString::from)
                .to_vec(),
        ),
        _ => None,
    }
}
