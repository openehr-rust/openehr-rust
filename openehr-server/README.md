# openehr-server

The operator's binary for the openEHR® HTTP service: it runs
[`openehr-axa`](../openehr-axa) unchanged, and before it does, `check` reads
every setting the service reads at boot, through the service's own parsing
functions, and reports every problem at once rather than one per restart.

> openEHR® is the registered trademark of the openEHR Foundation and is used
> with the permission of openEHR International. Use of the trademark does not
> constitute endorsement of this product by openEHR International or openEHR
> Foundation.

**Not published** (`FC8`). It **cannot be published before `openehr-axa`
is**, because a published crate cannot depend on an unpublished one
(`FC7a`); that ordering is the owner's decision.

## What it does, and what it does not

- **Runs the service unchanged** (`FC7`). `openehr-server serve`, or no
  subcommand, runs `openehr_axa::app::run` with Axa's `start`, as
  `openehr-axa start` does. Axa's other commands (`start`, `task`,
  `health`, `db`) are handed to Axa's own parser untouched; give `start`'s
  options (`--port`, `--binding`) to `openehr-server start`. No route is added.
- **Checks the configuration without starting anything.** `check` reads
  `APP_ENV` and Axa's settings (`axa::cli::check_report`), the PASETO keys
  and their issuer, audience and implicit assertion, the access log, the
  system id, both rate-limit settings, and the store path, in the order the
  service reads them, each with the function the service itself calls
  (`FC1`). It opens no listener and writes nothing: the store is opened
  read-only and only when it exists, and a file that does not exist yet is
  judged by whether its directory exists, and is not created.
- **Replaces Axa's `check` in this binary**, which reports only Axa's own
  settings; this report contains it as one item.

## Command line

```sh
openehr-server check            # text; exit 0 clean, 1 findings, 2 usage error
openehr-server check --json     # the same report as JSON
openehr-server check -e production
openehr-server serve            # or no subcommand: run the service
openehr-server start --port 9000  # Axa's own commands, parsed by Axa
```

Use a filesystem path for `OPENEHR_SQLITE_PATH`. Previously `check` could
approve a SQLite URI that lost all records on restart. The service path
reader now rejects `file:` URIs in preflight and at boot (`db:D-60`).

## Library

```rust
use openehr_server::preflight;

// The environment as a function, so nothing global is read or changed.
let report = preflight(|name| match name {
    "OPENEHR_PASETO_PUBLIC_KEYS" => Some("k4.public.not-a-key".to_owned()),
    _ => None,
});
assert!(!report.is_clean());
```

`preflight_os` takes operating-system strings, so a value that is not
Unicode is reported as the service would refuse it, not read as unset; the
binary uses it.

## Licence

As every crate in this repository: see [LICENSE.md](LICENSE.md).
