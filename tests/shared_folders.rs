//! The list of shared folders (`data/shared-folders.toml`) is the one source: every path is absolute and plain, parents come first, no
//! path twice, and every anchor of `LinuxPlaces` that is below the shared roots is named in it.

const LIST: &str = include_str!("../data/shared-folders.toml");
const PLACES: &str = include_str!("../src/places.rs");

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

#[test]
fn every_freesynergy_anchor_of_the_places_is_in_the_list() {
    let list = paths();
    // the anchors are the text of the calls `anchor("<path>")` of the places (not the paths of its own tests)
    let anchors: Vec<&str> = PLACES
        .split("anchor(\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .filter(|text| {
            text.starts_with("/usr/libexec/freesynergy")
                || text.starts_with("/usr/share/freesynergy")
        })
        .collect();
    assert_ne!(anchors.len(), 0, "no anchor found in places.rs");
    for anchor in anchors {
        assert!(
            list.contains(&anchor),
            "{anchor} is an anchor of LinuxPlaces but not in data/shared-folders.toml"
        );
    }
}
