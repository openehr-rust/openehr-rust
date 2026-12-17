# openehr-archetype

Whole-file reading and checking of openEHR® ADL archetypes (`.adls` for
ADL 2, `.adl` for ADL 1.4), over the readers in [`openehr::am`](../openehr).
It picks the dialect from the header, reads the header with that dialect's
reader, cuts the `definition` section out at the column-zero section keywords,
and parses it with `openehr::am::parse_definition`, and it says which of those
stages refused and why. It adds no rule of its own: every verdict comes from
`openehr`.

> openEHR® is the registered trademark of the openEHR Foundation and is used
> with the permission of openEHR International. Use of the trademark does not
> constitute endorsement of this product by openEHR International or openEHR
> Foundation.

Not published (`FC8`). The requirements are `FC1`–`FC3`, `FC6` and `FC6a` in
[`spec/focused-crates/index.md`](../spec/focused-crates/index.md).

## What "parsed" means, and does not

The header and the `definition` section were read, and nothing else. `language`,
`description`, `rules`, `terminology`, `annotations`, `invariant` and
`ontology` are not read, because `openehr` has no reader for them yet
(`lib:K15.5`). Without a terminology no `openehr::am::Archetype` can be built,
so `Archetype::check` is not run, and "parsed" does not mean "valid". An ADL 1.4
`definition` goes to the same parser as ADL 2's, which refuses by name what the
two dialects do not share (`lib:K15.8` is not implemented).

## Verdicts

| Verdict | Meaning |
| --- | --- |
| `parsed` | the header and the `definition` section were read |
| `refused` | an `openehr` reader refused the header or the definition, naming the construct at an offset (`lib:K15.6`) |
| `failed` | no reader was reached: the file is not UTF-8, or it has no `definition` line at column zero |
| `unreadable` | the file or directory could not be read, or a directory named holds no `.adls` or `.adl` file |

## Library

```rust
let source = "archetype (adl_version=2.0.6)
    openEHR-EHR-CLUSTER.device.v1.0.0

definition
    CLUSTER[id1] matches {
        items matches {
            ELEMENT[id2]
        }
    }

terminology
";
let file = openehr_archetype::read(source)?;
assert_eq!(file.archetype_id.to_string(), "openEHR-EHR-CLUSTER.device.v1.0.0");
assert_eq!(file.definition.rm_type_name(), "CLUSTER");

let summary = openehr_archetype::check_paths(&["no/such/directory"]);
assert_eq!(summary.totals().unreadable, 1);
```

## Command line

```sh
cargo run -- check path/to/archetypes            # one line per file, then totals
cargo run -- check --json one.adls two.adl       # JSON: {"files": [...], "totals": {...}}
cargo run -- check --tsv report.tsv path/to/dir  # also a tab-separated row per file
```

A directory is walked for `.adls` and `.adl` files (extensions matched exactly,
symbolic links followed, each directory once); a file named directly is read
whatever its extension. Files are reported in sorted path order, so two runs
over the same tree compare line by line.

Exit status (`FC2`): **0** every file parsed; **1** a file was refused or failed;
**2** a usage error, a path or file that could not be read, or a report that
could not be written.

## Licence

Seven licences, at your option; see [LICENSE.md](LICENSE.md).
