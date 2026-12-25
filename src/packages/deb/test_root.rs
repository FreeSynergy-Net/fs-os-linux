//! Pattern: Test Double - the pretended `Privilege` of the host: the person always agrees, and `apt-get` does to the pretended system
//! what it would.
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use fs_kernel_os::{ElevatedRun, Ended as RootEnded, Finished, OsRefusal, Privilege};

use crate::packages::deb::test_kit::System;

/// One root run, as it reached the host's privilege.
pub(crate) struct Run {
    pub(crate) program: PathBuf,
    pub(crate) args: Vec<String>,
    /// What the first file argument held when the run started.
    pub(crate) file: Option<Vec<u8>>,
}

/// The files of one install run, one after the other: a run that fails half way leaves what went in before.
fn install(system: &mut System, files: &[&str]) -> bool {
    for file in files {
        if let Some(left) = system.fail_after {
            system.fail_after = left.checked_sub(1);
            if left == 0 {
                return false;
            }
        }
        let held = fs::read_to_string(file).unwrap_or_default();
        if let Some((name, version)) = held.split_once('|') {
            system.installed.insert(name.into(), version.into());
        }
    }
    true
}

/// The privilege of the host: the person always agrees, and `apt-get` does to the pretended system what it would.
pub(crate) struct Root {
    system: Arc<Mutex<System>>,
    pub(crate) runs: Mutex<Vec<Run>>,
}

impl Root {
    pub(crate) fn new(system: Arc<Mutex<System>>) -> Self {
        Self {
            system,
            runs: Mutex::default(),
        }
    }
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
            .find(|a| a.starts_with('/'))
            .and_then(|path| fs::read(path).ok());
        self.runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Run {
                program: run.program().path().to_owned(),
                args: args.clone(),
                file,
            });
        let mut system = self.system.lock().unwrap_or_else(PoisonError::into_inner);
        if std::mem::take(&mut system.fail_once) || system.root != 0 {
            return Ok(Finished::silent(RootEnded::Failed));
        }
        if args[0] == "install" {
            let files: Vec<&str> = args
                .iter()
                .filter(|a| a.starts_with('/'))
                .map(String::as_str)
                .collect();
            let end = if install(&mut system, &files) {
                RootEnded::Succeeded
            } else {
                RootEnded::Failed
            };
            return Ok(Finished::silent(end));
        }
        if !system.deaf {
            let name = args.last().map(String::as_str).unwrap_or_default();
            system.installed.remove(name);
        }
        Ok(Finished::silent(RootEnded::Succeeded))
    }
}
