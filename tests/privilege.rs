//! Rows of the polkit elevation without a dialog: the command line is the program then its arguments as separate values, and the
//! exit codes of `pkexec` map to the three honest answers.
#![cfg(all(feature = "privilege", any(target_os = "linux", target_os = "android")))]

use fs_kernel_os::{Ended, OsRefusalKind};
use fs_os_linux::privilege::{PKEXEC, command_line, outcome};

#[test]
fn exit_codes_map_to_the_answers_of_pkexec() {
    assert_eq!(outcome(Some(0)), Ok(Ended::Succeeded));
    assert_eq!(outcome(Some(1)), Ok(Ended::Failed));
    assert_eq!(outcome(None), Ok(Ended::Failed), "a signal is no success");
    assert_eq!(
        outcome(Some(126)).unwrap_err().kind(),
        OsRefusalKind::Cancelled
    );
    assert_eq!(
        outcome(Some(127)).unwrap_err().kind(),
        OsRefusalKind::Forbidden
    );
}

#[test]
fn the_tool_is_an_absolute_constant() {
    assert!(PKEXEC.starts_with('/'));
    let _ = command_line; // the line itself needs a TrustedProgram, which only a `Places` proves: covered by the consumers' rows
}

#[test]
fn the_environment_is_cleared_to_the_session_names_and_a_fixed_path() {
    // `pkexec_command` needs an ElevatedRun, which needs a proved program: the proof of the real /usr/bin tool.
    use fs_kernel_os::{
        Anchor, ElevatedRun, PersonAnchors, PlaceRefusal, Places, SessionPerson, SystemAnchors,
        trust_system_tool,
    };
    struct Usr(SystemAnchors);
    impl Places for Usr {
        fn system(&self) -> &SystemAnchors {
            &self.0
        }
        fn person(&self, _: &SessionPerson) -> Result<PersonAnchors, PlaceRefusal> {
            Err(PlaceRefusal::Unreadable)
        }
    }
    let bin = || Anchor::new("/usr/bin").expect("absolute");
    let places = Usr(SystemAnchors {
        starter: bin(),
        modules: bin(),
        programs: bin(),
        share: bin(),
        tools: vec![bin()],
        elevatable: vec!["/usr/bin/true".into()],
    });
    let tool =
        trust_system_tool(&places, std::path::Path::new("/usr/bin/true")).expect("a listed tool");
    let command = fs_os_linux::privilege::pkexec_command(
        &ElevatedRun::new(tool, vec![fs_kernel_os::Argument::Flag("x")])
            .expect("a proved program with an identity"),
    );
    let envs: Vec<_> = command
        .get_envs()
        .filter_map(|(k, v)| v.map(|_| k.to_string_lossy().into_owned()))
        .collect();
    assert!(envs.iter().any(|k| k == "PATH"));
    assert!(
        envs.iter()
            .all(|k| k == "PATH" || fs_kernel_os::START_ENV.contains(&k.as_str())),
        "{envs:?}"
    );
    let args: Vec<_> = command
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        args,
        ["/usr/bin/true", "x"],
        "the proved path first, the arguments as separate values"
    );
}
