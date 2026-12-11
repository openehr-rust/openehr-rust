# Standing decisions

**Not normative** (`W0.2`). Each decision below is stated, with its reasons, in
the requirement this page links to; this page only lists them in one place, so
that someone asking "why is it like this?" finds the answer before proposing the
alternative. It repeats no reasoning, so it cannot drift from it (`W0.38`).

| Decision | Since | Decided in | In one line |
| --- | --- | --- | --- |
| The schema is **document-centric**: canonical JSON is the record, and the relational part indexes only what the Reference Model fixes | 2026-08-01 | [`db:S1.5`](databases/01-scope.md) | archetypes are authored after the software ships, so a shredded schema is a document store with extra joins and a migration per archetype |
| Canonical JSON is stored **byte-preserving**, never in `jsonb` or MySQL's `JSON` | 2026-08-02 | [`db:M3.43`](databases/03-storage-model.md), from `db:D-08` | a normalizing type reorders keys and rewrote a magnitude of `1.10` as `1.1`, and the content digest can no longer be reproduced |
| The MSRV is a formula, **N−2**, not a number | 2026-08-29 (was N−3) | [`RV1`](rust-msrv-n-minus-2/index.md) | the `msrv` job re-derives it, so it goes red within six weeks of a Rust release, deliberately |
| Every instant is stored **twice**: the text as written, and a derived, nullable UTC value | 2026-08-01 | [`db:M3.24`–`db:M3.27`](databases/03-storage-model.md) | `2024-05` is a date known to the month, not `2024-05-01` |
| `ColTy` is **not** `#[non_exhaustive]` | — | [`CLAUDE.md`](../CLAUDE.md), *Things that will trip you up* | a new column type should break all six dialects at compile time, not be absorbed by a `_` arm |
| `Cargo.lock` is **committed** in every crate, libraries included | 2026-08-01 | [`db:O10.10`](databases/10-operations.md) | so that "the tests passed" and "the audit ran against these versions" mean the same thing twice |

A decision not listed here is not thereby open. Add a row when a decision is
questioned twice.
