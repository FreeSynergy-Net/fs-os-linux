//! Rows of the polkit elevation without a dialog: the command line is the program then its arguments as separate values, and the
//! exit codes of `pkexec` map to the three honest answers.
#![cfg(all(feature = "privilege", any(target_os = "linux", target_os = "android")))]

use fs_core_os::{Ended, OsRefusalKind};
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

#[cfg(fs_os_fake)]
#[test]
fn the_environment_is_cleared_to_the_session_names_and_a_fixed_path() {
    // `pkexec_command` needs an ElevatedRun, which needs a tool of the contract: the made-up tool of the kit (no judgement here; the
    // judgement of a real tool is the contract's and its node's row).
    use fs_core_os::{ElevatedRun, TrustedTool};
    let tool = TrustedTool::made_up_for_kit(std::path::Path::new("/usr/bin/true"));
    let command = fs_os_linux::privilege::pkexec_command(
        &ElevatedRun::new(tool, vec![fs_core_os::Argument::Flag("x")])
            .expect("a proved program with an identity"),
    );
    let envs: Vec<_> = command
        .get_envs()
        .filter_map(|(k, v)| v.map(|_| k.to_string_lossy().into_owned()))
        .collect();
    assert!(envs.iter().any(|k| k == "PATH"));
    assert!(
        envs.iter()
            .all(|k| k == "PATH" || fs_core_os::START_ENV.contains(&k.as_str())),
        "{envs:?}"
    );
    for name in [
        "HOME",
        "USER",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
    ] {
        assert!(
            !envs.iter().any(|k| k == name),
            "{name} must never reach the elevation: {envs:?}"
        );
    }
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

// The time bound (rows over a made-up program: `run_bounded` is the part of `ask` that needs no pkexec and no proved program).
mod bounded {
    use std::process::Command;
    use std::time::{Duration, Instant};

    use fs_core_os::Ended;
    use fs_os_linux::privilege::{MAX_LIMIT, Pkexec, run_bounded};

    fn sh(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn a_program_that_never_ends_is_timed_out_not_failed() {
        let start = Instant::now();
        let done = run_bounded(sh("echo started; exec sleep 5"), Duration::from_millis(300))
            .expect("it ran");
        assert_eq!(done.ended(), Ended::TimedOut);
        assert_eq!(done.exit_code(), None);
        assert!(start.elapsed() < Duration::from_secs(3), "the bound held");
        assert!(done.output().to_string().contains("started"));
    }

    #[test]
    fn a_child_that_keeps_stdout_open_does_not_hold_the_caller() {
        // the shell ends at once, a grandchild keeps both pipes open for seconds
        let start = Instant::now();
        let done = run_bounded(sh("echo hi; sleep 4 &"), Duration::from_secs(30)).expect("it ran");
        assert_eq!(done.ended(), Ended::Succeeded);
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "reading stopped at the bound"
        );
        assert!(done.output().to_string().contains("hi"));
    }

    #[test]
    fn a_quick_program_answers_with_its_tail() {
        let done = run_bounded(
            sh("echo out; echo err 1>&2; exit 3"),
            Duration::from_secs(5),
        )
        .expect("it ran");
        assert_eq!(done.ended(), Ended::Failed);
        assert_eq!(done.exit_code(), Some(3));
        let text = done.output().to_string();
        assert!(text.contains("out") && text.contains("err"));
    }

    #[test]
    fn the_limit_is_cut_to_the_ceiling_and_zero_is_no_bound_removal() {
        assert_eq!(
            Pkexec::with_limit(Duration::from_secs(99_999)).limit(),
            MAX_LIMIT
        );
        assert_eq!(
            Pkexec::with_limit(Duration::ZERO).limit(),
            Duration::from_secs(1)
        );
    }
}
