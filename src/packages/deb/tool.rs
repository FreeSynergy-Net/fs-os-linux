//! The one elevated tool of this kind: `apt-get`.
//!
//! Pattern: Facade over the proof of the system crate - the two lists `trust_system_tool` needs (the tools place and the closed list of
//! elevatable tools) are CONSTANTS of this kind, never a setting, a request or a peer. The tool is proved on every run; the run is built
//! from typed arguments only. Written with AI help (Claude Sonnet 5.5).

use std::path::{Path, PathBuf};

use fs_module_packages_system::{
    Anchor, Argument, ElevatedRun, Ended, OsRefusal as Refusal, RootRun, TrustedProgram,
    trust_system_tool,
};

/// The tool of this kind, a constant: `/usr/bin` is named, never `/bin` (a link on a usr-merged system, which the proof refuses).
pub(crate) const APT: &str = "/usr/bin/apt-get";

/// The place of the tools of this kind.
const TOOLS: &str = "/usr/bin";

/// The tools anchors handed to the proof: a constant of this kind.
pub(crate) fn tools() -> Result<Vec<Anchor>, Refusal> {
    Anchor::new(TOOLS)
        .map(|anchor| vec![anchor])
        .map_err(|e| Refusal::cannot_prove(&e.to_string()))
}

/// The closed list of elevatable tools handed to the proof: exactly `apt-get`, a constant of this kind.
pub(crate) fn elevatable() -> Vec<PathBuf> {
    vec![PathBuf::from(APT)]
}

/// The proof of `apt-get`: the system crate walks the real file (below a tools place, no link, not writable by others, owned by root).
pub(crate) fn prove() -> Result<TrustedProgram, Refusal> {
    trust_system_tool(&tools()?, &elevatable(), Path::new(APT))
        .map_err(|e| Refusal::cannot_prove(&e.to_string()))
}

/// The run of `tool` with `arguments`. A proved tool has the identity of its file; the made-up tool of a test has none and is built
/// the way the kit builds it.
fn build(tool: TrustedProgram, arguments: Vec<Argument>) -> Result<ElevatedRun, Refusal> {
    #[cfg(test)]
    if tool.identity().is_none() {
        return ElevatedRun::made_up_for_kit(tool, arguments);
    }
    ElevatedRun::new(tool, arguments)
}

/// ONE elevated run of `tool`, through the handle of this write step. Only a run that ended well is `Ok`: a failure, a timeout and
/// any ending this code does not know are refused.
pub(crate) fn run(
    tool: TrustedProgram,
    arguments: Vec<Argument>,
    root: RootRun<'_>,
) -> Result<(), Refusal> {
    let run = build(tool, arguments)?;
    match root.run(&run)?.ended() {
        Ended::Succeeded => Ok(()),
        Ended::Failed => Err(Refusal::failed("apt-get failed")),
        _ => Err(Refusal::failed("apt-get did not end")),
    }
}
