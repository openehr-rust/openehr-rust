# Benchmarks

**Not normative** (`W0.2`). `W0.35` and `W0.36` in [`spec/index.md`](spec/index.md)
are what govern benchmarking here, and they say two things that shape this whole
document:

> Benchmarks are **run, never gated on.**

CI runs all four suites with criterion's `--test` flag — one iteration, correctness
only — and asserts nothing about wall-clock time. That is deliberate. A timing
threshold on a shared runner fails for reasons that have nothing to do with the
change under test, and a check that fails for unrelated reasons is a check that
gets silenced. So there is no performance gate, and **a number in this file
moving is not a build failure**.

## What is measured

Four criterion suites, twelve rows below — some of which are one named
`criterion` group covering several related measurements (`iso8601`,
`integrity`, `read`), which is why this is not the same as the number of
distinct timings a run reports.

| Suite | Group / benchmark | What it exercises |
| --- | --- | --- |
| [`openehr/benches/rm.rs`](openehr/benches/rm.rs) | `document/deserialize` | parsing a composition from openEHR canonical JSON |
| | `document/canonical_json` | serializing that composition back to canonical JSON |
| | `document/validate` | running the Reference Model's invariants over it |
| | `query/resolve_path` | resolving an openEHR path to a value |
| | `query/parse_aql` | parsing an AQL query |
| | `iso8601/date_time`, `iso8601/date_to_the_month`, `iso8601/duration` | the ISO 8601 parsers, including a partial date |
| [`openehr-store/benches/store.rs`](openehr-store/benches/store.rs) | `project/composition_index` | projecting a composition onto its index rows |
| | `project/version_row` | projecting a version onto its storage row |
| | `integrity/verify_versions/{1,10,100}` | re-verifying stored version digests, at three sizes |
| [`openehr-sqlite/benches/store.rs`](openehr-sqlite/benches/store.rs) | `commit/composition` | one commit against a real (in-memory) connection: validation, the commit rules, projection, and `SQLite`'s own transaction |
| | `read/get_version`, `read/latest_version` | reading one committed version back, by identity and by container head |
| [`openehr-axa/benches/http.rs`](openehr-axa/benches/http.rs) | `http/read_composition` | a full `GET` for a composition through the real router — auth, routing, the store read, response serialisation |

The three `verify_versions` sizes exist to show **shape**, not speed: whether the
integrity check is linear in the number of versions is a property worth knowing,
and it is one a single measurement cannot tell you.

`openehr-store` measures projection and verification specifically, not a commit
or a read, because it has no connection to round-trip through — see that
suite's own module documentation. `openehr-sqlite` is the crate with a real
connection behind `Store`, so it is where those two numbers live; `openehr-axa`
is where "how long does a request actually take" lives, one route deep through
the same in-memory connection, with no network socket opened (`tower::oneshot`
drives the router in process).

## How to run them

```sh
(cd openehr && cargo bench)
(cd openehr-store && cargo bench)
(cd openehr-sqlite && cargo bench)
(cd openehr-axa && cargo bench)

# the one-iteration form CI runs -- proves the benchmarks still compile and run,
# and measures nothing
(cd openehr && cargo bench -- --test)
(cd openehr-store && cargo bench -- --test)
(cd openehr-sqlite && cargo bench -- --test)
(cd openehr-axa && cargo bench -- --test)

# one group only
(cd openehr && cargo bench -- iso8601)
```

Criterion writes HTML reports and keeps a local baseline under
`target/criterion/`, so a second run reports change against your own first run.
That baseline is per machine and is not committed; the percentages criterion
prints are meaningful to you, locally, and to nobody else.

## A measurement, with its conditions attached

Recorded once, by hand, so that this file contains something rather than a
promise. **These numbers describe one laptop on one afternoon.** They are not a
performance claim, not a service level, not a comparison, and not a threshold.

| Condition | Value |
| --- | --- |
| Date | 2026-08-26 |
| Machine | Apple M4 Max, 16 cores, macOS 26.6.1 |
| Toolchain | rustc 1.98.0 (`88d9e12ae`), cargo 1.98.0, release profile |
| Commit | the working tree at 0.6.0 |
| Load | an ordinary interactive desktop; nothing was quiesced |

| Benchmark | Median | Criterion's 95% interval |
| --- | --- | --- |
| `document/deserialize` | 11.38 µs | 11.230 – 11.582 µs |
| `document/canonical_json` | 29.81 µs | 29.493 – 30.293 µs |
| `document/validate` | 419 ns | 414.43 – 426.40 ns |
| `query/resolve_path` | 638 ns | 630.54 – 648.47 ns |
| `query/parse_aql` | 581 ns | 574.54 – 590.03 ns |
| `iso8601/date_time` | 115 ns | 113.69 – 116.42 ns |
| `iso8601/date_to_the_month` | 38.6 ns | 37.938 – 39.396 ns |
| `iso8601/duration` | 86.1 ns | 83.431 – 90.029 ns |
| `project/composition_index` | 210 ns | 206.63 – 214.63 ns |
| `project/version_row` | 15.86 µs | 15.634 – 16.175 µs |
| `integrity/verify_versions/1` | 1.67 µs | 1.6474 – 1.6922 µs |
| `integrity/verify_versions/10` | 16.49 µs | 16.272 – 16.798 µs |
| `integrity/verify_versions/100` | 165.14 µs | 162.83 – 168.06 µs |

## A second measurement, added with the suites it covers

**2026-09-07**, the day `openehr-sqlite/benches/store.rs` and
`openehr-axa/benches/http.rs` were written — recorded immediately, on the
same terms as the table above, rather than left for a later run that might
not happen.

| Condition | Value |
| --- | --- |
| Date | 2026-09-07 |
| Machine | Apple M4 Max, 16 cores, macOS 26.6.1 |
| Toolchain | rustc 1.98.0 (`88d9e12ae`), cargo 1.98.0, release profile |
| Commit | the working tree at 0.9.0 |
| Load | an ordinary interactive desktop; nothing was quiesced |

| Benchmark | Median | Criterion's 95% interval |
| --- | --- | --- |
| `commit/composition` | 46.7 µs | 45.839 – 47.808 µs |
| `read/get_version` | 10.3 µs | 10.279 – 10.350 µs |
| `read/latest_version` | 11.9 µs | 11.815 – 11.936 µs |
| `http/read_composition` | 49.3 µs | 49.163 – 49.487 µs |

## A third measurement: contention in `openehr-axa`

**2026-11-27**, with `openehr-axa/examples/contention.rs` (triage item 7,
`db:P6.7`). It is a measuring program, not a criterion benchmark, and it is
run by hand and never gated: `cargo run --release --example contention`.

| Condition | Value |
| --- | --- |
| Date | 2026-11-27 |
| Machine | Apple M4 Max, macOS |
| Toolchain | rustc 1.100.0 (`0ef1bc386`), release profile |
| Commit | the working tree after `d255ef8` |
| Load | an ordinary interactive desktop; nothing was quiesced |
| Shape | one chart, one composition amended to *size* versions; in-memory SQLite; 4 runtime workers; router driven in process |
| Mix | each client sends 30 requests in turn: a history page (`_count=20` from the middle), a search page, an AQL query (`LIMIT 10`) |
| Probe | `GET /metadata` every 5 ms; reported as **lateness**, from when it was due to its answer |

Two runs of each, before and after the `db:D-34` fix (`lock`, above). Ranges
are across the two runs. The probe has a floor of about 2 ms, timer
resolution, even with one client.

| Size | Clients | Throughput before | Probe worst before | Throughput after | Probe worst after |
| --- | --- | --- | --- | --- | --- |
| 100 | 16 | 6,639–6,713/s | 65–67 ms | 4,190–5,169/s | 4.0–4.7 ms |
| 1,000 | 16 | 1,308–1,352/s | 346–357 ms | 1,102–1,207/s | 4.0–4.5 ms |
| 5,000 | 1 | 271–272/s | 2.6 ms | 260/s | 3.2–3.8 ms |
| 5,000 | 4 | 266–275/s | 402–434 ms | 249–251/s | 4.0–5.7 ms |
| 5,000 | 16 | 221–276/s | 1.71–1.88 s | 254–259/s | 6.1–7.2 ms |

Per request, one client, 5,000 versions (first run): history page p50 0.44 ms,
search page 2.2 ms, AQL 8.5 ms. Resident memory peaked at about 31 MB at 5,000
versions.

## What the shape says

- **Integrity verification is linear**, at roughly 1.65 µs per version across
  1, 10, and 100 rows. There is no hidden quadratic in re-verifying a version
  chain, which is the property that actually matters — a per-record constant can
  be paid for, and an accidental `O(n²)` cannot.
- **Serializing costs about 2.6× parsing** (29.8 µs against 11.4 µs on the same
  document). Canonical JSON is deliberately expensive: `serde_json` runs with
  `preserve_order`, `float_roundtrip`, and `arbitrary_precision`, which is what
  keeps `1.50` from becoming `1.5` (`lib:D3.18d`) and what makes the stored bytes
  byte-preserving (`db:M3.43`). This project pays that cost on purpose; `db:D-08`
  is what the alternative looks like.
- **Validation is cheap next to parsing** — 419 ns against 11.4 µs. Running
  `validate()` on everything that arrives as JSON, which `lib:A-23` requires
  because `Deserialize` does not validate, costs about 4% of what parsing the
  document cost. There is no performance argument for skipping it.
- **Projection is the cheap half of a write**; `project/version_row` at ~16 µs is
  dominated by producing canonical JSON, not by row assembly.
- **A commit costs about four reads.** `commit/composition` at ~46.7 µs against
  `read/get_version` and `read/latest_version` at ~10–12 µs each — expected,
  since a commit does everything a read does plus validation, the commit
  rules, and `SQLite`'s own transaction, none of which a read touches.
- **The whole HTTP layer adds roughly one more read's worth of cost on top of
  the store it wraps.** `http/read_composition` (~49.3 µs) against
  `read/get_version` (~10.3 µs) is not the same comparison — the HTTP route
  reads the *latest* version by container, closer to `read/latest_version`
  (~11.9 µs) — but either way, authentication, routing, and response
  serialisation together cost roughly what one more store read would, not a
  multiple of the store's own cost. Both numbers are against the same
  in-memory connection; nothing here says what a real deployment's network
  hop costs, only what this crate's own code costs once a request reaches it.

- **Throughput does not grow with clients.** On one chart it is the same for
  1, 4 and 16 clients, at every size. Every store request takes one lock, so
  the store is the queue. More clients only lengthen it.
- **A history page is cut by the engine; a search page and AQL are not free.**
  At 5,000 versions a history page costs about what it does at 100
  (`db:P6.25`). A search page from the middle costs 2.2 ms, because
  `OFFSET` still walks the rows before it. AQL costs 8.5 ms, because it reads
  every candidate's current version within its budget (`db:P6.26`).
- **Before `db:D-34`, a busy store silenced the health check.** The probe was
  late by the length of the whole run. A load balancer would have taken the
  instance out for being busy.

## What is not measured, and will not be claimed

- **No end-to-end throughput against a real database server.** Any number
  produced that way would mostly describe the server, the disk, and the
  container runtime.
- **No comparison against other openEHR implementations.** Running someone
  else's system badly and publishing the result is not a benchmark, and this
  project will not do it. If you have benchmarked this against another
  implementation on hardware you control, the tracker is the place for it, and
  a correction is as welcome as a confirmation.
- **No optimisation profile is committed.** There is no flamegraph, no
  `perf`/`samply` capture, and no allocation profile in the tree. Nothing here
  has been optimised against a profile yet; the numbers above are what the
  straightforward implementation costs.
- **`http/read_composition` opens no socket.** `tower::oneshot` drives the
  router in the same process, so this is the cost of this crate's own code —
  auth, routing, the store, serialisation — and not of TLS, a reverse proxy,
  or an actual network hop, none of which this crate terminates itself
  (`openehr-axa/README.md`: "no TLS").

## Trademarks

openEHR® is the registered trademark of the openEHR Foundation and is used with
the permission of openEHR International. Use of the trademark does not
constitute endorsement of this product by openEHR International or openEHR
Foundation.
