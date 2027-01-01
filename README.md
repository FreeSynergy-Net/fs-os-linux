# fs-os-linux

The Linux family of the FreeSynergy operating-system object, on the OS contract `fs-core-os`: the package systems `rpm` and `deb`, the package sources, the process query and the install helper (the only code that runs as root). Behind `cfg(any(target_os = "linux", target_os = "android"))`; empty elsewhere (Windows is `fs-os-windows`). The Unix socket, the places, the node and the family picker live in `fs-os-unix-peer`.

Working version, only lightly tested, may change (pre-V1).

One repo per OS, one crate per OS repo. Every part is an additive feature, off by default:

1. `rpm`: the package system `rpm` (rpm reads and typed install and remove steps; the kind starts nothing as root). Supported: dnf5 only.
2. `deb`: the package system `deb` (dpkg reads; a write step is refused in the first tag).
3. `sources`: the package sources of the system, read only (the dnf repo files).
4. `running`: the process query (does a process of the person run a file of a package), read from `/proc`.
5. `helper`: the root-side code of an elevation from a typed plan of `fs-core-os` (the plan check, a root-owned ledger of used nonces, the copy of the staged file, one package transaction per plan). The program `fs-install-helper` is its composition root; it takes a plan id and nothing else.

The helper does only what a signed plan names: no weak dependencies, no repository, every package name and path after `--`, the name of a package read from the header of its own copy, a remove only of a package that a plan of the helper installed.

AI participation: written with Claude (Sonnet 5.5) in the FreeSynergy sessions; every change is reviewed.
