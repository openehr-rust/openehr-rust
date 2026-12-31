# Contributing

This project is one person ([`MAINTAINERS.md`](MAINTAINERS.md)) and a large
specification tree. That combination means contributions are welcome and that
the bar is unusual: **the rules here are written down, machine-checked, and not
negotiable per patch**. Reading this page first is faster than discovering them
in review.

## What would help most, in order

1. **Take a dialect up the ladder.** SQLite and PostgreSQL are at Verified;
   MySQL, MariaDB, SQL Server and Oracle are at **Schema** — their DDL is
   executed against a real server in CI, and none has a `Store`. The level of
   each is owned by
   [`spec/databases/conformance-matrix.md`](spec/databases/conformance-matrix.md);
   start there for what is missing. `sh openehr-store/scripts/verify-schema.sh
   <engine>` (`postgresql`, `mysql`, `mariadb`, `mssql`, `oracle`) reproduces
   the schema run locally with Podman, and a `Store` for one of the four is the
   next rung. The conformance ladder is the point of this project, and only
   evidence moves a crate up it.
2. **Review the DDL for the engine you administer.** Not the Rust — the SQL. A
   DBA who says "that index will not be used" or "that type does not preserve
   bytes on this version" is worth more here than a feature. `db:D-08` — MySQL
   rewriting a stored `1.10` as `1.1` — is exactly the class of finding this
   asks for, and it came from running something rather than reading it.
3. **Work on the Archetype Model** (`lib:A-40`). The specification is written
   ([`openehr/spec/15-archetypes.md`](openehr/spec/15-archetypes.md)). The AOM2
   object model, validation of data against an archetype, retrieval through a
   repository, and readers for an ADL 2 file's header, `language`,
   `description`, `definition`, `terminology` and `annotations` exist.
   13 of the 56 archetype requirements are still marked `spec`: a whole ADL 2
   parser, ADL 1.4 ingestion, the rest of flattening, template expansion and
   operational templates among them. Each is a self-contained piece of work with its
   requirements already stated.
4. **Use it and say what broke.** There is no reported production deployment.
   The most valuable issue this project can receive is a real one.
5. **Tell it what it has got wrong.** See [`RFC.md`](RFC.md).

## The five rules a patch is held to

They are the repository's own, and CI enforces most of them:

1. **Specification first** (`W0.19`). The requirement is written down before the
   commit lands. Discovering a requirement while implementing is normal; adding
   the behaviour without adding the requirement is not.
2. **Never claim more than is verified** (`W0.3`). Not in a README, not in
   rustdoc, not in a commit message. "The same code path works elsewhere" is not
   evidence.
3. **A gap not written down reads as a pass** (`W0.4`). If you find something
   wrong and cannot fix it now, it goes in the audit register with evidence.
4. **A test that cannot fail proves nothing** (`lib:C0.10`). Show that it fails when
   the behaviour is removed or inverted — that is what `cargo mutants` checks on
   every pull request, and it has already stopped a release.
5. **The tree is at zero warnings.** Keep it there.

## Working in the repository

In VS Code, use **File → Open Folder** on the repository root for the
shared tasks and the SQLite tutorial launch. **Tasks → Run Test Task**
offers a check for one crate and a check for all buildable crates.
The tutorial uses CodeLLDB with full debug information for that build.
For rust-analyzer on a single workspace, open the crate directory
containing its `Cargo.toml`. The repository root has no Cargo manifest.

```sh
git clone https://github.com/openehr-rust/openehr-rust.git
cd openehr-rust/openehr && cargo test

# There is no root workspace: each of the twenty-two crates is its own.
# `RUSTFLAGS` matters — a lint that only fires under `-D warnings` passes
# locally and fails in CI without it.
RUSTFLAGS="-D warnings" cargo clippy --all-targets

# Return to the repository root before opening a pull request.
cd ..
bin/check-crates   # exits nonzero, naming the crates, if any fails
python3 scripts/check-docs.py          # counts, versions, levels, shared blocks
(cd openehr-assets && cargo run -- check)   # the committed DDL and coverage assets
python3 scripts/generate-llms-files.py # llms.txt / llms.json, current with the tree
```

[`AGENTS.md`](AGENTS.md) is the full operational guide and applies to human and
machine contributors alike; [`agents/`](agents/index.md) holds the topic guides —
adding an engine, conformance, publishing, openEHR concepts, auditing, and
[testing](agents/testing.md).
[`openehr-rust-maintainer-skill/SKILL.md`](openehr-rust-maintainer-skill/SKILL.md)
packages the same guide as a Claude Code Skill; the separate
[`openehr-skill/SKILL.md`](openehr-skill/SKILL.md) covers openEHR concepts
rather than this repository's conventions.

**Cite requirement ids** in code comments, commit messages, and test names, and
qualify them `lib:` or `db:` where the domain is not obvious (`W0.5`) — the two
specification trees allocate some of the same identifiers. A comment that
explains *why* a decision was made is the house style; when you change such
code, update the reasoning rather than deleting it.

**Disclose AI assistance** in the pull request description — which tool, and what
it did — and with a `Co-Authored-By: <tool>` trailer in the commit messages
themselves, per [`AI_STATEMENT.md`](AI_STATEMENT.md) §8. Nobody here will hold
it against you; an undisclosed one, discovered later, is a different
conversation.

## Contributing time without writing Rust

- **Clinical and modelling review.** Whether the terminology groups, the null
  flavours, and the path semantics match how records are actually authored.
- **Specification review.** The tree is public and normative
  ([`spec/`](spec/index.md), [`openehr/spec/`](openehr/spec/index.md)). A
  requirement that is wrong, unenforceable, or missing is worth reporting even
  with no patch attached.
- **Documentation.** The tutorials run as tests; if one is confusing, that is a
  defect in a checked artefact.
- **Triage and reproduction.** Turning a vague report into a failing test is the
  work that most often unblocks a fix.

## Money

**GitHub Sponsors is open, under the maintainer's personal account — there is
still no legal entity, and no other channel.** [`github.com/sponsors/joelparkerhenderson`](https://github.com/sponsors/joelparkerhenderson)
is the one real place to send money; `.github/FUNDING.yml` points there so it
also shows as the "Sponsor" button on the repository. Nothing above what
GitHub Sponsors itself provides is promised in return — no tiers with
deliverables, no SLA, no say over the roadmap. **Open Collective is not set
up.** A profile exists on that platform because the maintainer has one, the
same as any user of the site; there is no Collective for this project, no
fiscal host chosen, and no page to send money to there. Do not trust a page
claiming otherwise.

If you want to fund work rather than wait for it, the useful shapes are:

- **Pay for verification you need.** The gap between **Schema** and **Store** on
  an engine is engineering time on a database you may already run. A commercial
  engagement to close it for your engine is a conversation:
  joel@joelparkerhenderson.com.
- **Contribute infrastructure rather than cash.** Access to a licensed SQL
  Server or Oracle instance would move two crates off the bottom rung of the
  ladder, which no amount of code review can do.
- **Fund the archetype work** (`lib:A-40`). It is scoped, specified, and large.

Any such arrangement is disclosed the way everything else here is: if a
requirement, a level, or a release was funded by someone with an interest in the
outcome, that fact belongs beside the claim.

## Licensing of contributions

Inbound matches outbound. By contributing you offer your work under the same
seven-way choice the project publishes ([`LICENSE.md`](LICENSE.md)): MIT,
Apache-2.0, BSD-3-Clause, GPL-2.0-only, GPL-3.0-only, OGL-UK-3.0, or CC-BY-SA-4.0, at the recipient's
option. **There is no CLA and no copyright assignment.**

Do not contribute code you cannot license that way, including material copied
from another project or produced by a tool under terms that restrict it
(`AI_STATEMENT.md` §6).

## Conduct, and what to expect

Be straightforward and assume competence. Technical disagreement is welcome and
is settled by evidence — a specification citation, a failing test, or a server's
output — not by seniority or volume.

[`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) governs conduct — Contributor
Covenant 2.1, plus one clause specific to this project: overstating what the
software does is a conduct problem, not only a technical one. Security-relevant
reports go to joel@joelparkerhenderson.com rather than to a public issue, under
[`SECURITY.md`](SECURITY.md) — which also says what to expect, and what to do if
this project goes quiet on you. Who decides what, and how a disagreement is
settled, is [`GOVERNANCE.md`](GOVERNANCE.md).

## Trademarks

openEHR® is the registered trademark of the openEHR Foundation and is used with
the permission of openEHR International. Use of the trademark does not
constitute endorsement of this product by openEHR International or openEHR
Foundation.
