# Homebrew

How the four openEHR command-line tools (`openehr-aql`, `openehr-archetype`,
`openehr-json`, and `openehr-server`; [`focused-crates/index.md`](../focused-crates/index.md))
are offered through [Homebrew](https://brew.sh/).

Status: published in [`openehr-rust/homebrew-tap`](https://github.com/openehr-rust/homebrew-tap)
at `0.21.0` ([release `openehr-0.21.0`](https://github.com/openehr-rust/homebrew-tap/releases/tag/openehr-0.21.0)),
with `brew install --force-bottle` and `brew test` verified across Apple
Silicon macOS, Intel macOS, ARM64 Linux, and x86_64 Linux
([run 52693360362](https://github.com/openehr-rust/homebrew-tap/actions/runs/52693360362)).

## Rules

- **HB1** The formula is named `openehr`, lives in the tap repository
  `openehr-rust/homebrew-tap` as `Formula/openehr.rb`, and is installed with
  `brew install openehr-rust/tap/openehr` (or
  `brew tap openehr-rust/tap && brew install openehr`).
- **HB2** It installs prebuilt `openehr-aql`, `openehr-archetype`,
  `openehr-json`, and `openehr-server` binaries from the GitHub release of the
  signed tag `v<version>`, pinning each archive's SHA-256, for macOS and Linux
  on `arm64` and `x86_64`. Installing requires no Rust toolchain.
- **HB3** `bin/homebrew-formula DIR BOTTLES` builds deterministic, ownerless
  (`0:0`, fixed modification time, no AppleDouble `._` files) bottles and prints
  `Formula/openehr.rb`; the formula is not edited by hand.
  `bin/homebrew-formula-selftest` tests the generator and third-party notices.
- **HB4** Publishing the tag, bottles, and formula is a release action under
  maintainer authority ([`GOVERNANCE.md`](../../GOVERNANCE.md)).
- **HB5** `.github/workflows/release.yml` builds the four archives from a
  signed `v<version>` tag reachable from `main`, includes `LICENSE.md` and
  `THIRD-PARTY-NOTICES.txt` (`bin/third-party-notices`), attests build
  provenance, and attaches them to the GitHub release.
- **HB6** Each formula carries a bottle for `arm64_big_sur`, `big_sur`,
  `arm64_linux`, and `x86_64_linux`, hosted as assets on release
  `openehr-<version>` of `openehr-rust/homebrew-tap`, so Homebrew pours the
  binary rather than building from source.
- **HB7** The tap's `Test` workflow installs the published formula on each
  platform and asserts `brew test openehr` passes.

## Publishing a version

1. Push the signed tag `v<version>` on the release commit. This triggers
   `.github/workflows/release.yml`.
2. `gh release download v<version> -R openehr-rust/openehr-rust --dir dist`
3. `bin/homebrew-formula dist bottles > openehr.rb`
4. `gh release create openehr-<version> bottles/* -R openehr-rust/homebrew-tap`
5. Commit `openehr.rb` as `Formula/openehr.rb` in `openehr-rust/homebrew-tap`
   and push.
6. Verify `brew tap openehr-rust/tap && brew install openehr-rust/tap/openehr && brew test openehr`
   and confirm the tap's `Test` workflow passes.

## Trademarks

openEHR® is the registered trademark of the openEHR Foundation and is used with
the permission of openEHR International. Use of the trademark does not
constitute endorsement of this product by openEHR International or openEHR
Foundation. This project is not affiliated with, endorsed by, or certified by
openEHR International or the openEHR Foundation.
