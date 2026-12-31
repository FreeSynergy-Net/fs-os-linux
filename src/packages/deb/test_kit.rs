//! A pretended system behind the commander of `fs-lib-system-program` (queries).
//!
//! Pattern: Test Double - no test starts a program. The bytes of a pretended package are `name|version`. The stage entry and the
//! scratch folder are the kit of the contract crate; only the pretended `dpkg` is the kind's own.
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use fs_core_os::kit::{Bench as Folder, bench_folder, staged};
use fs_core_os::{Native, Order};
use fs_core_value::{CheckedName as _, PackageName, Version};
use fs_lib_system_program::Ended;
use fs_lib_system_program::fake::{Call, Fake};

use crate::packages::deb::Deb;

#[derive(Default)]
pub(crate) struct System {
    /// What is installed, by name.
    pub(crate) installed: BTreeMap<String, String>,
    /// Replaces the answer of every query of the system: exit code and output.
    pub(crate) query: Option<(i32, String)>,
    /// Replaces the answer about a file.
    pub(crate) file: Option<(i32, String)>,
}

fn ended(code: i32, out: &str) -> Ended {
    Ended::new(Some(code), out, "boom")
}

/// What `source:Upstream-Version` says of a full version.
fn upstream(full: &str) -> &str {
    let rest = full.split_once(':').map_or(full, |(_, rest)| rest);
    rest.rsplit_once('-').map_or(rest, |(upstream, _)| upstream)
}

fn answer(system: &System, program: &str, args: &[&str]) -> Ended {
    let last = args.last().copied().unwrap_or_default();
    if program == "/usr/bin/dpkg-deb" {
        if let Some((code, out)) = &system.file {
            return ended(*code, out);
        }
        let held = fs::read_to_string(args[1]).unwrap_or_default();
        let (name, version) = held.split_once('|').unwrap_or_default();
        return ended(0, &format!("Package: {name}\nVersion: {version}\n"));
    }
    if let Some((code, out)) = &system.query {
        return ended(*code, out);
    }
    if args.len() == 2 && args[0] == "-W" {
        // no name asked: the list of everything installed
        let all: String = system
            .installed
            .iter()
            .map(|(name, version)| format!("ii |{name}|{}\n", upstream(version)))
            .collect();
        return ended(0, &all);
    }
    match system.installed.get(last) {
        Some(version) => ended(0, &format!("ii |{}\n", upstream(version))),
        None => ended(1, ""),
    }
}

pub(crate) struct Bench {
    folder: Folder,
    pub(crate) files: PathBuf,
    pub(crate) object: Native<Deb>,
    system: Arc<Mutex<System>>,
    fake: Fake,
}

impl Bench {
    /// A bench below the folder of the test binary (inside the build's target folder, never below /tmp); the path is its own real path.
    pub(crate) fn new() -> Self {
        let folder = bench_folder("fs-deb-");
        let files = folder.files.clone();
        let system = Arc::new(Mutex::new(System::default()));
        let seen = Arc::clone(&system);
        let fake = Fake::new(move |program, args| Ok(answer(&seen.lock().unwrap(), program, args)));
        let deb = Deb::with_commander(&files, Box::new(fake.clone()));
        Self {
            folder,
            files,
            object: Native::new(deb),
            system,
            fake,
        }
    }

    /// Changes the pretended system.
    pub(crate) fn set(&self, change: impl FnOnce(&mut System)) {
        change(&mut self.system.lock().unwrap());
    }

    pub(crate) fn calls(&self) -> Vec<Call> {
        self.fake.calls()
    }

    /// Nothing of ours is left in the folder.
    pub(crate) fn clean(&self) -> bool {
        self.folder.clean()
    }

    /// The same order only looked at: the file holds what the command names (nothing is built).
    pub(crate) fn look(&self, file: &str) -> Result<(), String> {
        let bytes = staged(file.as_bytes());
        let tasks = name();
        self.object
            .look(&Order::new(&tasks, Version::new(1, 0, 0), &bytes, ""))
            .map_err(|r| r.detail().to_owned())
    }
}

pub(crate) fn name() -> PackageName {
    PackageName::parse("tasks").unwrap()
}
