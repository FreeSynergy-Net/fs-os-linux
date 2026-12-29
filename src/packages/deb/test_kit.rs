//! A pretended system behind the commander of `fs-lib-system-program` (queries) and a pretended privilege (the one elevated command).
//!
//! Pattern: Test Double - no test starts a program. The bytes of a pretended package are `name|version`. The privilege, the spy on the
//! elevated runs, the stage entry and the scratch folder are the kit of the system crate; only the pretended `dpkg` and `apt-get` are
//! the kind's own.
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use fs_core_value::{CheckedName as _, PackageName, Version};
use fs_lib_system_program::Ended;
use fs_lib_system_program::fake::{Call, Fake};
use fs_os_contract::kit::{Agreeing, Bench as Folder, Ran, bench_folder, staged};
use fs_os_contract::{Native, Order, Privilege, RootNode};

use crate::packages::deb::Deb;

#[derive(Default)]
pub(crate) struct System {
    /// What is installed, by name.
    pub(crate) installed: BTreeMap<String, String>,
    /// Replaces the answer of every query of the system: exit code and output.
    pub(crate) query: Option<(i32, String)>,
    /// Replaces the answer about a file.
    pub(crate) file: Option<(i32, String)>,
    /// The elevated run fails (anything but 0) and changes nothing.
    pub(crate) root: i32,
    /// The elevated run times out and changes nothing.
    pub(crate) timeout: bool,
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

/// What the pretended `apt-get` does to the pretended system when it works: install the files it is handed, or remove the last name.
fn change(system: &Mutex<System>, args: &[String]) {
    let mut system = system.lock().unwrap();
    if args.first().map(String::as_str) == Some("install") {
        for file in args.iter().filter(|a| a.starts_with('/')) {
            let held = fs::read_to_string(file).unwrap_or_default();
            if let Some((name, version)) = held.split_once('|') {
                system.installed.insert(name.into(), version.into());
            }
        }
    } else {
        system
            .installed
            .remove(args.last().map_or("", String::as_str));
    }
}

pub(crate) struct Bench {
    folder: Folder,
    pub(crate) files: PathBuf,
    pub(crate) object: Native<Deb>,
    host: Agreeing,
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
        let mut deb = Deb::with_commander(&files, Arc::new(RootNode), Box::new(fake.clone()));
        deb.made_up_tool = Some("/usr/bin/apt-get".into());
        let changed = Arc::clone(&system);
        let host = Agreeing::new(move |args| change(&changed, args));
        Self {
            folder,
            files,
            object: Native::new(deb),
            host,
            system,
            fake,
        }
    }

    pub(crate) fn privilege(&self) -> &dyn Privilege {
        &self.host
    }

    /// Changes the pretended system; a run of root that is set to fail or to time out changes nothing.
    pub(crate) fn set(&self, change: impl FnOnce(&mut System)) {
        let mut system = self.system.lock().unwrap();
        change(&mut system);
        if system.timeout {
            self.host.time_out();
        } else if system.root != 0 {
            self.host.fail();
        }
    }

    pub(crate) fn calls(&self) -> Vec<Call> {
        self.fake.calls()
    }

    /// What was run with root rights.
    pub(crate) fn as_root(&self) -> Vec<Ran> {
        self.host.ran()
    }

    /// Nothing of ours is left in the folder.
    pub(crate) fn clean(&self) -> bool {
        self.folder.clean()
    }

    /// `tasks` 1.0.0 with a file that holds `file`; the error is the detail of the refusal.
    pub(crate) fn place(&self, file: &str) -> Result<(), String> {
        let bytes = staged(file.as_bytes());
        let tasks = name();
        self.object
            .place(
                &Order::new(&tasks, Version::new(1, 0, 0), &bytes, ""),
                self.privilege(),
            )
            .map_err(|r| r.detail().to_owned())
    }
}

pub(crate) fn name() -> PackageName {
    PackageName::parse("tasks").unwrap()
}
