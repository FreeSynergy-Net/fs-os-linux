//! The installs of a plan: every staged file is copied and the name in its own header read, ONE transaction runs over the copies, the staged files of a
//! consumed plan are swept.
//!
//! Pattern: Template Method (copy, measure the name, run, record); split from `run` for size.
//!
//! Only the NAME of the header is compared with the step: the step carries a FreeSynergy version (semver), not the native version and
//! release of the header, and no architecture (card in the checklist).

use fs_core_os::{InstallPlan, PlanStep};

use super::{Installed, Places, Reason, Runner, copy_staged, identity_of_file, installs_command};

/// Copies every staged file of `steps` (all installs), runs ONE transaction over the copies, removes the copies and records the names.
pub(super) fn run_installs(
    steps: &[PlanStep],
    places: &Places,
    runner: &dyn Runner,
    installed: &Installed,
) -> Result<(), Reason> {
    let mut copies: Vec<super::StagedCopy> = Vec::new();
    for step in steps {
        let PlanStep::Install {
            digest,
            size,
            staged,
            ..
        } = step
        else {
            return Err(Reason::BadPlan);
        };
        match copy_staged(
            &places.staging,
            staged,
            digest,
            *size,
            places.person,
            &places.copies,
            places.root,
        ) {
            Ok(copy) => copies.push(copy),
            Err(reason) => {
                remove_copies(&copies);
                return Err(reason);
            }
        }
    }
    // the ledger records the name INSIDE the package (read by our own bounded reader, never by the tool that parses it as root), never the name the plan claims: a later `rpm -e` of a recorded name must name what
    // this plan installed
    for (step, copy) in steps.iter().zip(&copies) {
        let PlanStep::Install { name, .. } = step else {
            continue;
        };
        let measured = identity_of_file(copy.path());
        let same = measured
            .as_ref()
            .is_ok_and(|identity| identity.name == name.to_string());
        if !same {
            remove_copies(&copies);
            return Err(if measured.is_ok() {
                Reason::BadPlan
            } else {
                Reason::Io
            });
        }
    }
    let paths: Vec<&std::path::Path> = copies.iter().map(super::StagedCopy::path).collect();
    let Some(line) = installs_command(&paths) else {
        remove_copies(&copies);
        return Err(Reason::BadPlan);
    };
    let ended = runner.run(&line);
    remove_copies(&copies);
    if !ended? {
        return Err(Reason::StepFailed);
    }
    for step in steps {
        if let PlanStep::Install { name, .. } = step {
            // the packages are installed now: a failed write is its own reason, so the log says "installed, not recorded" and not a plain failure
            installed
                .record(name)
                .map_err(|_| Reason::InstalledButNotRecorded)?;
        }
    }
    Ok(())
}

fn remove_copies(copies: &[super::StagedCopy]) {
    for copy in copies {
        let _ = std::fs::remove_file(copy.path());
    }
}

/// Removes the staged files the plan names from the staging folder of the person (best effort, by name below the opened folder, never
/// following a link): a plan is consumed once, so what it staged is not left behind.
pub(super) fn sweep_staged(plan: &InstallPlan, places: &Places) {
    let Ok(folder) = super::ledger::open_private_folder(&places.staging, places.person) else {
        return;
    };
    for step in plan.steps() {
        if let PlanStep::Install { staged, .. } = step {
            let _ = rustix::fs::unlinkat(&folder, staged.as_str(), rustix::fs::AtFlags::empty());
        }
    }
}
