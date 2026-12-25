//! Pattern: Specification - reading what `dpkg-deb` and `dpkg-query` answer: the two fields of a control file and the upstream part of a
//! version.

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
