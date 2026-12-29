//! Row: the test profile that was asked for is the one that compiled. The gates job runs a second leg with `FS_TEST_CFG=fs_os_fake`
//! (and `RUSTFLAGS=--cfg fs_os_fake`); if the name is set but the cfg is not compiled in, every row behind the cfg was silently left out.

#[test]
fn the_profile_asked_for_is_the_profile_compiled() {
    if std::env::var("FS_TEST_CFG").as_deref() == Ok("fs_os_fake") {
        let compiled = std::hint::black_box(cfg!(fs_os_fake));
        assert!(
            compiled,
            "FS_TEST_CFG=fs_os_fake is set but the crate was compiled without `--cfg fs_os_fake`: the install, seal and repo-file rows did not run"
        );
    }
}

/// The root-owner floor of the repo-file read is not opened by a Cargo feature any more: a release tree has no `fake` feature to unify.
#[test]
fn no_cargo_feature_opens_the_root_floor() {
    let manifest = include_str!("../Cargo.toml");
    let features = manifest
        .split("[features]")
        .nth(1)
        .and_then(|rest| rest.split("\n[").next())
        .expect("a features table");
    assert!(
        !features
            .lines()
            .any(|line| line.trim_start().starts_with("fake")),
        "a Cargo feature `fake` would lower the root-owner floor in every tree that names it"
    );
}
