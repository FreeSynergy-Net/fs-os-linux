//! `fs-install-helper`: the ONE root-side program of an elevation. Polkit starts it for a person with the 64 hex digits of a plan id as its
//! only argument; it reads the signed plan the person left, judges it and runs it as the plan says, in one transaction of the package
//! tool for the installs. It asks no question: the consent is the signature over the plan.
//!
//! Pattern: Composition root (the places, the clock and the loader are made here and handed to [`enter`]; nothing else makes them). The
//! answer outward is ONE equal word and an exit code; the reason goes to the log of the system (standard error) as a stable word.
//!
//! The plan verifier is the door's key check (`KeyPlanVerifier`), which this build does not link yet (its crate still names the old
//! contract crates): until it is wired this program REFUSES EVERY PLAN (fail closed), so an installed helper can never run an unverified
//! plan. The card is IH-1 in the checklist.

#[cfg(any(target_os = "linux", target_os = "android"))]
mod linux {
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;
    use std::time::Duration;

    use fs_core_os::PlanId;
    use fs_core_time::{BootId, Ticks};
    use fs_os_linux::helper::{
        FolderPlanLoader, Places, ProcessRunner, ProvenRunner, Reason, Verify, enter,
        person_from_env,
    };

    /// The folders of the helper: root-owned, mode 0700, made by the package of the helper (not by this program).
    const STATE: &str = "/var/lib/freesynergy/install";
    /// The runtime root of the people (`/run/user/<uid>`).
    const RUNTIME: &str = "/run/user";
    /// The passwd file the home of a person is read from.
    const PASSWD: &str = "/etc/passwd";
    /// How long one command of a step may run before it is killed.
    const STEP_LIMIT: Duration = Duration::from_mins(30);

    /// Refuses every plan until the door's key check is linked.
    struct NoVerifier;

    impl Verify for NoVerifier {
        fn verify(&self, _id: &PlanId, _plan: &[u8], _signature: &[u8]) -> Result<Vec<u8>, Reason> {
            Err(Reason::BadPlan)
        }
    }

    /// The boot id of this boot and the ticks since boot, counting suspend (`/proc/uptime` counts it).
    fn boot_clock() -> Result<(BootId, Ticks), Reason> {
        let id =
            std::fs::read_to_string("/proc/sys/kernel/random/boot_id").map_err(|_| Reason::Io)?;
        let boot = BootId::parse(id.trim()).map_err(|_| Reason::Io)?;
        let uptime = std::fs::read_to_string("/proc/uptime").map_err(|_| Reason::Io)?;
        let seconds: f64 = uptime
            .split_whitespace()
            .next()
            .and_then(|word| word.parse().ok())
            .ok_or(Reason::Io)?;
        if !seconds.is_finite() || seconds < 0.0 {
            return Err(Reason::Io);
        }
        Ok((boot, Ticks::since_boot(Duration::from_secs_f64(seconds))))
    }

    fn run() -> Result<(), Reason> {
        let args: Vec<OsString> = std::env::args_os().collect();
        let person_value = std::env::var_os("PKEXEC_UID");
        let person = person_from_env(person_value.as_deref())?;
        let (boot, now) = boot_clock()?;
        let state = PathBuf::from(STATE);
        let runtime = PathBuf::from(RUNTIME);
        let places = Places {
            ledger: state.join("ledger"),
            installed: state.join("installed"),
            copies: state.join("copies"),
            staging: runtime
                .join(person.to_string())
                .join("fs-install")
                .join("staged"),
            person,
            root: 0,
        };
        let loader = FolderPlanLoader::new(runtime, PathBuf::from(PASSWD), NoVerifier);
        enter(
            &args,
            person_value.as_deref(),
            &loader,
            &boot,
            now,
            &places,
            &ProvenRunner::new(ProcessRunner::new(STEP_LIMIT), Path::new("/"), 0),
        )
    }

    pub fn main() -> ExitCode {
        match run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(reason) => {
                // the one equal outward word; the reason is a stable word for the log of the system
                if reason == Reason::InstalledButNotRecorded {
                    // not a refusal: the packages ARE installed; the one result line says so, so the log shows what is left to repair
                    eprintln!("fs-install-helper: installed but not recorded ({reason:?})");
                } else {
                    eprintln!("fs-install-helper: refused ({reason:?})");
                }
                ExitCode::FAILURE
            }
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn main() -> std::process::ExitCode {
    linux::main()
}

/// The helper is a program of the Linux family; on another system the crate is empty and the program does nothing.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn main() {}
