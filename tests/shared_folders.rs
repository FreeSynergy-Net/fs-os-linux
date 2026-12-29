//! The list of shared folders (`data/shared-folders.toml`) is the one source: every path is absolute and plain, parents come first, no
//! path twice.

const LIST: &str = include_str!("../data/shared-folders.toml");

fn paths() -> Vec<&'static str> {
    LIST.lines()
        .filter_map(|line| line.strip_prefix("path = \""))
        .filter_map(|rest| rest.strip_suffix('"'))
        .collect()
}

#[test]
fn every_path_is_absolute_plain_and_listed_once_after_its_parent() {
    let list = paths();
    // a table whose path is written another way (`path="..."`, extra spaces) would be missed by the line match: the counts must agree
    assert_eq!(
        LIST.matches("[[folder]]").count(),
        list.len(),
        "every [[folder]] table has its path in the form `path = \"...\"`"
    );
    assert_ne!(list.len(), 0, "the list names no folder");
    for (index, path) in list.iter().enumerate() {
        assert!(path.starts_with('/'), "{path}");
        assert!(!path.ends_with('/') && !path.contains("//"), "{path}");
        assert!(
            path.split('/')
                .skip(1)
                .all(|part| !part.is_empty() && part != "." && part != ".."),
            "{path}"
        );
        assert!(!list[..index].contains(path), "{path} twice");
        if let Some((parent, _)) = path.rsplit_once('/') {
            let shared_root = parent == "/usr/libexec" || parent == "/usr/share";
            assert!(
                shared_root || list[..index].contains(&parent),
                "{path}: its parent {parent} must be listed before it"
            );
        }
    }
}
