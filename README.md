# fs-os-linux

The Linux family of the FreeSynergy operating-system object: the POSIX defaults behind the shared traits of `fs-kernel-os` (the leaf and root of the OS tree). Behind `cfg(target_os = "linux" | "android")`; empty elsewhere (macOS comes as `fs-os-mac`, Windows as `fs-os-windows`).

One repo per OS, one crate per OS repo, named after the OS object. Module `link` (feature `link`, additive, off by default): the Unix socket as a `Way` of `fs_kernel_os::link` (listen, accept, connect), the lock file, the private folder, instances over `/proc` and a pidfd, the stop signal. The identity readers (`SO_PEERCRED`) stay in `fs_kernel_os::link`, where the `Caller` is sealed: this crate hands over a stream, never a fact. Module `packages::rpm` (feature `rpm`, additive, off by default): the package system `rpm` (rpm plus dnf) as a `fs_kernel_os::PackageSystem`; `dnf` is elevated only as a proved tool of the system with typed arguments, and every package name and path comes after `--`. Supported: dnf5 only (RHEL/Rocky 9 and Fedora before dnf5 are refused; `dnf-3` gets its own row later). Reading and writing the `.rpm` file itself is the format crate `fs-format-rpm`. Later Linux code (the package system deb, safe_open) comes as modules of this crate.

AI participation: written with Claude (Sonnet 5.5) in the FreeSynergy sessions; every change is reviewed.
