# openehr-archetype

Whole-file reading and checking of openEHR® ADL archetypes (`.adls` for
ADL 2, `.adl` for ADL 1.4), over the readers in [`openehr::am`](../openehr).
It picks the dialect from the header, reads the header with that dialect's
reader, cuts the sections out at the column-zero section keywords, and hands
each to its reader. `read` stops after `definition`; `build` goes on to an
`openehr::am::Archetype`, for ADL 2. Both say which stage refused and why. It adds no rule of its own: every verdict comes from
`openehr`.

> openEHR® is the registered trademark of the openEHR Foundation and is used
> with the permission of openEHR International. Use of the trademark does not
> constitute endorsement of this product by openEHR International or openEHR
> Foundation.

Not published (`FC8`). The requirements are `FC1`–`FC3` and `FC6`–`FC6b` in
[`spec/focused-crates/index.md`](../spec/focused-crates/index.md).

## What "parsed" and "built" mean, and do not

**Parsed**: the header and the `definition` section were read, and nothing else.
**Built** (`check --build`): `language` and `terminology` were read too, and
`Archetype::new` found no fault with the whole. Neither means "valid".
`rules` and `component_terminologies` have no reader in `openehr`
yet (`lib:K15.5`), so nothing in them was checked, and each built file's line
names those it has. The builder reads `description` and `annotations`
(`lib:K15.37`, `lib:K15.47`) independently. The line reports each metadata
refusal alongside the built archetype. Repeating a section the builder reads
makes extraction ambiguous and stops the build at the second keyword.
An ADL 1.4 file is never built, and its
`definition` goes to the same parser as ADL 2's, which refuses by name what the
two dialects do not share (`lib:K15.8` is not implemented).

## Verdicts

| Verdict | Meaning |
| --- | --- |
| `parsed` | the header and the `definition` section were read |
| `built` | an `Archetype` was built (`--build` only) |
| `refused` | an `openehr` reader refused a section, naming the construct at an offset (`lib:K15.6`), or `Archetype::new` refused the whole, naming the AOM2 rule |
| `failed` | the file is not UTF-8, a required section is missing, a section the builder reads is repeated, or `--build` was given an ADL 1.4 file |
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
cargo run -- check --build path/to/archetypes    # go on to build each ADL 2 archetype
cargo run -- check --json one.adls two.adl       # JSON: {"files": [...], "totals": {...}}
cargo run -- check --tsv report.tsv path/to/dir  # also a tab-separated row per file
```

A directory is walked for `.adls` and `.adl` files (extensions matched exactly,
symbolic links followed, each directory once); a file named directly is read
whatever its extension. Files are reported in sorted path order, so two runs
over the same tree compare line by line.

Exit status (`FC2`): **0** every file parsed, or was built; **1** a file was refused or failed;
**2** a usage error, a path or file that could not be read, or a report that
could not be written.

## Licence

Seven licences, at your option; see [LICENSE.md](LICENSE.md).
