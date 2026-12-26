//! Reading what `dpkg` and `dpkg-deb` answer.
//!
//! Pattern: Parser (pure functions, no file and no program) - the version of a deb without epoch and revision, and the two fields of a
//! control file. Written with AI help (Claude Sonnet 5.5).

/// The upstream part of a full deb version `[epoch:]upstream[-revision]`: what `source:Upstream-Version` says of an installed package.
pub(crate) fn upstream(full: &str) -> &str {
    let rest = match full.split_once(':') {
        Some((epoch, rest)) if epoch.bytes().all(|b| b.is_ascii_digit()) => rest,
        _ => full,
    };
    rest.rsplit_once('-').map_or(rest, |(upstream, _)| upstream)
}

/// The two lines `dpkg-deb -f <file> Package Version` writes, in the order of the control file; each exactly once.
pub(crate) fn fields(out: &str) -> Option<(&str, &str)> {
    let (mut name, mut version) = (None, None);
    for line in out.lines() {
        let (field, value) = line.split_once(": ")?;
        let slot = match field {
            "Package" => &mut name,
            "Version" => &mut version,
            _ => return None,
        };
        if slot.replace(value.trim()).is_some() {
            return None;
        }
    }
    Some((name?, version?))
}
