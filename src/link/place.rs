//! Where a program's socket is by default.
//!
//! Pattern: Value (the place is a function of the runtime folder and the program name, nothing else).

use std::ffi::OsString;
use std::path::PathBuf;

/// `$XDG_RUNTIME_DIR/freesynergy/<program>.sock`, the same place for every program.
#[must_use]
pub(crate) fn default_socket(program: &str) -> Option<PathBuf> {
    socket_in(std::env::var_os("XDG_RUNTIME_DIR"), program)
}

/// [`default_socket`] under the runtime folder `dir` (the variable's value).
fn socket_in(dir: Option<OsString>, program: &str) -> Option<PathBuf> {
    // An empty variable counts as unset (XDG Base Directory).
    let dir = dir.filter(|d| !d.is_empty())?;
    Some(
        PathBuf::from(dir)
            .join("freesynergy")
            .join(format!("{program}.sock")),
    )
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::socket_in;

    #[test]
    fn a_runtime_folder_is_the_place_and_an_empty_or_missing_one_is_none() {
        assert_eq!(
            socket_in(Some("/run/u".into()), "x").as_deref(),
            Some(std::path::Path::new("/run/u/freesynergy/x.sock"))
        );
        assert!(socket_in(Some(OsString::new()), "x").is_none());
        assert!(socket_in(None, "x").is_none());
    }
}
