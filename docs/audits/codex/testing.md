# Making test automation faster

**7 December 2026 · Reviewed at `c7a283a`.** Start with the seven Reference Model fuzz targets to shorten the wait for CI. To reduce runner use, move the mutation diff ahead of job setup. For a change with a measured local speedup, group the four schema-only dialects under one MSRV build directory. All three changes preserve the checks currently run.

## Where CI spends time

I examined the four most recent completed `main` pushes. Each ran 62 jobs. The Reference Model fuzz job finished last in all four, including the remediation merge that changed Rust in five crates. Workflow elapsed time includes queueing. Runner-minutes sum job start-to-finish times across parallel runners.

| Push | Workflow elapsed | Total runner-minutes | RM fuzz job | Its fuzz execution step | Time as sole remaining job¹ |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Audit remediation](https://github.com/openehr-rust/openehr-rust/actions/runs/47512232637) | 11m 14s | 95.6 | 8m 53s | 429s | 253s |
| [Release preparation](https://github.com/openehr-rust/openehr-rust/actions/runs/47520668772) | 8m 46s | 77.0 | 8m 42s | 429s | 186s |
| [Publication record](https://github.com/openehr-rust/openehr-rust/actions/runs/47541760340) | 10m 14s | 76.0 | 8m 32s | 429s | 278s |
| [Handoff notes](https://github.com/openehr-rust/openehr-rust/actions/runs/47698246337) | 9m 24s | 83.2 | 9m 20s | 430s | 95s |

¹ Seconds from completion of the penultimate job until RM fuzz finished. With every other job finishing at the same time, this bounds how much a faster RM fuzz job alone could save.

### 1. Run the seven RM fuzz targets in two lanes

The workflow builds the binaries once, then gives each target 60 seconds in a serial loop. That accounts for 420 of the observed 429–430 seconds. The six dialect crates and the store already run in parallel jobs and each has only two targets. [Fuzz job](../../../.github/workflows/ci.yml) · [Measured RM job](https://github.com/openehr-rust/openehr-rust/actions/runs/47698246337/job/146236078495)

Pilot **two simultaneous targets on the existing RM runner** after the build step. Seven targets then need four one-minute batches, a nominal saving of three minutes in that step. On the latest run the next job finished only 95 seconds earlier, so even that improvement could save at most 95 seconds end to end if the other jobs kept their timings.

Keep the full 60 seconds, seed corpus, sanitizer, and crash artifacts for every target. Give each child its own log, wait for every exit status, and compare completed target names against the seven declared binaries. Compare per-target execution counts and peak memory at the same revision. If two processes compete enough to reduce fuzzing materially, split the seven across two runners and measure the extra build and queue time. [Target manifest](../../../openehr-fuzz/Cargo.toml) · [Fuzz and guard requirements](../../../spec/databases/11-conformance-testing.md)

### 2. Determine the mutation scope before installing tools or freeing disk

On the three pushes with **zero changed Rust files**, the five mutation jobs together occupied **11.2, 10.4, and 6.8 runner-minutes**, respectively. Their mutation steps each took zero seconds at GitHub's timestamp resolution. Disk cleanup alone took 565, 516, and 311 aggregate seconds. The workflow currently cleans the disk, restores Cargo caches, and installs cargo-mutants before checking the diff. [Example mutation job](https://github.com/openehr-rust/openehr-rust/actions/runs/47698246337/job/146236078778) · [Workflow](../../../.github/workflows/ci.yml)

The smallest change is to move the existing diff step immediately after checkout and condition the expensive steps on its result. Keep a visible successful check explaining an empty diff. This keeps job names stable and still pays for five checkouts. A later single planning job could dispatch just the affected crates if that remaining overhead warrants it.

Validate against both extremes in the table. The handoff commit should report no Rust changes in each crate. The remediation merge should select all five workspaces. Preserve the PR merge-base range, the push `before..HEAD` range, crate-relative paths, the path-existence check, and the explicit first-push handling. A diff command failure must still fail the job. This change primarily saves runner-minutes.

### 3. Reuse compiled dependencies across the four schema-only MSRV suites

The MSRV job tests ten independent workspaces in sequence and deletes each target directory after use to stay within disk limits. Four consecutive crates have nearly identical dependency graphs. I ran their suites in the CI order on macOS arm64 with Rust 1.98, the committed locks, a warm package registry, empty target directories at the start of each layout, and the compiler cache wrapper disabled.

| Target layout | MySQL | MariaDB | SQL Server | Oracle | Total | Test and doctest passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Separate directory per crate | 12.72s | 8.80s | 10.93s | 7.74s | **40.19s** | 28 |
| One directory for these four crates | 10.73s | 2.29s | 2.35s | 1.43s | **16.80s** | 28 |

Cargo reported 37 packages compiling on each isolated invocation. With reuse it reported 37, 1, 1, and 1. The shared directory ended at 258 MiB. Each isolated directory ended at 224–225 MiB and the present CI loop reclaims it after each crate. Budget for the modestly larger peak and reclaim the shared directory after Oracle. The **58% reduction** is one local comparison of these four crates. The complete hosted ten-crate build-and-test step took 199–292 seconds across the sample. [MSRV job timing](https://github.com/openehr-rust/openehr-rust/actions/runs/47698246337/job/146236078642) · [MSRV requirements](../../../spec/rust-msrv-n-minus-2/index.md)

Set the same absolute `CARGO_TARGET_DIR` for those four iterations only. Continue invoking Cargo separately in each workspace with its own manifest and lockfile. To repeat the comparison, time `cargo +1.98 test --locked --all-features --offline --target-dir <absolute-dir>` from each of the four crate directories, first with a fresh path per crate, then with one fresh common path. A CI pilot should record elapsed time and peak disk on Linux before extending reuse to the larger crates.

### 4. Batch the 18 supply-chain workspaces

Across the four runs, the supply-chain matrix consumed **6.8–7.5 runner-minutes per push**. Its cache action alone accounted for 216–226 aggregate seconds. Across all 18 jobs, installing both pinned tools took only 5–10 seconds on these runs. Both substantive checks together took 72–80 aggregate seconds. Replacing the tool installer has little upside on this sample. [Example supply-chain job](https://github.com/openehr-rust/openehr-rust/actions/runs/47698246337/job/146236078627) · [Matrix and pinned commands](../../../.github/workflows/ci.yml)

Try three batches of six workspaces. Restore the necessary Cargo data and install the pinned tools once per batch. Run both `cargo deny` and `cargo audit` per workspace, including each fuzz lockfile, report failures per crate, and fail the batch if any check fails. Derive the union of batch members from the top-level manifests and check that each occurs exactly once. Compare cold- and warm-cache runs. The relevant metric here is total runner-minutes, with the slowest batch tracked for any increase in feedback time.

## Faster local feedback

I timed three runs per route in the `openehr` workspace on macOS arm64, Rust 1.100.1, with the machine's existing build cache and kache test runner. Timings include Cargo startup. The focused test ran exactly once in each invocation.

| Local command, from `openehr/` | Median wall time | What passed |
| --- | ---: | --- |
| `cargo test --locked --test main invariants::a_periodic_history_checks_that_its_events_fall_on_the_period -- --exact` | **0.19s** | One named regression |
| `cargo test --locked --all-features` | **1.65s** | 701 unit/integration tests and 90 doctests |
| `cargo nextest run --locked --all-features --no-fail-fast` plus `cargo test --locked --all-features --doc` | **6.75s** | Same 701 tests and 90 doctests |

For a tight edit loop, use the qualified name in the existing integration binary, verify the output says one test passed, then run the owning crate's full suite. For a change shared by several crates, `bin/check-crates` accepts the affected crate directories as arguments. Use the full ten-crate invocation for repository-wide verification. On this workstation the existing Cargo runner gave the shortest full RM suite time. A nextest switch for CI would need its own Linux measurement. [Integration test entry point](../../../openehr/tests/main.rs) · [Local check script](../../../bin/check-crates)

## How to judge the pilots

Compare the existing workflow and each candidate on the same revision and runner class. Record workflow elapsed time, last-finishing job, summed job durations, and cache state. Include both a documentation-only change and a change touching Rust in several crates. Retain each gate's observable evidence, especially per-target fuzz execution, doctest counts, and mutation scope. Treat timing as a measurement for choosing changes, consistent with `W0.35`. The hosted changes above are proposals. The MSRV and local-runner comparisons were exercised locally. [Repository specification](../../../spec/index.md)
