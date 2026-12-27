# openehr-json

Canonical openEHR® JSON documents, read whole: the top-level `_type` chooses
[`openehr`](../openehr)'s reader, the document is validated with
`openehr`'s Reference Model invariants, and it is written back and compared
with the input, so that every member the reader dropped or rewrote is
reported by JSON pointer. A library and a command-line binary.

> openEHR® is the registered trademark of the openEHR Foundation and is used
> with the permission of openEHR International. Use of the trademark does not
> constitute endorsement of this product by openEHR International or openEHR
> Foundation.

Not published (`FC8`). The requirements are `FC1`–`FC3`, `FC5` and `FC5a` in
[`spec/focused-crates/index.md`](../spec/focused-crates/index.md).

## What it reads

`COMPOSITION`, `EHR_STATUS`, `FOLDER`, `EHR`, `CONTRIBUTION`, `EHR_ACCESS`,
the five `PARTY` classes (`PERSON`, `ORGANISATION`, `GROUP`, `AGENT`,
`ROLE`), and `ORIGINAL_VERSION` / `IMPORTED_VERSION` of any of those, chosen
by the `_type` of the version's `data`. Each is a class `openehr` both reads
and validates. Anything else is refused by name: not JSON, not an object, no
`_type`, or a `_type` it does not read.

## What "clean" means

`openehr` read the document, found no invariant broken, and writes back every
member the input had, with the same value. Numbers are compared by their
written digits (`1.50` written back as `1.5` is a change), a `null` member
is the same as an absent one, and array elements compare by position.

A `_type` that `openehr` leaves implicit on writing (it writes `_type` only
where the declared type is abstract) is listed, as `implicit-type`, and does
not count as a finding: in real documents there are hundreds, and counted
they would bury the losses that matter.

Two losses are `openehr`'s deliberate design, not defects, and are reported
because a reader of the document should know about them:

- an empty list (`"items": []`, `"content": []`) is read as an absent one, so
  it is not written back (the `Vacuous` dispositions in `openehr-assets`);
- an interval's `lower_unbounded` and `upper_unbounded` are derived from its
  bounds, so a payload whose flags contradict its bounds is written back with
  the flags that agree (`openehr/src/base/interval.rs`).

This crate adds no rule of its own (`FC1`). Every verdict is `openehr`'s;
a defect found here is a finding against `openehr`.

## As a library

Given the document's text as `text: &str`:

```rust
use openehr_json::{Verdict, check};

match check(text) {
    Verdict::Read(report) => {
        for violation in report.violations.violations() {
            println!("{violation}");
        }
        for loss in report.findings() {
            println!("{loss}"); // missing /favourite_colour
        }
    }
    Verdict::Refused(error) => println!("refused: {error}"),
}
```

`read` returns a `Document`, `Document::validate` its `ValidationReport`,
and `write` its written form: pretty-printed, two-space indented, members in
the order `openehr` declares. That is a form for people and `diff`; the bytes
a digest is taken over are `openehr::security::canonical`'s.

## On the command line

```sh
openehr-json check [--json] FILE...   # a verdict line per file, then a summary
openehr-json canonical FILE           # print the written form
```

`FILE` may be `-` for standard input. The exit status is `0` when every input
is clean, `1` when any is refused or has findings, and `2` on a usage error
or an input that could not be read (`FC2`). An unreadable input is a verdict
of its own and is never counted clean (`FC3`).

```text
$ openehr-json check tests/fixtures/ehr_status_extra_member.json
tests/fixtures/ehr_status_extra_member.json: findings, EHR_STATUS, 0 violations, 1 loss (2 _types left implicit)
  missing /favourite_colour
1 file: 0 clean, 1 with findings, 0 refused, 0 unreadable
```

Losses are reported by JSON pointer. Parser failures give a fixed category,
line and column. Earlier versions tried to remove quoted spans from parser
messages, which could leave part of a rejected value in the output. The
reader now discards those messages entirely. For an unknown document or
version data class, the dispatch error can include up to 64 characters of
a class name (`lib:X11.7a`).
