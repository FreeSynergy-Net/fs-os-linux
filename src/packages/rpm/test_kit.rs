//! Pattern: Test Double - a pretended system behind the commander of `fs-lib-system-program` and a pretended `Privilege` that does
//! what `dnf` would do to it. No test starts a program. The bytes of a pretended package are `name|version`.
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use fs_core_value::{CheckedName as _, PackageName};
use fs_lib_system_program::Ended;
use fs_lib_system_program::fake::{Call, Fake};
use fs_os_contract::RootNode;
use fs_os_contract::{ElevatedRun, Ended as RootEnded, Finished, Native, OsRefusal, Privilege};

use crate::packages::rpm::Rpm;
use crate::packages::rpm::object::DNF;

#[derive(Default)]
pub(crate) struct System {
    /// What is installed, by name.
    pub(crate) installed: BTreeMap<String, String>,
    /// Replaces the answer of every query of the system: exit code and output.
    pub(crate) query: Option<(i32, String)>,
    /// Replaces the answer about a file.
    pub(crate) file: Option<(i32, String)>,
    /// Replaces the answer to `rpm -qp --requires`.
    pub(crate) requires: Option<(i32, String)>,
    /// Capabilities some installed package provides.
    pub(crate) provides: Vec<String>,
    /// The answer to `rpm -qp --provides`, and to the versions of an installed capability.
    pub(crate) says: (String, String),
    /// The answer to `dnf repolist --all`: exit code and output.
    pub(crate) repos: (i32, String),
    /// The answer to `rpm -ql`: exit code and the files of the package, one per line.
    pub(crate) listing: (i32, String),
    /// The answer to `rpmkeys --list`: the keys the rpm db trusts, one per line (fingerprint, then the name).
    pub(crate) keys: String,
    /// The answers about where a package came from.
    pub(crate) origin: crate::packages::rpm::tests_origin::Says,
    /// The root run ends with this code (`Failed` when not 0) and changes nothing.
    pub(crate) root: i32,
    /// The next root run fails and changes nothing.
    pub(crate) fail_once: bool,
    /// A removal says it went well and does nothing.
    pub(crate) deaf: bool,
    /// After `rpm -qp` read a file, the file is overwritten with these bytes (a swap between the read and the install).
    pub(crate) swap: Option<String>,
}

fn ended(code: i32, out: &str) -> Ended {
    Ended::new(Some(code), out, "boom")
}

/// `rpm -q --qf <name|version> -- names`: one line per name, exit code 1 when one is not installed.
fn state_of(system: &System, names: &[&str]) -> Ended {
    if let Some((code, out)) = &system.query {
        return ended(*code, out);
    }
    let lines: Vec<String> = names
        .iter()
        .map(|name| match system.installed.get(*name) {
            Some(version) => format!("{name}|{version}\n"),
            None => format!("package {name} is not installed\n"),
        })
        .collect();
    let missing = names.iter().any(|n| !system.installed.contains_key(*n));
    let out = lines.concat();
    ended(i32::from(missing), &out)
}

/// What the pretended `rpm`, `rpmkeys` and `dnf` answer to the person.
pub(crate) fn answer(system: &mut System, program: &str, args: &[&str]) -> Ended {
    let last = args.last().copied().unwrap_or_default();
    if args.first() == Some(&"-qa") {
        let all: String = system
            .installed
            .iter()
            .map(|(name, version)| format!("{name}|{version}\n"))
            .collect();
        return system
            .query
            .clone()
            .map_or_else(|| ended(0, &all), |(code, out)| ended(code, &out));
    }
    if args.first() == Some(&"-ql") {
        return ended(system.listing.0, &system.listing.1);
    }
    if program == "/usr/bin/rpmkeys" && args == ["--list"] {
        return ended(0, &system.keys);
    }
    if args.first() == Some(&"repolist") {
        return ended(system.repos.0, &system.repos.1);
    }
    if let Some(ended) = crate::packages::rpm::tests_origin::answer(system, program, args) {
        return ended;
    }
    if args.contains(&"--provides") {
        return ended(0, &system.says.0);
    }
    if args.contains(&"--whatprovides") && args.contains(&"--qf") {
        return ended(0, &system.says.1);
    }
    if args.contains(&"--whatprovides") {
        if system.provides.iter().any(|p| p == last) {
            return ended(0, "tasks-1.0.0-1.fc45.x86_64\n");
        }
        return Ended::new(Some(1), &format!("no package provides {last}\n"), "");
    }
    if args.contains(&"--requires") {
        let (code, out) = system.requires.clone().unwrap_or((0, String::new()));
        return ended(code, &out);
    }
    if args[0] == "-qp" {
        let held = || fs::read_to_string(last).unwrap_or_default();
        let said = system.file.clone();
        let answer = said.map_or_else(
            || ended(0, &format!("{}\n", held())),
            |(code, out)| ended(code, &out),
        );
        if let Some(other) = &system.swap {
            fs::write(last, other).expect("the pretended swap");
        }
        return answer;
    }
    let at = args
        .iter()
        .position(|a| *a == "--")
        .map_or(args.len(), |i| i + 1);
    state_of(system, &args[at..])
}

/// One root run, as it reached the host's privilege.
pub(crate) struct Run {
    pub(crate) program: PathBuf,
    pub(crate) args: Vec<String>,
    /// What the last file argument held when the run started.
    pub(crate) file: Option<Vec<u8>>,
}

/// The privilege of the host: the person always agrees, and `dnf` does to the pretended system what it would.
pub(crate) struct Root {
    system: Arc<Mutex<System>>,
    pub(crate) runs: Mutex<Vec<Run>>,
}

impl Privilege for Root {
    fn ask(&self, run: &ElevatedRun) -> Result<Finished, OsRefusal> {
        let args: Vec<String> = run
            .arguments()
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let file = args
            .iter()
            .rfind(|a| a.starts_with('/'))
            .and_then(|a| fs::read(a).ok());
        self.runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Run {
                program: run.program().identity().path().to_owned(),
                args: args.clone(),
                file,
            });
        let mut system = self.system.lock().unwrap_or_else(PoisonError::into_inner);
        if std::mem::take(&mut system.fail_once) || system.root != 0 {
            return Ok(Finished::silent(RootEnded::Failed));
        }
        if args[0] == "install" {
            for path in args.iter().filter(|a| a.starts_with('/')) {
                let held = fs::read_to_string(path).unwrap_or_default();
                if let Some((name, version)) = held.split_once('|') {
                    system.installed.insert(name.into(), version.into());
                }
            }
        } else if !system.deaf {
            let name = args.last().map(String::as_str).unwrap_or_default();
            system.installed.remove(name);
        }
        Ok(Finished::silent(RootEnded::Succeeded))
    }
}

pub(crate) struct Bench {
    pub(crate) tmp: tempfile::TempDir,
    pub(crate) native: Native<Rpm>,
    pub(crate) system: Arc<Mutex<System>>,
    pub(crate) root: Arc<Root>,
    pub(crate) fake: Fake,
}

impl Bench {
    pub(crate) fn new() -> Self {
        Self::built(|rpm| rpm)
    }

    /// The object as `build` shapes it (sealed, trusting a key), over the pretended system.
    pub(crate) fn built(build: impl FnOnce(Rpm) -> Rpm) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let system = Arc::new(Mutex::new(System::default()));
        let seen = Arc::clone(&system);
        let fake = Fake::new(move |program, args| {
            let mut system = seen.lock().unwrap_or_else(PoisonError::into_inner);
            Ok(answer(&mut system, program, args))
        });
        let places = Arc::new(RootNode);
        let mut rpm =
            Rpm::with_commander(&tmp.path().join("files"), places, Box::new(fake.clone()));
        // the kernel proves a real file owned by root; a test has none, so the tool is made up (the origin rule still holds)
        rpm.made_up_tool = Some(DNF.into());
        let root = Arc::new(Root {
            system: Arc::clone(&system),
            runs: Mutex::default(),
        });
        Self {
            tmp,
            native: Native::new(build(rpm)),
            system,
            root,
            fake,
        }
    }

    pub(crate) fn rpm(&self) -> &Rpm {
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
    PackageName::parse("tasks").unwrap()
}
