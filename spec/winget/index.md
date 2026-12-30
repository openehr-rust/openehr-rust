# winget

How the four openEHR command-line tools (`openehr-aql`, `openehr-archetype`,
`openehr-json`, and `openehr-server`; [`focused-crates/index.md`](../focused-crates/index.md))
are offered through [winget](https://learn.microsoft.com/windows/package-manager/),
the Windows Package Manager.

Status: not yet published in `microsoft/winget-pkgs`. The `0.21.0` manifests
are attached to the [`v0.21.0` release](https://github.com/openehr-rust/openehr-rust/releases/tag/v0.21.0)
and validated and tested with `winget validate`, `winget install --manifest`,
and `winget uninstall` on Windows x64
([run 52646139437](https://github.com/openehr-rust/openehr-rust/actions/runs/52646139437)).
The earlier `0.20.1` manifests remain staged on
[`joelparkerhenderson/winget-pkgs` branch `openehr-rust.openehr-0.20.1`](https://github.com/joelparkerhenderson/winget-pkgs/tree/openehr-rust.openehr-0.20.1/manifests/o/openehr-rust/openehr/0.20.1)
awaiting pull-request submission and review.

## Rules

- **WG1** The package identifier is `openehr-rust.openehr`, with
  `PackageName: openehr` and `Moniker: openehr`. Once merged into
  `microsoft/winget-pkgs`, it installs with `winget install openehr` (or
  `winget install --id openehr-rust.openehr`).
- **WG2** It installs prebuilt portable executables (`openehr-aql.exe`,
  `openehr-archetype.exe`, `openehr-json.exe`, and `openehr-server.exe`) from
  the GitHub release of the signed tag `v<version>`, pinning each archive's
  SHA-256, for `x64` (`x86_64-pc-windows-msvc`) and `arm64`
  (`aarch64-pc-windows-msvc`). No administrator rights are required.
- **WG3** Every Windows executable statically links the C runtime
  (`-C target-feature=+crt-static`, `CMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded`),
  so the package needs no Visual C++ redistributable. `bin/package-windows`
  refuses any executable containing a `vcruntime140` reference.
- **WG4** `bin/package-windows TARGET OUTDIR` builds all four executables,
  copies `LICENSE.md`, generates `THIRD-PARTY-NOTICES.txt`, and creates
  `openehr-<version>-<target>.zip`. In CI it MUST run all four executables
  on the matching Windows architecture before packaging. Use the operating
  system architecture because Git Bash may run under x64 emulation on ARM64.
- **WG5** `bin/winget-manifest DIR OUTDIR` generates the three Winget schema
  `1.28.0` manifest files (`openehr-rust.openehr.yaml`,
  `openehr-rust.openehr.installer.yaml`, and
  `openehr-rust.openehr.locale.en-US.yaml`). `bin/winget-manifest-selftest`
  tests the generator.
- **WG6** Submitting the manifest to `microsoft/winget-pkgs` is a release action
  under maintainer authority ([`GOVERNANCE.md`](../../GOVERNANCE.md)).

## Publishing a version

1. Push the signed tag `v<version>` on the release commit. This triggers
   `.github/workflows/release.yml`, which builds both Windows archives.
2. `gh release download v<version> -R openehr-rust/openehr-rust --dir dist`
3. `bin/winget-manifest dist winget`
4. Open a pull request against `microsoft/winget-pkgs` adding the three files
   under `manifests/o/openehr-rust/openehr/<version>/`.
5. Once merged, verify `winget install --id openehr-rust.openehr` and update
   the status notice in this file and in `INSTALL.md`.

## Trademarks

openEHR® is the registered trademark of the openEHR Foundation and is used with
the permission of openEHR International. Use of the trademark does not
constitute endorsement of this product by openEHR International or openEHR
Foundation. This project is not affiliated with, endorsed by, or certified by
openEHR International or the openEHR Foundation.
