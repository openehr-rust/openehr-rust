# openehr-aql

Archetype Query Language tooling over [`openehr`](../openehr)'s AQL parser:
an inventory of what a query touches, its canonical form, and parameter
binding that substitutes values in the query's tree rather than its text. A
library and a command-line binary of the same name.

> openEHR® is the registered trademark of the openEHR Foundation and is used
> with the permission of openEHR International. Use of the trademark does not
> constitute endorsement of this product by openEHR International or openEHR
> Foundation.

Not published: the name is reserved by publishing, which is the owner's
decision (`FC8`). The requirements are `FC1`–`FC4a` of
[`spec/focused-crates/index.md`](../spec/focused-crates/index.md).

## What it does, and what it does not

- `analyse` parses a query, runs `AqlQuery::check`, and returns the canonical
  text, each `FROM` class with its alias and archetype id, the parameters,
  the identified paths grouped by alias, and `DISTINCT` / `TOP` / `LIMIT` /
  `OFFSET` (`FC4`). It serialises to JSON.
- `format` returns the canonical text, which parses back to an equal tree.
  Comments (`-- …`) are read as whitespace and do not survive it (`Q12.9f`).
- `bind` replaces each `$parameter` node with a literal node, and refuses by
  name a parameter left unbound, a binding the query does not use, and a
  non-finite number (`FC4a`). A value such as `x' OR '1'='1` stays one string.
  `literal_from_json` turns a JSON string, number or boolean into the literal,
  and refuses `null`, arrays and objects by name.

It does not parse AQL itself, add an AQL rule of its own, or execute queries
(`FC1`). Every syntax error and every unbound-alias refusal is
`openehr::aql`'s.

## Library

```rust
use openehr_aql::{AqlQuery, analyse, bind, literal_from_json};
use std::collections::BTreeMap;

let text = "SELECT c/uid/value FROM EHR e[ehr_id/value = $ehr] \
            CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]";

let analysis = analyse(text).unwrap();
assert_eq!(analysis.parameters, ["ehr"]);
assert_eq!(analysis.paths[1].paths, ["c/uid/value"]);

let query: AqlQuery = text.parse().unwrap();
let value = literal_from_json(&serde_json::json!("x' OR '1'='1")).unwrap();
let bound = bind(&query, &BTreeMap::from([("ehr".to_owned(), value)])).unwrap();
assert!(bound.parameters().is_empty());
```

## Command line

```sh
openehr-aql check [--json] FILE...          # one verdict per file
openehr-aql fmt [--json] FILE               # the canonical form
openehr-aql inspect [--json] FILE           # classes, archetypes, parameters, paths
openehr-aql bind [--json] FILE --param NAME=JSON...
```

`FILE` may be `-` for standard input. Each `--param` value is JSON, so a
string needs its quotes: `--param ehr='"7d44b88c-4199-4bad-97dc-d78268e01398"'`.

Exit status (`FC2`): **0** every input is clean, **1** an input was refused
(it does not parse, `check` refused it, or binding refused it), **2** a usage
error or an input that could not be read. An unreadable input is reported as
such and never counted clean (`FC3`).

## Licence

`MIT OR Apache-2.0 OR BSD-3-Clause OR GPL-2.0-only OR GPL-3.0-only OR
OGL-UK-3.0 OR CC-BY-SA-4.0`; see [LICENSE.md](LICENSE.md).
