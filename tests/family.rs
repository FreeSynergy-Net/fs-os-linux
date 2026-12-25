//! The family Linux: which hosts it fits, which parts it brings, and the words of the families under it.
#![cfg(all(feature = "family", any(target_os = "linux", target_os = "android")))]

use fs_kernel_os::{DistroProfiles, FamilyRegistry, Fit, Host, HostFact, NoFamily, OsFamily};
use fs_os_linux::family::{LinuxFamily, distro_fits};
use std::sync::Arc;

fn host(triplet: &str, facts: &[(&str, &str)]) -> Host {
    Host::new(
        triplet,
        facts.iter().map(|(n, t)| HostFact::new(n, t)).collect(),
    )
}

#[test]
fn fits_linux_triplets_only_and_not_android() {
    let family = LinuxFamily::new();
    assert_eq!(
        family.fits(&host("x86_64-unknown-linux-gnu", &[])),
        Fit::Yes
    );
    assert_eq!(family.fits(&host("aarch64-linux-android", &[])), Fit::No);
    assert_eq!(
        family.fits(&host("aarch64-unknown-linux-android", &[])),
        Fit::No
    );
    assert_eq!(family.fits(&host("x86_64-pc-windows-msvc", &[])), Fit::No);
    assert_eq!(family.fits(&host("aarch64-apple-darwin", &[])), Fit::No);
}

#[test]
fn brings_four_parts_and_declares_the_rest_away() {
    let family = LinuxFamily::new();
    assert!(family.privilege().here().is_some());
    assert!(family.places().here().is_some());
    assert!(family.processes().here().is_some());
    assert!(family.link().here().is_some());
    assert!(family.activity().here().is_none());
    assert!(family.confinement().here().is_none());
    assert!(family.package_systems().is_empty());
}

#[test]
fn the_picker_takes_it_on_linux_and_refuses_elsewhere() {
    let mut registry = FamilyRegistry::new(DistroProfiles::default());
    registry
        .register(Arc::new(LinuxFamily::new()))
        .expect("registered once");
    let picked = registry
        .pick(&host("x86_64-unknown-linux-gnu", &[]))
        .expect("fits");
    assert_eq!(picked.name().to_string(), "linux");
    assert_eq!(
        registry.pick(&host("aarch64-apple-darwin", &[])).err(),
        Some(NoFamily::NoneFits)
    );
}

#[test]
fn distro_words_read_id_and_id_like_exactly() {
    let fedora = ["fedora", "rhel", "centos", "rocky", "almalinux"];
    assert_eq!(
        distro_fits(&host("t", &[("os-release.id", "rocky")]), &fedora),
        Fit::Yes
    );
    assert_eq!(
        distro_fits(
            &host(
                "t",
                &[
                    ("os-release.id", "nobara"),
                    ("os-release.id-like", "rhel fedora")
                ]
            ),
            &fedora
        ),
        Fit::Yes
    );
    assert_eq!(
        distro_fits(&host("t", &[("os-release.id", "debian")]), &fedora),
        Fit::No
    );
    assert_eq!(
        distro_fits(&host("t", &[("os-release.id", "fedora-like")]), &fedora),
        Fit::No
    );
    assert_eq!(distro_fits(&host("t", &[]), &fedora), Fit::No);
}
