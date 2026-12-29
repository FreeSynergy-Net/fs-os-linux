//! The one elevated tool of this kind: `apt-get`.
//!
//! Pattern: Facade over the tool part of the node - the closed list of trusted tools is DATA of the node (`TrustedProgramPart`), never a
//! setting, a request or a peer. The tool is proved on every run; the run is built from typed arguments only.

use std::path::Path;

use fs_os_contract::{
    Argument, ElevatedRun, Ended, OsRefusal as Refusal, RootRun, TrustedProgramPart, TrustedTool,
};

/// The tool of this kind, a constant: `/usr/bin` is named, never `/bin` (a link on a usr-merged system, which the proof refuses).
pub(crate) const APT: &str = "/usr/bin/apt-get";

/// The proof of `apt-get`: the node walks the real file (on its closed list, no link, owned by root all the way).
pub(crate) fn prove(tools: &dyn TrustedProgramPart) -> Result<TrustedTool, Refusal> {
    tools
        .trust_tool(Path::new(APT))
        .map_err(|e| Refusal::cannot_prove(&e.to_string()))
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
