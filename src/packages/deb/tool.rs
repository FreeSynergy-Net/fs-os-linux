//! The one elevated tool of this kind: `apt-get`.
//!
//! Pattern: Facade over the trusted-program part of the node - the node judges the tool from its own compiled list and floor; this kind
//! passes only the path, a CONSTANT of this kind, never a setting, a request or a peer. The tool is proved on every run; the run is
//! built from typed arguments only. Written with AI help (Claude Sonnet 5.5).

use std::path::Path;

use fs_core_os::{
    Argument, ElevatedRun, Ended, OsRefusal as Refusal, RootRun, TrustedTool, this_node,
};

/// The tool of this kind, a constant: `/usr/bin` is named, never `/bin` (a link on a usr-merged system, which the proof refuses).
pub(crate) const APT: &str = "/usr/bin/apt-get";

/// The proof of `apt-get`: the node judges the real file by handle (on its compiled list, below the system floor, no link, owned by root).
pub(crate) fn prove() -> Result<TrustedTool, Refusal> {
    this_node()
        .trusted_program()
        .trust_tool(Path::new(APT))
        .map_err(|refused| Refusal::cannot_prove(refused.code()))
}

/// ONE elevated run of `tool`, through the handle of this write step. Only a run that ended well is `Ok`: a failure, a timeout and
/// any ending this code does not know are refused.
pub(crate) fn run(
    tool: TrustedTool,
    arguments: Vec<Argument>,
    root: RootRun<'_>,
) -> Result<(), Refusal> {
    let run = ElevatedRun::new(tool, arguments)?;
    match root.run(&run)?.ended() {
        Ended::Succeeded => Ok(()),
        Ended::Failed => Err(Refusal::failed("apt-get failed")),
        _ => Err(Refusal::failed("apt-get did not end")),
    }
}
