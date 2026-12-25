//! Pattern: Test Double - a pretended system behind the commander of `fs-lib-system-program` and a pretended `Privilege` that does
//! what `apt-get` would do to it. No test starts a program. The bytes of a pretended package are `name|version`.
use std::collections::BTreeMap;
use std::fs;
use std::sync::{Arc, Mutex, PoisonError};

use fs_kernel_os::kit::FakePlaces;
use fs_kernel_os::{Native, PackageName, ProgramOrigin, TrustedProgram};
use fs_lib_system_program::Ended;
use fs_lib_system_program::fake::{Call, Fake};

use crate::packages::deb::Deb;
use crate::packages::deb::object::APT;
use crate::packages::deb::test_root::{Root, Run};

#[derive(Default)]
pub(crate) struct System {
    /// What is installed, by name (the full version, as the control file writes it).
    pub(crate) installed: BTreeMap<String, String>,
    /// Replaces the answer of every query of the system: exit code and output.
    pub(crate) query: Option<(i32, String)>,
    /// Replaces the answer about a file.
    pub(crate) file: Option<(i32, String)>,
    /// The elevated run fails (anything but 0) and changes nothing.
    pub(crate) root: i32,
    /// The next elevated run fails and changes nothing.
    pub(crate) fail_once: bool,
    /// A removal says it went well and does nothing.
    pub(crate) deaf: bool,
    /// This many packages of the next installs go in, the one after fails and ends its run.
    pub(crate) fail_after: Option<usize>,
    /// After `dpkg-deb` read a file, the file is overwritten with these bytes (a swap between the read and the install).
    pub(crate) swap: Option<String>,
}

fn ended(code: i32, out: &str) -> Ended {
    Ended::new(Some(code), out, "boom")
}

/// What `source:Upstream-Version` says of a full version.
fn upstream(full: &str) -> &str {
    let rest = full.split_once(':').map_or(full, |(_, rest)| rest);
    rest.rsplit_once('-').map_or(rest, |(upstream, _)| upstream)
}

/// What the pretended `dpkg-deb`, `dpkg-query` and `dpkg` answer to the person.
fn answer(system: &mut System, program: &str, args: &[&str]) -> Ended {
    let last = args.last().copied().unwrap_or_default();
    if program == "/usr/bin/dpkg-deb" {
        let file = args
            .iter()
            .find(|a| a.starts_with('/'))
            .copied()
            .unwrap_or_default();
        let answer = system.file.clone().map_or_else(
            || {
                let held = fs::read_to_string(file).unwrap_or_default();
                let (name, version) = held.split_once('|').unwrap_or_default();
                ended(0, &format!("Package: {name}\nVersion: {version}\n"))
            },
            |(code, out)| ended(code, &out),
        );
        if let Some(other) = &system.swap {
            fs::write(file, other).expect("the pretended swap");
        }
        return answer;
    }
    if let Some((code, out)) = &system.query {
        return ended(*code, out);
    }
    match system.installed.get(last) {
        // the version as the system names it: without epoch and revision
        Some(version) => ended(0, &format!("ii |{}\n", upstream(version))),
        None => ended(1, ""),
    }
}

pub(crate) struct Bench {
    pub(crate) tmp: tempfile::TempDir,
    pub(crate) native: Native<Deb>,
    pub(crate) system: Arc<Mutex<System>>,
    pub(crate) root: Arc<Root>,
    pub(crate) fake: Fake,
}

impl Bench {
    pub(crate) fn new() -> Self {
        Self::built(|deb| deb)
    }

    /// The object as `build` shapes it, over the pretended system.
    pub(crate) fn built(build: impl FnOnce(Deb) -> Deb) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let system = Arc::new(Mutex::new(System::default()));
        let seen = Arc::clone(&system);
        let fake = Fake::new(move |program, args| {
            let mut system = seen.lock().unwrap_or_else(PoisonError::into_inner);
            Ok(answer(&mut system, program, args))
        });
        let places = Arc::new(FakePlaces::standard());
        let mut deb =
            Deb::with_commander(&tmp.path().join("files"), places, Box::new(fake.clone()));
        // the kernel proves a real file owned by root; a test has none, so the tool is made up (the origin rule still holds)
        deb.made_up_tool = Some(TrustedProgram::made_up_for_kit(
            APT.into(),
            ProgramOrigin::SystemTool,
        ));
        let root = Arc::new(Root::new(Arc::clone(&system)));
        Self {
            tmp,
            native: Native::new(build(deb)),
            system,
            root,
            fake,
        }
    }

    pub(crate) fn deb(&self) -> &Deb {
        self.native.system()
    }

    pub(crate) fn set(&self, change: impl FnOnce(&mut System)) {
        change(&mut self.system.lock().unwrap_or_else(PoisonError::into_inner));
    }

    pub(crate) fn calls(&self) -> Vec<Call> {
        self.fake.calls()
    }

    /// What was run with root rights.
    pub(crate) fn as_root(&self) -> Vec<Run> {
        std::mem::take(
            &mut *self
                .root
                .runs
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }

    /// Nothing of ours is left in the folder.
    pub(crate) fn clean(&self) -> bool {
        fs::read_dir(self.tmp.path().join("files")).map_or(true, |d| d.count() == 0)
    }
}

pub(crate) fn name() -> PackageName {
    PackageName::new("tasks").unwrap()
}
