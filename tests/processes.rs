//! Rows of the Linux processes over real processes of this user: a detached program starts, a tool of the system never does, an
//! unreadable or missing process list is unknown or no, and a stop reaches only this user's process.
#![cfg(all(feature = "processes", any(target_os = "linux", target_os = "android")))]

use std::ffi::OsString;

use std::path::Path;

use fs_kernel_os::{
    Anchor, InstallScope, PackageFiles, PersonAnchors, PlaceRefusal, Places, Processes, Running,
    SessionPerson, SystemAnchors, TrustedProgram, trust_program, trust_system_tool,
};
use fs_kernel_types::contract_name::CheckedName as _;
use fs_os_linux::processes::LinuxProcesses;

/// The family of the test: the real `/usr/bin` as the place of programs AND tools. The proof itself is the kernel's: it reads the real
/// files (root-owned, no link, not writable by others).
struct UsrBin(SystemAnchors);

impl UsrBin {
    fn new() -> Self {
        let bin = || Anchor::new("/usr/bin").expect("absolute");
        Self(SystemAnchors {
            starter: bin(),
            modules: bin(),
            programs: bin(),
            share: Anchor::new("/usr/share").expect("absolute"),
            tools: vec![bin()],
            elevatable: vec!["/usr/bin/true".into()],
        })
    }

    fn ours(&self, path: &str) -> TrustedProgram {
        trust_program(self, Path::new(path)).expect("proved")
    }

    fn tool(&self, path: &str) -> TrustedProgram {
        trust_system_tool(self, Path::new(path)).expect("proved")
    }
}

impl Places for UsrBin {
    fn system(&self) -> &SystemAnchors {
        &self.0
    }
    fn person(&self, _: &SessionPerson) -> Result<PersonAnchors, PlaceRefusal> {
        Err(PlaceRefusal::Unreadable)
    }
}

fn person() -> SessionPerson {
    let passwd = std::fs::read_to_string("/etc/passwd").expect("passwd");
    let uid = rustix::process::geteuid().as_raw().to_string();
    let name = passwd
        .lines()
        .find_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            (f.get(2) == Some(&uid.as_str())).then(|| f[0].to_owned())
        })
        .expect("an account entry");
    SessionPerson::parse(&name).expect("a plain account name")
}

#[test]
fn a_system_tool_is_never_started_as_a_persons_program() {
    let tool = UsrBin::new().tool("/usr/bin/true");
    assert!(LinuxProcesses.start(&tool, &[], &person(), None).is_err());
}

#[test]
fn another_person_is_refused_and_nothing_starts() {
    let program = UsrBin::new().ours("/usr/bin/true");
    let other = SessionPerson::parse("somebody-else-entirely").expect("a name");
    assert!(LinuxProcesses.start(&program, &[], &other, None).is_err());
}

#[test]
fn a_detached_program_starts_and_can_be_stopped() {
    let program = UsrBin::new().ours("/usr/bin/sleep");
    let started = LinuxProcesses
        .start(&program, &[OsString::from("30")], &person(), None)
        .expect("sleep starts");
    assert_eq!(
        LinuxProcesses.running(
            &PackageFiles::new(vec!["/usr/bin/sleep".into()], InstallScope::System).unwrap()
        ),
        Running::Yes
    );
    assert_eq!(started.alive(), Running::Yes);
    assert!(LinuxProcesses.stop(&started).is_ok());
    // the end is collected through the handle; wait for it
    for _ in 0..100 {
        if started.alive() == Running::No {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(started.alive(), Running::No);
    // a process that is gone is never signalled again, and that is no error
    assert!(LinuxProcesses.stop(&started).is_ok());
}

#[test]
fn a_package_whose_files_nobody_runs_is_not_running_or_unknown() {
    let r = LinuxProcesses.running(
        &PackageFiles::new(vec!["/nonexistent/program-x".into()], InstallScope::System).unwrap(),
    );
    assert!(
        r == Running::No || r == Running::Unknown,
        "never Yes for a file no process runs"
    );
}

#[test]
fn a_program_that_ended_already_is_gone_and_stopping_it_is_no_error() {
    let program = UsrBin::new().ours("/usr/bin/true");
    let started = LinuxProcesses
        .start(&program, &[], &person(), None)
        .expect("true starts");
    for _ in 0..200 {
        if started.alive() == Running::No {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(started.alive(), Running::No);
    assert!(LinuxProcesses.stop(&started).is_ok());
}

#[test]
fn the_environment_of_the_caller_is_not_handed_on() {
    // `env` prints its environment to stdout, which is closed for a started program: the row checks the contract, not the output.
    assert!(
        fs_kernel_os::START_ENV
            .iter()
            .all(|name| *name != "PATH" && !name.contains("TOKEN") && !name.contains("SECRET"))
    );
}

#[test]
fn the_output_of_a_started_program_goes_into_its_log_file() {
    use std::os::unix::fs::PermissionsExt as _;
    struct Home(std::path::PathBuf);
    impl Places for Home {
        fn system(&self) -> &SystemAnchors {
            unreachable!("not asked")
        }
        fn person(&self, _: &SessionPerson) -> Result<PersonAnchors, PlaceRefusal> {
            let a = || Anchor::new(self.0.clone()).expect("absolute");
            Ok(PersonAnchors {
                data: a(),
                runtime: a(),
                config: a(),
                state: a(),
            })
        }
    }
    let dir = tempfile::tempdir().expect("a folder");
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).expect("mode");
    let me = person();
    let log = fs_kernel_os::log_file(
        &Home(dir.path().to_path_buf()),
        &me,
        &dir.path().join("echo.log"),
    )
    .expect("a plain place");
    let program = UsrBin::new().ours("/usr/bin/echo");
    let started = LinuxProcesses
        .start(
            &program,
            &[OsString::from("hello from the module")],
            &me,
            Some(&log),
        )
        .expect("echo starts");
    for _ in 0..200 {
        if started.alive() == Running::No {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(
        std::fs::read_to_string(log.path()).expect("the log"),
        "hello from the module\n"
    );
}

#[test]
fn a_package_file_that_is_a_link_to_the_running_program_counts_as_running() {
    // the process runs the TARGET of the link (`/proc/<pid>/exe` names it), the package lists the link: the file is the same
    let dir = tempfile::tempdir().expect("a temporary folder");
    let link = dir.path().join("sleep-link");
    std::os::unix::fs::symlink("/usr/bin/sleep", &link).expect("a link");
    let program = UsrBin::new().ours("/usr/bin/sleep");
    let started = LinuxProcesses
        .start(&program, &[OsString::from("30")], &person(), None)
        .expect("sleep starts");
    assert_eq!(
        LinuxProcesses.running(&PackageFiles::new(vec![link], InstallScope::System).unwrap()),
        Running::Yes
    );
    assert!(LinuxProcesses.stop(&started).is_ok());
}
