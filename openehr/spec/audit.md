# Audit findings

**Non-normative.** This is the register of known gaps between what
[`spec/`](index.md) requires, what the documentation claims, and what the code
does. Every finding carries evidence a reader can check.

A finding stays here until it is fixed or the specification is amended to match
reality. Deleting one because it is inconvenient, or because the text that
stated it was rewritten, is the failure mode this file exists to prevent
(`C0.9`).

**Audit date:** 2026-07-31; **remediation pass:** 2026-08-01. **Scope:** the whole crate at first release
(0.1.0). **Method:** every requirement in `spec/*.md` read against the code that
implements it and the test that exercises it; the specification sources
re-fetched from `specifications.openehr.org` and `openEHR/specifications-TERM`;
`cargo clippy --all-targets` and `cargo test` run clean.

**203 findings, 203 in the table below: 33 High, 101 Medium, 69 Low. 194 fixed or
classified, 9 open.** These counts are checked against the table by CI
(`claims` / *the audit summary counts itself correctly*) — if this paragraph
and the table disagree, the table is correct (`W0.3`: never claim more than is
verified), and the check should have failed. Every one of the 9 open findings
is open by a stated reason rather than by omission — **A-40** is the largest,
a specification section in force and partly built — **A-203**
is an `EHR` without the reference lists its schema expects, open until a store can
say what a record holds — **A-87**
is a decode that names the record subject for an untyped party, open pending
a decision on the library's inference rule — **A-151** reports a zero period
under openEHR's `Periodic_validity`, which a zero period does not break, open
pending a decision on which name `R4.12`'s own rule reports under — **A-152**
is an AQL literal `Display` cannot write faithfully, open pending a decision on
where a non-finite number is refused — **A-162** is an RM invariant the
published model states and the BMM the accounting reads omits, open pending a
decision on the invariant source — and the rest: **A-02** and **A-08**
are declared departures the crate does not intend to close (**A-19** is the same
kind of departure, and is *classified*, which the count above treats as closed, as
**A-05** now is); **A-10** is a recorded limitation with the reasoning
for leaving them written beside them — **A-38** is a defect in `serde_json`
that this repository could not repair — a conclusion that turned out to be
wrong, and is the reason that entry is worth reading; **A-27** was closed by making the
decision it recorded as unmade, and **A-30** by implementing what it recorded as missing. **A-09**
(no property-based testing) is closed: `tests/properties.rs` covers the laws, and
`openehr-fuzz` now drives five targets over the parsers — ISO 8601, the
identifier grammars, AQL, paths, and canonical-JSON deserialization — run in CI
on every push rather than merely committed. The `canonical_json` target is
seeded with a real composition and reaches roughly 4,800 covered edges, against
650 for `iso8601`; without the seed it would have exercised the JSON lexer and
nothing else.

Deliberately **not** treated as findings: deep nesting on deserialization, which
`S1.15` states as a documented limitation rather than a defect, and for which
`serde_json`'s own recursion limit bounds the input. **A-10** was opened by the work that closed
A-06, which is the usual pattern: closing a finding is what surfaces the next
one.

**A-13, A-14, and A-15 were all found in a single afternoon by running the
generated DDL against PostgreSQL 18 and MySQL 8.4** — the two engines that could
be provisioned locally. Both crates passed every golden DDL test while emitting
a script the engine rejected. That is the measured cost of the distance between
*Dialect* and *Schema* in `openehr-store/spec/conformance.md`: two of two crates
tested were wrong, and the tests that existed could not have said so, because a
golden test compares an emitter against its author's belief rather than against
an engine.

**Four of the seven were closed by reading a primary source** — one per
Reference Model package — and **all four times the source contradicted what had
been implemented** from the rendered specification pages. The rendered pages
omit every class-definition table: the sources `include::` them from a UML
export generated at build time, and the model itself is a binary `.mdzip`. So
anything written from the prose alone is a guess.

Across the four: three rules backwards, sixteen invariants missing, five
reported under names openEHR does not use, two undeclared narrowings, and one
place where **openEHR contradicts itself** (`V8.7a`). Every one of the four also
caught at least one of this crate's own test fixtures, which had been wrong
since they were written.

That is the standing lesson of this register: for an invariant, go to the
published PDF and the amendment record. Never the rendered page.

**A-01 was the one worth chasing.** Two of the three rules it flagged were
genuinely wrong, both rejecting conformant data, and reading the primary source
found four further invariants missing entirely — including
`Normal_range_and_status_consistency`, which is the one that lets a clinician
see a normal flag beside an abnormal result. None of the nine is a false claim
in the documentation, which is the class this register most exists to catch.

## Severity

| | Meaning |
| --- | --- |
| **High** | Makes a false claim about clinical software, or defeats a control. |
| **Medium** | A real gap with a bounded blast radius, or one that will grow. |
| **Low** | Cosmetic, or already stated where a reader will meet it. |

## Summary

| Id | Severity | Finding | Status |
| --- | --- | --- | --- |
| A-01 | Medium | Three quantity rules came from secondary sources; two were wrong | **fixed** |
| A-02 | Low | ISO 8601 basic format refused | open, by decision |
| A-03 | Medium | Reading a composition cost more stack than a test thread has | **fixed**, residual documented |
| A-04 | Low | Reference ranges were not navigable by path | **fixed** |
| A-05 | Low | AQL re-rendering differs cosmetically from its input | **classified** 2026-12-14: redundant parentheses no longer rendered; spacing around operators is a deliberate normalisation |
| A-06 | Medium | 54 requirements implemented with no test | **fixed** |
| A-07 | Low | `COMPOSITION` persistent/context invariant not implemented | **fixed** — the uncertainty was a misreading |
| A-08 | Low | The `property` and `extract_*` terminology groups are not carried | open, by decision |
| A-09 | Low | No property-based or fuzz testing; mutation verification is not systematic | **fixed** — property tests added (`A-17`); `openehr-fuzz` drives five targets over the parsers, run in CI |
| A-10 | Low | `X11.24` fail-closed has no provokable error path | open |
| A-18 | Medium | `ORIGINAL_VERSION` cannot carry a `signature`; openEHR puts it on `VERSION` | **fixed** — field, builder, accessor, round-trip test |
| A-19 | Medium | `COMPOSITION.Territory_valid` and `Language_valid` are neither enforced nor declared | **classified** — declared as `S1.18`, and in-crate enforcement is the wrong answer rather than missing work: ISO 3166-1 and ISO 639-1 change, and a table compiled into a library rejects conformant data from the day one does. What was genuinely open — whether a caller can do the check `S1.18` tells them to — is now pinned by a test |
| A-20 | Medium | `L10.4` requires openEHR's own invariant names; citations diverged and nothing checked | **fixed** — 15 renamed; the 13 crate *additions* declared under `L10.9`; both checked every build |
| A-21 | Medium | `EHR.Ehr_status_valid` and `Ehr_access_valid` unenforced; the shared fixture violated both | **fixed** — `Ehr::new` checks, fixture corrected, round-trip assertion strengthened |
| A-22 | Medium | `DV_MULTIMEDIA`: `Integrity_check_validity` reported for the wrong rule; three checkable invariants unenforced despite the crate shipping their code sets | **fixed** — four checks added, the addition renamed and declared |
| A-23 | High | A `VERSION`'s invariants were checked by `OriginalVersion::new` and by nothing else — deserialization bypassed them and no `Validate` impl existed, so the path an HTTP service takes was unchecked | **fixed** — `Validate for Version`, the store validates the envelope, and `Preceding_version_uid_validity` enforced for the first time |
| A-24 | Medium | The 75 unnamed RM invariants were undifferentiated, so a real gap was indistinguishable from a class deliberately not modelled | **classified** — 29 out of scope, 17 vacuous, 25 unenforced, 1 enforced-but-misnamed; the build now fails on an unclassified one. **Unenforced now 21**: the four `EHR` reference rules and the interval rename are fixed; two sub-findings open |
| A-25 | High | The invariant-coverage count matched invariant **names** without their class, matched names in comments, and saw only two of the ways a rule is reported | **fixed** — matches the cited `(class, name)` pair through a real scanner; **83 named became 69**, and 24 invariants nobody had examined were revealed |
| A-26 | Low | The conformance matrix boasted mechanical completeness — "291 ids, 291 covered, none missing" — and six requirements added afterwards had no row | **fixed** — 297 of 297, and CI re-derives the count on every push |
| A-27 | Medium | AQL could not express a **negative numeric literal** — `WHERE o/value/magnitude > -2.5` was refused at the lexer, and `Parser::integer`'s `v >= 0` guard was therefore unreachable | **fixed** — the sign is resolved by the parser at operand position, never by the number scanner, so an archetype id cannot be affected (`Q12.9b`, `Q12.9d`) |
| A-28 | High | The query surface — `aql.rs` and `path.rs` — had **115 surviving mutants of 435**, the largest untested area in the crate; fifty of them were navigation-table arms whose loss turns a resolvable path into an empty result | **fixed** for the navigation table and the AQL parser; the count is in the `A-09` table |
| A-29 | Medium | The four temporal data types carry `DV_ORDERED` attributes and implement `DvOrdered`, but `path.rs` reached them on five classes only — a normal range on a `DV_DATE` was unreachable by path, against `Q12.7a` | **fixed** — nine classes; found by a test written to kill a mutant |
| A-30 | Low | AQL has no node-id predicate shorthand: `c[at0001]` is refused, not read as `archetype_node_id = 'at0001'` | **fixed** 2026-12-11 — `c[at0001]` and `c[at0001, 'name']` parse to the tree of their long forms (`Q12.9c` amended); a node id is still never an archetype id |
| A-31 | Medium | The invariant scanner paired **any** uppercase literal with a following identifier-shaped one, so eleven pairs that were never a citation — `ROLE._type`, `EHR_STATUS._type`, `ELEMENT.archetype_node_id` and eight more — stood in the committed divergence register | **fixed** — the two must be one call's arguments; 74 named is unchanged, so no real citation was lost |
| A-32 | Medium | `Eq` on the ISO 8601 types was lexical while `PartialOrd` compared instants, so `11:00:00Z` and `12:00:00+01:00` ordered `Equal` and were not `==` — contrary to the standard library's requirement that the two agree | **fixed** — `PartialOrd`/`Ord` removed from `Date`, `Time`, `DateTime`, `Duration`; semantic ordering is now the plain method `semantic_cmp`, so no trait contract applies |
| A-33 | Medium | The Gregorian leap rule was implemented **twice** — `base::iso8601` and `rm::data_structures` — byte-identical but for the fallback arm, and the second copy had never been run by any test | **fixed** — one implementation, `pub(crate)`; the interval-event arithmetic that used it is now tested against hand-computed dates |
| A-34 | Medium | `DV_ENCAPSULATED`'s `charset` and `language` were preserved across a round trip and **unreadable** — `EncapsulatedAttrs` is exported but no type returned one, so a caller holding a `DV_MULTIMEDIA` or `DV_PARSABLE` could not ask what it declared | **fixed** — an `encapsulated()` accessor on both; found because the two accessors had no reachable caller to test |
| A-36 | Medium | `DV_URI` and `DV_EHR_URI` enforced their invariants in the constructor only. A `DV_URI` deserialized from `{"value":"nocolon"}` **panicked** in `scheme()`, whose rustdoc said "# Panics — Never"; a `DV_EHR_URI` deserialized from `{"value":"https://example.org/x"}` reported scheme `https`, which is what the type exists to make impossible. `Validate for DataValue` reached both through a `_ => {}` arm, and `LINK.target` was validated nowhere | **fixed** — `scheme()`/`rest()` are total (`D3.30a`), validation checks both types and every `LOCATABLE`'s links, and `openehr-fuzz` has a `uri` target that reproduces the panic in seconds |
| A-37 | High | The `aql` fuzz target had been **failing in CI since 2026-08-04** and nobody had triaged it. Two defects: the lexer copied a string literal one UTF-8 **byte** at a time, so `'Müller'` lexed to `'MÃ¼ller'` and a `WHERE` against it matched nobody; and the `FROM` renderer omitted the parentheses its own grammar needs, so `Or(Contains(a,b), c)` rendered as text that re-parsed to `Contains(a, Or(b,c))` — a query over different records | **fixed** — slices not bytes, escaped rendering, precedence-correct parentheses (`Q12.15`, `Q12.15a`, `Q12.15b`) |
| A-38 | Medium | `serde_json`'s float parser was not the inverse of its own serializer, so a `DV_QUANTITY` magnitude **drifted** across repeated canonical round trips. Filed as open and upstream ([serde-rs/json#1336](https://github.com/serde-rs/json/issues/1336)); it was neither | **fixed** — `serde_json`'s `float_roundtrip` feature already existed and this repository had not enabled it (`spec/serde-json-float-roundtrip-arbitrary-precision/` `SJ1`) |
| A-39 | Medium | Two matches in `DataValue` whose arms could be deleted in silence — `semantic_cmp` (6 of 9) and `is_strictly_comparable_to` (all of them, plus the whole function replaceable with `false`) — and `trim_float`, whose guarded branch produced the same string as its `else` for **every finite `f64`**. Found by the retrospective mutation pass `W-18` required, not by anything failing | **fixed** — one table-driven test per arm with a row-count assertion, and the dead branch deleted rather than tested |
| A-35 | Medium | Ten types — every `DV_ORDERED` descendant and `DataValue` — implemented `PartialOrd` while deriving `PartialEq` over all their fields, so `a != b` while `a <= b` and `a >= b` were both true. Recorded as the lexical-vs-semantic shape of `A-32` and scoped to five types; the mechanism is `OrderedAttrs`, which every `DV_ORDERED` carries, and it reached five more | **fixed** — no `DV_ORDERED` implements `PartialOrd`; comparison is `DvOrdered::semantic_cmp`, and `INTERVAL<T>` is bounded on a new `SemanticOrd` (`D3.18b`, `D3.18c`) |
| A-11 | Medium | The Common Information Model was implemented from prose | **fixed** |
| A-12 | Medium | The Data Structures model was implemented from prose | **fixed** |
| A-13 | Medium | One `IF NOT EXISTS` flag covered two statements MySQL treats differently | **fixed**, verified on MySQL 8.4 |
| A-14 | Medium | SQL Server and Oracle documented an idempotence guard that was never emitted | **fixed**, not verified on either engine |
| A-15 | High | Append-only was enforced in the schema on two engines of five | **fixed**, verified on PostgreSQL 18 and MySQL 8.4 |
| A-16 | High | `Time`/`DateTime` panicked on a multi-byte character in the offset | **fixed**, regression pinned |
| A-17 | Medium | The first property tests passed vacuously | **fixed**, mutation-verified |
| A-40 | Medium | The Archetype Model remains incomplete under `S1.21`, with 13 of the 50 archetype requirements still marked `spec` | open — object model, in-memory-archetype validation, and repository resolution of a filled slot built 2026-08-26/30; `am::parse_adl2` (`K15.49`, 2026-12-30) reads a whole ADL 2 archetype file including core `rules` (`K15.50`, 2026-12-30; carried losslessly and reported unchecked in validation until evaluated); an archetype is merged with its parents, refusing what it cannot (`K15.43`, `K15.44`); `rules` evaluation, ADL 1.4 bodies, and template expansion are not built |
| A-41 | Low | The conformance matrix's own totals went stale a second time — 291 claimed, 300 in one sentence, 311 in the rows | **fixed** — re-derived mechanically to 344 on 2026-08-26 |
| A-42 | Medium | Three invariants checked at construction and nowhere else: `AUDIT_DETAILS.System_id_valid`/`Change_type_valid` on a `VERSION`'s own `commit_audit`, `ISM_TRANSITION.Transition_valid`, `INTERVAL_EVENT.Math_function_validity` — `A-23`'s exact shape, recurring | **fixed** — a shared `check_audit_details` helper, and one group-membership check each beside the sibling check already there |
| A-43 | Low | `base::Interval<T>` had only the BASE foundation type's element-membership function (`has`, named `contains` here); `intersects` and interval-vs-interval `contains` did not exist | **fixed** — `contains_interval` and `intersects`, both checked exactly at shared open/closed boundaries rather than approximated |
| A-44 | Low | `C_ATTRIBUTE.container` checked children's occurrences lower-bound sum against the cardinality but not any child's own occurrences upper bound (`VACMCU`); `C_ATTRIBUTE.single` checked nothing about its children's occurrences at all (`VACSO`) | **fixed** — both added; `single`'s check required splitting out a shared `new_raw` constructor so `container`, built on `single`, would not inherit a rule that belongs only to single-valued attributes |
| A-45 | Medium | `C_DATE`/`C_TIME`/`C_DATE_TIME`/`C_DURATION` had no `CPrimitive` variant at all — every node they governed was `Unchecked`, which on most real archetypes (nearly all constrain at least one date or time field) meant `is_conformant()` was `false` far more often than the disclosure's wording suggested | **fixed** — `SemanticOrd` implemented for the four `base` temporal types (previously blocked on nothing implementing it, not a choice to skip it), then the four `CPrimitive` variants, each a list of ranges matching AOM2's own shape |
| A-46 | Low | `C_PRIMITIVE_OBJECT` could not carry a `node_id` at all, though `CObject::node_id`'s dispatcher already read the field — it just stayed `None` forever, since nothing could set it | **fixed** — `with_node_id`/`node_id()` added, plus a `PRIMITIVE_NODE_ID` constant for AOM2's own inline-form sentinel, which is a literal string rather than coded syntax |
| A-47 | Low | `Terminology_code`/`Terminology_term`, the BASE foundation types `AUTHORED_RESOURCE.original_language`, `RESOURCE_DESCRIPTION_ITEM.language`, and `TRANSLATION_DETAILS.language` are typed as, did not exist in this crate at all | **fixed** — both added to `openehr::base`; a standalone prerequisite, not a claim that any of the three classes that use them is now modelled |
| A-48 | Low | `C_PRIMITIVE_OBJECT.assumed_value` had no field at all — a default value could not be attached to a primitive constraint under any representation | **fixed** — `PrimitiveValue` and `with_assumed_value`/`assumed_value()` added; residual (`Inv_valid_assumed_value` unchecked) closed by **A-56** |
| A-49 | Medium | `parse_adl14_header`/`parse_adl2_header` used `ArchetypeId` for the header's own identifier — narrower than the grammar both cite in their own error messages, `ARCHETYPE_HRID`, which allows a namespace prefix and a prerelease version suffix neither reader accepted | **fixed**, residual documented — `ArchetypeHrid` added and both readers corrected to use it for the archetype's own identifier; the `specialize` line's identifier is unchanged and remains narrower than its own grammar allows |
| A-50 | Medium | `C_COMPLEX_OBJECT` had no `attribute_tuples` field — `C_ATTRIBUTE_TUPLE`/`C_PRIMITIVE_TUPLE` did not exist under any name, so a `{units, magnitude}` or `{value, symbol}` co-varying constraint (AOM2's replacement for ADL 1.4's `C_DV_QUANTITY`/`C_DV_ORDINAL`) could not be represented at all, not even as `CPrimitive::Unsupported` | **fixed** — `CAttributeTuple`/`CPrimitiveTuple` added, wired onto `CComplexObject` via a builder; the tree walk reports a node governed by one as `Unchecked` rather than silently passing it; residual (tuple constraints carried but never evaluated against instance data) closed by **A-58** |
| A-51 | Medium | `CPrimitive::TerminologyCode` had no `constraint_status` field, so an `extensible`/`preferred`/`example` (non-`Required`) terminology constraint could not be distinguished from a required one — `am::validate` reported a violation for conformant data whenever the actual code did not match the list or value set, which AOM2 states plainly is not a violation for a soft constraint | **fixed**; residual (`code_list` had no AOM2 counterpart) closed by **A-55** |
| A-52 | Low | `ARCHETYPE.rm_overlay` had no counterpart at all — visibility and aliasing statements for RM attributes outside the constrained structure could not be attached to an `Archetype`, silently vanishing on JSON read the same way `A-50`/`A-46` found elsewhere | **fixed** — `RmOverlay`/`RmAttributeVisibility`/`VisibilityType` added in a new `am::rm_overlay` module, attached via `Archetype::with_rm_overlay`; `Inv_alias_validity` checked at construction |
| A-53 | Medium | `C_COMPLEX_OBJECT_PROXY` had no counterpart under any name — an archetype using a proxy node to reference a constraint defined elsewhere in the same archetype, rather than repeating it, could not be represented at all, the same shape of gap `A-50` found for tuple constraints | **fixed**; residual (`use_target_occurrences()` unmodelled) closed by **A-54** |
| A-54 | Low | **BREAKING.** `CComplexObjectProxy` could not represent AOM2's `use_target_occurrences()` — `A-53`'s own residual — because `CObject::occurrences()` returned `&MultiplicityInterval`, a shape every other `C_OBJECT` variant already committed to as published API | **fixed** — `occurrences()` widened to `Option<&MultiplicityInterval>`; the four other variants are unaffected (always `Some`), and `CAttribute::single`/`container`'s own construction-time checks treat a deferred child per AOM2's own stated default (lower bound `0`, upper bound unchecked) rather than guessing |
| A-55 | Low | **BREAKING.** `CPrimitive::TerminologyCode::code_list: Vec<String>` — `A-51`'s own residual — had no counterpart in AOM2's actual single-valued `constraint: String` | **fixed** — `code_list` removed; multiple alternative codes are now expressed as sibling `C_OBJECT`s, matching every other node kind's own alternative-matching shape; `constraint`'s `at`-code/`ac`-code kind is now distinguished by AOM2's own `"ac"` leader convention rather than by which of two fields it was written into |
| A-56 | Low | `C_PRIMITIVE_OBJECT.assumed_value` conforming to its own `constraint` (`Inv_valid_assumed_value`) — `A-48`'s own residual — was never checked; a kind-mismatched or out-of-range assumed value was accepted silently all the way to a caller who never suspected one | **fixed** — checked in `Archetype::check`, not at `CPrimitiveObject::with_assumed_value` (which builds a node in isolation, before the terminology a `C_TERMINOLOGY_CODE` `ac`-code needs is in scope); `C_UNSUPPORTED` is excluded rather than guessed at |
| A-57 | High | `adl_lexer::Lexer::skip_parenthesised` put a side-effecting `self.next()` call inside `debug_assert!`, whose argument is not evaluated at all in a release build — every ADL 2/1.4 archetype header with a `meta_data` clause failed to parse in any release-profile build, silently, since the header readers were first added | **fixed** — the token consumed unconditionally into a binding, `debug_assert!` checking only the value; caught by `cargo bench --benches -- --test` (a release-profile run), invisible to `cargo test` (always debug profile) and to CI's own `test` job for the same reason |
| A-58 | Low | `walk_complex` visited a `C_ATTRIBUTE_TUPLE` and reported it `Unchecked` unconditionally — `A-50`'s own residual — never resolving the instance's actual values and comparing them against a row, so a co-varying `{units, magnitude}`/`{value, symbol}` constraint was never actually enforced no matter what the data said | **fixed** — `walk_attribute_tuple` resolves each co-varying attribute to its one instance value, evaluates every row's every column by delegating to `walk_primitive` itself, and combines the three-valued result (`Conforms`/`Violates`/`Unchecked`) across a row by AND and across the tuple by OR; a column that cannot be resolved to exactly one value, or a `tuples` list with no rows at all, stays `Unchecked` rather than being guessed at |
| A-59 | Low | `ArchetypeSlot` had no `is_closed` field — AOM2's `ARCHETYPE_SLOT.is_closed` and its `any_allowed()` function could not be represented at all, so an archetype that closes a slot to further filling could not say so under any representation | **fixed** — `is_closed`/`closed()`/`is_closed()`/`any_allowed()` added, defaulting `false` per AOM2's own stated default; residual (`crate::path::Node` did not expose `ARCHETYPED.archetype_id`, so nothing could be checked) closed by **A-60** |
| A-60 | Medium | `am::validate::walk_object`'s `CObject::Slot` arm reported every `ARCHETYPE_SLOT` `Unchecked` unconditionally, including a slot closed with `is_closed()` (`A-59`) that the instance filled anyway — a defect this crate could state (`A-59` gave it somewhere to put `is_closed`) but never actually catch, because `crate::path::Node` had no way to tell whether a position was filled by another archetype at all | **fixed** — `Node::archetype_details()` added, exposing `ARCHETYPED` at an archetype root; `walk_object`'s slot handling now reports a real violation when a closed slot was filled regardless, needs no further check when an open, unrestricted slot was filled or any slot was correctly left open, and stays `Unchecked` only for the one case this crate genuinely cannot resolve — a restricted open slot's filler, since `includes`/`excludes` assertions are not parsed (`K15.10`) |
| A-61 | Low | `TermDefinition` had no `other_items` field — AOM2's `ARCHETYPE_TERM.other_items`, a hash of extra keyed items "e.g. provenance", could not be represented at all, the same silent-loss shape `A-46`/`A-48`/`A-50`/`A-52`/`A-59` each found in a different class | **fixed** — `other_items`/`with_other_item()`/`other_items()` added, defaulting to an empty map and `#[serde(default)]` on the wire; carried, not interpreted, the same position this crate already takes on `ArchetypeTerminology`'s own external bindings — no fixed list of recognised keys exists to check against |
| A-62 | Medium | `am::cadl` (`A-40`'s own "smallest real slice") refused `use_archetype`, `use_node`, and `allow_archetype` outright, though `C_ARCHETYPE_ROOT`, `C_COMPLEX_OBJECT_PROXY`, and `ArchetypeSlot` all already existed as types (`A-50`, `A-53`) — the blanket refusal overstated what stood in the way: only `allow_archetype`'s own `matches { include ... }` form genuinely needs the `K15.10` assertion grammar this parser does not lex | **fixed** — `use_archetype`/`use_node` fully implemented (`archetype_ref` reconstructed by slicing the source between token boundaries, `ADL_PATH` read as raw text to the next whitespace — two new `Lexer` primitives, since neither lexes atomically as a `Word`); `allow_archetype` implemented for its unrestricted form only, with `closed` and `matches {...}` each refused by name for a distinct, real reason (the former's own grammar carries no occurrences to build `ArchetypeSlot` from; the latter genuinely needs `K15.10`) |
| A-63 | Low | **BREAKING.** `CPrimitive::String::pattern: Option<String>` had no counterpart in AOM2's actual single-`List<String>` `constraint` — the same shape `A-51`'s second pass fixed for `TerminologyCode::code_list`, found while researching `A-62`'s own `CONTAINED_REGEXP` boundary | **fixed** — `pattern` removed; a regex is now a `/…/`- or `^…^`-delimited element of `list` itself, matching `C_STRING`'s real AOM2 shape; `is_c_string_pattern` is the one place that recognises the delimiter convention, called from both `am::validate::walk_primitive` and `am::archetype::assumed_value_conforms` (`lib:A-33`) |
| A-64 | Low | `am::cadl` could not parse a primitive constraint's own assumed value — `'; ' <value>`, a shape every primitive kind's grammar production states (`cadl2_primitives.g4`), and `[ac3; at5]` for `Terminology_code` specifically — though `CPrimitiveObject::with_assumed_value` (`A-48`) has existed to receive one since before this parser did | **fixed** — a shared assumed-value reader per kind (five direct, four more through the existing `temporal_primitive!` macro) plus a dedicated `[ac3; at5]` reader refusing the grammar's own stated case (an assumed at-code after a bare at-code), all wired into both call sites `parse_inline_primitive` has |
| A-65 | Medium | No ISO8601 date, time, date-time, or duration literal can be lexed by `am::cadl` at all — found writing `A-64`'s own tests, not by a fuzzer or a report — because `cadl_lexer::Lexer`'s word-scanner treats `-`/`:` as `Symbol`s (needed for archetype identifiers elsewhere), splitting every such literal into several tokens before `expect_temporal`'s `expect_word` ever sees one | **fixed** — `Lexer::read_iso8601`, a dedicated scan reached only from `expect_temporal` (where a temporal literal is grammatically expected, so there is no ambiguity with a plain `INTEGER`/`REAL` for it to resolve), reads a maximal run of ISO8601-shaped characters and hands it to `T::from_str`, the same validation-not-lexing split `expect_word`-based parsing already used; a `.` is only consumed when followed by a digit, so a `..` range separator is never swallowed |
| A-66 | Medium | `am::cadl` refused every `ARCHETYPE_SLOT` `matches { include ... exclude ... }` block outright, and every `C_STRING` regex, though only the full BEOM `boolean_expr` grammar genuinely needs work this parser has not done — `constraint_expr` (`bound_path SYM_MATCHES CONTAINED_REGEXP`) is the one assertion shape every real `ARCHETYPE_SLOT` assertion this repository has found actually uses, and `CONTAINED_REGEXP` is the same lexical token `C_STRING`'s own regex form needs (`A-63`) | **fixed** — `Lexer::try_read_contained_regexp` reads a `CONTAINED_REGEXP`'s delimited body (raw-scanned, since it may contain almost any character); `parse_slot_assertion` implements exactly `bound_path SYM_MATCHES CONTAINED_REGEXP` for `include`/`exclude`, refusing anything richer by name; `c_attribute`'s own `SYM_MATCHES CONTAINED_REGEXP` shorthand builds an unwrapped `C_STRING` whose `list` holds the pattern (`A-63`'s single-list shape); `closed` and a richer assertion remain the two real refusals left in `am::cadl`'s own `ARCHETYPE_SLOT` support |
| A-67 | Medium | `am::cadl` refused `C_ATTRIBUTE_TUPLE` (`[units, magnitude] matches {...}`) outright, though `crate::am::CAttributeTuple`/`CPrimitiveTuple` have existed since `A-50` and `am::validate` has evaluated them since `A-58` — nothing in the parser could ever produce one to evaluate | **fixed** — `c_attribute_def` dispatches to a leading `[` (nothing in `c_attribute` starts with one); `c_attribute_tuple`/`c_primitive_tuple`/`c_primitive_tuple_item` build the type directly, the latter sharing `A-66`'s own `CONTAINED_REGEXP` handling and a new `unwrapped_primitive` helper with `c_objects`'/`c_attribute`'s own unwrapped-primitive shorthands (`lib:A-33`); a tuple row's own items are always unwrapped, with no room in the grammar for a wrapping `rm_type_id`, so a row using an interval (AOM2's own canonical `{units, magnitude}` example among them) still hits the pre-existing, separate unwrapped-interval ambiguity — a discrete-valued row parses cleanly |
| A-68 | Low | `CPrimitiveObject` had no `is_enumerated_type_constraint` field — AOM2's own `C_PRIMITIVE_OBJECT.is_enumerated_type_constraint`, "True if this object represents a constraint on an enumerated type from the reference model" — could not be represented at all, the same silent-loss shape `A-46`/`A-59`/`A-61` each found in a different class, noticed in passing while re-reading `C_PRIMITIVE_OBJECT`'s own class definition for `A-63` | **fixed** — `is_enumerated_type_constraint`/`with_is_enumerated_type_constraint()`/`is_enumerated_type_constraint()` added, `None` by default (AOM2's own `Void`, not `false`) and `#[serde(default)]` on the wire; carried, not derived — this crate has no Reference Model enumeration table to check it against |
| A-69 | Low | **BREAKING.** `Archetype.archetype_id` was `base::ArchetypeId`, but AOM2 states `ARCHETYPE.archetype_id: ARCHETYPE_HRID` — the richer, authoring-time identifier `A-49` built `ArchetypeHrid` for, never propagated to the one field it was actually for; `ArchetypeId::from_str` rejects a namespace prefix and a prerelease suffix `ARCHETYPE_HRID`'s own grammar allows (`A-49`), so a real archetype using either could not be held by `Archetype::new` at all | **fixed** — `archetype_id`/`Archetype::new`/`Archetype::archetype_id()`/`ArchetypeViolation.archetype_id` all retyped to `ArchetypeHrid`; `ArchetypeHrid::specialisations()` added (the same `-`-splitting rule applied to `concept_id`) so `specialisation_depth()` needed no logic change; the one place an `ArchetypeHrid` and an `ArchetypeId` now meet — verifying a repository answered the identifier a `C_ARCHETYPE_ROOT` asked for (`K15.26`) — compares by text, both types sharing one textual convention for exactly this reason; `parent_archetype_id`, `ArchetypeRepository::resolve`, and `CArchetypeRoot.archetype_ref` are unchanged, since those are reference/lookup forms, correctly `ArchetypeId`-shaped already (`A-52`'s own residual already confirmed `parent_archetype_id`) |
| A-70 | Medium | `am::cadl` accepted the lexer's fallback one-character "word" `/` as an attribute name, so an attribute in differential form — `/data/events cardinality matches {2..8; ordered}`, `c_attribute`'s `ADL_PATH` alternative, the way every specialised ADL 2 archetype states what it redefines — mis-parsed into several attributes and was refused later as a `VOKU` duplicate with the name `""`: a valid archetype refused, and refused naming the wrong thing (`K15.6`). Found by the first external-corpus run (`openehr/spec/corpus.md`), not by reading; `C_ATTRIBUTE.differential_path` itself had no counterpart in `CAttribute` | **fixed** — `CAttribute.differential_path`/`with_differential_path()`/`differential_path()` added (`#[serde(default)]`, absent on the wire when `None`); `Lexer::peek_raw_path` lets `c_attribute_def` tell an `ADL_PATH` (contains `/`) from a bare name before reading either; the path is split at its last `/` into parent and attribute; a name that is not an `IDENTIFIER` is refused by name; `VOKU` keyed on (parent, name); `am::validate` reports a differential attribute *unchecked* naming its parent path, since resolving it is flattening (`K15.11`) — never read under the wrong object |
| A-71 | Medium | **BREAKING.** AOM2's `C_OBJECT.occurrences` is `0..1` — "only set if it overrides the parent archetype … or else the occurrences inferred from the underlying reference model existence and/or cardinality of the containing attribute" — but `CComplexObject`, `CPrimitiveObject`, `ArchetypeSlot`, and `CArchetypeRoot` each required a `MultiplicityInterval`, so the model could not represent an unstated `occurrences` at all (`K15.1`, `K15.3`) and `am::cadl` refused every non-root node that omitted one. The first external corpus run (`corpus.md`) measured that refusal at 1,197 of 1,739 refusals over 1,972 real files: two thirds of everything the parser turned away, on the construct most published archetype nodes use | **fixed** — `occurrences: Option<MultiplicityInterval>` on all four types (constructors take `Option`; `#[serde(default, skip_serializing_if)]`, absent on the wire when unstated); `CObject::effective_occurrences(owner)` implements AOM2's rule (lower `0`; upper the owner's cardinality upper bound, else `1` for an attribute built single-valued), `None` only for a proxy deferring to its target; `MultiplicityInterval::from_zero_to`; the parser carries an omitted one as `None` (the root still defaults to exactly one); `am::validate` checks the effective value — `K15.32` states the rule and the one assumption. **Residual:** the single-or-container decision is still syntactic (`cadl`'s own module documentation), so a real `items matches {` with no cardinality clause is built single-valued and its unstated children infer `0..1`, not `0..*` |
| A-72 | Medium | `A-67` refused every unwrapped interval (a bare `0..100` between bars under an attribute, and every `C_ATTRIBUTE_TUPLE` row with a range) on the stated ground that `C_INTEGER` and `C_REAL` "cannot be told apart without a wrapping `rm_type_id`". The ground is false: `odin_values.g4` builds `integer_interval_value` from `INTEGER` tokens and `real_interval_value` from `REAL` tokens (`base_lexer.g4`: `DIGIT+` vs `DIGIT+ '.' DIGIT+`), so the kind is lexical, the same distinction the parser already applied to an unwrapped single value. Corpus run 2 measured the refusal at 184 files, the largest left, 120 of them CKM/NEHTA clinical archetypes | **fixed** — `Lexer::peek_interval_bound` looks past the opening bar and any relop/sign symbols to the first bound's token without consuming; `parse_inline_primitive` dispatches `Integer` to `C_INTEGER`, `Real` to `C_REAL`; a bound beginning like an ISO 8601 literal is refused by name as an unwrapped temporal interval, and a bound mixing the kinds (`0..100.0`) is refused as the grammar refuses it. The tuple fixture that had asserted `A-67`'s refusal now asserts the parse |
| A-73 | Low | `am::cadl` refused `allow_archetype … closed` by name (`A-62`) because the grammar's `SYM_CLOSED` alternative carries no `c_occurrences` and `ArchetypeSlot` could hold only a stated interval — a correct refusal that `A-71` made unnecessary the moment `occurrences` became `Option` on every `C_OBJECT`, and that nobody re-examined: 13 corpus files | **fixed** — `closed` builds `ArchetypeSlot::new(…, None).closed()`, its effective occurrences inferred from the owning attribute like any other node's; `am::validate` already enforced `is_closed` (`A-60`), so a closed slot read from ADL is now checked, not carried |
| A-74 | Low | The relop interval spelling — one bound with `>`, `>=`, `<`, or `<=` between bars, `odin_values.g4`'s second `*_interval_value` alternative and the way 134 corpus files write a non-negative magnitude — was a stated limitation of `am::cadl`, but was not refused by name: the range reader consumed the `>` as its own optional open lower bound and then failed on the `=` as "expected a real number, found `=`", a symptom rather than the construct (`K15.6`). Visible only once `A-72` let unwrapped intervals reach the reader: 106 files in run 3 | **fixed** — one `parse_numeric_interval` reads both spellings for the integer and real kinds, deciding by what follows the first bound; a relop followed by `..` and the third, `+/-` spelling (no corpus file uses it) are refused by name |
| A-75 | Medium | `am::cadl` could not read a temporal `*_CONSTRAINT_PATTERN` (`yyyy-mm-??`, `??:??:??`, `yyyy-mm-ddThh:mm:ss`, a `PnYnMnD` letter pattern) for any of the four temporal kinds — carried as `CPrimitive::Date::pattern` and its siblings since an earlier session's modelling pass, but nothing built one — and could not read any of the four kinds *unwrapped* at all, though `c_inline_primitive_object` gives the shorthand no narrower a set than the wrapped form has (`cadl2_primitives.g4`); a bare `PT0S` under an attribute mis-tokenized as an RM type name and was refused as "expected `[`, found `}`" (corpus run 1, candidate 5) | **fixed** — `Lexer::peek_iso8601` (non-consuming) lets both the pattern check and the unwrapped dispatch look at the raw run before committing; four pattern validators (`is_date_pattern` and three siblings) check the grammar's own field shapes directly rather than through a regex engine (`plan.md`'s own reason none is a dependency); `classify_temporal` decides which of the four kinds an unwrapped run is **structurally** — `-`/`:` presence, `P`/`-P` prefix — before consulting that kind's own value or pattern check, found necessary by this finding's own test: trying all four kinds' `from_str` in a fixed order first misclassified a bare `C_DATE` value as `C_DATE_TIME`, since `DateTime::from_str` accepts a date with no time part |
| A-76 | Medium | `primitive_kind` matched a wrapped `rm_type_id` against the nine primitive-kind names case-insensitively, so a genuine RM class spelled in capitals the same as a primitive kind — `DATE`, ISO 13606's own type — was wrongly read as `openehr::am::CPrimitive::Date`. Recorded as corpus run 1's second candidate, not reproduced there; found reproduced for real while pursuing `A-75`: `Reference/ISO_13606/Spanish_MOH/ADL_14/CEN-EN13606-CLUSTER.Muestra.v1.adls` wraps `DATE[id3]` around a `C_COMPLEX_OBJECT` with its own attribute (`date`), and the attempt to read that attribute's first word as the primitive's own value failed as "`d` is not a valid `ISO8601_DATE`" — a refusal this crate caused, not a limitation of it | **fixed** — matched exactly; no file anywhere in the corpus wraps a genuine primitive constraint in *any* casing of the nine names (every real archetype uses the unwrapped shorthand this crate already reads), so exact matching costs nothing measured |
| A-77 | Low | A negative unwrapped `integer_value`/`real_value` (`{-3}`, a `C_ATTRIBUTE_TUPLE` row item; also a plain `attr matches {-3}`) was refused as "expected a primitive value, found `-`": the leading `-` tokenizes as `Symbol('-')` on its own, and neither `starts_inline_primitive` nor `parse_inline_primitive`'s dispatch had a case for it — found in `DV_ORDINAL`'s own canonical `[value, symbol]` tuple, `openEHR-EHR-CLUSTER.symptom.v1` (both the CKM and NEHTA copies), corpus run 5's own new candidate | **fixed** — `Lexer::peek_after_sign`, a two-token lookahead past a leading `+`/`-` to the token the ordinary tokenizer would read next, without consuming either; both call sites use it, and a negative *duration* (`-PT1H`) is unaffected, already reached through the temporal check ahead of it |
| A-78 | Medium | `Time`/`DateTime`/`Duration::from_str` accepted only `.` as a fractional-second decimal sign, though `openEHR/adl-antlr`'s own `fragment SECOND_DEC_SEP : '.' \| ',' ;` (`base_lexer.g4`) states both, and ISO 8601 itself permits either — found running `EHRbase`'s own reference canonical-JSON test corpus (`tests/json_corpus.rs`, the JSON half of `tasks.md`'s external-corpus item): 21 of 57 real fixtures write `,` and none of them parsed | **fixed** (`D3.10b`) — the fractional-second split in `Time::from_str` and the decimal-sign check in `Duration::from_str`'s scanner both accept either character; the exact input text, separator included, is still what `Display` prints either way (`D3.10`), since neither type ever reconstructs its `Display` form from the parsed digits |
| A-79 | Medium | `TEMPLATE_ID` refused any value containing whitespace (`I2.16`), though openEHR gives its lexical form as "to be determined" and the requirement's own reasoning already warned that "inventing a stricter grammar would reject valid identifiers from conformant tools" — found by exactly that: `EHRbase`'s own corpus names a real template `Virologischer Befund`, refused by every version of this crate before this fix, in 8 of 57 fixtures | **fixed** — the whitespace check is removed; only emptiness is refused, the one floor `I2.16`'s reasoning actually supports. `I2.16`'s text corrected in place, id unchanged (`C0.5`) |
| A-81 | Medium | `DV_CODED_TEXT.check_openehr_rubric` compared `value` against an **English-only** rubric table with no enclosing language, so valid Spanish `"evento"` for openEHR code `433` was reported as a violation | **fixed** — validation uses the coded text's language or its enclosing `COMPOSITION.language`; only `ISO_639-1::en` reaches the English table, every other declared language is unchecked; direct tests and live SQLite/PostgreSQL commits cover Spanish, unknown, and English-negative cases |
| A-82 | Low | `am::cadl` refused two real constructs *correctly* but *unhelpfully* — an ADL 1.5-form `use_archetype` with no id code named the archetype's own first word (`` `CIMI` is not a valid id-, at-, or ac-code ``), and ADL 1.4's `matches {*}` wildcard named the token, not the construct (`` expected an attribute name, found `*` ``, 38 files) — both stated as open since corpus run 1's own candidate 3, neither reproduced against the real grammars this parser targets (`openEHR/openEHR-antlr4`'s `Cadl2Parser.g4`/`Cadl14Parser.g4`) until this pass | **fixed** — message only, nothing reparsed; `expect_use_archetype_node_id` clones the lexer to look ahead for the comma ADL 2's grammar requires before choosing which message applies, so a genuinely malformed id code (a comma *does* follow) keeps the original message; `c_complex_object` and its own duplicated tail (`A-40`'s residual) both name the `*` wildcard specifically, confirmed against `Cadl14Parser.g4`'s `cComplexObjectDef` production (one or more `cAttribute`, or a bare `'*'`) having no ADL 2 counterpart at all |
| A-83 | Medium | `DateTime::semantic_cmp` ordered local calendar dates before applying their UTC offsets, and `Time::semantic_cmp` truncated chronology after three fractional digits. Equal instants across midnight could compare unequal, while distinct sub-millisecond instants could compare equal (`D3.18`). | **fixed** — compare the offset-adjusted calendar minute, second, and every significant fractional digit. |
| A-84 | Medium | `Real::from_f64` accepted `NaN` and infinities, whose authoritative text is not a JSON number; converting that `Real` into `serde_json::Number` silently substituted `0` after both parses failed (`base/real.rs:148-155`). Reference Model constructors rejected such a `Real` before it reached a document, but the public primitive conversion itself turned an invalid value into a plausible clinical number. Found by the production-only coverage pass: the fallback was the file's only uncovered function. | **fixed** — `D3.18g` chooses construction-time refusal: `from_f64` and `TryFrom<f64>` return a PHI-safe error for all three non-finite classes, infallible `From<f64>` is removed, and serialization reconstructs only from authoritative number text with no substitute. A syntactically valid out-of-range JSON number still round-trips by that text. |
| A-85 | Medium | `am::cadl`'s ISO-8601 scanner included every comma in a temporal token, so the comma separating two `C_DATE` values was handed to `Date::from_str` as part of the first value and every temporal primitive list was effectively unreadable. Removing comma wholesale would instead reject the ISO-8601 comma decimal sign required by `D3.10b`. Found by the production-only external `parse_definition` coverage suite. | **fixed** (`K15.33`) — the scanner consumes a comma only when the surrounding text makes it a fractional-second decimal sign; otherwise it remains the cADL list token. Tests cover no-whitespace lists and comma-decimal time, date-time, and duration values. |
| A-86 | High | `DvOrdered::is_abnormal` compares a quantity's magnitude as if it were exact: `magnitude_status` (`<`, `>`, `~`…) is ignored, so against a 3–5 mg/L range `< 4 mg/L` and `> 4 mg/L` both answer "inside" (`Some(false)`), and `< 6 mg/L` answers "outside" although the value could be 4. The validator's flag-agreement check (`D3.24b`) uses the same answer. Found by an external clinical-safety audit; reproduced. | **fixed** (2026-11-26): `D3.14b`, `DvOrdered::range_position`, `RangePosition`/`Indeterminate`; `is_abnormal` is now "not established inside" |
| A-87 | Low | The damaged-row tests found that both `{}` and `[]` in a stored committer decoded as the patient (`db:D-28`). The reader inferred `PARTY_SELF` from the absence of identifying fields, including when serde supplied them from an empty sequence. | **open** for library input — an empty object still denotes `PARTY_SELF` under `M5.12`. The library refuses arrays, and the service requires an explicit party class on stored committers (`db:PR12.25`). |
| A-88 | Medium | The AQL depth limit counted parentheses and tree levels in one budget, so the rendering of an accepted query could be refused (`Q12.15`). Found by the `aql` fuzz target in CI run 47121241361, 2026-12-03. The counter also reset per chain, so it did not bound tree height. | **fixed** 2026-12-03 (`Q12.15c`) |
| A-89 | Medium | `VersionedObject::version_at_time` answered in commit order, so with a backdated version it disagreed with the stores (`db:H5.13`). An external audit, reproduced 2026-12-04. The stores in turn could not order a branch against its trunk version at one instant. | **fixed** 2026-12-04 (`V8.6`), released in 0.13.0 |
| A-90 | High | `display_value` dropped `magnitude_status` and recorded precision. External audit, 2026-11-30. | **fixed** 2026-11-30 (`D3.14b`, `D3.18e`) |
| A-91 | Medium | Redaction left feeder audit, instruction narrative and timing readable. External audit, 2026-11-30. | **fixed** 2026-11-30 (`X11.20`–`X11.25`) |
| A-92 | High | A foreign access policy silently became an empty reference policy. External audit, 2026-11-30. | **fixed** 2026-11-30 (`X11.3`, `X11.3a`) |
| A-93 | High | A keyed chain with an untagged, rewritten suffix verified. External audit, 2026-11-30. | **fixed** 2026-11-30 (`X11.13`) |
| A-94 | High | The AQL parser recursed without bound on untrusted input. External audit, 2026-11-30. | **fixed** 2026-11-30 (`Q12.15`) |
| A-95 | Medium | The base64 decoder silently truncated corrupt payloads. External audit, 2026-11-30. | **fixed** 2026-11-30 (`D3.29`) |
| A-96 | Low | Integrity checking assumed SHA-256 when no algorithm was recorded. External audit, 2026-11-30. | **fixed** 2026-11-30 (`D3.26`) |
| A-97 | Low | The AQL alias check named an unbound alias of any length, where `X11.7a` asks for truncation. Found 2026-12-06, with `db:D-50`. | **fixed** 2026-12-06 (`X11.7a`), released in 0.13.1; `aql::tests::an_unbound_alias_is_named_truncated` |
| A-98 | High | `am::cadl::parse_definition` recursed once per nested object with no bound, so archetype text could overflow the stack and abort the process (`db:T11.9`). A release build on a 2 MiB thread aborted at 2,000 levels, about 86 KB; published through 0.13.0. Found 2026-12-07 reading for a fuzz target. | **fixed** 2026-12-07 (`K15.34`), released in 0.13.1: more than 64 blocks is refused; `cadl_contract::nesting_is_accepted_to_the_bound_and_refused_beyond_it` |
| A-99 | Medium | The cADL lexer sliced two bytes into a timezone's minutes, so a multi-byte character there panicked `parse_definition`. Found 2026-12-07 by the new `adl` fuzz target. | **fixed** 2026-12-07, released in 0.13.1; `cadl_contract::a_multi_byte_character_in_a_timezone_is_refused_not_a_panic` |
| A-100 | Medium | An object naming a member twice was accepted, keeping the last, by the three hand-written identifier readers, the access-control settings, the Archetype Model's maps, and `openehr-axa`'s `query_parameters`. Published through 0.14.0. Found 2026-12-08. | **fixed** 2026-12-08 (`J9.16`, `db:PR12.26`), released in 0.15.0 |
| A-101 | High | Attributes of the model were read and silently not written back: `magnitude_status` and `accuracy` of `DV_PROPORTION`, `accuracy` of the temporal types and `DV_DURATION`, and `FEEDER_AUDIT_DETAILS.other_details`. | **fixed** 2026-12-08 (`J9.17`, `D3.22a`), released in 0.15.0 |
| A-102 | Medium | `validate()` does not apply the `DV_AMOUNT` accuracy rules, so a document read from JSON may carry a 500% accuracy and pass. | **fixed** 2026-12-08 (`D3.21b`), released in 0.15.0 |
| A-103 | Medium | `CONTRIBUTION.versions` is read as version ids; RM types it `OBJECT_REF`, and a reference is refused. | **fixed** 2026-12-13 (`V8.16a`): the field holds `OBJECT_REF`s, `Contribution::from_version_ids` builds local ones; **breaking**, released in 0.16.0 |
| A-104 | Low | `CITATION`, `VIEW_SECTION`, `ITEM_TAG` and the resource-use classes of RM 1.1.0 are not implemented, and §1 did not say so. | **classified** 2026-12-13: `ITEM_TAG` implemented (`V8.20`), naming openEHR's `Inv_key_valid` and `Inv_value_valid`; the other five declared out of scope in §1 (`S1.22`) |
| A-105 | Medium | `validate()` gave `DV_DATE`, `DV_TIME`, `DV_DATE_TIME` and `DV_DURATION` none of the `DV_ORDERED` checks, so an invented `normal_status` on a date passed. Found 2026-12-08 while fixing `A-102`. | **fixed** 2026-12-08 (`D3.24a`, `D3.24b`), released in 0.15.0 |
| A-106 | Low | `validate()` does not check the accuracy of a date, time or duration held as a typed attribute, such as `EVENT.time`, rather than as a data value. | **fixed** 2026-12-10 (`D3.21c`): nine typed attributes, then both ends of `PARTICIPATION.time`, the feeder audits' times and `FEEDER_AUDIT.original_content`; released in 0.16.0 |
| A-107 | Low | `validate()` did not report a `FEEDER_AUDIT.original_content` that is not a `DV_ENCAPSULATED`; only the builder refused one, so a document read from JSON could carry a `DV_COUNT` there. Found 2026-12-11 while adding the feeder audit's builders. | **fixed** 2026-12-11 (`M5.10a`), released in 0.16.0 |
| A-108 | Medium | `validate()` did not repeat ten rules that data-value constructors enforce, so a document could carry a unitary proportion with denominator 2, a percentage over 50, a non-finite proportion or scale, a `DV_PARSABLE` with no formalism, an empty `DV_IDENTIFIER.id`, an empty `DV_PARAGRAPH`, an empty `formatting`, or an empty `code_string`. A non-empty `DV_TEXT` data value reached no check at all, mappings included. Found 2026-12-11 by listing every constructor invariant `validation.rs` never names. | **fixed** 2026-12-11 (`L10.12`), released in 0.16.0 |
| A-109 | Medium | `validate()` did not repeat seven rules that the constructors of structures enforce: `EHR.Directory_in_folders`, `PARTY.Uid_mandatory` and `Identities_valid`, `CONTACT.Addresses_valid`, `ACTIVITY.Action_archetype_id_valid`, `INSTRUCTION_DETAILS.Activity_path_valid` and `PARTY_IDENTIFIED.Name_valid`. Examined 2026-12-11 from the `A-108` list; `PARTY_IDENTIFIED.Basic_validity` was already reported, under the invariant of the attribute holding the party. | **fixed** 2026-12-11 (`L10.13`), released in 0.16.0 |
| A-110 | Medium | `CONTRIBUTION`, `REVISION_HISTORY` and `REVISION_HISTORY_ITEM` had no `Validate` implementation, so `Versions_valid`, `Audit_change_type_valid`, `Items_valid` and `Audit_valid` were enforced by their constructors only. `CODE_PHRASE.Code_string_valid` was not reported for a code phrase held by a composition, an entry or a text. No caller in this repository reads the three classes from a document; the types derive `Deserialize`, so any other caller can. Left from `A-109`. | **fixed** 2026-12-11 (`L10.14`), released in 0.16.0 |
| A-111 | Low | `CODE_PHRASE.Code_string_valid` was not reported for the `charset` and `language` of a `DV_ENCAPSULATED` or the `media_type` of a `DV_MULTIMEDIA`. Examined 2026-12-11: every `CODE_PHRASE` field in `rm` is now either checked for it or held to a terminology group. | **fixed** 2026-12-11 (`L10.14`), released in 0.16.0 |
| A-112 | Low | `openehr-assets` read a JSON member in a test (`"_type": "DV_PARSABLE", "value"`) as the crate citing `DV_PARSABLE.value`, and four such phantoms stood in `assets/invariant-coverage.md` as names the crate reports that openEHR does not. Found 2026-12-11 when a new test added a fifth. A literal after a colon is now never a class argument. | **fixed** 2026-12-11 |
| A-113 | Low | A party with no name, identifier or reference was reported as `AUDIT_DETAILS.Committer_valid`, `COMPOSITION.Composer_valid`, `ENTRY.Subject_valid`, `ENTRY.Provider_valid` or `PARTICIPATION.Performer_valid`. openEHR declares none of these, and the rule broken is `PARTY_IDENTIFIED.Basic_validity` (`L10.4`, `L10.5a`). The generated register listed all five as undeclared names; nothing failed on it. | **fixed** 2026-12-11: reported as `PARTY_IDENTIFIED.Basic_validity` at the holding attribute's path; released in 0.16.0 |
| A-114 | Low | The rustdoc of `CObject::occurrences` said `None` was impossible for every kind of node but a proxy. Since `A-71` every `C_OBJECT` constructor takes `Option<MultiplicityInterval>`, and the parser leaves an unstated `occurrences` as `None`, so a reader trusting the text would have treated an ordinary unstated node as a proxy. Found 2026-12-12 while writing an example for `effective_occurrences`. | **fixed** 2026-12-12: text corrected; `effective_occurrences` has a compiled example showing an unstated node and its inferred `0..3` |
| A-115 | Low | The rustdoc of `Interval::point` said it fails "never in practice", and those of `Interval::closed` and `Interval::open` said they fail only when `lower > upper`. All three also refuse bounds with no order (`Limits_consistent`), and `Interval::point(f64::NAN)` is `Err`, because `NaN` is ordered against nothing, itself included. Found 2026-12-12 by running the constructors while writing their examples. | **fixed** 2026-12-12: text corrected; each constructor has a compiled example, `point`'s showing the `NaN` refusal |
| A-116 | Medium | Two more of `A-36`'s kind: a `# Panics — Never` resting on a constructor or a parser that the derived `Deserialize` bypasses. `RevisionHistory::most_recent_version` and `most_recent_version_time_committed` panicked on `{"items":[]}` (and the second on a last item with no audits), which `validate()` already reported as `Items_valid`; `ArchetypeHrid::major_version` panicked on a deserialized `"release_version": "x"`. Found 2026-12-12 by reading every `# Panics — Never` in `openehr` and `openehr-store` and running the two whose reason was a constructor or a parser. | **fixed** 2026-12-12 (`L10.1c`): **BREAKING** — both `RevisionHistory` accessors return `Option`; `ArchetypeHrid` deserialization applies the parser's version rule to `release_version` (wire format unchanged); released in 0.16.0 |
| A-117 | Low | `conformance-matrix.md`'s Totals said **347 ids, 347 covered**, written 2026-12-07, when the specification already defined 352; by 2026-12-12 it defined 362, and the status table's newest column said 271 **•** against 288. The third drift of these numbers after `A-26` and `A-41`: CI re-derived each id's coverage on every push and never read the totals the paragraph states. Found 2026-12-12 while adding `L10.1c`. | **fixed** 2026-12-12: totals re-derived (362 ids, 288 **•**, a 2026-12-12 column); the CI matrix step now fails when the bold total or the status table's newest column disagrees with the rows, and was run against the stale text first to see it fail |
| A-118 | Medium | A reference read from a document was held to none of its constructor's rules: an `OBJECT_REF` in namespace `not a namespace!` with an empty `type`, a `PARTY_REF` naming `COMPOSITION`, a `LOCATABLE_REF` with an empty path and an `ACCESS_GROUP_REF` of type `PERSON` all read, and `validate()` reported nothing, since no visit reached any of the thirty-odd attributes holding one. `A-23`'s kind. Found 2026-12-13 by reading a `CONTRIBUTION` while fixing `A-103`. | **fixed** 2026-12-13 (`I2.21a`): each reference type is read through its constructor; a document breaking one of the rules is refused at the reader; released in 0.16.0 |
| A-119 | Low | A `GENERIC_ID` deserialized on its own accepted an empty value and an empty scheme, both of which `GenericId::new` refuses; read inside an `OBJECT_ID` it went through the constructor. No attribute holds a bare `GenericId`, so only a caller reading one directly was exposed. Found 2026-12-13 by listing the `base` types whose derived `Deserialize` bypasses a fallible constructor. | **fixed** 2026-12-13 (`I2.21a`): read through `GenericId::new`; released in 0.16.0 |
| A-120 | Low | CI's `Doc` step ran `cargo doc` with no `RUSTDOCFLAGS` and without `--document-private-items`, so rustdoc's own lints were warnings and a private item's docs were never read. `openehr-axa` carried two defects that passed: a link to `crate::app::App::prepare`, which does not exist (the function is `crate::app::prepare`), and a public doc linking the private `configured_path`. Found 2026-12-13 by running `RUSTDOCFLAGS="-D warnings" cargo doc --document-private-items` in every crate. | **fixed** 2026-12-13: both links corrected; the `Doc` step now sets `RUSTDOCFLAGS: -D warnings` and documents private items, which all ten crates in its matrix pass |
| A-121 | Medium | An interval read from a document met no check: `Interval` reads through an infallible wire conversion, and `validate()` applied `Limits_consistent` nowhere, so a `DV_INTERVAL` of `5..1`, one between a `DV_COUNT` and a `DV_QUANTITY`, a normal range upside down, a reversed `PARTICIPATION.time` and a contact valid from 2025 to 2024 all validated clean. A `DV_INTERVAL` data value and a `DV_STATE` reached the `_` arm of `Validate for DataValue`, so an interval's bounds (a quantity with empty units) and a state's coded value (an empty `code_string`) were never checked. Found 2026-12-13 by listing the variants that `_` arm still caught. | **fixed** 2026-12-13 (`L10.15`): every interval-holding attribute checked for `Limits_consistent` and the included-flag rules; `DV_INTERVAL` bounds and `DV_STATE` values validated as values; released in 0.16.0 |
| A-122 | Low | `validate()` did not report `FEEDER_AUDIT_DETAILS.System_id_valid`: a feeder audit read from JSON with an empty `system_id` in either of its two audit details validated clean, though `FeederAuditDetails::new` refuses one. Found 2026-12-13 by listing every `(class, invariant)` a constructor cites that `validation.rs` never names. | **fixed** 2026-12-13 (`L10.16`); released in 0.16.0 |
| A-123 | Low | One rule, two names: `DvProportion::new` refused a fractional kind with non-whole parts as `DV_PROPORTION.Is_integral_validity`, while `validate()` reported the same rule as `Fraction_validity`, which is openEHR's name for it. `Is_integral_validity` is a different invariant, about the derived `is_integral`. Found 2026-12-13 by the same listing. | **fixed** 2026-12-13 (`L10.4`): the constructor cites `Fraction_validity`; `Is_integral_validity` is dispositioned as cannot-fail, `is_integral()` being computed from the parts; released in 0.16.0 |
| A-124 | Low | README Rust fragments were compiled nowhere but `openehr`, and there nothing compared them: `openehr/tests/readme.rs` said a change made to only one copy "fails here", while a comment in the first fragment had already been rewrapped differently in the two. The fragments of `openehr-store`, `openehr-sqlite` and the five dialect crates had no compiled copy at all. Found 2026-12-13 by looking for an `include_str!` of any README. | **fixed** 2026-12-13 (`T13.8a`): `check-docs.py` requires each crate README fragment to appear, whitespace aside, in its crate's tests; copies added for the seven crates; the `openehr-sqlite` one runs against a real database, the `openehr-store` one is compiled only, needing a `Store`. The root `README.md`'s eleven fragments followed the same day, compiled and run by `openehr-sqlite/tests/root_readme.rs`; doing so found one that could not compile (`return Err(/* … */)`) and one importing `Pathable` it never used, and the README's fragments now take rustfmt's form |
| A-125 | Low | Four documents said `install()`, or the DDL a MySQL and a MariaDB server executed, makes "five tables"; it makes six, the schema-version table having been the sixth since 2026-08-02. `INSTALL.md`, both those READMEs and `openehr-sqlite`'s first tutorial carried it; `verify-schema.sh` counts no tables, so nothing contradicted them. (`M3.21`'s "five tables of openEHR data" was right all along: the sixth is not openEHR data.) Found 2026-12-13 while checking `INSTALL.md`'s one Rust fragment. | **fixed** 2026-12-13: all four say six tables and seven indexes; `check-docs.py` derives both counts from `openehr_store::TABLES` and the `Index` literals; `INSTALL.md`'s fragment joins the compiled ones (`T13.8a`), with a test counting what `install()` creates, twice |
| A-126 | Low | `openehr-axa`'s README opened its evidence with "54 tests" for `tests/http.rs`, which held 98: the number had not moved since the crate was renamed on 2026-11-24, while the file nearly doubled. Found 2026-12-13 by grepping the documentation for counts nothing derives. | **fixed** 2026-12-13: the README states the file's own count, and `check-docs.py` derives it from the file's test attributes |
| A-127 | Medium | `FOLDER` had no `Validate` implementation: a folder read from JSON could carry an empty `archetype_node_id`, an `ELEMENT` with neither value nor null flavour in its `details`, and broken subfolders to any depth, and nothing reported any of it, nor could a caller ask. `A-110`'s kind, for the one versioned class left. Found 2026-12-13 by comparing the classes with a `Validate` implementation against those openEHR versions. | **fixed** 2026-12-13 (`L10.17`): `Validate for Folder` applies the `LOCATABLE` checks, validates `details`, and recurses into subfolders; released in 0.16.0 |
| A-128 | Medium | `validate()` on a `PARTY` checked the party's own rules and reached none of its parts: an `ELEMENT` with neither value nor null flavour in a person's `details`, an identity's `details`, an address, a relationship's `details` or a role's capability `credentials` passed, and so did an address with an empty `archetype_node_id`. A demographic record's content lives almost entirely in those structures. Found 2026-12-13 by probing the party a `FOLDER` fix (`A-127`) had just compared against. | **fixed** 2026-12-13 (`L10.18`): every identity, contact, address, relationship and capability is checked as a `LOCATABLE` and its structure validated; released in 0.16.0 |
| A-129 | Medium | Three parts of the instruction workflow met no check: an `ACTIVITY`'s own `LOCATABLE` rules (an empty name and node id passed), an `ISM_TRANSITION`'s `careflow_step` and `reason` (an empty code and an empty reason passed), and `INSTRUCTION_DETAILS.wf_details`, an `ITEM_STRUCTURE` that was read and written back but had no accessor, so neither a caller nor `validate()` could reach it. Found 2026-12-13 by listing every `ITEM_STRUCTURE`-typed attribute and the accessors `validation.rs` calls. | **fixed** 2026-12-13 (`L10.19`): all three checked; `InstructionDetails::wf_details` and `with_wf_details` added; released in 0.16.0 |
| A-130 | Low | Four `DV_TEXT`-typed attributes could be empty and pass `validate()`: a `LINK`'s `meaning` and `type`, a `REFERENCE_RANGE`'s `meaning`, and an `ACTOR`'s `languages`. Nothing read any of them; each breaks `DV_TEXT.Valid_value`. Found 2026-12-13 by listing every `Text`-typed attribute against the accessors `validation.rs` calls. | **fixed** 2026-12-13 (`L10.20`): `check_text_value` applies the text checks and the empty-value rule to all four; released in 0.16.0 |
| A-131 | Medium | Values held outside `ELEMENT.value` met no check: an `ACTIVITY`'s `timing` and an `INSTRUCTION`'s `wf_definition` could be `DV_PARSABLE`s with no value or formalism (and `wf_definition` had no accessor at all); a `DV_MULTIMEDIA`'s own `uri` could be `nocolon` and its `thumbnail` have size -5; an `ATTESTATION`'s `attested_view` was never visited; a feeder audit's item ids could be empty. Found 2026-12-13 by listing every value-typed attribute against the accessors `validation.rs` calls. | **fixed** 2026-12-13 (`L10.21`): each checked as the value it is, through `check_parsable` and `check_multimedia`; `Instruction::wf_definition` and `with_wf_definition` added; released in 0.16.0 |
| A-132 | Medium | A `VERSION`'s attestations were never validated: `check_attestation` existed, public, with a comment saying a caller validating a version "calls it directly", and no caller did, `Validate for Version` included, so an attestation with an empty `system_id` passed. And `A-106`'s typed-attribute rule, which names durations, reached none: `INTERVAL_EVENT.width` and `HISTORY.period` and `duration` could claim a 500% accuracy. Both found 2026-12-13 by the accessor sweep behind `A-127`–`A-131`, which is also the defect in kind: six findings in a day of a checkable value nothing read, each found by hand. | **fixed** 2026-12-13 (`L10.22`): `Validate for Version` checks each attestation; `check_typed_duration` serves the three durations; `tests/validation_reach.rs` fails the build when a public accessor returning a checkable value is read by nothing in `validation.rs` and is not allowlisted with a reason, and was seen to fail with the `duration` check removed; released in 0.16.0 |
| A-133 | High | The navigation table did not reach the instruction workflow: `ACTION.ism_transition`, `ACTION.instruction_details` and `INSTRUCTION.expiry_time` resolved to nothing, an instruction's `activities` led straight to each activity's `description` so `activities[at0001]/description[…]` matched nothing, and `protocol` was reachable on an `OBSERVATION` only. A path naming any of them is no match (`Q12.6`), so an AQL query filtering medication orders by state returned no rows, read as "no such record": `A-37`'s outcome by another route. `Q12.7` required the composition tree be covered. Found 2026-12-13 by checking which attributes `path.rs` names. | **fixed** 2026-12-13 (`Q12.7c`): `Node::Activity`, `Node::IsmTransition` and `Node::InstructionDetails` added; every arm has a row in `every_navigable_attribute_of_a_structural_node_reaches_its_value`, and `tests/workflow_paths.rs` resolves the paths templates write; **behaviour change**: `activities` now yields the `ACTIVITY` and not its description; released in 0.16.0 |
| A-134 | Medium | `EVALUATION`, `INSTRUCTION` and `ACTION` each held care-entry attributes (`protocol`, `guideline_id`) that were read and written back and reachable by no accessor, so no caller could read them and `validate()` checked a protocol on an `OBSERVATION` only. `tests/validation_reach.rs` did not see it: the `protocol` accessor exists, on `CareEntryAttrs`, and is read — the guard matches by name. Found 2026-12-13 with `A-133`. | **fixed** 2026-12-13 (`L10.23`): `care_entry` and `with_care_entry` on all three, `Entry::care_entry`, and every care entry's protocol validated; released in 0.16.0 |
| A-135 | Medium | A feeder audit's `location`, `subject` and `provider` had no accessors or builders, and `ENTRY.workflow_id` no accessor: read and written back, reachable by no caller. `validate()` checked none of the three parties, nor a feeder audit's `other_details`, whose accessor exists but whose name `validation.rs` reads for `EHR_STATUS`, so `A-132`'s name-matching guard counted it as covered. Third case in a day (after `A-129` and `A-134`) of a checkable field with no accessor at all, which that guard cannot see. Found 2026-12-13 by listing every such field without an accessor of its name. | **fixed** 2026-12-13 (`L10.24`): accessors and builders added; the three parties and `other_details` validated, `PARTY_IDENTIFIED` rules shared through `check_party_identified`; `every_checkable_field_has_an_accessor` fails on a checkable field with no accessor of its name unless listed with how it is reached, and was seen to fail with one renamed; released in 0.16.0 |
| A-136 | High | A coded text's `defining_code` and a value's `normal_status` resolved to the code string itself, a leaf with no attributes, so `…/defining_code/code_string` and `…/defining_code/terminology_id/value`, the spelling openEHR's examples and every other implementation's queries use, matched nothing. An AQL `WHERE …/value/defining_code/code_string = 'at0005'` returned no rows, read as "no such record". `Q12.7` named `defining_code` as the leaf, so the departure was chosen, and nowhere recorded as one. Found 2026-12-13 while extending navigation for `A-133`. | **fixed** 2026-12-13 (`Q12.7d`): `Node::CodePhrase` and `Node::TerminologyId`; `TerminologyId::value` lends the whole identifier; the store's executor and archetype validation read a code phrase that ends a path as its code string, so a query written the old way still works. Residual `ELEMENT.null_flavour` fixed as `A-138`; released in 0.16.0 |
| A-137 | High | A composition's `context`, `composer`, `language` and `territory`, and an entry's `subject`, `provider`, `language` and `encoding`, were not navigable at all, and a typed date-time (`time`, `origin`, `expiry_time`) resolved to its text rather than to a `DV_DATE_TIME`. So `c/context/start_time/value`, the commonest time filter in AQL, and `c/composer/name` matched nothing, and `…/time/value` matched nothing either; a query on them returned no rows. Found 2026-12-13 while fixing `A-136`. | **fixed** 2026-12-13 (`Q12.7e`): `Node::EventContext`, `Node::PartyProxy`, `Node::DateTime`; the store's executor and archetype validation read a date-time that ends a path as its text, so `…/time` still works. Released in 0.16.0 |
| A-138 | Medium | An `ELEMENT`'s `null_flavour` resolved to its code string rather than to the `DV_CODED_TEXT` openEHR defines, so `…/null_flavour/defining_code/code_string` matched nothing; `null_reason` was not navigable at all. The residual `A-136` recorded. | **fixed** 2026-12-13 (`Q12.7f`). A query stopping at `…/null_flavour` is now refused as naming a structure, a loud change from a silent code; released in 0.16.0 |
| A-139 | High | No node answered the attributes every `LOCATABLE` carries: `uid`, `archetype_node_id`, `archetype_details`. So `c/uid/value` and `c/archetype_details/template_id/value`, which queries use to find a record by id or by template, matched nothing and returned no rows. The identifiers had no borrowed text to lend: `HierObjectId`, `ObjectVersionId` and `ArchetypeId` rendered theirs on demand. Found 2026-12-13 while extending navigation. | **fixed** 2026-12-13 (`Q12.7g`): `Node::Uid`, `Archetyped`, `ArchetypeId`, `TemplateId`; each identifier keeps its text (`value()`); `ArchetypeId` now slices its parts from that text rather than holding five copies, which kept `RepositoryError` under clippy's size limit. `links` and `feeder_audit` were left, fixed as `A-141` (and an interval event's attributes as `A-140`); released in 0.16.0 |
| A-140 | Medium | An `INTERVAL_EVENT`'s `width`, `math_function` and `sample_count` were not navigable, so a query could not tell a 24-hour mean from a point reading (`…/events/math_function/defining_code/code_string`), and an archetype's `C_DURATION` on `width` constrained a path that reached nothing. Found 2026-12-13 while extending navigation. | **fixed** 2026-12-13 (`Q12.7h`): `Node::Duration`; the store's executor and archetype validation read a duration ending a path as its text; released in 0.16.0 |
| A-141 | Medium | A `LOCATABLE`'s `links` and `feeder_audit` were not navigable, so a query could not follow a link's target or ask which system a converted record came from (`…/feeder_audit/originating_system_audit/system_id`). A `DV_IDENTIFIER` answered `id` alone; its `issuer`, `assigner` and `type` matched nothing. The residual `A-139` recorded. Found 2026-12-13. | **fixed** 2026-12-13 (`Q12.7i`): `Node::Link`, `EhrUri`, `FeederAudit`, `FeederAuditDetails`, `PartyIdentified`, `Identifier`; released in 0.16.0 |
| A-142 | Medium | Six value classes had attributes no path reached: a `DV_PROPORTION`'s `type` and `precision`, a `DV_STATE` entirely, a `DV_PARSABLE` entirely, a `DV_MULTIMEDIA`'s `media_type`, `alternate_text` and `size`, a `DV_PARAGRAPH`'s `items`, and a `DV_TEXT`'s `language`, `encoding` and `formatting`. A query could not ask whether a proportion was a percentage, what state a workflow value was in, or which images were PNGs. Found 2026-12-14 by listing `data_value_children`'s arms against the classes. | **fixed** 2026-12-14 (`Q12.7j`); released in 0.16.0 |
| A-143 | Medium | Eight findings in two days (`A-136`–`A-143`) were one defect — an attribute the model carries that no arm of `Node::children` answers — and nothing guarded the class: each was found by listing accessors by hand. The listing found more: a quantified value's `magnitude_status` on all seven classes that carry it, a quantity's `units_system`, `units_display_name` and `accuracy`, a history's `period` and `duration`, an ISM transition's `reason`. Found 2026-12-14. | **fixed** 2026-12-14 (`Q12.7k`): those are navigable, and `tests/navigation_reach.rs` fails on any accessor of a navigable class no path reaches and no listing explains. Residual, listed there: participations, `workflow_id`, `guideline_id`, an activity's `timing`, an instruction's `wf_definition`, `instruction_id`, a party's `external_ref` and `identifiers`, a multimedia value's thumbnail and integrity fields, a text's `hyperlink` and `mappings`; released in 0.16.0 |
| A-144 | Medium | The residual `A-143` recorded, made navigable: participations (a context's and an entry's), the `workflow_id`, `guideline_id` and `instruction_id` references, a party's `external_ref` and `identifiers`, an activity's `timing` and an instruction's `wf_definition`. A query could not ask who prescribed, under which guideline, or on what schedule. Found 2026-12-14 by `tests/navigation_reach.rs`. | **fixed** 2026-12-14 (`Q12.7l`): nodes for participations, the three reference kinds, object ids and parsable values. The guard itself read `path.rs` whole, test fixtures included, so a name quoted only in a test's JSON (`"scheme"`, `"uri"`, `"accuracy_is_percent"`) passed as navigated; it now reads production code only, and a multimedia value's `uri` and `accuracy_is_percent` on four classes are navigable. Residual: a participation's `time` (fixed as `A-145`), which the guard cannot see, because other classes answer an attribute named `time`; a multimedia value's thumbnail and integrity fields and a text's `hyperlink` and `mappings` remain listed; released in 0.16.0 |
| A-145 | Low | A participation's `time` was not navigable — the residual `A-144` recorded, and one `tests/navigation_reach.rs` cannot see, because it matches by name and other classes answer `time`. A query could not ask when someone took part. | **fixed** 2026-12-14 (`Q12.7l`): `interval_children` is generic over its bound, and a participation's `time` is an interval of date-times navigable to `lower/value`, `upper/value` and the inclusion and boundedness flags; released in 0.16.0 |
| A-146 | Medium | A text's `mappings` and `hyperlink` were not navigable, and a coded text answered only `value` and `defining_code` — not its language, encoding, formatting or mappings. So `…/value/mappings/target/code_string`, how a query finds a local code's SNOMED CT equivalent, matched nothing. A multimedia value's two algorithm codes were unreachable too. The residual `A-143` listed. Found 2026-12-14. | **fixed** 2026-12-14 (`Q12.7m`): `Node::TermMapping`; a coded and a generic text fall back to their `DV_TEXT`'s attributes. A multimedia value's `thumbnail` (fixed as `A-147`) and its `integrity_check`, which is bytes, were left; released in 0.16.0 |
| A-147 | Low | A multimedia value's `thumbnail` — itself a multimedia value — was not navigable, the last RM attribute `tests/navigation_reach.rs` listed as unreached. Found 2026-12-14. | **fixed** 2026-12-14 (`Q12.7m`): `Node::Multimedia`, and the multimedia arms move into one helper that a data value and a thumbnail share. The guard's listing now holds no attribute left for later, only derived values, respellings, identifier parts and binary content, each with its reason; released in 0.16.0 |
| A-148 | Medium | `am::cadl` refused two valid ADL 2 temporal spellings that real CKM and NEHTA archetypes use. A duration pattern narrowed by a range or a value, `PWD/|PT0S..P50W|` (`c_duration: DURATION_CONSTRAINT_PATTERN ( '/' ( duration_interval_value \| duration_value ))?`, `cadl2_primitives.g4`), was refused as "expected `}`, found `/`" in 15 corpus files, among them gestation, pregnancy and fasting-duration archetypes. A temporal interval with one relop bound, `|>=PT0S|` (`duration_interval_value`'s second alternative, and the same for date, time and date-time in `odin_values.g4`), was read only as a range. Corpus run 1 listed the first as "not yet examined" (`expected [, found /`) and it stayed so for eight runs. Found 2026-12-17 (corpus run 9). | **fixed** 2026-12-17: the pattern branch of `c_duration` reads an optional `/` and a range or value into the `range` beside `pattern`; the four temporal interval readers use `parse_numeric_interval`, so every spelling a number takes is read for a time too. Corpus: `.adls` parsed 969 → 981, no file that parsed before is refused. Validation already applies the range and reports the pattern unchecked (`check_temporal`). Released in 0.17.0 |
| A-149 | Low | `am::cadl` refused an unwrapped temporal interval (`attr matches {|PT0S..PT1H|}`, `{|2024-01-01..2024-12-31|}`) by name, stating that its kind could not be decided without a wrapping type. It can: `classify_temporal` (`A-75`) already decides an unwrapped temporal *value*'s kind from its shape, and an interval's first bound has the same shape. 7 corpus files were refused for this alone, 3 of them CKM clinical archetypes. Found 2026-12-17 (corpus run 10). | **fixed** 2026-12-17: `parse_inline_primitive` classifies the first bound with `classify_temporal` and dispatches to the date, time, date-time or duration reader, which reads the interval in every spelling (`A-148`); a bound shaped like ISO 8601 that is none of the four is refused by name. Corpus: `.adls` parsed 981 → 988, no file that parsed before is refused. Released in 0.17.0 |
| A-150 | Medium | `am::cadl` refused every generic `rm_type_id` (`DV_INTERVAL<DV_COUNT>[id5]`), which `cadl2.g4` allows (`rm_type_id: ALPHA_UC_ID ( '<' rm_type_id ( ',' rm_type_id )* '>' )?`), in 108 corpus files. The refusal also named the wrong construct for 36 of them: ADL 1.4's embedded ODIN block `C_DV_QUANTITY < property = <…> >` is not a type parameter (`K15.6`). Data validation compared a node's class with the constraint's whole `rm_type_name`, so a generic constraint, once read, would have rejected every conforming node. Found 2026-12-17 (corpus run 11). | **fixed** 2026-12-17: `expect_rm_type_id` reads the parameters in a loop (no recursion, so no depth overflows the stack) and keeps the name whole, as AOM2 does; an embedded ODIN block is refused by its own name. `validate_against_archetype` matches the class before `<` and reports the parameters unchecked, never as a pass (`K15.18`). Corpus: `.adls` parsed 988 → 1,052 (20 of the 64 are CKM or NEHTA archetypes); no file that parsed before is refused. Released in 0.17.0 |
| A-151 | Low | `validate()` reports a `HISTORY` whose `period` is zero (`PT0S`) as breaking `Periodic_validity`, and `History::with_period` refuses one under that name. openEHR's own `Periodic_validity` is `is_periodic xor period = Void` (`assets/rm-1.1.0-invariants.json`), and a zero period satisfies it: a period is present and the history is periodic. The rule broken is this crate's `R4.12` ("`HISTORY.period` MUST be positive"), which cites `Periodic_validity` as if the RM stated it. A report that names an RM invariant the data does not break misleads its reader (`W0.3`, the shape of `K15.6`'s wrong-name refusals). It matters on real data: `EHRbase`'s SDK writes `period: PT0S` with `duration: PT0S` as a default, in 2 of 57 corpus files (`interval_partial_date.json`, `my_spanish_template_v0_COMPOSITION_EXAMPLE.json`), and `ehrbase/integration-tests` in 33 of 127 compositions (JSON corpus run 3, 2026-12-19). Found 2026-12-17 (JSON corpus run 2). | **open** — needs a decision on behaviour. Either report the zero period under its own name (a crate rule, as `R4.12` is, not an RM invariant), under `Period_consistency` (whose `mod` a zero period leaves undefined), or not at all for `PT0S`. Each changes what a caller's report says. `R4.12` and the `with_period` docs would change with it |
| A-152 | Low | `aql::Literal::Number`'s `Display` writes a non-finite value as `NaN.0`, `inf.0` or `-inf.0`. The lexer reads that back as a word, so the parser makes it an `Operand::Path`: the query's text says something other than its tree, and a literal becomes a path. The parser refuses non-finite numbers, so only a tree built in code reaches it, but `Literal` is a public enum and building a tree in code is what parameter binding does. Found 2026-12-17 by `openehr-aql`'s round-trip test (`FC4`); `openehr-aql`'s `bind` refuses a non-finite value by name (`BindError::not_finite`), and `a_non_finite_number_is_refused_because_it_would_render_as_a_path` demonstrates the changed shape. | **open** — needs a decision on behaviour. AQL has no spelling for a non-finite number, so `Display` cannot write one faithfully. Either `AqlQuery` gains a check that refuses one before it is written, or `Literal::Number` stops admitting one (a breaking change to a public enum) |
| A-153 | Medium | `am::parse_adl2_header` and `am::parse_adl14_header` read the specialisation keyword only as `specialize`. `adl_keywords.g4`, which both grammars import, defines `SYM_SPECIALIZE` as `[Ss][Pp][Ee][Cc][Ii][Aa][Ll][Ii][SsZz][Ee]` (adl-antlr `17cc378`): the British `specialise` is the same keyword. 170 files of the public corpus (118 `.adl`, 52 `.adls`) write `specialise` and were refused at the header. `adl_corpus.rs` reads only the `definition` section, so no corpus run could see it. Found 2026-12-17 by `openehr-archetype`'s whole-file corpus run (`FC6`). | **fixed** 2026-12-17: both readers accept either spelling, in any case, through one `is_specialize_keyword` per reader; `specialised` is still refused. Mutation-checked: 13 mutants of `parse_header` and the keyword test, 11 caught, 2 unviable. `openehr-archetype check` over the corpus (commit `093c77ea`): whole files read 1,006 → 1,031 of 1,972; the other 145 now fail later, at the definition, for reasons already registered. Released in 0.17.0 |
| A-154 | Low | `aql` read no comments. AQL's lexer (`AqlLexer.g4`, `COMMENT`) defines `-- …` to the end of the line, and the specification's own examples use it (`master02-overview.adoc`); every such query was refused as "expected `SELECT`" or "expected `FROM`", naming no comment. Found 2026-12-17 by running the 34 example queries of `openEHR/specifications-QUERY` (`28575a39`, read from a checkout, not copied) through `openehr-aql check` (`FC4`). | **fixed** 2026-12-17: `Q12.9f` added; the lexer skips a comment exactly as the grammar defines one, and `--5`, a lone `\r`, and `--` inside a string, a predicate or an archetype id are unchanged. A word no longer ends in `--`: `fuzz / openehr` found that `EHR e--\r x` (not a comment) rendered as `EHR e-- x` (a comment), changing the tree on reparse; such input is now refused, and a comment seed was added to the fuzz corpus. Mutation-checked with `A-155` (49 mutants, 42 caught, 7 unviable, none timed out). Released in 0.17.0 |
| A-155 | Medium | `aql` accepted `TERMINOLOGY('expand', …)` as an ordinary function call, in a projection and inside a `MATCHES` set, and `openehr-aql check` called such a query clean — the "parsed-and-ignored" `Q12.9a` forbids, while the module documentation said terminology-function subqueries were refused. `MATCHES TERMINOLOGY(…)`, `COUNT(*)`, `COUNT(DISTINCT …)`, `TOP n FORWARD` and a `URI` or `TERM_CODE` value were refused, but as "expected `{` or `(`", "expected a value or a path", "expected `)`", "expected `FROM`" and "unexpected character": the right answer under a reason that named no requirement. `openehr-store`'s executor refuses every function call, so no query returned a wrong answer. Found 2026-12-17 by the same run as `A-154`. | **fixed** 2026-12-17: `Q12.9a` amended to list every construct refused; each is now refused at its own token with an error naming `Q12.9a`. Of the 34 example queries, 25 parse (24 before); 7 are refused naming `Q12.9a`; 2 are outside the AQL 1.1 grammar (`NOT IN` with a subquery, an ODIN block inside `MATCHES`) and are refused as before. Released in 0.17.0 |
| A-156 | Low | Three constructs of the AQL 1.1 grammar were refused under reasons that named no requirement: a predicate on a path's root alias (`identifiedPath: IDENTIFIER pathPredicate? …`, `SELECT c[openEHR-EHR-COMPOSITION.x.v1]/uid`) as "unexpected character" or "expected `FROM`"; an archetype id with a name (`nodePredicate: ARCHETYPE_HRID (SYM_COMMA …)?`, `FOLDER f[openEHR-EHR-FOLDER.generic.v1, 'root']`) and a parameter as a whole class predicate (`archetypePredicate: PARAMETER`) as "expected a comparison operator". Found 2026-12-18 by running the 250 queries quoted in `ehrbase/ehrbase`'s sources (`f42bb516`, Apache-2.0, read from a checkout) through `openehr-aql check`. | **fixed** 2026-12-18: `Q12.9a` amended; each is refused by name. They are refused rather than read because `IdentifiedPath` has no place for a root predicate, and reading the other two as conditions would hide an archetype from `archetype_ids()`, which authorisation reads (`Q12.13`). The same day, at the owner's request, root predicates (`Q12.9h`) and the `VERSION` class (`Q12.9g`) were given a representation and are now parsed; the other two remain refused. Of the 250 queries, 185 parse (unchanged); of the 65 refused, 58 name `Q12.9a` (28 `VERSION`, 24 root predicates, 3 named archetype predicates, 2 parameter predicates, 1 `COUNT(*)`), and the other 7 are not single AQL queries (3 Java `%s` templates, a `…` placeholder, pairs of queries joined by `=>` or by a bar in two test tables) or an EHRbase negative test (`SELECT invalid FROM INVALID i`). Released in 0.17.0 |
| A-157 | Medium | `aql` read every escape in a string literal as the character after the backslash. AQL's lexer gives them C's meanings and adds hex and octal escapes, so a newline written as backslash-n was read as the letter `n`, a euro sign written as backslash-u-20AC as the text `u20AC`, and an octal escape as its digits. A condition comparing against such a literal matched nothing, with no error — the shape of `A-37`. A backslash before a character the grammar gives no escape, such as `x`, was accepted instead of refused. Found 2026-12-18 by running the 117 queries quoted in `ehrbase/openEHR_SDK`'s sources (`53675f93`, Apache-2.0, read from a checkout) through `openehr-aql check`: its parser tests write escapes. | **fixed** 2026-12-18: `Q12.9i` added; each escape is read as the grammar defines it, and anything else after a backslash is refused at the backslash. Mutation-checked (19 mutants, all caught). A query that wrote such an escape now matches a different string, or is refused. Released in 0.17.0 |
| A-158 | Low | `aql` read the node-id shorthand only when it stood first and alone in a predicate (`[at0001]`, `[at0001, 'x']`). AQL's `nodePredicate` also combines them with `AND` and `OR` (`[at001 or at002]`, `[at001, 'Name' OR at002, $x]`, `[at001 and archetype_node_id = name/value]`), and each such predicate was refused as "expected a comparison operator", naming no requirement. Found 2026-12-18 by the same `openEHR_SDK` run as `A-157`. | **fixed** 2026-12-18: `Q12.9c` amended; inside a predicate's condition a node id standing alone as an operand is read as the condition it abbreviates. In `WHERE` it remains a path. Mutation-checked (15 mutants, 10 caught, 5 unviable). Released in 0.17.0 |
| A-159 | Low | Three documents still said "five-table schema" after `A-125` had corrected "five tables": `agents/index.md`'s one-paragraph summary, and `assets/README.md` and `openehr-assets/README.md` describing `schema.json`, which holds six tables. `check-docs.py` checked only the phrasing "N tables and N indexes", so nothing contradicted them. (`M3.21`'s "five tables of openEHR data" is still right; the sixth is schema metadata.) Found 2026-12-19 rereading `agents/`. | **fixed** 2026-12-19: all three say six; `check-docs.py` also derives "N-table schema" from `openehr_store::TABLES`, and fails on the old text (checked by restoring it) |
| A-160 | Low | `aql` read only `ASC` and `DESC` after an `ORDER BY` path. AQL's `orderByExpr` also allows `ASCENDING` and `DESCENDING`, and `ORDER BY c/name/value DESCENDING` was refused as "unexpected trailing input". The grammar's `NULL` literal was read as a path rooted at an alias `NULL` and refused as unbound, a reason that misnamed the query. Found 2026-12-19 running the 869 distinct queries in `ehrbase/integration-tests` (`71960e8`, Apache-2.0, read where it is) through `openehr-aql check`: 719 parsed before, 721 after. | **fixed** 2026-12-19: `Q12.9` amended to take the long direction words, rendered short; `Q12.9a` amended to refuse `NULL` by name. Supporting `NULL` needs a new `Literal` variant, a breaking change left to the owner. Released in 0.17.0 |
| A-161 | Low | `base::iso8601` refused the basic format (`A-02`, by decision) under reasons false of it: `20190114` as "year is not four digits" and `091500` as "hour is not two digits". `A-02` states the consequence as "fails to parse, with a clear error", and it did not. The module documentation also still said the basic format "does not appear in openEHR canonical JSON", a sentence `A-02` withdrew from `D3.13a` on 2026-09-05. Found 2026-12-19 (JSON corpus run 3): `ehrbase/integration-tests` writes `DV_DATE` as `"20190114"` in 2 of 127 compositions. | **fixed** 2026-12-19: `D3.13a` amended; a basic date (`YYYYMMDD`) or time (`hhmm`, `hhmmss`) is refused naming the format and `D3.13a`, in a date, a time, and either half of a date-time. Other lengths keep their own reasons. The refusal itself is unchanged. Released in 0.17.0 |
| A-162 | Low | The RM invariant accounting (`openehr-assets`, `lib:A-24`) can see only what `assets/rm-1.1.0-invariants.json` lists, and that file, distilled from `specifications-ITS-BMM`'s `openehr_rm_1.1.0.bmm.json`, gives `FOLDER` no invariants. The published RM 1.1.0 Common Information Model does: §5.2.2, `FOLDER`, "Invariants Folders_valid : not folders.is_empty" (read from the page text of `specifications.openehr.org/releases/RM/Release-1.1.0/common.html`, 2026-12-19). So no disposition exists for it and none is required: a guard as wide as its input list (CLAUDE.md rule 3). The crate's behaviour matches its rule for `SECTION.Items_valid` (an empty `Vec` is openEHR's absent case), so `"folders": []` reads as no sub-folders and is not written back; `openehr-json check` reports that as a loss. Found 2026-12-19: `ehrbase/integration-tests`'s `folder_simple.json` carries `"folders": [ ]`. A scripted comparison of all eight RM 1.1.0 pages against the file found no other invariant the BMM omits, but it parses HTML and its noise was checked by hand only for `DV_SCALE`. | **open** — needs a decision on the invariant source: add the published-only invariants to the asset with their provenance (and dispose of `Folders_valid` as vacuous, as `SECTION`'s is), or record the omission upstream and keep the BMM as the only source |
| A-163 | Low | `aql` refused three things EHRbase's integration-test queries write under reasons that were true and did not say why. `LIMIT 5 ORDER BY …` (7 queries) and `TIMEWINDOW PT12H/…` (4), which SPECQUERY-20 removed from AQL, were both "unexpected trailing input"; `SELECT e/ehr_id/value AS uid … WHERE uid = '…'` (5 queries) was "path is rooted at `uid`, which FROM does not bind", which reads as wrong to an author looking at the `AS uid` they wrote. Found 2026-12-19 by grouping the 148 refusals among the suite's 869 queries (`71960e8`, Apache-2.0, read from a checkout) by reason. | **fixed** 2026-12-19: `Q12.9j` added and `Q12.14` amended; `ORDER BY` after `LIMIT` or `OFFSET` and `TIMEWINDOW` are refused at the word naming `Q12.9j`, and a path rooted at an `AS` name says it is one, naming `Q12.14`. What is refused is unchanged. Released in 0.17.0 |
| A-164 | Medium | `IntervalEvent::interval_start_time` walked back from `time` one day per loop iteration, and stopped only when the year underflowed `i32`. A width is a value in the document, so one `INTERVAL_EVENT` with `width` `PT9000000000000000000S` (a duration `DvDuration::new` and the reader both accept) cost 395 s of CPU in a release build, to return a refusal. A start before year 0000 cannot be written at all: a `DV_DATE_TIME` year has four digits. Not reached by `validate()` or the store: a caller has to ask for the start time. Its refusals also cited `R4.9` (`ITEM_TABLE`) rather than `R4.16`. Found 2026-12-20, when a whole-file `cargo mutants` run over `rm/data_structures.rs` timed out on four mutants of `subtract_seconds`. Re-run unmutated, the loop itself was the hang. | **fixed** 2026-12-20 (`R4.16a`): the walk refuses as out of range when it steps into year -1, so it covers at most 3.7 million days from year 9999; the refusals cite `R4.16`. Released in 0.17.0 |
| A-165 | Low | The invariant scanner (`openehr-assets`, `A-24`, `A-31`) read a character literal `'"'` as a string's opening quote. `openehr/src` holds several (the cADL and AQL lexers, `path.rs`), and each put every literal after it out of phase until another stray quote put it back, which is how forty rules were once silently un-named (`A-25`). It also refused `br"…"` and `cr"…"` as raw strings, because it looked behind the `r` for an identifier character. Neither changed the committed report: `check` regenerated it byte for byte, so no citation had yet been lost. Found 2026-12-21 by a whole-crate `cargo mutants` run, in which 40 of 87 mutants survived because no test compared what `build` produces with what is committed. | **fixed** 2026-12-21: a character literal is skipped whole and a lifetime or label left alone; any `r` followed by hashes and a quote opens a raw string. New tests run `check` itself, the staleness comparison, the three spellings an invariant is named by, stale dispositions, and `lib:L10.11`'s register table. 1 of 98 mutants survives: `main`, excluded with its reason |
| A-166 | High | A time with a missing minute or second was compared as if the missing part were zero, so `09:00Z` ordered before `09:00:30Z`, though it may be any second of that minute (`D3.14`). An encounter from `09:00:30Z` to `09:00Z`, ended in the minute it began, was refused as ending before it started, and a store would not commit it. An event at `09:00Z` under an origin of `09:00:30Z` was reported as `Time_after_origin`. `version_at_time` answered with a version committed at `09:00Z` when asked about `09:00:30Z`, before it is known to exist. First recorded in an audit of 2026-12-07; the refusals and the as-of reads found 2026-12-22. | **fixed** 2026-12-22: `D3.14` and `V8.6` clarified; a time covers all its precision leaves open and is ordered only where every reading agrees. `DateTime::earliest_cmp` added for choosing among versions that already qualify. The stores widen their candidate query to match (`db:H5.13`). An `INTERVAL` whose bounds have no order was already refused, so one from `09:00Z` to `09:00:30Z` now is. Released in 0.17.0 |
| A-167 | High | `IntervalEvent::interval_start_time` dropped the time's fraction of a second and rounded the width: `09:00:03` less `PT1.5S` was `09:00:01`, and less `PT0.4S` was `09:00:03`, the end itself. `History::is_period_consistent` did the same and answered `Some(true)` for an offset of 2 s under a period of `PT1.5S`, where `R4.12c` requires no verdict. All of it returned success. First recorded in an audit of 2026-12-07; reproduced 2026-12-22. | **fixed** 2026-12-22: `R4.12c` and `R4.16` clarified; both work in decimal digits, not `f64`. The start is exact to the last digit, or refused past what 128 bits count. `History::offset_seconds` answers `None` for a difference that is not whole. Released in 0.17.0 |
| A-168 | Low | `parse_definition` did not check the attribute names of a `C_ATTRIBUTE_TUPLE`: `[/, magnitude] matches {…}` built a tuple over an attribute called `/`, and `a.b` passed too. The same names on an ordinary attribute have been refused since `A-70`. No attribute has such a name, so the tuple could constrain nothing. Found 2026-12-23 rewriting an arm excluded from coverage as unreachable (`W-23`). | **fixed** 2026-12-23: both go through one check and are refused by name at the name (`K15.6`). Released in 0.17.0 |
| A-169 | Low | `parse_definition` refuses a real number with a leading zero, `007.5`, as "not a valid REAL". ADL's grammar allows it (`REAL` is digits, a point, digits); `Real` holds the text of a JSON number, which does not. `C_INTEGER` reads `007` as 7. Refused by name and never misread. Found 2026-12-23, behind an arm recorded as unreachable (`W-23`). | **classified** 2026-12-23: a departure by the maintainer's decision, declared in `K15.6`. Dropping the zeros would change the text the author wrote, which `D3.18d` promises to keep. The error now names the leading zero and the requirement. Released in 0.17.0 |
| A-170 | High | `Archetype::new` and `check` refused valid archetypes. They demanded a term definition for every node identifier, where AOM2 asks for one only under a container (`VATID`), reported it as `VATDF`, and did not check the value codes `VATDF` is about: a constraint naming an undefined `at`-code passed. They also required a value set for every `ac`-code, where AOM2 lets its members live in an external terminology or a parent; `am::validate` reported a value under such a constraint as a violation. 736 of the 926 corpus files that build an `Archetype` leave a code undefined, which the old rule did not allow a node to do. Found 2026-12-24, on the first run that built whole archetypes from published files. | **fixed** 2026-12-24 (`K15.36`): each code is required where AOM2 requires it; one an ancestor could define is let through and listed by `undefined_codes()`; a constraint with no value set here is reported unchecked. A value set's own code must now be defined (`VTVSID`), and the root's must be a concept code (`VARCN`), neither of which was checked. Released in 0.18.0 |
| A-171 | Medium | `Archetype::specialisation_depth` counted the hyphens in the archetype's name. ADL 1.4 wrote the lineage there; ADL 2 does not, and AOM2 derives the depth from the concept code (`id1.1` is 1). A specialised archetype named without a hyphen was refused (`VATCD`), 129 corpus files among them, and a top-level one named with a hyphen was given a depth it does not have. Found 2026-12-24. | **fixed** 2026-12-24 (`K15.36`): the depth is the root code's, and the name's only where the root has no code. Released in 0.18.0 |
| A-172 | Medium | `am::parse_adl2_header` and `am::parse_adl14_header` refused a file that begins with a UTF-8 byte-order mark, as "expected `archetype`, found `archetype`". Windows editors write one; 594 files of the corpus have it, 106 of them `.adls`. Found 2026-12-24. | **fixed** 2026-12-24: a mark at the very start is skipped, and counted in offsets. Anywhere else it is still refused. Released in 0.18.0 |
| A-173 | High | A conforming record was reported as violating its archetype. `parse_definition` filled in an unstated `existence` as mandatory, so an archetype that only mentions an optional attribute required it: an `ELEMENT` with a value and no `null_flavour` failed with `Existence`. The code called this AOM2's default. AOM2 says `existence` is "only set if it overrides the underlying reference model". About 15,600 attributes of the corpus state none and 210 state one, so nearly every archetype read from ADL was affected. One built in memory was not. Found 2026-12-24, reading why valid files were refused. | **fixed** 2026-12-24 (`K15.38`): `CAttribute::existence` is `None` when unstated, and `am::validate` reports nothing for it. Versions through 0.17.0 are affected. Released in 0.18.0 |
| A-174 | High | `am::validate` passed records that break their archetype, in two ways. An attribute the archetype prohibits (`existence matches {0}`) was accepted when present: only the lower bound was read. A required child (`occurrences matches {1}`) was not missed when the optional attribute that should hold it was absent, because the walk stopped there. Found 2026-12-24 while fixing `A-173`. | **fixed** 2026-12-24 (`K15.38`): both bounds are checked, and children are counted whether or not the attribute is present. Versions through 0.17.0 are affected. Released in 0.18.0 |
| A-175 | Medium | `am::validate` limited a container to one member when the archetype stated no `cardinality`. A `CLUSTER` with two items conforming to `items matches {ELEMENT[id2]}` was reported as violating both `Cardinality` and `Occurrences`. Found 2026-12-24 with `A-173`. | **fixed** 2026-12-24 (`K15.38`): the Reference Model's own multiplicity holds. ADL 2 and AOM2 disagree ([ambiguities](ambiguities.md)), so 0.18.0's parser still refuses a child with an upper bound above 1 there (`VACSO`); `K15.39`, after it, does not. Released in 0.18.0 |
| A-176 | Medium | `am::validate` misread an attribute with no child constraints, which AOM2 calls `any_allowed`. A coded value under it was reported as `Unrecognised_node_id`, and an uncoded one as unchecked for having "more than one constraint alternative", when there were none. Found 2026-12-24 by the tests for `A-173`. | **fixed** 2026-12-24 (`K15.38`): any value is accepted. Released in 0.18.0 |
| A-177 | Medium | `am::validate` reported every correctly filled slot as a violation. The root of an archetype in a record carries that archetype's identifier in `archetype_node_id`, and it was compared only with the slot's own code, so it was always `Unrecognised_node_id`. The tests missed it because their data carried the slot's code. Found 2026-12-24 by checking a cluster in an open slot. | **fixed** 2026-12-24 (`K15.41`): it is matched to the slot that names the archetype, or to an open slot for its class. 0.18.0 and earlier are affected. Released in 0.19.0 |
| A-178 | High | `am::validate` passed a record against a specialised archetype alone. Such an archetype states only what it changes, so nothing its parent asks was checked, and the report said conformant. The module documentation said the parent was not merged in; the report did not, which `K15.20` requires. A node the parent defines was reported as a violation. Found 2026-12-24. | **fixed** 2026-12-24 (`K15.42`): the root and any node the parent may define are unchecked, unless `Archetype::as_flat` says the archetype is complete. 0.18.0 and earlier are affected. Released in 0.19.0 |
| A-179 | Medium | `am::validate` compared classes by name alone, so a `DV_CODED_TEXT` was a violation where the archetype allows `DV_TEXT`, and nothing could satisfy a constraint on `EVENT`, which is abstract. 467 of the corpus's 1,379 ADL 2 files constrain a `DV_TEXT` and 149 an `EVENT`. Found 2026-12-24. | **fixed** 2026-12-24 (`K15.41`): a class accepts those that inherit from it. `openehr-assets/tests/rm_classes.rs` checks every pair against openEHR's own model. 0.18.0 and earlier are affected. Released in 0.19.0 |
| A-180 | Medium | `am::validate` never decided a choice of data values. A value has no `archetype_node_id`, so with two alternatives it was unchecked even when its class allowed only one, and an alternative with `occurrences matches {1}` was reported missing though the value was there. Found 2026-12-24. | **fixed** 2026-12-24 (`K15.41`): the class decides, and within one class each alternative is tried. 0.18.0 and earlier are affected. Released in 0.19.0 |
| A-181 | Medium | The fix for `A-180` accepted a value under any alternative whose class allows it. Where an archetype limits `DV_CODED_TEXT` and also allows `DV_TEXT`, a coded text that broke its own limit passed as a `DV_TEXT`. The same code counted `id2` and an `id2.1` beside it apart, so a record could hold more of the two than the one limit allows. Found 2026-12-24 by checking records against merged archetypes. | **fixed** 2026-12-24 (`K15.41`): the alternatives for the nearest class are the ones tried, and a node's count includes those that redefine it. Never released: 0.18.0 has `A-180` instead |
| A-182 | Medium | `am::parse_definition` misread the strength of a terminology constraint. ADL 2 writes `defining_code matches {preferred [ac1]}`; it was read as a node of class `preferred` with the code `ac1`, and nothing said so. The published grammar has no rule for the four words, only the text does. No file of the public corpus uses one. Found 2026-12-24 by a test that compares two constraints. | **fixed** 2026-12-24: `required`, `extensible`, `preferred` and `example` are read into `constraint_status`. 0.18.0 and earlier are affected. Released in 0.19.0 |
| A-183 | Medium | An archetype in a filled slot was resolved only where the repository held one with exactly the version text the slot wrote. A slot that names `…device.v1` got "a different archetype than the one requested" for `…device.v1.0.3`, so its content was left unchecked. 315 of the 350 such references in the public ADL 2 corpus state the major version alone. No record passed because of it. A slot that names an archetype with a namespace was never resolved either. Found 2026-12-24 while finding parents by the same rule. | **fixed** 2026-12-24: the answer is held to each part of the version, the maturity and the namespace the reference states (`K15.26`). 0.19.0 and earlier are affected |
| A-184 | Low | A text value was reported as a violation of a `C_STRING` that lists both a literal and a regular expression, when it matched the expression and not the literal. An assumed value was refused for the same reason. ADL 2 gives a string either literals or one expression, so only a constraint built in memory or read from JSON could hold both. Found 2026-12-24 while matching expressions. | **fixed** 2026-12-24: any item of the list may allow the value (`K15.45`). 0.19.0 and earlier are affected |
| A-185 | Medium | A `C_STRING` expression such as `/red/` allowed its own spelling as a literal, both in a record and as an assumed value. The shortcut in `5044464` tested equality before distinguishing expressions from literals. | **fixed** 2026-12-29: only literals take the shortcut (`K15.45`). Affects 0.20.1 |
| A-186 | Medium | The new `ResourceAnnotations` reader in `d216096` rejected JSON with extra members, including `_type`, contrary to `J9.9`. | **fixed** 2026-12-29: ignore unmodelled JSON fields. Duplicate modelled keys still fail and the ODIN reader still refuses unknown groups (`K15.47`). Unreleased |
| A-187 | Medium | A redefinition of a `use_node` with a different target was refused as a change of meta-type (`VSONT`). Both objects are proxies. The same misdiagnosis applied to a restated proxy with changes below it. | **fixed** 2026-12-29: report these changes as unsupported at the proxy's path (`K15.43`, corpus run 20). Narrowing has yet to be established |
| A-188 | Medium | Flattening a `use_node` could infer the target's count from the reference's container. A child could replace a reference to an `ELEMENT` under cardinality `0..1` with two elements, or even a `CLUSTER` where the reference named `ITEM`. The final lookup also accepted references to other references. | **fixed** 2026-12-29: resolve one complex target and its owner, check both classes, and preserve deferred bounds (`K15.32`, `K15.41`, `K15.43`). Affects 0.20.1 |
| A-189 | High | Excluding a target erased the constraints of a `use_node` that still permitted a member by its own count. On `1f9a116`, a Boolean passed where the parent allowed only text. Earlier validation reported the reference as unchecked. | **fixed** 2026-12-29: copy the original constraints to the live reference before returning the flat form, or refuse where they cannot be preserved (`K15.13`, `K15.43`). The false pass was unreleased |
| A-190 | High | `am::expand_template` removed what an archetype prohibits, as OPT2 §3.3 says to, and validation then read the result as allowing it: an attribute no constraint mentions is unconstrained, and one with no children is open to any value (`A-176`). A record with an attribute of existence `{0}`, an element or a class of data value excluded by `occurrences {0}`, or an archetype in a closed slot was refused against the archetype and **conformant** against its template. Found 2026-12-31 by giving one record to both. | **fixed** 2026-12-31: the prohibition is kept with nothing beneath it, a declared departure from OPT2 (`K15.51`). `archetype_templates_agree` checks each record both ways. The false pass was unreleased |
| A-191 | High | A `use_node` with no `occurrences` of its own takes its target's, and where the target states none, the bound of the target's own container (`K15.32`). `am::expand_template` copied the target without it, so the copy took the bound of the container it was copied into: two elements passed where the archetype allows one. Found with `A-190`. | **fixed** 2026-12-31: the copy states the count the reference had (`K15.51`). Unreleased |
| A-192 | Medium | A slot may name a parent of its filler's class. `am::expand_template` kept the slot's class on the expanded filler, so an `ELEMENT` that named a `CLUSTER` archetype as its own passed at a slot for `ITEM`. Found with `A-190`. | **fixed** 2026-12-31: an expanded filler has its archetype's class (`K15.51`). Unreleased |
| A-193 | High | `am::parse_opt14_xml` read no real template, and skipped what it did not know without a word. Of 75 templates in EHRbase's openEHR_SDK it refused all 75, most for `C_CODE_PHRASE`: `K15.53` was satisfied only by samples written with it. A slot's `includes` and `excludes`, an `assumed_value` and `list_open` were dropped in silence, against `K15.9`. `1` and `0`, which `xs:boolean` allows, were misread, an absent upper bound became unbounded, and an archetype embedded twice lost its first terms. Found 2026-12-31 by reading the code and then real templates. | **fixed** 2026-12-31: rewritten to openEHR's schema, refusing every element it does not know (`K15.53`, corpus run 23). It reads 71 of the 75; one of the others contradicts itself and three have a slot with no code. Unreleased |
| A-194 | Medium | Where siblings share a node code, `am::validate` checked a member against the first of them only, and counted the members of all against each. An OPT 1.4 repeats a code for each name a node is given, and 10 of 75 real templates do, so valid records were refused. No reader produced such siblings before `K15.53`; an archetype built in memory or read from JSON could hold them. Found 2026-12-31 by checking real records against their templates. | **fixed** 2026-12-31: each is tried, and each keeps its own count (`K15.41`). 0.19.0 to 0.21.0 are affected |
| A-195 | Medium | `am::validate` knew the root of another archetype only by its `archetype_details`. In EHRbase's openEHR_SDK 87 of 360 roots have none, and name the archetype in `archetype_node_id` alone. Such a root was refused as an unknown code, in a slot that names its archetype and in an open one, so valid content was refused. Found 2026-12-31 by checking real records against their templates (corpus run 23). | **fixed** 2026-12-31: the identifier is enough (`K15.41`, corpus run 24). 0.19.0 to 0.21.0 are affected |
| A-196 | Medium | `am::validate` took an attribute that a class does not have for one the record left out. An archetype that requires it refused every record. One that only constrains it had the constraint skipped, and the record reported as conforming, against `K15.20`. `EVENT.offset` and `DV_PROPORTION.is_integral` are functions, and `DV_QUANTITY.property` is ADL 1.4's own. The openEHR archetype library constrains `property` 540 times, `is_integral` 78 and `offset` 72. Found 2026-12-31 by checking a real record against its template (corpus run 24). | **fixed** 2026-12-31: `is_integral` is navigable (`Q12.7b`), and any other such attribute is unchecked by name. `openehr-assets` holds the attribute table to openEHR's model (`K15.20`). 0.21.0 and every version before it with `am::validate` are affected |
| A-197 | High | A conforming record was reported as violating its archetype, as in `A-173`. `parse_definition` gave a value written inline, as in `precision matches {1}`, `occurrences` of exactly one, which no source states and `K15.32` forbids. So an archetype that only constrains an optional attribute required it: a `DV_QUANTITY` with no `precision` failed with `Occurrences`. `A-173` was the same mistake for `existence`, and hid this one: until it was fixed the record failed there first. Found 2026-12-31 by the test for `A-196`. | **fixed** 2026-12-31: an inline value states no count (`K15.32`). Every version before it with `am::validate` and `parse_definition` is affected |
| A-198 | High | `am::convert_adl14` converted none of the 593 ADL 1.4 files in openEHR's archetype library. It handed the definition to the reader of cADL 2, which refuses `matches {*}`, `C_DV_QUANTITY <…>` and an object with no code, and it refused the `copyright` that 520 files have in their descriptions. Where a definition did pass, an object that states no `occurrences` was taken as optional, though ADL 1.4's default is `1..1`, so a record that left out a required element conformed. A specialised archetype, which ADL 1.4 writes whole, was taken for a list of changes. `K15.52`'s tests used one archetype written for them. Found 2026-12-31 by running it over the library (corpus run 25). The converter was first published, fixed, in `openehr` 0.22.0. | **fixed** 2026-12-31: `am::cadl14` reads cADL 1.4 (`K15.52`), and 563 files are converted. `scripts/check-corpora.py` pins the verdict of each |
| A-199 | Medium | `am::parse_definition` gave a primitive with no constraint a `C_BOOLEAN`, whatever its type: under `String[id3]` every valid text was a `Primitive_kind_mismatch`. Present in 0.21.0. It also refused `matches {*}`, which ADL 2 recommends that parsers accept, and `∈`, one of the three spellings of `matches`. The texts here called the first of these refusals correct, after a check of the grammar and not of the specification's words. Found 2026-12-31 while making `matches {*}` readable. No file in openEHR's archetype library has such a primitive. | **fixed** 2026-12-31: `K15.54`. 43 more definitions of the library parse (corpus run 26) |
| A-200 | High | A short archetype could take all memory, or days. Where a `use_node` was written out, two references to a node that itself has two doubled the result at every step: 16 such nodes gave `am::flatten` 25 MB in 0.21.0, and 18 gave `am::expand_template`, then unpublished, 198 MB. A long chain of them was written out as deep as it went. A record was checked against each alternative of each alternative, so an archetype that refers to itself twice under one code cost twice as much for each level of the record. `K15.34` bounded the parser only. Archetypes and records can come from outside. Found 2026-12-31 by reading `am::template` and measuring. | **fixed** 2026-12-31, released in `openehr` 0.22.0 ([`GHSA-xwgc-69hc-425q`](https://github.com/openehr-rust/openehr-rust/security/advisories/GHSA-xwgc-69hc-425q)): `K15.34` bounds all three. `tests/archetype_bounds.rs`. An alternative that was not decided is no longer counted as missing when the member fits another |
| A-201 | High | `am::parse_rules` bounded its own recursion and not the tree it built, though `K15.50` says nesting is bounded to 64. A chain such as `1 + 1 + …` with 100,000 operators was read, and writing the result as JSON overflowed the stack, which ends the process. `$x: A<A<…` overflowed it while reading. `parse_rules` was first published, fixed, in `openehr` 0.22.0. Found 2026-12-31 by reading `am::rules` after a mutation run, and by running both. | **fixed** 2026-12-31: `built` checks the height of each tree, and a type's parameters are counted. The lexer holds the text still to be read and no position, so its loops end. Compared with the old parser over 3,000,000 random inputs, the only difference is that a missing `)` or `>` is reported where it is missing |
| A-202 | High | A document could hold a subclass where this crate holds the parent, and what the subclass added was read and dropped in silence: the code of a `DV_CODED_TEXT` in `REFERENCE_RANGE.meaning` or `DV_PARAGRAPH.items`, the `relationship` of a `PARTY_RELATED` health care facility or provider location, the `reason` and `proof` of an `ATTESTATION` given as a `commit_audit`, and the `path` of a `LOCATABLE_REF` in a folder, which was written back still declaring itself a `LOCATABLE_REF`. A record committed after such a read does not hold them. `A-101`'s check builds each class in its own place and never a subclass in its parent's. Found 2027-01-01 by building documents from openEHR's ITS-JSON schemas for RM 1.1.0 and reading them. | **fixed** 2027-01-01 (`J9.18`): each is refused, naming the attribute, and `openehr-assets/tests/rm_attributes.rs` now writes every subclass into every place its parent is declared. Not released. Carrying them instead is not done |
| A-203 | Low | `EHR.contributions` is mandatory in openEHR's ITS-JSON schema for RM 1.1.0, and `J9.11` omits an empty list, so an `EHR` with none does not validate. The service's `GET /ehr` lists no contributions or compositions whatever the record holds, since a store keeps no reference lists on the `EHR`. Found 2027-01-01 by validating the service's responses against the schemas. | **open**: writing `[]` would be right for an `EHR` that has none and would claim the same of every record the service serves. It needs the store to say which contributions a record has |
| A-204 | Low | A reference kept whatever `_type` its document declared and wrote it again: an `OBJECT_REF`, `PARTY_REF`, `LOCATABLE_REF` or `ACCESS_GROUP_REF` read with `"_type": "BOGUS"` was written with it, where `J9.10` asks for the canonical form. Every place with an abstract declared type refuses such a tag, as `J9.7` asks. Found 2027-01-01 by corrupting each tag in documents built from openEHR's ITS-JSON schemas (corpus run 28). | **fixed** 2027-01-01: a tag that names neither the class nor a subclass of it is ignored. Not released |


---

## A-01 — Three quantity rules came from secondary sources

**Severity:** Medium. **Status:** fixed — two of the three were wrong.
**Requirements:** `D3.20`, `D3.20a`, `D3.21`, `D3.21a`, `D3.22`, `D3.23a`,
`D3.24a`, `D3.24b`.

**What was found.** The rendered RM 1.1.0 Data Types page omits its
class-definition tables — the specification sources `include::` them from a UML
export generated at build time and absent from the repository, and the `.mdzip`
model is binary. Three rules had therefore been written from the class
*descriptions* and from implementation practice. The invariants were eventually
read from the **Release 1.0.2 publication** (Rev 2.1.1, 20 Nov 2008,
§6.2.1–6.2.12), and the amendment record checked for every change since (see
§3, *Where the quantity invariants come from*).

Two of the three were wrong, both in the direction that **rejects conformant
data**:

| Rule | Was | openEHR says |
| --- | --- | --- |
| `DV_QUANTITY.precision` | `>= 0` | `Precision_valid: precision >= -1` — `-1` is the stated "unlimited decimal places" |
| `DV_PROPORTION.precision` | an integral *kind* forbids a non-zero precision | `Precision_validity: precision = 0 implies is_integral` — the other direction entirely |
| `magnitude_status` | `{=, <, >, <=, >=, ~}` | the same six, confirmed verbatim |

Reading the tables also surfaced four rules that were simply **missing**:

- `DV_AMOUNT.Accuracy_is_percent_validity` — an accuracy of `0` must not be
  flagged as a percentage; `0` means 100% accurate and "0%" reads as the
  opposite.
- `DV_AMOUNT.unknown_accuracy_value` — `-1.0` records "accuracy not measured".
  Nothing in the crate honoured it, so `-1` would have been read as an error of
  minus one.
- `DV_ORDERED.Normal_status_validity` — the abnormal flag must come from the
  openEHR code set. A renderer prints it verbatim beside a result.
- `DV_ORDERED.Normal_range_and_status_consistency` — `N` if and only if the
  value is inside its normal range. This is the one that matters clinically: it
  is exactly the case where a result arrives from one system and its flag from
  another, and a clinician sees a normal flag beside a potassium of 9.9.

**Fix.** All seven rules are now implemented and each has a test that names the
failure it guards. `DvQuantity::UNLIMITED_PRECISION` and
`DvQuantity::UNKNOWN_ACCURACY` name the two sentinels rather than leaving them
as bare numbers, and the two `DV_ORDERED` invariants are checked by
[`crate::validation`] because the second is a relationship between attributes
rather than a property of one.

**Residual.** One inference is not read from a source: `DV_SCALE`, new in
1.1.0, is taken to inherit `DV_ORDERED`'s invariants unchanged. It is a
`DV_ORDERED` descendant and the amendment record describes it as `DV_ORDINAL`
with a `Real` value, so the inference is a short one — but it is an inference,
and it is recorded rather than assumed.

**What this finding is really evidence of.** The two wrong rules were both
plausible, both written by someone reading the prose carefully, and neither
would have failed a test written by the same person from the same reading. The
only thing that found them was going back to a primary source. That is the
argument for `C0.3`.

---

## A-02 — ISO 8601 basic format is refused

**Severity:** Low. **Requirement:** `D3.13a`, which records the decision.

`20240517` and `T091500` are valid ISO 8601 and are refused. Accepting four
bare digits would make `2024` ambiguous between a year and a basic-format
fragment.

**Consequence:** an instance converted from a system that emits basic format
fails to parse, with a clear error, at the boundary.

**To close, if it should be closed:** accept basic format only where the length
is unambiguous, and never for a bare four-digit string. Recorded here rather
than left for a reader to discover from a rejection.

**Corrected 2026-09-05, running the JSON half of `tasks.md`'s external-corpus
item** (`tests/json_corpus.rs`): this finding, and `D3.13a`'s own text, both
originally gave a second ground alongside the ambiguity argument — that the
basic format "does not appear in openEHR canonical JSON". That claim was
false, and checkable: `EHRbase`'s own reference test corpus writes
`DV_DATE.value` as `"20190114"` in three real, ordinary fixtures
(`all_types_no_multimedia.json` and two siblings, `openehr/spec/
json_corpus.md`), not the corpus's own deliberately-invalid files. The false
sentence is withdrawn from both this finding and `D3.13a`'s requirement text,
in place — `C0.5`: neither id is renumbered for a text correction. The
ambiguity argument is untouched and is now the *only* stated ground for this
decision, which sharpens rather than resolves the "to close" question above:
whether `2024` (a bare year, four digits) is genuinely confusable with
`20240517` (a full basic-format date, eight digits) under any real reading,
or whether the ambiguity was only ever a concern about the *general* basic
format family and not about the specific eight-digit case three real files
now ask for. Still open, and still not this finding's decision to make
unilaterally.

**Added 2026-12-12.** The refusal departs from a BASE recommendation: BASE
Release 1.2.0 *Foundation Types* §6.2 says "both forms should be supported"
while strongly recommending the extended form for writing. A *should*, not a
*must*; recorded in [`ambiguities.md`](ambiguities.md), where the question
of whether it binds a canonical-JSON reader is written down for upstream.

---

## A-03 — Reading a composition cost more stack than a test thread has

**Severity:** Medium. **Status:** fixed; residual documented.
**Requirements:** `J9.15`, `S1.15`.

**What was found.** Deserializing even a *minimal* `COMPOSITION` overflowed the
2 MiB stack Rust gives a spawned thread, in a debug build. `cargo test` runs
every test on a spawned thread, so this was not an edge case: a caller's own
test suite would have aborted with a stack overflow the first time it read a
composition. It surfaced when the README's own fragments were made into tests
(`tests/readme.rs`) — the first document small enough that nobody would have
suspected it.

**Cause.** `#[serde(flatten)]` and internally tagged enums both make serde
generate a `visit_map` holding an `Option<T>` local per field, and flattening
composes them: an `ENTRY` carries three flattened attribute groups, each
embedding types that reach `DATA_VALUE` — a 22-variant enum. In an unoptimized
build the locals are not coalesced, so the frames multiply down the tree.

**Fix.** The heavy *optional* fields on the hot path were boxed:
`LocatableAttrs::archetype_details` and `feeder_audit`, `Element::value`,
`EVENT::state`, `HISTORY::summary`, `COMPOSITION::context`,
`EHR_STATUS::other_details`, `EVENT_CONTEXT::other_context`,
`ENTRY::provider`, `CARE_ENTRY::protocol`, and `OBSERVATION::state`. Each trades
an allocation on a field that is absent from most nodes for a stack cost paid on
every node of every document.

**Measured**, 2026-07-31 on `rustc 1.96.1`, debug profile, by binary-searching an
explicit `stack_size` per type with each probe in its own `#[inline(never)]`
function — the last detail matters, because a debug frame is sized for the union
of all branches and an earlier measurement that dispatched inside one function
reported a uniform 1 MiB for everything, including
`serde_json::from_str::<u32>`:

| Type | Before | After |
| --- | --- | --- |
| `LocatableAttrs` | 128 KiB | 24 KiB |
| `ELEMENT` | 192 KiB | 48 KiB |
| `ITEM_STRUCTURE` | 384 KiB | 96 KiB |
| `ENTRY` (`EVALUATION`) | 1024 KiB | 192 KiB |
| `COMPOSITION` (minimal) | 2048 KiB | 256 KiB |
| the ~10 KB fixture in `tests/canonical_json.rs` | > 2048 KiB | 768 KiB |

`tests/canonical_json.rs::reading_a_composition_stays_within_a_small_stack`
guards the result at a 1 MiB ceiling, so a regression fails there rather than in
a user's CI.

**What remains open.** The cost is still a function of document depth and build
profile, and it is still unbounded (`S1.15`): a caller reading **untrusted**
documents must bound depth at the edge, because unbounded nesting is a
denial-of-service vector in every recursive-descent reader. Two earlier changes
made for the same reason are also still in place and were not sufficient on
their own: two intermediate `serde_json::Value` round trips were removed from
the `Text` and `PARTY_PROXY` readers, and `ContentItem`'s tagged-plus-untagged
encoding was replaced with one flat six-way dispatch.

---

## A-04 — Reference ranges were not navigable by path

**Severity:** Low. **Status:** fixed. **Requirements:** `Q12.7a`, `Q12.7b`.

`normal_range`, `other_reference_ranges`, and `normal_status` were modelled,
serialized, and round-tripped, and the path navigator would not walk into them:
a path into an interval bound needs `lower`/`upper` steps that were not defined.
AQL addressing a reference range therefore parsed and would not have resolved.

**Why it mattered more than it looked.** "Results outside their own normal
range" is a population query clinicians actually ask, and it is precisely the
one that needs `…/value/normal_range/upper/magnitude`.

**Fix.** `Node` gained `Interval`, `ReferenceRange`, and `PlainText` variants;
the three `DV_ORDERED` attributes are resolved once for all five ordered
classes rather than per class — five chances to omit one, taken away.

---

## A-05 — AQL re-rendering differs cosmetically from its input

**Severity:** Low. **Requirement:** `Q12.15` is satisfied; this is about the
text, not the meaning.

**Status:** classified 2026-12-14.

`AqlQuery`'s `Display` writes `[ehr_id/value = $ehrUid]` where the input had
`[ehr_id/value=$ehrUid]`, and until 2026-12-14 it also parenthesised every
boolean group and every right operand of `CONTAINS` — the everyday query
rendered as `EHR e CONTAINS (COMPOSITION c CONTAINS OBSERVATION o)`.
The rendered text re-parses to an equal query, which is what `Q12.15` requires,
so this is a normalisation and not a defect — recorded because a caller
round-tripping query text for storage will see it and should not have to guess
whether it matters.

The parentheses are now rendered only where the parser needs them: in
`WHERE`, around an operand that binds looser than its operator (or, on the
right, no tighter, since `AND` and `OR` associate left); in `FROM`, around a
left operand that is not a bare class, since every right operand is read to
the end of the clause. `aql::tests::a_rendering_parenthesises_only_where_the_grammar_needs_it`
pins each case and its reparse. The spacing around operators stays: it is one
canonical form, and a caller comparing query texts should compare parsed
queries instead.

**Evidence:** run `cargo run --example 03_paths_and_aql` and compare the
`normalised:` line with `QUERY`.

---

## A-06 — 54 requirements were implemented with no test

**Severity:** Medium. **Status:** fixed. **Requirement:** `T13.1`.

The matrix marked 54 of 269 requirements `?`: the code appeared to implement
them and nothing would have failed if the implementation were removed. Most of
them were **rejections** — a constructor refusing something openEHR forbids —
which is the worst kind of untested code, because the failure mode is silent.
The check stops working, nothing errors, and invalid clinical data is accepted
and stored.

**Fix.** `tests/invariants.rs` adds 29 tests covering 41 of them, each asserting
**both** directions — the invalid case refused and the valid one not — because a
constructor that refuses everything passes the first half. The largest is
`every_validation_check_fires_on_a_document_that_breaks_it`, which drives twelve
`L10.6` checks from JSON documents rather than from constructed values, since
validation exists precisely for data that never met a constructor (`L10.1a`).

A further 13 were **reclassified `type`** rather than tested: requirements the
compiler enforces, where a runtime test could not fail. Marking them `type`
rather than `•` keeps the verified count meaning what it says.

**Mutation verification.** Five checks were disabled one at a time and the tests
watched to fail: `DV_QUANTITY.Units_valid`, `DV_PROPORTION.Valid_denominator`,
`DV_PROPORTION.Precision_validity`, the `skip_serializing_if` that keeps `null`
out of the JSON, and the document-order walk in `validation`. All five were
detected — but **two initially reported "survived" and had never applied**,
because the substitution silently failed to match. A mutation that does not
mutate is a false negative, and the technique needs the mutation itself
verified. That is now noted in `T13.2`.

**What remains.** Three requirements are still `?`, and the reasons differ: a
constant-time comparison nobody has timed (`X11.12`), an error path that cannot
be provoked (`X11.24`, now **A-10**), and the fact that mutation verification is
five checks rather than a policy (`T13.2`, part of **A-09**).

---

## A-07 — `COMPOSITION` persistent/context invariant was not implemented

**Severity:** Low. **Status:** fixed — the uncertainty was mine, not the
specification's. **Requirements:** `E6.6a`, `E6.6b`, `E6.3a`, `E6.7a`,
`E6.12a`.

**What the finding claimed.** That RM 1.0.2 and 1.1.0 disagreed about whether a
persistent composition may carry an `EVENT_CONTEXT`, so neither rule could be
enforced.

**What was actually true.** They do not disagree. Reading the 1.0.2 class table
(*EHR Information Model*, Rev 5.1.1, §5.4.1) gives the formal invariant —
`Is_persistent_validity: is_persistent implies context = Void` — and the prose
two sections earlier says the same thing in words: *"Persistent Compositions do
not have an Event context."* The EHR amendment record shows nothing after 5.1.1
touching it. The 1.1.0 narrative sentence I had read as a relaxation
("optional for persistent composition updates") is about **when an event
context is used at all**, not about persistent compositions specifically. The
misreading was mine.

**What reading the tables also found.** Four more invariants missing, none of
them related to the original question:

| Invariant | Was |
| --- | --- |
| `COMPOSITION.Is_archetype_root` | not enforced |
| `EHR_STATUS.Is_archetype_root` | not enforced |
| `EVENT_CONTEXT.location_valid` | an empty location was accepted |
| `COMPOSITION.Language_valid`, `Territory_valid` | not enforced, and not declared |

The first two are now checked by validation; the third is refused by the
constructor and reported by validation; the fourth is a **declared**
non-enforcement (`E6.7a`) — the code sets are external and out of scope
(`S1.10`), which is a legitimate position but only once it is written down
(`C0.12`).

**Evidence the checks work.** Adding `Is_archetype_root` immediately failed five
of this crate's own fixtures, in `validation`, `redact`, `guarantees`,
`canonical_json`, and the crate-level doctest — every one of them a
`COMPOSITION` built without `archetype_details`. They were wrong and had been
wrong since they were written.

---

## A-08 — The `property` and `extract_*` terminology groups are not carried

**Severity:** Low.

`src/terminology.rs` carries sixteen of the twenty groups in
`openehr_terminology.xml`. Absent are `property` (about seventy physical
property codes, used by archetypes rather than by the Reference Model) and the
three `extract_*` groups, which belong to the EHR Extract model that is out of
scope (`S1.6`).

**Consequence:** a caller validating `DV_QUANTITY` against the openEHR property
vocabulary has to supply it. Nothing in the Reference Model refers to these
codes, so nothing in this crate reports them as unknown.

**To close, if wanted:** transcribe the `property` group. The `extract_*` groups
should stay out while `S1.6` stands — shipping their codes would imply support
for a model this crate cannot build.

---

## A-09 — No property-based or fuzz testing

**Severity:** Low.

Every test is example-based. The parsers most likely to reward fuzzing are the
ISO 8601 reader, the path parser, and the AQL lexer — all three take
attacker-influenced text and all three are hand-written.

**What exists instead:** the round-trip property is asserted over one broad
fixture (`T13.4`), and each parser has an explicit rejection test enumerating
near-misses.

**To close:** add `proptest` round-trip properties for the ISO 8601 types and
`cargo-fuzz` targets for the three parsers. Neither is in the dependency tree
today, and adding either is a supply-chain decision rather than a code change.

---


**Amended 2026-08-03 — mutation testing, measured.** `T13.2` has said since it
was written that mutation verification is "not systematic": four checks in
`tests/invariants.rs` and one in `validation` had been mutated by hand, and the
rest of the suite had not. This session added roughly fifteen more by hand, one
per change, which is evidence and still not systematic.

`cargo-mutants` was run over `security/audit_chain.rs` — the module carrying the
tamper-evidence chain, and the one where a weak test is worth the most.

| Run | Missed | Caught | Unviable |
| --- | --- | --- | --- |
| Before | **40** | 27 | 13 |
| After | **1** | 66 | 13 |

**What it found, which reading had not.** The largest cluster of survivors was
arithmetic inside the hex codecs — every `*`, `/`, `%` and `+` in
`hex_bytes`/`hex_vec` could be changed without a test noticing, because
**nothing in the crate had ever put a `Chain` through serde**. A digest or a tag
is what a chain *is*; a codec that drops a nibble drops the evidence. Four tests
closed it: a keyed chain through JSON, malformed hex refused, key ids selecting
keys, and a digest displaying as hex.

**What it found about coverage itself.** `Chain::from_stored` and
`Chain::resume_from` both survived being replaced with `Default::default()`,
because their only callers are in `openehr-store` and `cargo mutants` runs the
tests of the crate it mutates. A cross-crate caller is not coverage of this
crate — the `openehr-sqlite` tamper tests exercise both paths and could not have
caught a regression here.

**The one survivor.** `Debug for Mac` replaced with `Ok(())` prints nothing,
which is *safer* than what it does now, and pinning exact `Debug` output would
freeze formatting for no benefit. Recorded rather than chased.

**The blind spot, applied.** The cross-crate caveat above was then used as a
lead rather than a footnote, on the most safety-critical code written this
session: `openehr_store::integrity`, the detector `M3.16d` requires. Its tests
all live in `openehr-sqlite/tests/tamper.rs`.

| Run | Missed | Caught |
| --- | --- | --- |
| Before | **15 of 15 viable** | 0 |
| After | 0 | **15** |

Nothing in `openehr-store` caught anything. `is_breach` could return `true` for
every verdict, `is_intact` either constant, the content-digest comparison could
be inverted, and every match arm could be deleted, with that crate's suite
green. The engine tests would have caught each — in another crate's job, after
this one reported success.

A conformance suite shared by engines is the right home for *engine* behaviour.
This file is pure logic and needs no engine, and it now has seven unit tests
beside it.

**It also found dead code.** `verify_versions` began with an early return for an
empty slice, which made the `ChainStatus::Empty` arm below unreachable —
deleting that arm changed nothing, which is how the mutant survived. Removed:
an empty slice hashes nothing, builds an empty chain, and `verify` reports
`Empty`. One path instead of two saying the same thing.

**Four modules, and the pattern holds.**

| Module | Missed before | After | What the survivors were |
| --- | --- | --- | --- |
| `openehr/security/audit_chain.rs` | 40 of 67 | 1 | nothing had put a `Chain` through serde |
| `openehr-store/integrity.rs` | **15 of 15** | 0 | every test was in `openehr-sqlite` |
| `openehr-store/record.rs` | 4 of 6 | 0 | `M3.34` and half of `D-07` asserted on one side only |
| `openehr-store/dialect.rs` | 25 of 27 | 5 | the shared generator is only run by the six engine crates |
| `openehr-axa/auth.rs` | 0 of 6 | 0 | already covered; the module was written test-first with mutation checks |
| `openehr-axa/controllers/` | 6 of 36 | 0 | an endpoint with no test at all, and the status mapping |
| `openehr/validation.rs` | 25 of 115 | 9 | three whole `visit` bodies removable, two of them added the day before |
| `openehr-axa/access.rs` | 1 of 4 | 0 | a public accessor with no caller |
| `openehr-sqlite/store.rs` | 9 of 28 | 1 | `create_contribution` could write nothing |
| `openehr/security/redact.rs` | 8 of 33 | 0 | two of three redaction rule kinds had no test |
| `openehr/security/access.rs` | 6 of 20 | 1 | the `EHR_ACCESS` accessors |
| `openehr/security/canonical.rs` | 1 of 13 | 0 | nothing canonicalised an **array** |
| `openehr/aql.rs` + `openehr/path.rs` | **115 of 435** | 4, all equivalent | the query surface: fifty navigation-table arms, the whole path parser |
| `openehr/base/iso8601.rs` + `object_id.rs` | **95 of 510** | 2 | `days_from_civil`, `DURATION` ordering, the offset parser, the identifier grammars |
| `openehr/rm/common.rs` + `data_types/quantity.rs` | **72 of 386** | 1, equivalent | the change-control envelope's accessors, and the clinical markers |
| `openehr/rm/ehr.rs` + `rm/data_structures.rs` | **59 of 313** | **0** | `EHR_STATUS`'s two flags, and a duplicated calendar (`A-33`) |
| `openehr/rm/data_types/{text,encapsulated,basic}.rs` + `base/interval.rs` | **53 of 228** | **3, all equivalent** | `EncapsulatedAttrs` was unreachable (`A-34`); `Interval::contains`'s strict comparison |
| `openehr/rm/demographic.rs` + `terminology.rs` + `base/{object_ref,uid}.rs` | **49 of 148** | **0** | `ObjectRef::is_local`, `Role::was_held_on` — closes `openehr`'s measurable surface |
| five engine crates: `src/lib.rs` (`postgresql`, `mysql`, `mariadb`, `mssql`, `oracle`) | 20 of 59 | **0** | `Dialect::name` and `append_only_sql` were unchecked in all five |
| `openehr-sqlite/dialect.rs` | 2 of 10 | **0** | `Dialect::name`, same as the five above |
| `openehr-axa/app.rs` + `tasks.rs` + `views.rs` | 4 of 25 | 1, structural | `App::before_run` never installed anything under test — see below |

`record.rs` is the one worth reading twice. A test called
`the_attributes_that_used_to_be_dropped_are_persisted` existed, named for
`D-07`, and asserted two of the four attributes that finding restored — the two
that do not go through `encode_if_any`. Replacing that function with `Ok(None)`
dropped the other two and the test stayed green: the defect `D-07` is about,
reachable again with one edit, under a test named after it.

And `party_name` could return `Some("xyzzy")` for every party without failing
anything, while `M3.34` — an anonymous committer stored as `NULL`, so that a
privacy decision does not become a data-quality problem someone later cleans
up — was marked **•** in the conformance matrix.

`openehr-axa` is the counter-example that makes the pattern legible. `auth.rs`
missed **nothing** on the first run — it is the one module written test-first,
with a mutation check per guarantee. The controllers missed six, and the
sharpest was `contribution::routes` returning `Default::default()`: an endpoint
added earlier this session, wired into the router, documented in the README, and
**never called by a test**. Every other test passed with it removed.

The other two were the `hex` helper rendering every chain digest as an empty
string — a response claiming a digest of `""`, which a reader compares against a
witness and finds equal — and three arms of `status_for`, where a duplicate
commit would answer `500` instead of `409` and tell a caller to retry when it
should re-read.

`validation.rs` is where this session's invariant work lives, so it is the run
that matters most, and it found three `Validate` impls whose **entire body**
could be replaced with `()` while `openehr` stayed green.

- `Version<T>` — `A-23`'s fix. Its tests are in `openehr-axa` and
  `openehr-sqlite`, so the remedy for a High finding was removable without this
  crate noticing.
- `EhrAccess` and `Party` — added the day before, **with no test at all**. Not
  cross-crate coverage; none. Reading the diff had not shown it, including by
  the person who wrote it.

It also found that `Section`, `ContentItem` and `Event` could each stop
descending: every test put its entry directly in `content` and its element
directly in a tree, so the two nesting paths a real composition uses were never
walked. And `check_ordered` ran only for `DV_QUANTITY` — a `DV_COUNT` with a
normal status outside openEHR's code set is a result a renderer shows verbatim
beside a number, and nothing checked it.

Nine survive. Four are the `Range_is_simple` variant arms, which need a
reference range whose endpoint is itself an ordered value carrying reference
ranges; the rest are boolean operators and one boundary. Recorded rather than
chased.

The security modules produced two findings worth naming, and one methodological
correction.

**Redaction had one rule kind tested of three.** Every test used
`RedactionRule::node_id`, so the arms matching by **name** and by **archetype
root** could each be inverted with the suite green. Redaction is the
PHI-withholding mechanism (`X11.24`, `X11.25`); two thirds of its vocabulary
unexercised is not a coverage statistic but a rule nobody has watched work.

**Nothing canonicalised an array.** The separator's `i > 0` could become
`i < 0` — emitting no commas, producing `[1 2 3]` — and no test noticed. A
`COMPOSITION` is arrays most of the way down, and every digest in the system is
taken over these bytes (`db:M3.16`), so a broken separator breaks the chain and
the checkpoint together.

**The correction.** A survivor in `matches_element` looked like a live
PHI-disclosure bug, so it was reproduced by hand — and the hand-applied mutation
*did* fail the suite, which suggested `cargo mutants` was reporting falsely.
It was not. The mutation was on line 262, which is the `Name` arm; the
hand-edit had changed the `NodeId` arm on the line above. The tool was right and
the reproduction was wrong. Checking that before writing it up cost ten minutes
and would have cost a false finding in this register.

Redaction also turned out to depend on shape rather than `_type`: this crate
does not tag a bare `ELEMENT`, measured rather than assumed, so `is_element`'s
structural fallback is the path every `ITEM_SINGLE` takes and was untested.

**The query surface was the largest untested area in the crate** — 115
survivors of 435, more than every other module measured so far put together
(`A-28`). Three things came out of closing it, and only the first is a test.

*Fifty were arms of the navigation table.* `Node::children` answers an
attribute a class does not have with an empty vector, deliberately, so that a
wrong attribute is `NoMatch` rather than an error. The consequence is that
losing an arm is **silent**: the path stops resolving, an AQL query returns no
rows, and an empty result set reads as "there is no such record". Two
table-driven tests now state every navigable attribute of every data value and
every structural node, which is also the first place a reader can see what the
path language actually reaches.

*Writing those fixtures found a defect the mutant only pointed at.*
`ordered_attrs_of` listed five classes. The four temporal types implement
`DvOrdered` and carry `OrderedAttrs` like any other, so a normal range on a
`DV_DATE` was unreachable by path although the model held it — against
`Q12.7a`, whose stated purpose is the query "results outside their own normal
range" (`A-29`). The mutation report said one arm was untested; the fixture is
what read the list.

*Two survivors were proofs rather than gaps.* `Parser::integer`'s `v >= 0`
could become `true` because it is unreachable: a numeric token starts only at an
ASCII digit and `-` is not in the symbol table, so **AQL here cannot express a
negative literal at all** (`A-27`, declared as `Q12.9b`). And no bracketed
predicate may be a bare word (`Q12.9c`; a node id is read as a condition since
`A-30` was fixed) — which is what makes those cases evidence, because widening either `&&` in `Parser::predicate` accepts them
*as archetype ids*, and `archetype_ids()` is what an authorisation check reads
before a query runs (`Q12.13`).

**Four survivors remain, and each was checked rather than left.** All four are
equivalent mutants — no test could distinguish them — and the reason is recorded
here because an unexplained survivor and an impossible one look identical in a
report:

| Survivor | Why no test can see it |
| --- | --- |
| `aql.rs:958` `v >= 0` → `true` | unreachable: the lexer never emits a negative integer (`A-27`) |
| `path.rs:166` `\|\|` → `&&` | both `""` and `"/"` reach the same empty-segment result by the ordinary path; the early return is a shortcut, not a decision |
| `path.rs:195` `+=` → `-=` | `i` is the index of `[`, and an empty attribute name is already refused, so `open >= 1` and the character before `[` is part of an attribute name — never a quote. The scan arrives at `open + 1` with the same state |
| `path.rs:195` `+=` → `*=` | `i * 1 == i`: the scan starts at `[` instead of past it, and `[` is not a quote either |

Each was confirmed by applying it and running a probe over the parser, not by
reading. That is the same standard the rest of this register holds, and the one
time it was skipped a survivor was nearly reported as a live PHI-disclosure bug
(below).

**The parsers of untrusted input came next**, and the shape of what was
missing repeated: the tests exercised each function on inputs where most of its
arithmetic cancels.

*`days_from_civil` had every operation free* — the era division, the `y - 399`
correction for negative years, the day-of-year term. It is reachable only
through `diff_seconds`, and every existing test differenced two dates in the
same era on the same side of the epoch, which is precisely where those terms
cancel. This is the conversion behind the derived UTC column that `db:P6.14`
requires time-ranged queries to use, so a wrong day is a query that returns the
wrong encounters and says nothing. The replacement table's values come from
Python's `datetime`; a table generated by running the function under test would
confirm only that it still does what it did.

*The same for `Duration::approx_seconds`*, where a flipped sign made `P2W`
shorter than `P1W`, and for `Time::millis_local`, whose fraction padding meant
`.5` could be read as smaller than `.499`.

*And for the offset parser*, which is where `A-16` lived: nineteen mutants, the
sign among them. A flipped sign on `-05:00` is a ten-hour error in a stored
clinical timestamp.

*Five of the nine survived the first round of tests too*, and the reason is the
one worth remembering: `days_from_civil` is private and its only caller
**differences** two of its results. A difference cancels every constant, so
`+ day - 1` could become `+ day + 1` and `- 719_468` could become `+ 719_468`
— shifting every date by the same amount — and no comparison could tell. The
fix was to call the function directly from the module's own test, which is
possible and was simply not done. Testing a function only through the caller
that cancels half of it is a coverage measurement that flatters itself.

The same round found that no test reached a **negative** `y`: `0001-01-01`
gives `y = 0`, which is still the non-negative branch, so the `y - 399`
correction that keeps the era division truncating the right way was never
exercised. `datetime` cannot represent year 0; those rows come from their
year-400 counterparts less one 400-year cycle of 146,097 days, which is exact
by construction and was checked against a representable pair.

And in `Time::millis_local`, comparing `09:00:00` with `09:01:00` cannot tell
`m * 60_000` from `m + 60_000` — addition is monotonic too, so the ordering is
unchanged. Only a pair that crosses a component boundary, like `00:02:00`
against `00:00:59`, tests the *scale* of a term rather than its direction.

*A third round found the `DURATION` ordering untested altogether.* Seven
mutants lived in `partial_cmp`, including the guard that **refuses** to order
`P1M` against `P30D`. That refusal is the point of the impl — a month is 28 to
31 days, so there is no order without a calendar anchor — and answering `Equal`
because the approximations agree would sort a medication interval into the
wrong place. The sign in `approx_seconds` was free too, which makes `-P1D` and
`P1D` the same length; openEHR permits negative durations (`SPECRM-96`).

*Two survivors were refused for the wrong reason rather than not refused.* A
non-numeric `VERSION_TREE_ID` component is caught again by `parse`, and a bare
`0` again by the zero check, so both guards could be inverted and the value
stayed rejected. Refusal alone could not tell them apart; only the reason
could, and the reason is what a caller is shown. Pinning it also surfaced that
`0` reports `trunk_version is 0` rather than the branch constructor's message —
correct, and previously unstated.

**Two survivors remain, and both were checked.**
`split_offset`'s `digits.len() == 2` can be `true` with no observable
difference: the `hh.len() != 2` check below it rejects everything the widened
arm would admit. Confirmed by applying the mutation and probing eight offset
spellings, not by reading — every result was identical. The other is a serde
`Visitor::expecting`, which only shapes the text of a deserialization error;
pinning that text would freeze a message for no benefit, the same judgement
already recorded for `Debug for Mac`.

**Writing those tests found `A-32`**, which was not a coverage gap at all: `Eq`
on these types is derived and lexical while `PartialOrd` normalised to UTC, so
`11:00:00Z` and `12:00:00+01:00` ordered `Equal` and were not `==`. That
contradicted the standard library's requirement that the two agree. First
recorded as `D3.18a` and left declared rather than fixed, on the reasoning that
both halves were load-bearing — the text *is* the stored value (`db:M3.28`),
`.5` and `.50` must round-trip, and `Hash` must agree with `Eq` — and a caller
who sorted and then `dedup`ed a collection of times got both spellings of one
instant.

**Later fixed properly, once asked to be:** `PartialOrd`/`Ord` do not have to
exist for a type at all, and removing them from `Date`, `Time`, `DateTime` and
`Duration` costs nothing that mattered — nobody needs `<` on a bare ISO 8601
value to compile, only the *comparison itself* to be available. Semantic
ordering is now the inherent method `semantic_cmp`, which returns the same
`Option<Ordering>` as before under a name that does not claim to be `Ord`. The
RM-level wrapper types (`DvDate`, `DvTime`, `DvDateTime`, `DvDuration`) keep
their own `PartialOrd` impls unchanged — they now delegate to `semantic_cmp`
internally rather than to the removed trait method — so `Interval<DvDate>`,
`ReferenceRange`, and everything built on `DvOrdered` kept compiling and kept
behaving identically. Those wrapper types have the same lexical-`Eq`-versus-
semantic-order shape one layer up and were not touched; that is a sibling gap,
not this one, and is left for whoever next has reason to look at it.

**The Reference Model classes failed a third way: nothing read them back.**
Almost every survivor in `rm/common.rs` was an *accessor returning a
constant*. The constructors here are thorough — `Basic_validity`,
`Data_valid`, `System_id_valid`, `Versions_valid` are all enforced on the way
in — but a getter could answer `None`, `""` or `"xyzzy"` on the way out and the
suite stayed green.

That matters more in this module than it would elsewhere, because these are the
fields the store projects into columns and the audit chain is taken over. A
lying accessor produces a record that reads back wrong **while its digest still
verifies**, because the digest is computed from the stored bytes and not from
what an accessor says about them (`db:M3.16d`).

The ones worth naming:

| Accessor | A constant answer means |
| --- | --- |
| `AuditDetails::is_deletion` | every version looks logically deleted |
| `OriginalVersion::data` | the same, from the other side: absent data *is* how a deletion is recorded |
| `Version::is_deleted` | as above, at the envelope |
| `VersionedObject::has_version_at_time` | a record existed before it did — the query `db:P6.11` requires |
| `PartyIdentified::identifiers`, `external_ref` | a party that satisfies `Basic_validity` reads as anonymous |
| `Contribution::versions` | a change set that changed nothing, contradicting `Versions_valid` |

**`quantity.rs` was worse in kind if not in number,** because its survivors
carry clinical meaning rather than structure:

- `MagnitudeStatus` — the `<` / `>` / `~` marker. `as_str` could return one
  wrong constant for all six variants and three `parse` arms could be deleted.
  Confusing `<` with `>` inverts what a result *means* while leaving the number
  correct: a below-detection-limit reading becomes a measured one.
- `ReferenceRange::contains` — a constant `true` reports every result as within
  its normal range. This is the machinery `A-01` already found rules missing
  from; the membership test underneath was equally unwatched.
- `DvScale::is_strictly_comparable_to` — `D3.16`. Answering `true` lets a
  pain-scale 2 order against a sedation-scale 2 as though they measured the
  same thing.
- `accuracy_is_percent` — a constant makes `±5` read as `±5%`; on a magnitude
  of 200 those differ by an order of magnitude.
- `ProportionKind::from_i32` — openEHR encodes the kind as a bare integer, so a
  deleted arm silently reinterprets `1/2` between a half, fifty percent, and
  one-in-two.

One survivor remains and it is the mutant writing itself: `PartySelf::anonymous`
replaced by `Default::default()` is the same code, because that is the whole
body of the function. The last real one was subtler — the tests read
`Version::attestations` through the enum but never `OriginalVersion::attestations`
on the concrete type, which is a *different accessor* that could still answer
nothing. Testing the wrapper is not testing what it wraps.

Note the denominator: 149 of 386 mutants here were **unviable**, meaning they
did not compile. That is generic and macro-generated code, and it makes the
usable sample 237 rather than 386 — worth knowing before reading 72 as a rate.

Three of the tests written for this were wrong before the code was: a version
with no data must be in the `DELETED` lifecycle state, `links` and
`feeder_audit` are defaults on the `Locatable` trait rather than on
`LocatableAttrs`, and `FEEDER_AUDIT.original_content` must be a
`DV_ENCAPSULATED`. All three are invariants the crate enforces correctly and the
test author did not know.

**`rm/ehr.rs` and `rm/data_structures.rs` repeated the accessor pattern, and
added two findings of their own.**

*`EhrStatus::is_queryable` could answer `true` for every record.* That is not a
descriptive field: `is_queryable = false` means the record must not appear in
population queries, because a patient or organisation excluded it. An accessor
that always says `true` **discloses a record that opted out**, and nothing
downstream can detect it. `is_modifiable` was equally free in both directions —
a constant `true` admits writes to a closed record, a constant `false` refuses
every write. All four combinations are now asserted, so neither flag can be a
constant nor be answering the other's field.

*The Gregorian leap rule existed twice* — `base::iso8601` and
`rm::data_structures`, byte-identical but for the fallback arm, and the second
copy had never been run by any test. That is `W-01` one level down: a calendar
rule fixed in one of two copies is a rule that disagrees with itself. Recorded
as `A-33` and consolidated to one `pub(crate)` implementation rather than
tested twice. The arithmetic that copy existed for —
`IntervalEvent::interval_start_time`, which computes when a measurement window
opened — had all fifteen of its mutants surviving, and is now tested against
hand-computed dates including `1900-03-01` (the century exception) and
`2000-03-01`.

Three more worth naming. `Item::type_name` could return one wrong constant for
both variants, and it is what goes into `_type` in canonical JSON — so a
`CLUSTER` would deserialize as an `ELEMENT`, under a digest that still
verifies. `ItemList::named_item`'s `==` could be `!=`, returning the first
element that is *not* the one asked for; the method matches on runtime name
rather than node id precisely because a list built from a repeating archetype
node shares one node id across every item, so the test gives three elements the
same `at0001`. And `History::is_period_consistent` must distinguish `None` from
`Some(false)`: a series *declared* periodic whose samples are off the period
will be resampled or graphed wrongly by anything that trusts the declaration.

**A structural note.** Several optional attributes have **no builder at all** —
`IntervalEvent::state`, `Folder::details`, `CareEntryAttrs::guideline_id`,
`FeederAuditDetails::version_id`. The crate can read records it cannot
construct. That is legitimate for round-tripping, but it means those paths are
reachable only through deserialization, and a test that only builds objects
will never touch them. Each is now covered through JSON.

**Two of the survivors were gaps in the first round of tests, not in the code.**
The seconds term of `subtract_seconds` survived because every event time in the
new table ended `:00` — added to zero, `+` and `-` are the same. And
`Folder::details` survived because only its absent case was asserted. Asserting
`None` is half a test.

**The last four `openehr` modules turned up one accessor that did not exist at
all.** `lib:A-34`: `DV_ENCAPSULATED`'s `charset` and `language` were preserved
across a round trip and **unreadable**. `EncapsulatedAttrs` is exported and both
its accessors exist, but neither `DvMultimedia` nor `DvParsable` returned one —
a caller holding either type had no way to ask what character set or language
it declared. This was not found by reading; it was found by trying to write a
test and discovering there was nowhere to call it from. Fixed with an
`encapsulated()` accessor on both types.

`Interval::contains`'s strict-exclusive-bound comparison (`value < hi`) had
survived becoming `value > hi`, because the only existing test checked the
value *equal to* the excluded bound — which both comparisons reject identically.
A value strictly inside the range is what tells them apart, and this is the
membership test `ReferenceRange::contains` delegates to (found closing
`rm/common.rs` two rounds earlier), so a flipped comparison here silently
inverts which results read as abnormal.

The rest repeated the now-familiar pattern: `DvIdentifier`'s `id_type`,
`issuer`, `assigner` (the fields that route a national identifier to the right
authority's namespace), `TermMapping`'s three predicates (`is_broader`,
`is_equivalent`, `is_narrower` — what an ICD-10 crosswalk claims about a
mapped SNOMED CT code), and several `Display` impls that could print nothing.

Three survivors remain in `base64::{encode,decode}`, where `|` could become
`^`: both operators agree because the implementation always assembles bits
into disjoint, non-overlapping ranges, which is what the algorithm is.

**The last four `openehr` modules closed out the crate's measurable surface,
and repeated the accessor pattern once more.** `terminology.rs` — the code-set
lookups everything else depends on — came through with **zero** survivors,
consistent with being exercised by every other module's tests.

The two worth naming: `ObjectRef::is_local` could be a constant or have its
comparison inverted. This is the flag an access-control decision reads first —
a reference into this system's own identifier space is one the system can
resolve and enforce policy on; a foreign one is not. And `Role::was_held_on`
could answer a constant — the predicate behind "was this person the on-call
registrar at the time?", where a wrong answer is a wrongly attributed
signature. It joins `Capability::was_valid_on`, already tested, as the same
question asked of a role rather than a credential.

Also closed: `Party::type_name` — one wrong constant for any of the five
variants would deserialize a `PERSON` as an `ORGANISATION` under a digest that
still verifies — and `Uuid`'s `Hash`, which could be replaced with a no-op.
`Hash` has to agree with the type's hand-written case-insensitive `PartialEq`,
or a `HashSet` keyed on an `OBJECT_ID` silently gains a duplicate entry per
case spelling of what is really one identity; the test proves the point with
an actual `HashSet`.

**Two of the survivors from the first pass were gaps in the tests, not the
code, and both repeat lessons from earlier in this register.** The first
`Uuid::hash` test used a `HashSet` and could not distinguish a real hash from a
no-op: `HashSet` correctness only requires equal keys to hash equal, so a
constant hash is pathological but not wrong, and lookup still works via `Eq`.
Fixed by hashing through `DefaultHasher` directly and comparing the digests.
And four `demographic.rs` accessors — `Capability::time_validity`,
`PartyRelationship::details`, `PartyAttrs::details`, `Role::time_validity` —
had only their absent case asserted, the same "asserting `None` is half a
test" mistake recorded during the `rm/ehr.rs` round.

**Mutation testing then moved outside `openehr` for the first time, into
`openehr-store` and the five schema-level engine crates.** `openehr-store`'s
`schema.rs`, `store.rs` and `error.rs` turned out to have almost no mutable
surface: `schema.rs` is the shared table layout declared as `const` data plus
six tests asserting invariants over it, `store.rs` is a bare trait with no
method bodies, and `error.rs` is thiserror-derived enums. `conformance.rs` —
the actual logic, the suite every engine runs — was deliberately not measured
*from this crate*, because nothing in `openehr-store`'s own test target calls
it; it is a library function the engine crates consume as a dev-dependency,
and mutating it here would report "untested" for code that `openehr-sqlite`'s
own run already exercises. Recorded rather than silently skipped.

**Every one of the five schema-level dialects — `postgresql`, `mysql`,
`mariadb`, `mssql`, `oracle` — had the same two blind spots**, and finding them
identical five times is itself the finding: `Dialect::name()` is used only
inside `conformance::check_dialect`'s panic messages, never compared against
anything, so it could return `""` in every dialect and nothing would notice.
And `append_only_sql` — the SQL enforcing `V8.10`, the rule the whole
change-control model rests on — is asserted **structurally** by the existing
golden `tests/ddl.rs` (does the DDL contain this table, this index, this
quoting) but never checked for containing an actual refusal. A generator that
emitted an empty trigger body would have passed every existing test in all
five crates.

Fixing it also exposed why the five differ: PostgreSQL and Oracle emit one
trigger covering both operations; MySQL and MariaDB emit two, because
`SIGNAL` cannot name more than one triggering event; SQL Server uses `INSTEAD
OF` rather than `AFTER`, so the refusal happens before anything is written.
Oracle's `terminator()` — the SQL*Plus block marker `
/`, not `;` — was
equally unchecked and is now pinned alongside it.

`openehr-mariadb`'s `tests/ddl.rs` is more thorough than its four siblings',
because it is the crate `W-01` was found in — the copy-of-MySQL defect — and
was hardened afterward. The other four never received the same treatment even
though the same risk applies to each of them individually (an Oracle crate
that silently started emitting MySQL types has no test here that would catch
it structurally beyond the type-spelling assertions already present). Adding
the same `name`/`append_only_sql` test to all five is a step toward that parity,
not the whole of it.

**`openehr-sqlite/dialect.rs` had the identical `name()` gap** the five
schema-only crates did, confirming the pattern is about the trait method's one
call site, not about any one crate's test discipline.

**`openehr-axa`'s `App::before_run` never actually ran in a test.**
`before_run` is the fail-closed startup path the module's own doc comment
singles out — a service that started without a working verifier would serve an
entire EHR to anyone who asked, with a green health check and no symptom
(`db:PR12.16`) — and `tests/http.rs` builds its router against a hand-populated
`AppContext`, bypassing `before_run` (and the whole `Hooks` trait) entirely. A
version that did nothing at all would have failed no test in this crate.

Testing it directly needs three environment variables (`PasetoVerifier::
from_env`, `AccessLog::from_env`, `OPENEHR_SQLITE_PATH`), and setting a
process environment variable has required `unsafe` since Rust's 2024 edition —
which this crate forbids outright (`unsafe_code = "forbid"`), with no local
override, by design. So the fix was a split, not a test-only workaround:
`before_run` now does three `from_env()` calls and one `?`-propagated error
each, then hands the results to a new private `install`, which does the part
with a consequence — putting the verifier, the access log, and the store into
`ctx.shared_store`. `install` takes its three arguments directly and is fully
tested.

**One survivor remains, and it is `before_run`'s own body**, not `install`'s:
the whole function could still be replaced with `Ok(())`, skipping all three
`from_env()` calls and the call to `install`. Closing it would mean either the
forbidden env-var mutation, or spawning the compiled binary as a long-running
server subprocess and managing its lifecycle from the test — disproportionate
for three lines whose only content is `?`-propagating three independently-
tested constructors into a function that is itself tested. Recorded rather
than forced.

`store.rs` produced the one that would have mattered most in production:
`create_contribution` could return `Ok(())` **without inserting anything** and
the entire suite passed, because nothing reads a contribution back and no later
operation depends on the row. A change set that silently vanished takes the
attribution of every version in it — `db:PR12.10` keeps a contribution's audit
distinct from its versions' precisely so one act can be traced across several
changes. It also found the untested half of `db:O10.16`: an **empty** database
predating the version table is treated as fresh, and only the populated half was
covered, so the comparison could have been `>=` and a fresh install refused.

`access.rs` produced the opposite kind of result — one survivor, and the right
answer was to **delete** rather than test. `AccessLog::path` was a public
accessor with no caller, carrying a doc comment describing a use that did not
exist. A log's location is the deployment's to know.

Two runs needed `--in-place`: `openehr-sqlite` dev-depends on its five sibling
engine crates so one test can compare all six dialects (`W-01`), and
`cargo mutants` copies a crate to a temporary directory where those relative
paths do not resolve. Worth knowing before concluding a crate cannot be
measured.

`dialect.rs` stops at 5. The remainder are branch conditions needing a third and
fourth test dialect for idempotence modes the schema does not currently use, and
the two written cover what it does.

**Residual.** Four modules of many, and not in CI: 80 mutants take two minutes
for one file, and a whole crate would be hours. `T13.2` stays **?** — what
changed is that "not systematic" is a measurement with numbers rather than an
impression, the method is written down, and its sharpest use has been aiming it
at code whose tests live in another crate.

## A-11 — the Common Information Model was implemented from prose

**Severity:** Medium. **Status:** fixed. **Requirements:** `M5.13a`, `M5.18a`,
`V8.7a`, `V8.7b`, `V8.17a`, `L10.5a`.

Opened and closed on 2026-08-01 by applying the lesson of **A-01** and **A-07**
to the one large package that had not been checked against a primary source.
Reading the *Common Information Model* (Rev 2.1.1, 20 Dec 2008) found five gaps
and one genuine contradiction in openEHR itself.

**The contradiction.** `REVISION_HISTORY`'s class table says three things about
the order of `items`:

| Where | Says |
| --- | --- |
| class *Purpose* | most-recent-**first** |
| `items` *Meaning* | most-recent-**last** |
| `most_recent_version` postcondition | `items.**last**.version_id.value` |

This crate had implemented most-recent-first, from the Purpose line and from the
rendered narrative. Two of the three sources say last, and one of those two is
executable, so the crate now follows the postcondition. A caller rendering an
audit trail from the other sentence gets it backwards — and gets it backwards
silently, because both orders look plausible.

**The four missing checks**, all of the same shape: an attribute openEHR binds
to a terminology group *when it happens to be coded* —
`PARTY_RELATED.relationship` (`Relationship_valid`),
`PARTICIPATION.function` and `.mode` (`Function_valid`, `Mode_valid`), and
`ATTESTATION.reason` (`Reason_valid`). None was checked. The first matters most:
`relationship` is the attribute that says whom an entry is about, so an
unrecognised code means a finding may be attributed to the wrong person.

The check is deliberately conditional. Applying it to a code from another
terminology would reject a SNOMED-coded participation function, which is the
commonest real case — so it fires only for openEHR's own terminology, and a
test asserts both halves.

**One misattribution.** An empty `LOCATABLE.name` was reported as
`LOCATABLE.Name_valid`; openEHR's `Name_valid` is only `name /= Void`, and an
empty name breaks `DV_TEXT.Valid_value` — reported as `Value_valid` until
`A-20` corrected the crate to openEHR's own spelling. The wrong invariant name
sends a reader to the wrong class definition, which is what `L10.4` exists to
prevent — so `L10.5a` now requires the attribution to be right.

---

## A-12 — the Data Structures model was implemented from prose

**Severity:** Medium. **Status:** fixed. **Requirements:** `R4.12a`–`R4.12c`,
`R4.15a`, and invariant-name corrections across `R4.3`, `R4.8`, `R4.11`,
`R4.12`, `R4.15`.

The last of the four Reference Model packages to be checked against a primary
source (*Data Structures Information Model*, Rev 1.7.1, 5 Nov 2008). Four for
four: the source again contradicted what had been implemented.

**A missing invariant with teeth.** `HISTORY.period_consistency` —
`is_periodic implies events.for_all (e | e.offset.to_seconds.mod(period.to_seconds) = 0)`
— was not implemented at all. A history that *declares* a period its samples do
not follow is not periodic, and software that resamples or graphs it on the
strength of that declaration draws the wrong picture with nothing in the data
looking wrong.

Implementing it required `EVENT.offset` (`time.diff(parent.origin)`), which the
crate also did not have, which in turn required exact date-time differencing —
now `DateTime::diff_seconds`, using Hinnant's civil-days algorithm and
inheriting the partial semantics of `D3.14`: an offset that is not established
yields *not answerable*, never a verdict.

**Evidence it works.** The check immediately failed this crate's own kitchen-sink
fixture, which declared `period = PT8H` over events fifteen minutes apart. The
fixture had been wrong since it was written.

**Five invariants were reported under names openEHR does not use** —
`Items_valid` for `CLUSTER.Items_non_empty`, `Value_null_flavour_valid` for
`ELEMENT.Null_flavour_indicated`, and three more. `L10.4` requires openEHR's own
invariant names precisely so a reader can find the rule in the class definition;
a name the specification does not contain fails that.

**One undeclared narrowing.** `INTERVAL_EVENT.width >= 0` is this crate's rule,
not openEHR's. Now declared (`R4.15a`) with what it buys and what it costs.

---

## A-10 — `X11.24` fail-closed has no provokable error path

**Severity:** Low. **Requirement:** `X11.24`.

Redaction returns `Result` and yields nothing on error, so a caller cannot
forward the unredacted original by mistake. There is no test, because there is
no way to make it fail: every `Composition` this crate can construct
serializes, and the only error variant is a round-trip failure.

This is recorded rather than papered over with a test that constructs an
impossible value through unsafe means. The requirement is satisfied by
construction — the function has no partial-output path — and "satisfied by
construction with no test" is `?`, not `•` (`C0.8`).

**Amended 2026-08-02 — the premise is now checked, and the reason it holds was
wrong.** This finding said every constructible `Composition` serializes. True,
and not for the reason implied. Measured:

```
serde_json::to_string(&f64::NAN)           = Ok("null")
serde_json::to_value(f64::NAN)             = Ok(Null)
security::to_canonical_string(&f64::NAN)   = Ok("null")
```

**`serde_json` does not refuse a non-finite float. It writes `null`.** So a
`NaN` magnitude reaching serialization would not fail the redactor — it would
silently become an absent value, in the canonical form the content digest of
`db:M3.16` is taken over. Serialization is not a barrier; it is a place where
the value disappears quietly.

What actually holds the line is the constructors. Every `f64` entry point in the
crate — `DV_QUANTITY.magnitude`, `DV_SCALE.value`, `DV_AMOUNT.accuracy`, and
both parts of `DV_PROPORTION` — refuses `NaN` and both infinities, and
`guarantees::no_document_this_crate_can_build_carries_a_non_finite_float`
asserts all five against all three values, plus the `null` behaviour that makes
them load-bearing.

That changes what this finding is about. It is not "a `Result` nobody can
provoke"; it is "five constructors standing between a document and silent data
loss, with nothing downstream to catch a miss". The test fails and names the
constructor if one is ever relaxed.

**To close:** unchanged. `X11.24` stays `?` — the redactor's error path is still
unprovokable, and making the redactor generic purely to inject a failing type
would be a test of the test harness. What has changed is that the *premise* is
no longer taken on trust.

---

## A-13 — one flag covered two statements that differ per engine

**Severity:** Medium. **Requirement:** `C0.8`. **Status: fixed.**

`Dialect::supports_if_not_exists()` was a single boolean governing both
`CREATE TABLE` and `CREATE INDEX`. MySQL accepts `CREATE TABLE IF NOT EXISTS`
and **rejects** `CREATE INDEX IF NOT EXISTS`, so `openehr-mysql` emitted a
script that created all five tables and then failed at the first index with
`ERROR 1064`. An operator running `install()` would be left with a schema that
had every table, no index, and no error until the first slow query.

Every golden DDL test passed throughout. They asserted the emitter's output
against an expectation written by the same author, from the same wrong belief.

**Fixed** by replacing the flag with `Idempotence` per object kind
(`IfNotExists` / `Guard` / `Inline`). MySQL declares `Inline` and now carries
its indexes inside `CREATE TABLE`, where they inherit the table's own
idempotence. Verified against MySQL 8.4: three consecutive runs, all clean, all
seven indexes present.

**Found by** executing the DDL against the engine it names, which is exactly the
step the Dialect level says it does not perform.

---

## A-14 — a guard that was documented but never emitted

**Severity:** Medium. **Requirement:** `C0.8`. **Status: fixed.**

The `Dialect` trait's own documentation read: "Oracle and SQL Server do not
[support `IF NOT EXISTS`], and both need a guard around the statement instead."
No guard existed. Both dialects emitted bare `CREATE TABLE` and `CREATE INDEX`,
so re-running `install()` on either engine fails outright.

This is the repository's signature failure mode — prose describing a mechanism
that was never built — and it was reintroduced here in the one file that
warns about it.

**Fixed** by giving `Dialect::guard` a real contract: SQL Server wraps in
`IF NOT EXISTS (SELECT 1 FROM sys.objects …) EXEC(…)`, Oracle in a PL/SQL block
that swallows ORA-00955 and re-raises every other `SQLCODE`.
`conformance::check_dialect` now fails any dialect that declares `Guard` and
inherits the no-op default, so the gap cannot silently reopen.

**Not verified against either engine, at the time.** SQL Server 2022 segfaults
under qemu on arm64 and the Oracle images available then required registry
authentication. The fix was reasoned and unit-tested, not observed, and both
crates stayed at **Dialect**.

**Update, 2026-09-06.** Oracle's guard is now observed, not only reasoned:
`gvenzl/oracle-free` needed no registry login, and `openehr-store/scripts/
verify-schema.sh oracle` ran the DDL — including this guard — against a real
server, twice, with the second run a no-op. `openehr-oracle` is **Schema**
(`spec/databases/conformance-matrix.md`). SQL Server's guard remains unobserved;
`openehr-mssql` stays **Dialect**.

---

## A-15 — append-only was enforced on two engines of five

**Severity:** High. **Requirement:** `V8.10`, `X11.9`. **Status: fixed.**

`Dialect::append_only_sql` returns empty by default, and `openehr-mysql`,
`openehr-mssql`, and `openehr-oracle` all inherited that default. Only
PostgreSQL and SQLite refused mutation in the schema.

The severity is not the missing SQL; it is that the guarantee was described in
the shared documentation as a property of the design. The method's own doc
comment says an engine that *can* enforce it in the schema **should**, "because
a guarantee enforced only in application code is a guarantee that ends the first
time somebody opens a SQL console" — and all three silently could and did not.
For a clinical record, an append-only claim that holds on 40% of the supported
engines is worse than no claim, because it is relied upon.

**Fixed** on all three: MySQL via `SIGNAL SQLSTATE '45000'` (with
`DROP TRIGGER IF EXISTS` first, because MySQL 8 has neither
`CREATE TRIGGER IF NOT EXISTS` nor `CREATE OR REPLACE TRIGGER` — found when
run 2 failed with `ERROR 1359`), SQL Server via an `INSTEAD OF` trigger that
throws, Oracle via `raise_application_error`.

`dialects.rs` now fails any dialect whose append-only tables lack enforcement
for both `UPDATE` and `DELETE`, so a sixth engine cannot be added without it.

Observed refusing both operations, with a row present, on PostgreSQL 18 and
MySQL 8.4. Reasoned only on SQL Server and Oracle.

---

## A-16 — a parser panicked on one multi-byte character

**Severity:** High. **Requirement:** `X11.7`, `T13.3`. **Status: fixed.**

`split_offset` in `base/iso8601.rs` split a suspected UTC offset with

```rust
None if digits.len() == 4 => digits.split_at(2),
```

`len()` counts **bytes**. A single four-byte character satisfies `len() == 4`,
and `split_at(2)` then lands inside it and panics instead of returning `None`.

`Time::from_str("0-\u{10348}")` panicked. So did any date-time whose offset
position held such a character.

The severity is the reachability, not the subtlety: parsers exist to consume
text from outside, and this crate's own module header says so. A service
accepting an openEHR document could be stopped by one character in a field it
was about to reject anyway. It is a denial of service reachable before
authentication in any deployment that parses before it authorizes.

**Fixed** by rejecting non-ASCII in the offset before any split, which is the
actual domain constraint — an offset is digits and an optional colon — and so
removes the class rather than that one index.

**Found by** the first run of the new `parsers_never_panic` property. Every
example-based test passed, and had passed since the parser was written: nobody
writes `0-𐍈` as an example. Pinned additionally as
`a16_multibyte_offset_returns_err_and_does_not_panic`, because the property
only finds it while its generator still emits multi-byte characters, and a
later edit could narrow that generator without anyone noticing what was lost.

---

## A-17 — the first property tests passed without testing anything

**Severity:** Medium. **Requirement:** `T13.2`. **Status: fixed.**

The partial-order laws were written over a generator drawing years uniformly
from 0–9999. Every interesting comparison in a partial order happens between
values agreeing on a prefix — same year, different precision — and two
independent draws share a year about once in ten thousand. At proptest's
default 256 cases the `None` branch was reached essentially never.

All four laws passed. They would have passed against almost any implementation.

Caught by mutating `Date::partial_cmp` to compare on the left operand's
precision, which makes the order non-antisymmetric: **every law still passed**.
Narrowing the generator to four values per component makes prefix collisions
the common case, and the same mutation now fails antisymmetry.

Mutation also showed the four laws were jointly satisfiable by a *total* order
— reflexivity, antisymmetry, and transitivity say nothing about when a
comparison must be undecidable, and returning `Some` unconditionally passed all
of them. That is the entire purpose of the type. Two laws were added:
incomparability of a value with its own refinement, and its complement, that
differing known components stay decidable so `None` cannot come to mean merely
"different precision".

**The general lesson, recorded because it recurs here:** a passing test is
evidence only after it has been shown capable of failing. This is the third
time in this work that a check reported success while proving nothing — the
others were a mutation that silently failed to apply (`T13.2`) and an
append-only trigger tested against zero rows (`openehr-store/spec/conformance.md`).
The three share one shape: the subject of the test was absent, and absence
reads as success.

---


## A-23 — a version's invariants were checked in one place, and not the one that matters

**Severity:** High. **Requirement:** `V8.1`, `L10.9`, `J9.9`. **Status: fixed.**

Found while classifying the 75 invariants
[`assets/invariant-coverage.md`](../../assets/invariant-coverage.md) reports as
unnamed — a list whose own header says distinguishing out-of-scope from vacuous
from unenforced "needs a human".

**Found.** `OriginalVersion::new` checks `Lifecycle_state_valid` and
`Data_valid`. The type derives `Deserialize`, which writes the fields straight
in, and no `Validate` implementation existed for a version at all — `validation.rs`
did not mention `OriginalVersion` once. The store validated
`version.data()`, the composition *inside* the envelope, and never the envelope.

So a version arriving as JSON was checked by nothing. Measured, not inferred: a
document naming lifecycle state `9999` and carrying no data at all deserialized
to `Ok`, and `openehr-axa`'s `POST` accepted exactly that shape.

**A third invariant was enforced nowhere.**
`VERSION.Preceding_version_uid_validity` — `uid.version_tree_id.is_first xor
preceding_version_uid /= Void` — was in neither the constructor nor the store.
The store refuses a rootless successor only by comparing against the container's
head, so committing **version 2 into an empty container** succeeded and produced
a history whose first entry says it is not the first.

Two things make it credible that this went unnoticed:

- The conformance suite tested the rootless successor *with* a head present.
  One case, and the guard was only as wide as it.
- A unit test in `common.rs` built version 2 with no predecessor while testing
  something else entirely. The impossible version was easy enough to construct
  that a test did it by accident, and enforcing the invariant is what surfaced
  it.

**Fixed.** Three parts, because the gap had three:

1. `OriginalVersion::new` enforces `Preceding_version_uid_validity`.
2. `impl Validate for Version<T>` covers `Lifecycle_state_valid`, `Data_valid`,
   and `Preceding_version_uid_validity`, and descends into the data. This is the
   half that covers deserialized input.
3. `commit_composition` validates the **version**, not the composition inside
   it.

Deserialization stays lenient rather than being made to refuse, because `J9.9`
says so and the reason holds: a document that cannot be read cannot be inspected,
repaired, or reported on. What was missing was any way to ask whether it was
valid, and now there is one.

`Attestations_valid` and `Other_input_version_uids_valid` are named in the new
impl and deliberately not checked: both are `X /= Void implies not X.is_empty`,
and a `Vec` has no way to be present and empty in the openEHR sense. Named so a
reader finds the reason rather than concluding they were missed.

**Residual.** None. The other 74 were classified by `A-24`, which this finding
prompted — and that work found `A-25` in turn.


## A-24 — seventy-five invariants nobody had looked at

**Severity:** Medium. **Requirement:** `L10.4`, `L10.9`, `W0.4`. **Status:
classified; three sub-findings open.**

**Found.** `assets/invariant-coverage.md` reported 75 of RM 1.1.0's 155
invariants as "not named in the crate's source", and said in its own header that
telling out-of-scope from vacuous from unenforced "needs a human, and this file
does not attempt it".

That sentence was true for as long as nobody did it. While it stood, a genuine
gap and a class this crate deliberately does not model looked identical, which
is `W0.4` exactly: a gap not written down reads as a pass. `A-23` was found in
the first hour of doing the work.

**Classified.** Every one is now dispositioned in `openehr-assets`, and the
build fails if an invariant is named nowhere and dispositioned nowhere — or if a
disposition outlives the invariant it explains.

| | Count |
| --- | --- |
| Out of scope | 29 |
| Cannot fail in Rust | 17 |
| Enforced under another name | 1 |
| **Not enforced** | **25** |

"Cannot fail in Rust" is the largest honest answer and the least obvious one.
Most are `X /= Void implies not X.is_empty`, and a `Vec` has no way to be
present and empty — openEHR's absent case *is* the empty collection. The rest
are predicates derived from the field they constrain: `is_null()` returns
`value.is_none()`, `is_archetype_root()` returns `archetype_details.is_some()`,
`is_merged()` returns `!other_input_version_uids.is_empty()`. Each is true by
construction, and each would have read as a missing check forever.

**Three sub-findings, open:**

- ~~**`DV_INTERVAL.Limits_consistent` is enforced under the wrong name.**~~
  **Fixed.** `Interval::new` refused `lower > upper` and reported `INTERVAL`
  with prose. `L10.4` requires openEHR's own name so a reader can find the rule
  in the class definition — the same defect `A-20` fixed fifteen times,
  surviving because the grep that found those looks for names that *are* used
  and this one used none.

- **`TERM_MAPPING.Purpose_valid` is unenforced although the crate ships the code
  set.** `term_mapping_purpose::GROUP` exists and is registered; nothing checks
  a mapping's purpose against it. Same shape as `A-22`, which found three
  `DV_MULTIMEDIA` invariants unenforced "despite the crate shipping their code
  sets".

- ~~**`VERSION.owner_id` is not modelled at all.**~~ **Resolved 2026-08-02, and
  the suspicion was wrong.** This said confirming it needed the BMM's attribute
  lists read rather than inferred from, and that the register does not guess
  (`W0.3`). The BMM was then read.

  `VERSION` declares three **properties** — `contribution`, `signature`,
  `commit_audit` — and `owner_id` is not among them. It is a **function**, whose
  documentation says: *"Copy of the owning `VERSIONED_OBJECT._uid_` value;
  extracted from the local `_uid_` property's `_object_id_`."* So
  `Owner_id_valid` constrains a derived value against the thing it is derived
  from, and cannot fail. The crate is right not to store it.

  Reading the BMM for that one question answered six more. `is_simple`,
  `purpose`, `type` on `PARTY`, `ADDRESS`, `CONTACT`, `PARTY_IDENTITY` and
  `PARTY_RELATIONSHIP` are all derived functions — `purpose` and `type` are
  documented as *"taken from the value of the inherited `name` attribute"* —
  so `Is_simple_validity`, `Purpose_valid`, `Type_valid` and `Type_validity`
  are definitional too. **Unenforced fell from 25 to 18.**

  The distinction the register had been missing is now vendored as
  `assets/rm-1.1.0-attributes.json`, so the next classification does not have
  to re-derive it: an invariant constraining a *property* is a rule, and one
  constraining a *function* is usually a definition.

**Also recorded rather than fixed:** the four `PARTY`/`PARTY_RELATIONSHIP` graph
invariants need a demographic *repository* — an object store that can be asked
for the reverse of a relationship. The crate models demographics as values with
no back-references. That is a legitimate exclusion and it is **not declared
anywhere**, which `C0.16` calls a defect in its own right. It needs a numbered
requirement beside `S1.4` and `S1.6`.

**Fixed alongside the classification.** The four `EHR` reference-collection
rules — `Compositions_valid`, `Contributions_valid`, `Folders_valid`,
`Directory_valid` — now have an `impl Validate for Ehr`, and the store validates
an EHR before it writes one.

That fix is `A-23` in a second class, and worth stating as such. `A-21` made
`Ehr::new` check `Ehr_status_valid` and `Ehr_access_valid`. The four collections
are filled by **infallible** `with_*` builders, which no constructor can see,
and `Deserialize` is derived — so an EHR read from JSON reached none of the six
checks. Both of `A-21`'s rules are therefore repeated in the `Validate` impl
rather than assumed, and a test deserializes an EHR whose status and access
references are both typed `"EHR"` and asserts both violations come back.

Every one of these is an `OBJECT_REF`. Rust cannot tell a reference to a
composition from one to a contribution, so the type name is the only thing that
can — which is why the rules exist and why nothing else would have caught a
`compositions` list naming a `CONTRIBUTION`.

**Since.** `ENTRY.Is_archetype_root` and `ENTRY.Subject_validity` are now
enforced, and `VERSIONED_OBJECT.Latest_version_valid` joined its two siblings as
definitional — `latest_version()` returns `versions.last()`.

Enforcing `Is_archetype_root` found **seven fixtures that violated it**,
including the README's own example of "a composition another openEHR
implementation wrote". Every one carried the archetype id as its
`archetype_node_id` and no `archetype_details`, which `LOCATABLE.Archetyped_valid`
makes the same statement as not being an archetype root. That is `A-21`'s shape
for the third time: the fixtures were built from what an entry looks like rather
than from what the model requires, and nothing compared the two.

`Subject_validity` is the more interesting of the pair, because openEHR gets it
free and this crate does not. The BMM documents `subject_is_self` as *"True if
this Entry is about the subject of the EHR, in which case the subject attribute
is of type PARTY_SELF"* — an implication that holds by construction there.
Here `PartyProxy::is_subject` also answers true for a `PARTY_RELATED` whose
relationship is `self`, so an entry could claim to be about the patient while
naming a related party, and the two readings of "who is this about" diverged in
silence.

**Since, again.** `REFERENCE_RANGE.Range_is_simple` and `Is_archetype_root` on
`EHR_ACCESS` and `PARTY` are enforced, and the two `EVENT` timing rules turned
out to be definitional — the BMM makes `offset` and `interval_start_time`
derived functions, and this crate stores neither.

**Ten unenforced invariants remain, and none of them is merely undone.** Nine
need external code sets the crate deliberately does not carry — ISO 639, ISO
3166, IANA character sets and media types, the `A-19` decision. The tenth,
`EHR_ACCESS.Scheme_valid`, is a **declared departure**: openEHR derives `scheme`
from the concrete `settings` and requires it non-empty, so an `EHR_ACCESS` must
always carry a policy. `EhrAccess::new` deliberately records none, because "no
access policy has been set" and "the policy is deny-all" are different facts and
collapsing them would invent one.

That is the end of the classification `A-24` began. Every one of RM 1.1.0's 155
invariants is now either cited by the crate, definitional, out of scope,
enforced under another name, or unenforced **for a stated reason** — and the
build fails if a new one appears with no answer.

**Residual.** None. Both departures this finding recorded are now declared:
`S1.19` excludes the demographic repository the four `PARTY` graph invariants
constrain, and `S1.20` declares the `EHR_ACCESS.Scheme_valid` departure. `L10.11`
adds the register `L10.9` had only in the other direction — every openEHR
invariant the crate does not enforce, with its reason — and `openehr-assets`
fails the build when that register and the generated report disagree, in either
direction.


## A-25 — the measurement was wrong, and wrong in the flattering direction

**Severity:** High. **Requirement:** `L10.4`, `W0.3`, `W0.4`. **Status: fixed.**

Found by `A-24`'s own staleness guard. After enforcing `TERM_MAPPING.Purpose_valid`
the build refused to proceed, naming ten dispositions it said were now
unnecessary — among them `CONTACT.Purpose_valid` and `PARTY_IDENTITY.Purpose_valid`,
which nothing had been done to.

**Found.** `invariant_coverage` decided an invariant was named by asking whether
the crate's source *contained the string*. Two things follow, and both inflate:

1. **The class was ignored.** openEHR reuses 15 invariant names —
   `Language_valid` belongs to seven classes, `Value_valid` to six,
   `Is_archetype_root` to five, `Purpose_valid` to four. Naming one marked all
   of them.
2. **Comments counted.** A doc comment saying an invariant is *not* checked, and
   why, made it count as named. `A-24`'s own careful notes — "`Attestations_valid`
   and `Other_input_version_uids_valid` are named here and deliberately not
   checked" — did exactly that.

Both are false passes, in a file written to remove that kind of ambiguity.

**Fixed.** An invariant counts as named when the source cites the
`(class, name)` **pair**, using the same parser that already reads
`ParseError::invariant(...)` and `ctx.violation(...)` for the `L10.4` divergence
check. Comments cannot satisfy it; a rule belonging to another class cannot
satisfy it.

| | Before | After |
| --- | --- | --- |
| Named | 83 | **69** |
| Not named | 72 | **86** |

Twenty-four invariants nobody had examined were revealed, and are now
dispositioned: 6 enforced under another name, 5 that cannot fail, 4 out of
scope, and 7 genuinely unenforced.

**Two of them I called unenforced, and they were not.** `ATTESTATION.Reason_valid`
and `PARTICIPATION.Function_valid` are checked by `check_optional_group`, which
takes the class and invariant as literals and reports through them. The parser
matched two call forms — `ParseError::invariant(` and `.violation(` — and a
rule enforced by a helper was invisible to both. I wrote "genuinely unenforced,
with their groups already shipping" into this finding before reading the code
that enforces them, which is `W0.3` in the register that exists to enforce it.

An enumerated list of call forms is a guard only as wide as its list, and that
shape had now bitten twice in one finding. The parser matches the **pair** —
any two adjacent string literals shaped like a class and an invariant — so a
helper added tomorrow is covered without anyone remembering to add it.

Making that change needed a second correction. Comments must not count, and the
first attempt skipped them by searching for `//` — which truncated `"https://…"`
mid-literal and put every quote after it out of phase, silently *un*naming forty
rules that were fine. Replaced with a scanner that tracks whether it is inside a
string, a line comment, or a block comment.

**It also caught my own code.** The first `impl Validate for Ehr` raised its six
violations through a closure taking the invariant name as a *variable*. The
citation parser reads literals, so all four new `EHR` rules still counted as
unnamed. Rewritten with the class and invariant spelled out at each call site —
which is what makes them findable by a human grepping too, and is now noted in
the code so the next person does not tidy it back.

**The honest reading.** This did not make the crate worse; it made the report
true. Sixteen invariants that had been counted as covered never were, and the
number had been quoted in a generated file that says at the top it is evidence.

## A-26 — a total that was derived once

**Severity:** Low. **Requirement:** `C0.7`, `C0.20`. **Status: fixed.**

Found by checking `db:D-09`'s defect against the other tree.

**Found.** The matrix said, of itself:

> Counted mechanically from the tables below, with every requirement id in
> `spec/*.md` checked to appear exactly once — 291 ids, 291 covered, none
> missing. A hand-written total in a file like this is a number nobody
> rechecks; this one was derived from the rows.

It was derived from the rows, once. Six requirements added afterwards had no row
at all: `S1.18`, `S1.19`, `S1.20`, `L10.9`, `L10.10`, `L10.11` — three of them
added the same day, the other three earlier in the same sequence of work. The
sentence warning against a number nobody rechecks was itself the number nobody
rechecked.

Milder than `D-09`: nothing contradicted anything, and the *covered* figure was
right. What was wrong was the denominator, and the claim of completeness that
rested on it.

**Fixed.** The six have rows, the header records the version it was actually
assessed against, and **CI re-derives the count on every push** — expanding the
ranges in the `Id` column, comparing against the requirements the specification
defines, and failing on a requirement with no row, a row for a requirement that
does not exist, or an id covered twice.

**A near miss worth recording.** The first measurement reported nine missing,
including `R4.12a`–`R4.12c`. Those are covered, by a row reading
`R4.12a–R4.12c`; the range expander dropped letter suffixes and collapsed it to
`R4.12`. Three of nine reported gaps were defects in the instrument, which is
`A-25` in miniature and the second time in two days that a measurement of this
specification has been wrong before the specification was.

## A-36 — a URI checked at one gate, and a panic behind the other

**Found 2026-08-20**, by writing a fuzz target for a type that had none and
running it. Two defects, one cause.

**The panic.** `DvUri::scheme()` read:

```rust
self.value.split_once(':').map(|(s, _)| s).expect("constructor guarantees a scheme")
```

with rustdoc saying `# Panics — Never: the constructor guarantees a colon is
present`. The constructor does. `Deserialize` is derived, writes `value`
straight in, and calls no constructor — which is `L10.1a`, stated in this
crate's own specification and in `CLAUDE.md`, and the sentence in the rustdoc
was written as though only one construction path existed.

```rust
let u: DvUri = serde_json::from_str(r#"{"value":"nocolon"}"#).unwrap();  // Ok
u.scheme();  // panicked at src/rm/data_types/uri.rs:86
```

`rest()` was the same function with the other half of the tuple.

**The silent half, which is worse.** `DvEhrUri` is `#[serde(transparent)]` over
`DvUri`. Its whole reason for existing is that `LINK.target` is typed
`DV_EHR_URI` so that *a link cannot point out of the record without saying so*
(`D3.31`, `M5.9`) — and the type's own doctest asserts that
`"https://example.org/x".parse::<DvEhrUri>()` is an error. It is. The JSON path
is not:

```rust
let u: DvEhrUri = serde_json::from_str(r#"{"value":"https://example.org/x"}"#).unwrap();
assert_eq!(u.scheme(), "https");   // passed
```

No panic, no error, no violation — a link out of the record, in a record, with
the type system satisfied.

**Why nothing reported it.** `impl Validate for DataValue` ends in `_ => {}`.
`Uri` and `EhrUri` fell into it. This is the hazard `CLAUDE.md` records about
`Node::children` — *a path that resolves to nothing is not an error* — appearing
in the validation table instead of the navigation one: an absent arm is
indistinguishable from a value with nothing to check. And `LINK.target` was
reached by no validation at all, on any class.

The invariant scanner did not catch it either, and could not have: it asks
whether an invariant is **named** somewhere in the crate.
`DV_URI.Value_valid` was named — as a *disposition*, `Renamed`, reading "the
URI parser refuses invalid text and reports itself". True of the parser. The
disposition described gate one and was read as covering both.

**Consequence.** `openehr-axa` deserializes documents from HTTP. A composition
carrying one malformed link target was a panic in a request handler, and one
carrying a well-formed `https://` target was accepted and stored. Neither
required anything unusual — a hand-written JSON document reaches both.

**Fixed**, in four parts:

1. `scheme()` and `rest()` are **total**: no colon means an empty scheme, which
   compares unequal to `ehr` and to every other real scheme, so a caller that
   dispatches on it fails closed. `D3.30a` now requires this of any accessor on
   a type whose `Deserialize` is derived.
2. `check_uri` and `check_ehr_uri` in `validation.rs`, reached from the
   `DataValue` arms that used to fall through. `check_uri` re-runs `DvUri::new`
   rather than restating its rules, so the two gates cannot drift (`W0.1`).
   Emptiness reports openEHR's own `DV_URI.Value_valid`; the scheme and
   character rules report `Uri_well_formed`, registered as a crate addition
   under `L10.9` because openEHR's `Value_valid` is only `not value.is_empty`.
3. Links are validated on `LOCATABLE`, so every node of every structure is
   covered by one call, at path `/links[N]/target`.
4. The `DV_URI.Value_valid` disposition is removed. `openehr-assets` **refused
   the build** until it was — "dispositions for invariants the crate now names"
   — which is `A-24` working as designed.

**Reproduced before and after.** Four tests in `tests/guarantees.rs`, each
naming its failure mode, plus the `uri` fuzz target, which finds the panic from
an empty corpus.

**What this says about the class.** Every finding here is some version of "a
claim was written once and never re-checked". This one is narrower and worth
naming separately: **a mitigation was recorded against the gate it worked at,
and read as covering the gate it did not.** The disposition was not wrong. It
was scoped, and nothing carried the scope.

## A-35 — ten types whose equality and order contradicted each other

**Opened** while fixing `A-32`, as a note that the base-layer defect had the
same shape one level up, in `DvDate`, `DvTime`, `DvDateTime`, `DvDuration`, and
`DataValue`. Left open because closing it looked like it meant rippling a trait
removal through `Interval<T>`'s bound.

**Closed 2026-08-21**, and the survey that closed it found the record was wrong
about both the scale and the cause.

**The cause is not lexical form.** That is where it was first seen. Every
`DV_ORDERED` descendant carries `OrderedAttrs` — normal range, normal status,
other reference ranges — and every one derives `PartialEq` over all its fields
while comparing only its magnitude. Run against each type in turn:

| These two values | `==` | `partial_cmp` |
| --- | --- | --- |
| `DV_DATE_TIME` `11:00:00Z` and `12:00:00+01:00` | false | `Some(Equal)` |
| `DV_TIME` `11:00:00Z` and `12:00:00+01:00` | false | `Some(Equal)` |
| `DV_DURATION` `PT60M` and `PT1H` | false | `Some(Equal)` |
| `DV_QUANTITY` `5 mg` with `precision` 1 and with 2 | false | `Some(Equal)` |
| `DV_QUANTITY` `5 mg` with and without `units_display_name` | false | `Some(Equal)` |
| `DV_COUNT` `5` with and without a normal range | false | `Some(Equal)` |
| `DV_PROPORTION` `1/4` with `precision` 1 and with 2 | false | `Some(Equal)` |
| `DATA_VALUE` wrapping any of the above | false | `Some(Equal)` |

Five types were named in the finding. Ten had it — the four temporal wrappers,
`DV_QUANTITY`, `DV_COUNT`, `DV_ORDINAL`, `DV_SCALE`, `DV_PROPORTION`, and
`DATA_VALUE` — and the three that the original note did not reach have nothing
to do with ISO 8601.

**What was actually wrong.** Rust requires `a == b` if and only if
`partial_cmp(a, b)` is `Some(Equal)`. Every row above ships `a != b` together
with `a <= b` and `a >= b`. Inside this crate that is invisible, because every
comparison here goes through the ordering consistently — which is exactly why it
survived two audits. It surfaces in a caller: `binary_search` can return a hit
that is not `==` to the needle, `dedup_by` leaves adjacent "equal" elements,
`sort_by` and `max_by` are underdetermined.

**Neither trait could move**, which is why the fix is to drop one:

- Making `==` semantic would make `DvCount::new(5).with_normal_range(r)` equal
  to `DvCount::new(5)`, and would let a canonicaliser that rewrote `1.10` as
  `1.1` pass its own round-trip test. That is `db:D-08` reintroduced, in the
  crate rather than in a database.
- Making `partial_cmp` return `None` where the values are ordered-equal but not
  `==` would satisfy the contract and break reference ranges: an interval of
  `[11:00Z, 13:00Z]` would stop containing `12:00+01:00`. A wrong clinical
  answer in exchange for a satisfied trait.

**Fixed** as `D3.18a` was, one level up:

1. No `DV_ORDERED` implements `PartialOrd`, and neither does `DataValue`.
   Comparison is `DvOrdered::semantic_cmp`, a required method so a new
   `DV_ORDERED` cannot forget it, and `DataValue::semantic_cmp` for the enum.
2. `INTERVAL<T>` is bounded on `SemanticOrd` rather than `PartialOrd`
   (`D3.18c`), with explicit impls and deliberately no blanket one — a blanket
   `impl<T: PartialOrd> SemanticOrd for T` collides under coherence, and the
   explicit list is what stops a type with this defect reaching `INTERVAL<T>`
   again without anyone deciding it should.
3. `Interval::contains` is rewritten against `semantic_cmp`. The operators it
   used read "not comparable" as "not greater, therefore below", which is a
   wrong answer rather than a missing one.

**No behaviour changed.** The comparison logic is the same logic; what changed
is which trait it is reachable through. Verified by the suite, by the doctests,
and by the four downstream crates, which needed **no edits at all** — the whole
blast radius was inside `openehr`, and every affected call site was a compile
error rather than a silent change. That is the argument for the trait removal
over the alternatives: the compiler enumerated the work.

**Breaking for callers**, and cheaply: `a < b` becomes
`a.semantic_cmp(&b) == Some(Ordering::Less)`, `a.partial_cmp(&b)` becomes
`a.semantic_cmp(&b)`, and `DvOrdered` has to be in scope. Recorded in
`CHANGELOG.md`; the next release is not a patch.

**Pinned** by `guarantees::equality_and_order_disagree_by_design_and_neither_is_partial_ord`,
which asserts both halves for each shape — that the values are `!=`, and that
they order `Equal` — so restoring `PartialOrd` fails the suite rather than
quietly reintroducing the contradiction. And by
`guarantees::a_reference_range_is_unmoved_by_how_an_instant_is_spelled`, because
the rewrite of `contains` is the part that could have changed an answer.

## A-37 — a red fuzz job nobody read, and two ways an AQL query changed meaning

**Found 2026-08-21**, not by fuzzing but by *looking at the last CI run on
`main`*. It was a failure, from 2026-08-04, seventeen days old:

```
thread '<unnamed>' panicked at fuzz_targets/aql.rs:33:9:
assertion `left == right` failed: AQL normalisation is not idempotent
```

**The finding before the findings.** `CLAUDE.md` said "CI is green".
`openehr-fuzz/README.md` said "No crashes. All seven targets run in CI on every
push." Both were written when they were true and neither was re-checked, and a
red job on the default branch is about as visible as a signal gets. `W0.3` is
usually about a claim nobody could check; this one anybody could, in one
command, and for seventeen days nobody did.

Two independent defects were behind it.

### The lexer widened UTF-8 bytes into characters

```rust
value.push(bytes[i] as char);   // one byte -> one char
```

Scanning the input as bytes is correct — the only bytes the lexer examines are
ASCII delimiters, and an ASCII byte never occurs inside a multi-byte UTF-8
sequence. **Copying** by byte is not. Every non-ASCII character in a string
literal came out as Latin-1 mojibake:

| Written | Lexed as |
| --- | --- |
| `'Müller'` | `'MÃ¼ller'` |
| `'日本語'` | `'æ—¥æœ¬èªž'` |

`WHERE c/name/value = 'Müller'` therefore parsed, checked clean, and asked
about a string nobody is named. There was no error to see: the query was valid,
it was simply about something else. This is the same shape as `db:D-08`, where
MySQL rewrote a magnitude of `1.10` as `1.1` — a silent transformation of
clinical data by a layer that was only supposed to carry it.

Fixed by appending **slices** of the input, tracking the start of each run
between escapes.

### The renderer omitted the parentheses its own grammar needs

`FROM` puts `CONTAINS`, `AND` and `OR` at one precedence level, and `CONTAINS`
takes the whole remainder as its right operand — `containment` calls itself
there. The renderer wrote `{left} CONTAINS {right}` with no parentheses:

| Tree | Rendered | Re-parsed as |
| --- | --- | --- |
| `Or(Contains(a, b), c)` | `(a CONTAINS b OR c)` | `Contains(a, Or(b, c))` |

The caller asked for *either (a containing b) or c*. What came back was *a
containing either b or c*. Both are valid AQL, both select records, and they
select **different** records.

`Q12.15` said a rendered query must re-parse to an "equivalent" query, and by
that word the renderer passed: the output parses. The word was doing no work.
It now says **equal** — the same tree — and the test compares trees rather than
strings.

Fixed by parenthesising any operand that is not a bare class, which leaves the
ordinary `EHR e CONTAINS COMPOSITION c` unchanged.

### A third, found while fixing the second

`Literal::Display` wrote `'{v}'` with no escaping, so a string containing a
quote rendered as `'it's'`. Rendering now escapes `'` and `\` — and only
those, because the lexer's rule is "a backslash introduces the next character
literally" and not a C-style table, so a rendered `\n` would mean the letter
`n`.

**Verified.** The `aql` target, which reproduced all of this from an empty
corpus in under two minutes, now runs seven minutes clean. Pinned by
`guarantees::an_aql_string_literal_is_not_mangled_by_the_lexer` and
`guarantees::aql_rendering_round_trips_through_the_parser`, the second of which
asserts tree equality and not only text equality — the assertion `Q12.15`'s
original wording could not make.

**What this says about the process.** Every finding in this register was found
by running something. This one was found by *reading the result of something
that had already run* — which had been sitting in the open, red, on the default
branch. The fuzz target did its job on 2026-08-04. The gap was between the job
failing and anyone looking, and no amount of additional checking closes that
one.

## A-38 — `serde_json` reads back a number it did not write

**Found 2026-08-21** by the `data_value` fuzz target, on its **first CI run**,
which is the outcome that justifies writing a fuzz target at all.

```
assertion `left == right` failed: canonical JSON is not a fixed point
  left:  …,"value":1.5777777777770001}
 right:  …,"value":1.577777777777}
```

**It is not this crate's arithmetic.** Reduced:

| Operation | Result |
| --- | --- |
| `core::str::parse::<f64>("1.5777777777770001")` | `0x3ff9_3e93_e93e_863b` |
| `serde_json::from_str::<f64>("1.5777777777770001")` | `0x3ff9_3e93_e93e_863a` |

One ULP apart. `serde_json` 1.0.151 serialises `…863b` as
`1.5777777777770001` — correctly, since `core` reads that string back as
`…863b` — and then its own parser reads it as `…863a`. **The serializer and the
parser disagree.**

**The consequence is drift, not a single lost bit.** The first version of this
finding said the value "converges on the second application and stays there".
That was written from one example and was wrong; the fuzz target disproved it
within two minutes of the claim being made. Iterating on a `DV_QUANTITY`
magnitude:

```text
4.4444444444444444e-7  →  4.4444444444444454e-7  →  4.444444444444446e-7  →  stable
```

Three applications there. **No bound is established** — it settles in the cases
observed, and nothing here proves it must. Each serialise-and-reparse cycle can
move a magnitude, and a record that is read, amended in one field, and
re-committed passes every *other* field through such a cycle.

**What this costs, exactly.** Measured rather than reasoned about:

| Question | Answer |
| --- | --- |
| Are the stored bytes stable? | **Yes.** `1.5777777777770001`, written once. |
| Is the digest over them stable? | **Yes.** |
| Can `verify_versions` raise a false tamper alarm? | **No.** |
| Is the value read back equal to the value written? | **No.** One ULP low. |
| Do re-canonicalised bytes match the stored bytes? | **No.** |

The first three are "no" **because of a decision already made**.
`db:M3.43` requires canonical JSON to be stored in a byte-preserving type, and
`openehr_store::integrity::hashed_bytes` hashes `row.data_json` **as bytes**
rather than re-deriving them from the parsed value. Had the integrity check
re-canonicalised — the obvious implementation — a clinical record carrying a
high-precision number would report `ContentAltered` with nobody having altered
it.

That requirement was written for `db:D-08`, where MySQL rewrote a magnitude of
`1.10` as `1.1`. It turns out to defend against the JSON library too. A rule
that pays twice for reasons its author did not know about is the argument for
writing rules about *properties* rather than about the specific thing that went
wrong.

**Reported upstream 2026-08-21** as
[serde-rs/json#1336](https://github.com/serde-rs/json/issues/1336), *"Bug? float
parser is not the inverse of its own serializer."* Open, unlabelled, no
maintainer response yet.

**Still open here, because a report is not a fix.** Nothing in this repository
can make `serde_json`'s parser agree with its serializer, and this finding stays
open until either the upstream issue is resolved and the dependency moves, or
this repository takes option 2 below. Three responses exist and none is free:

1. **Leave it**, with the containment above and this finding. The residual is
   that a caller who reads a value back and compares it to what they wrote
   finds them unequal in the last bit. **This is the current position.**
2. **`serde_json`'s `arbitrary_precision`**, which keeps a number as its
   original text and would preserve the input digits exactly. It changes the
   type of every numeric Reference-Model field from `f64` to something
   text-backed — a large API change with its own arithmetic questions.
3. ~~**Report it upstream**~~ — **done**, see above. Worth doing regardless of
   1 or 2, and it is the only one of the three that helps anybody outside this
   repository.

**What to watch for.** If #1336 is fixed, the pinning test below starts failing
— by design, because it asserts the drift is *present*. That failure is the
signal to bump `serde_json`, delete the test, and close this finding. Do not
"fix" the test by relaxing it.

Choosing between them is a design decision, not a repair, so it is written down
rather than made silently (`W0.19`).

**The fuzz targets assert only that canonical form re-parses** (`W0.31`: a
target must not report a documented limitation as a finding). Convergence was
tried first and is not assertable — see above; the attempt is why the drift is
described accurately here instead of by extrapolation from one example.

The behaviour is pinned instead by
`guarantees::canonical_json_drifts_on_a_high_precision_float`, which fails when
the drift **stops** — an upstream fix or a move to `arbitrary_precision` — so
whoever closes this finding is told what it was. That test also asserts the
containment rather than restating it: a digest over the stored bytes is stable
because it is taken over bytes.

## A-27 — a sign the lexer could not have added

**Closed 2026-08-21.** Opened as a limitation with the decision explicitly
unmade: `WHERE o/value/magnitude > -2.5` is ordinary clinical AQL — a base
excess, a temperature difference, a scale scored below zero — and this parser
refused it outright.

**Why it stayed open.** `-` is also the character that separates the parts of an
archetype id. Adding a sign to the number scanner means deciding what
`openEHR-EHR-COMPOSITION.encounter.v1` is when it follows an operator, and the
finding said so rather than guessing. `CLAUDE.md` carried the warning in as many
words: *do not "fix" it by adding a sign to the number scanner*.

**The decision.** The sign is resolved by the **parser**, at a position where an
operand is expected — never by the lexer's number scanner. The lexer gains `-`
as an ordinary symbol and nothing else changes there.

The ambiguity then cannot arise, and not by care: an archetype id begins with a
**letter**, so it is scanned as a *word*, and the word scanner already absorbs
its own hyphens. It never reaches the symbol branch. A `-` stands alone only
where no word claimed it, and the parser looks at that position and asks a
single question — is a number next?

| Input | Result |
| --- | --- |
| `WHERE o/value/magnitude > -2.5` | a comparison against −2.5 |
| `WHERE c/v MATCHES {-1, 0, 1}` | a three-element set; `MATCHES` parses operands like everything else |
| `COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]` | unchanged, and asserted to be |
| `WHERE c/v > -openEHR-EHR-…` | **error**: "expected a number after `-`" |

**A dead guard, made honest.** `Parser::integer`'s `v >= 0` was unreachable —
`Token::Integer` starts at a digit and never carries a sign — and mutation
testing could have replaced it with `true` unnoticed. It is gone. In its place
`LIMIT`/`OFFSET` refuse a sign **deliberately** (`Q12.9d`), because what used to
be refused incidentally as `unexpected character` stopped being refused that way
the moment a sign became lexically well formed. The message now names the
reason: *LIMIT and OFFSET are counts and must not be negative*. A `LIMIT` that
clamped `-5` to `0` would return an empty result set that looks like an answer
(`db:P6.15`).

**And it uncovered an older one.** The fuzz target, run against the widened
grammar, found `SELECT -0.0` rendering as `-0` and reparsing as `Integer(0)`.
The sign was not the defect: `format!("{v}")` writes `0` for `0.0`, and this
lexer reads digits with no `.` as an **integer**, so `Number(0.0)` had always
round-tripped to `Integer(0)` — a literal changing type, which `Q12.15`'s tree
equality forbids. It was invisible because the *text* matched; `-0.0` is the
first value where it does not. Fixed by `Q12.9e`: a real renders with a decimal
point.

Two defects, one of them years older than the other, and the second only
reachable because the first was fixed. That is the ordinary shape of this work
and is worth noting against the instinct to treat a new failure after a change
as evidence the change was wrong.

**Verified.** `aql::a_sign_is_a_number_where_a_value_belongs_and_nowhere_else`
drives all four rows above; the `aql` fuzz target ran clean over the widened
grammar. The test that pinned the limitation was **rewritten rather than
deleted**, and its doc comment says what it used to assert — a pinned limitation
and a pinned capability are the same test with the sign flipped, and the history
is the part worth keeping.

## A-39 — two silent matches and a branch that never ran

**Found 2026-08-21** by the retrospective mutation pass that `W-18` left as a
residual — nine commits had reached `main` without the `mutants` job ever
running on them. Nothing had failed. The code was correct; the tests were not
checking it.

### Deleting a match arm is silent, again

`CLAUDE.md` carries this warning about `path.rs`:

> **A path that resolves to nothing is not an error.** … The consequence is that
> **deleting a match arm from the navigation table is silent** … Fifty such arms
> had no test (`A-28`).

The same shape, in a different file, unnoticed. `DataValue::semantic_cmp` is a
match over nine same-class pairs ending in `_ => None`, and **six of the nine
arms could be deleted with the whole suite still green**: `Ordinal`, `Scale`,
`Proportion`, `Date`, `Time`, `Duration`. `DataValue::is_strictly_comparable_to`
is the same match again and was worse — every arm deletable, and the entire
function replaceable with `false`.

**The wrong answer is not an error, which is why it is quiet.** A deleted arm
falls to `_ => None` — *not comparable* — which is a correct answer for a
quantity against a count and a wrong one for two dates. And it does not stop
there:

`DvOrdered::is_abnormal` asks `normal_range.contains(&DataValue::…)`, and
`Interval::contains` reads "not comparable" as "not inside" — deliberately, so
that an undecidable comparison never admits a value. So a `DV_DATE` **outside**
its recorded normal range would report as **not abnormal**, and that method's
own documentation says what happens next: *"a dashboard that renders the first
as the second is reassuring for the wrong reason."*

**Fixed** by one table-driven test with a row per arm, asserting `Less`,
`Greater` and `Equal` in both directions, plus `is_strictly_comparable_to` for
the same rows, plus the cross-class `None` that makes the `_` arm's own job
visible. It asserts `rows.len() == 9`, so adding a variant to either match
without adding a row fails — the same instruction `CLAUDE.md` gives for
`path.rs`.

### A branch that could not change its own output

`trim_float` read:

```rust
if v.fract() == 0.0 && v.abs() < 1e15 { format!("{v:.0}") } else { format!("{v}") }
```

Every mutation of that comparison survived — `<` replaced by `==`, by `>`, by
`<=`. That reads as an untested bound. It is not: **the two branches produce the
same string for every finite `f64`**, measured across 3,952 values spanning
`1e-20` to `f64::MAX` in both signs, with zero differences.

Both halves were solving a problem `Display` had already solved. `{:.0}` existed
to drop the trailing `.0` — `Display` writes `184`, not `184.0`. And
`v.abs() < 1e15` existed to stop `{:.0}` printing a large float's *exact binary
value*: `9876543209999998976` where `Display` writes `9876543210000000000` —
sixteen digits of noise implying precision the value does not have. The guard
protected a branch that was never needed.

**A test could not have fixed this**, and that is the point worth keeping. Two
branches with identical output are indistinguishable by any assertion on the
output, so the surviving mutants were **equivalent mutants over dead code**
rather than a coverage gap. The remedy was to delete the branch and pin the
*property* instead: a whole number renders without `.0`, a huge one gains no
false digits. That test stays, because the property is not this crate's to
guarantee — it rests on `Display for f64` choosing the shortest round-tripping
form, and if that ever changed a chart would start reading `184.0 mm[Hg]`.

### What this says about the method

Every finding in this register was found by running something. This one was
found by running something **at the code rather than at the behaviour** — the
suite passed, the fuzz targets passed, CI was green, and three of these
functions were still not doing anything a test would notice. Mutation testing is
the only check here that asks *what would break if this were wrong*, and it was
switched off for the branch these changes landed on (`W-18`).

## A-19 — a departure whose advice nobody had checked was followable

**Classified 2026-08-22.** Opened because `COMPOSITION.Territory_valid` and
`Language_valid` were neither enforced nor declared; the declaration landed as
`S1.18` and the row has read *"enforcement open"* ever since, which implied
work that `S1.18` argues against.

**The register and the specification disagreed, quietly.** `S1.18` does not say
enforcement is pending. It says implementing it in this crate would be **wrong**:
ISO 3166-1 and ISO 639-1 are closed, small, and *mutable*, a table compiled into
a library is wrong from the day a country changes, and validating against a
stale copy rejects conformant data — which `D3.5`'s own reasoning calls the
worse failure. That is a decision, and `A-02` and `A-08` are already carried as
"open, by decision" for departures of exactly this kind.

**What was actually open** is the sentence the departure ends on:

> A deployment that needs the check should do it where the tables can be
> updated.

That is only true while a caller can **reach** every code the crate declines to
check, and reachability is not free. `A-34` is the finding where
`DV_ENCAPSULATED`'s `charset` and `language` round-tripped perfectly and could
not be read at all — `EncapsulatedAttrs` was exported and no type returned one.
The accessors that make `S1.18`'s advice followable were *added by that
finding*, two departures later, by accident of looking at something else.

**Checked, and it holds.** All nine codes behind the ten unenforced invariants
are reachable through the public API:

| Code | Reached by |
| --- | --- |
| `COMPOSITION.language`, `.territory` | direct accessors |
| `ENTRY.language`, `.encoding` | `Entry::entry_attrs()` — one indirection, the `A-34` shape |
| `DV_TEXT.language`, `.encoding` | optional accessors; absent is a fact and is asserted too |
| `DV_ENCAPSULATED.charset`, `.language` | `encapsulated()`, added by `A-34` |
| `DV_MULTIMEDIA.media_type` | direct accessor |

`guarantees::a_caller_can_read_every_code_the_crate_declines_to_check` pins it.
The failure mode it guards is specific: an accessor with no caller can be
deleted or narrowed with every test still green, and at that moment the
departure becomes **silently worse than declared** — the crate does not do the
check and the caller can no longer do it either.

The encapsulated codes are reached by deserializing, not by building, because
`EncapsulatedAttrs` has no builder. That is the right path to test anyway: a
code the crate will not check is a code that came from outside it.

## A-38 — an upstream defect that was a missing feature

**Closed 2026-08-22**, by being handed a specification naming a `serde_json`
feature I had not looked for.

The finding was accurate about the behaviour and wrong about everything else.
`serde_json` did parse `1.5777777777770001` one ULP below `core::str::parse`,
its parser was not the inverse of its serializer, and a magnitude did drift
across repeated canonical round trips. What was wrong was the conclusion:

> **Open, and upstream.** Nothing in this repository can make `serde_json`'s
> parser agree with its serializer.

`serde_json` has a **`float_roundtrip`** feature that makes exactly that true,
and this repository had not enabled it. The fix is one word in thirteen
manifests. With it the two agree bitwise and canonical form is a fixed point
from the first application:

```text
before   4.4444444444444444e-7 → …4454e-7 → …446e-7 → stable
after    4.4444444444444444e-7 → stable
```

**Three responses were written down and the real one was not among them.** The
entry listed: leave it contained, adopt `arbitrary_precision`, report upstream.
All three took as given that the crate could not fix it. That premise was never
checked — it came from reducing the defect to a minimal case, confirming it,
and stopping. Nobody read the feature list of the dependency the finding was
about.

The upstream report stands and is not wasted: the default parser really is not
the inverse of the default serializer, which is worth someone's attention
whatever this repository does. But it was filed as *the* remedy rather than as
a courtesy, and it delayed the fix by a day.

**`arbitrary_precision` is separately refused**, with evidence, as `SJ2`. It is
incompatible with this crate's `#[serde(tag)]` and `#[serde(flatten)]` layout —
four round-trip tests fail with `invalid type: map, expected f64` — and its
benefit reaches only `serde_json::Number`, where the Reference Model stores
magnitudes as `f64` fields.

**What the pinning test did.** `canonical_json_drifts_on_a_high_precision_float`
asserted the drift was **present** and failed the moment it stopped, with the
message *"If serde-rs/json#1336 was fixed, that is the good outcome: bump
`serde_json`, delete this test, and close A-38."* It fired on the first run
after the feature was enabled and told the next reader what to do. It is kept,
inverted: the property now rests on a cargo feature staying enabled, which is
one careless edit from silently reverting to drift nothing else would notice.

The two fuzz targets are restored to asserting canonical form is a **fixed
point**, which was weakened to "must re-parse" while this was open.

## Closed findings

**A-01** and **A-03** are fixed and kept above with their evidence, because the
evidence is the reason each fix is trusted and because each leaves a residual
that is still live — an inference about `DV_SCALE`, and unbounded recursion
depth. A finding is not deleted when it is fixed; it is marked.

## A-40 — an entire section in force, and nothing behind it

**Severity: Medium. Status: open — object model built 2026-08-26; validation
against an in-memory archetype, and repository resolution of a filled slot,
built 2026-08-30; a bounded `definition`-only cADL parser (`am::cadl`, not
`K15.5` — see its own module documentation for the exact boundary) built
2026-09-02, covering most `C_OBJECT`/`C_PRIMITIVE_OBJECT` shapes and their
assumed values (`A-62`, `A-64`); readers for the `language` and
`terminology` sections built 2026-12-24 (`K15.35`), so that with the header and
`definition` an ADL 2 file builds an `Archetype`; a `description` reader built
the same day (`K15.37`). Flattening is partial (`K15.43`, `K15.44`).
The `annotations` reader landed on 2026-12-29 (`K15.47`). There is still
no `rules` reader and no template expansion.
Scope reviewed 2026-12-29.**

**What happened.** `S1.4` — *the crate MUST NOT implement the Archetype Model* —
was withdrawn on 2026-08-26 and replaced by `S1.21` and
[§15](15-archetypes.md): AOM2 as types, ADL 2 parsing, ADL 1.4 ingestion,
specialisation and flattening, template expansion, operational templates,
validation against an operational template, and a repository abstraction for
retrieval. Thirty-one requirements in §15 plus `S1.21`, all in force from the
day they were written.

**The gap, as it stands.** `K15.1`–`K15.4` are implemented and tested:
`openehr::am` is the AOM2 object model — `ARCHETYPE`, the constraint tree,
multiplicities, and archetype terminology — with construction-time checking of
the AOM2 validity conditions decidable from one artefact (`VARDT`, `VATDF`,
`VACDF`, `VATCD`, `VOKU`), a lossless JSON round trip, and an `Unsupported`
primitive-constraint variant so an unmodellable constraint is carried rather
than dropped. `K15.18`–`K15.23` are implemented and tested since 2026-08-30:
`openehr::am::validate` walks a Reference Model instance against an
`Archetype`'s definition — existence, cardinality, occurrences, RM class and
node identity, and primitive value constraints — reports a construct it cannot
check (a filler without a repository, an unmodelled primitive kind, a
`C_STRING` pattern outside the supported forms of `K15.45`) as
*unchecked* rather than passing it, and keeps the verdict a distinct type from
[`crate::validation`]'s, per `K15.19`. `K15.24`–`K15.27` are implemented and
tested since 2026-08-30 as well: `openehr::am::repository` defines the
retrieval abstraction (`openehr` itself performs no I/O, `K15.25`), and
`validate_with_repository` resolves a `C_ARCHETYPE_ROOT` filler through it —
verifying the repository answered the identifier asked for, requiring the
caller to opt in before validating against a result with no established
provenance (`K15.26`), and never treating a retrieval failure as a pass
(`K15.27`).

**Recounted 2026-12-29.** The [matrix](conformance-matrix.md) marks
13 of the 47 archetype requirements `spec`. Including `S1.21` brings the
total to 14. The September count of sixteen included `S1.21` and preceded
the implementation of `K15.12` and `K15.13`. Some open requirements have
partial implementations.

The earlier account said the definition reader could not read a closed
`ARCHETYPE_SLOT` or `SIBLING_ORDER`. The first was corrected on 2026-09-07
after `A-73`. The second became stale with `K15.40` on 2026-12-24.
`K15.5` remains open. The corpus runner combines the section readers
to build an `Archetype` from four sections. `openehr-archetype` also
reads the metadata and reports any refusal. `rules` and
`component_terminologies` remain unread.

`K15.6`–`K15.7` — that an unimplemented construct is
refused by name at its offset, never skipped or returned as a partial tree —
moved to **•** on 2026-09-03, with tests for `am::cadl` and the two
header readers. ADL 1.4 body ingestion and conversion (`K15.8`, `K15.9`)
remain open. Slot assertions are read (`K15.46`), but `rules` still
blocks `K15.10`. Template expansion and operational templates
(`K15.14`–`K15.17`) remain open. Flattening is partly built since
2026-12-24: an archetype is merged with its parents, and what cannot be merged is
refused (`K15.43`, `K15.44`). Since 2026-12-29 optional alternatives can
share one upper bound after the parent node is removed (corpus run 20).
A reference now follows a unique replacement even along a nested path.
Other shared counts, ambiguous replacements, and copying an excluded
target containing further references still limit `K15.11` (`A-189`).
Validation now checks local references against the current flat definition
(`A-188`), including a definition retrieved for a slot filler.
This crate can tell you whether a
`COMPOSITION` conforms to an archetype it already holds in memory or can
retrieve through a repository it is given, and still cannot tell you whether
it conforms to the *published* archetype named on the instance, because
nothing here reads a whole ADL source into an `Archetype`. A filled `ARCHETYPE_SLOT`
is checked against `is_closed`/`any_allowed()` since `A-60`, which closed
the `crate::path` residual this paragraph used to name (`Node` did not
expose `ARCHETYPED.archetype_id` at all), and against its `include` and
`exclude` since 2026-12-24 (`K15.46`).

**Why this is a finding rather than a plan.** `C0.9` — a gap that is not written
down reads as a pass. A specification section with no code is the most flattering
possible document about a crate, and this repository has already been caught
believing its own documentation twice (**W-09**, **A-26**). The register is where
the distance between the specification and the code is kept visible, and 32
requirements was the largest such distance this crate has carried.

**Evidence, corrected 2026-09-13 and reviewed 2026-12-29.** The August
account said there were no parsers and no repository abstraction. The
September correction pointed to `am::cadl`, `am::adl2`, `am::adl14` and
`am::repository`. It still described flattening as absent. See
[`am::flatten`](../src/am/flatten.rs) and the matrix tests for `K15.43`
and `K15.44` for the operations now supported and the remaining refusals.

That correction also attributed the difference between sixteen and fifteen
open requirements to `K15.32`. Adding an already satisfied requirement
could not change the number open. Expanding the ranges in the September
matrix gave fifteen open `K15` ids. The sixteenth was `S1.21`.

**What holds in the meantime.** `K15.30` and `K15.31` require an explicit
refusal for missing functionality and limit what the documentation can
claim. The [module table](../src/am/mod.rs) records the boundaries.
Reference Model validation alone cannot establish conformance to the
archetype named on the instance (`L10.2`).

**Historical citations, reviewed 2026-12-29.** The reversal of `S1.4`
originally left references to the withdrawn requirement in
`openehr-store/src/store.rs`, `openehr-store/src/schema.rs`,
`openehr-fuzz/README.md` and the engine READMEs. The cited passages no
longer refer to that withdrawal. The database engine floor (`db:S1.4`)
has a separate meaning.

**Residual, added 2026-08-30, closed 2026-09-02.** `validate_with_repository`
resolves a `C_ARCHETYPE_ROOT`, but a bare `ARCHETYPE_SLOT` stayed unchecked
with or without a repository, because `crate::path::Node` — built for AQL and
path resolution, before archetype support existed — exposed only
`archetype_node_id`, the short code, never `ARCHETYPED.archetype_id`, which
is where the identity of whatever fills a slot actually lives. `A-60` added
`Node::archetype_details()` and rewired `am::validate`'s slot handling
(`walk_slot`) around it: a closed slot filled anyway is now a real
violation, an unrestricted slot's filler needs no further check, and a slot
correctly left open needs none either. Restricted slots are covered below.

**Slot assertions, added 2026-09-02, closed for slots 2026-12-24.**
`A-66` added parsing of the `bound_path SYM_MATCHES CONTAINED_REGEXP`
form of `include` and `exclude`. At the time `walk_slot` could only
report a restricted slot as unchecked. It now evaluates the supported
forms (`K15.45`, `K15.46`). The wider assertion language in `rules`
remains open under `K15.10`.

**Residual, added 2026-09-02, closed 2026-09-02.** `am::cadl` could not
parse any ISO8601 date, time, date-time, or duration literal at all,
discovered while extending assumed-value parsing (`A-64`) and tracked
separately as `A-65`: a lexer defect, not a grammar-coverage gap, affecting
every use of the four temporal `CPrimitive` kinds this parser's own
dispatch table already named, not merely their assumed values. `A-65`
added a dedicated lexer scan for the shape and closed it the same day it
was found.

## A-41 — the matrix's totals went stale, again

**Severity: Low. Status: fixed — re-derived mechanically to 344 on 2026-08-26.**

**What happened.** [`conformance-matrix.md`](conformance-matrix.md) stated three
different totals at once: a sentence claiming *300 ids, 300 covered*, a totals
table summing to **291**, and rows covering **311**. All three were written to be
derived from the tables, and none was re-derived after the requirements that
followed them.

**Why the existing guard did not catch it.** The `claims` job re-derives
*coverage* — every requirement has exactly one row — which is what **A-26**
asked for, and it passed the whole time. Coverage and tally are different
claims, and only one of them was mechanised. That is **A-26** one level down: the
boast moved from "every id has a row" to "here is how many of each", and the new
boast had no check.

**Fix.** Both numbers re-derived by expanding every `Id` cell and counting
statuses: 344 requirements, 344 covered, and a per-status tally that now includes
the `spec` and `withdrawn` statuses this reversal introduced.

**Residual.** The tally is still hand-transcribed into the file. The honest
statement is in the matrix itself — it names the method, so the next reader can
re-run it — and mechanising the tally the way coverage is mechanised is the
better fix, not yet done.

## A-42 — three more invariants checked at construction and nowhere else

**Severity: Medium. Status: fixed.**

Found by re-reading the canonical RM's own invariant list against what
`Validate` actually walks, the same method `A-23` used — not by a fuzzer or a
bug report, and not restating `A-23` itself: this is three fresh instances of
its exact shape, in three different classes.

**Found.**

1. `AUDIT_DETAILS.System_id_valid` and `Change_type_valid`. `AuditDetails::new`
   checks both, but `impl Validate for Version<T>` (the fix `A-23` added)
   never visited `self.commit_audit()` — it covered the version's own
   envelope invariants and stopped short of the audit record every commit
   carries. `check_attestation` was no better: it checked an attestation's
   committer (`Committer_valid`) but not the same `AUDIT_DETAILS`'s
   `system_id`/`change_type`. Measured: a `VERSION` deserialized from JSON with
   `"system_id":""` and a `change_type` code outside `audit_change_type`
   reported no violation for either.
2. `ISM_TRANSITION.Transition_valid`. `IsmTransition::with_transition` checks
   that `transition` is from the `instruction_transitions` group; the `Action`
   arm of `impl Validate for Entry` checked `current_state` and never
   `transition`, immediately beside it in the same struct.
3. `INTERVAL_EVENT.Math_function_validity`. `IntervalEvent::new` checks that
   `math_function` is from the `event_math_function` group; the `Interval` arm
   of `impl Validate for Event` called `check_coded_text` on it (the
   `DV_CODED_TEXT`-level rubric check) but never the group-membership check
   that is `Math_function_validity` itself.

All three are `A-23`'s shape exactly: a rule a constructor enforces, on a type
that also derives `Deserialize`, which writes the field straight in and calls
no constructor (`db:V9.8`, `lib` side).

**Fixed.** A shared `check_audit_details` helper (checking all three
`AUDIT_DETAILS` invariants, including `Committer_valid`) is called from both
`impl Validate for Version<T>` and `check_attestation`, replacing the
narrower, duplicated `check_party` call the latter used alone. `Transition_valid`
and `Math_function_validity` are each a direct group-membership check beside
the sibling check already there, matching that sibling's own style rather
than introducing a new one.

`openehr/tests/canonical_json.rs`'s `kitchen_sink()` fixture already builds a
real `ISM_TRANSITION` and `INTERVAL_EVENT` through their checked constructors;
a new test corrupts each in a serialized copy and confirms `validate()`
reports it, then confirms the unmodified fixture stays clean — a check strict
enough to fail only on the corrupted copy, not the original. A second new
test extends the existing `a_version_envelope_is_checked_on_data_that_arrived_as_json`
JSON-literal test (the one `A-23` added) with a bad `system_id` and a bad
`change_type`, the same way that test already covers `Lifecycle_state_valid`
and `Data_valid`.

**Residual.** None found in this pass. The method — re-reading invariants
against `Validate`'s actual walk rather than trusting a prior fix's scope —
is the same one that found `A-23`'s two other invariants inside itself; it was
not re-run over the rest of the RM exhaustively, so more instances of this
shape may remain uncounted.

## A-43 — `INTERVAL<T>` had no interval-vs-interval operations

**Severity: Low. Status: fixed.**

Found while cross-checking `openehr::base` against the canonical BASE
foundation types (`openEHR/specifications-BASE`,
`org.openehr.base.foundation_types.interval.adoc`), which declares three
abstract functions on `INTERVAL`: `has(e: T)` (element membership),
`intersects(other: INTERVAL)`, and `contains(other: INTERVAL)`. This crate's
`Interval<T>` had only the first, under the name `contains` — a name already
public and not renamed to make room for the other two, since a rename is a
breaking change for a method that already does what it says.

**Why this is Low rather than Medium.** Nothing in this crate calls for
either missing operation yet: `am::multiplicity::MultiplicityInterval::narrows`
hand-rolls the same interval-vs-interval logic for a different type, because
`base::Interval` offered it nowhere generically — a duplicated rule waiting to
diverge, in the shape CLAUDE.md's Gregorian-leap-rule note warns about, but not
yet a defect anyone has hit.

**Fixed.** `contains_interval` (all points of `other` are points of `self`)
and `intersects` (at least one limit of `other` falls strictly inside `self`).
Both compare bounds directly through `SemanticOrd` rather than reusing
`contains` on `other`'s raw bound values, which gets one case wrong: `self =
(0, 10)`, `other = (0, 5)` share the excluded point `0`; neither interval
contains it, so `self.contains(0)` alone answers `false` and a check built on
it would wrongly conclude `other` is not contained, when every point `other`
actually has (everything strictly between `0` and `5`) is a point of `self`.
Worked through by hand before writing the implementation, not found by a
failing test — the naive approach was never committed — and then confirmed
by a test built for exactly this shape.

Six new tests, including the shared-excluded-boundary case above, an
open-vs-closed-at-the-same-point case, one-sided-unbounded intervals (both
directions), and `intersects`'s "touching but not overlapping" case
(`(0, 10)` and `(10, 20)`, open at the shared point on at least one side, so
neither interval contains it and they do not intersect).

**Residual.** `MultiplicityInterval::narrows` was not rewritten to use the new
methods — it operates on a different type (`am::multiplicity`'s own interval,
not `base::Interval`), so there is no direct duplication to remove, only a
parallel implementation that could in principle be expressed the same way if
the two types were ever unified. Not attempted here.

## A-44 — two cardinality/occurrences agreement rules `C_ATTRIBUTE` did not check

**Severity: Low. Status: fixed.**

Found by diffing `openehr::am`'s implemented surface against AOM2's own
class definitions (`openEHR/specifications-AM`,
`docs/AOM2/master04.5-constraint_model-class_definitions.adoc`), not against
anything the crate's own documentation had flagged — `am/mod.rs` and
`spec/15-archetypes.md` already disclose the large gaps (no parser, no
flattening, `VASID`/`VACSD` unchecked) accurately; these two were not among
them.

**Found.**

1. `VACMCU`. Where a container attribute's cardinality states a finite upper
   bound, every child's own occurrences, where finite, must have an upper
   bound no greater than it. `CAttribute::container` already summed the
   children's *lower* bounds against the cardinality's upper bound
   (`a_cardinality_that_cannot_hold_its_children_is_refused`), but never
   compared an individual child's *upper* bound against it — so a cardinality
   of `0..2` accepted a single child declared `0..10` without complaint,
   which no runtime resolving that constraint against real data could
   satisfy.
2. `VACSO`. A single-valued attribute's child occurrences must not have a
   finite upper bound greater than `1`. `CAttribute::single` validated only
   that the attribute name was non-empty; a child declared `0..3` under a
   single-valued attribute — which by definition holds at most one object —
   was accepted.

**Fixed.** `CAttribute::container` gains the `VACMCU` check alongside its
existing lower-bound-sum one. `CAttribute::single` gains the `VACSO` check —
which required extracting a private `new_raw` constructor shared by both
`single` and `container`, since `container` had been built *on* `single`:
adding `VACSO` inside `single` directly would have made every container
attribute's children subject to a rule that exists specifically because a
single-valued attribute cannot hold more than one object, wrongly refusing
container children that legitimately occur more than once. Caught before it
shipped, by reasoning through what `container`'s existing delegation to
`single` implied for the new check, not by a failing test.

Four new tests, including one confirming a child `VACSO` refuses under
`single` is accepted unchanged under `container` — the case that would have
silently broken had the two checks not been separated.

**Residual.** The AM object model's other agreement rules between
`C_ATTRIBUTE`'s cardinality and its children's constraints — `VACMLB` (the
existing lower-bound-sum check) already accounted for — were the two checked
here. This pass did not re-derive the full AOM2 validity-rule list
exhaustively against every `C_ATTRIBUTE`/`C_OBJECT` construction path;
`A-40`'s residual (specialisation, `VASID`/`VACSD`, flattening) remains the
larger, already-declared gap this finding does not touch.

## A-45 — the four temporal primitive constraint kinds were entirely unmodelled

**Severity: Medium. Status: fixed.**

Found while cross-checking `openehr::am::CPrimitive` against AOM2's own
constraint-kind list: `C_DATE`, `C_TIME`, `C_DATE_TIME`, and `C_DURATION`
had no variant at all. A node governed by any of the four fell into
`CPrimitive::Unsupported` and was always reported `Unchecked` — disclosed
accurately (`CPrimitive::Unsupported`'s own doc comment names this as
deliberate, and `K15.20` requires exactly this rather than a silent pass),
but with a practical cost the disclosure did not size: most realistic
clinical archetypes constrain at least one date or time field (event time,
onset, therapeutic frequency), so `validate_against_archetype` reported at
least one `Unchecked` node — and therefore `is_conformant() == false` — on
nearly every real archetype, not an edge case.

**Why it had not been done already.** `base::Interval<T>` requires `T:
SemanticOrd`, and none of `base::Date`/`Time`/`DateTime`/`Duration`
implemented it — each has its own inherent `semantic_cmp` (used internally
by the RM's `DvDate`/`DvTime`/etc. wrappers), but no `SemanticOrd` impl, so
`Interval<Date>` was a compile error before this, not a missing check
someone chose to skip.

**Fixed**, in two parts:

1. `SemanticOrd` implemented for all four `base` temporal types, each
   delegating to the type's own already-tested inherent `semantic_cmp` —
   `base::interval`'s own doc comment is explicit that this trait has **no**
   blanket impl, deliberately, so a type reaching `Interval<T>` needs this
   decision made for it, not inherited from satisfying some other bound.
2. `CPrimitive::Date`/`Time`/`DateTime`/`Duration` added, each `{ range:
   Vec<Interval<T>>, pattern: Option<String> }` — a *list* of ranges, matching
   AOM2's own `C_DATE.constraint: List<Interval<Iso8601_date>>` shape, not an
   approximation of `C_INTEGER`/`C_REAL`'s discrete-list-plus-one-range shape.
   `pattern` is carried and never evaluated, the same choice already made for
   `C_STRING`'s own pattern field, for the same reason (no pattern-matching
   implementation exists) — reported `Unchecked` rather than silently
   ignored, same as `C_STRING`'s.

No change was needed in `crate::path`: it already exposed
`DV_DATE`/`DV_TIME`/`DV_DATE_TIME`/`DV_DURATION`'s `value` attribute as
`Scalar::Str` of the ISO 8601 lexical text, which is exactly what the new
`check_temporal` parses and compares.

Ten new tests: four in `base::iso8601` proving `Interval` over each of the
four types uses the semantic comparison (not a lexical one — `PartialOrd` is
deliberately not implemented for these types, `lib:A-32`); six in
`am::validate` — a table-driven test covering all four kinds' range checks
in one pass, plus a dedicated pattern-is-unchecked test matching
`C_STRING`'s own equivalent test.

**Residual.** `pattern` matching itself remains unimplemented for all five
kinds that carry one (`C_STRING` and the four here) — `valid_iso8601_date_
constraint_pattern`-style matching is its own, separately scoped piece of
work, not attempted in this pass.

## A-46 — `C_PRIMITIVE_OBJECT` had no way to carry a `node_id`

**Severity: Low. Status: fixed.**

Found while cross-checking `openehr::am::CObject`'s node-id story end to end.
Every `C_OBJECT` has a `node_id` (`org.openehr.am.aom2.c_object.adoc`:
`1..1`), and `CObject::node_id`'s own dispatcher already read
`CPrimitiveObject`'s field — `Self::Primitive(o) => o.node_id.as_deref()` —
but nothing existed to ever set that field to anything but `None`.
`CPrimitiveObject::new` always left it `None`, and there was no
`with_node_id` to call afterwards, unlike `CArchetypeRoot`, which already had
one.

**Fixed** — `CPrimitiveObject::with_node_id`/`node_id()` added, mirroring
`CArchetypeRoot`'s own pair. Also added: `CPrimitiveObject::PRIMITIVE_NODE_ID`,
the constant `"Primitive_node_id"` — AOM2's own sentinel
(`org.openehr.am.aom2.c_primitive_object.adoc`: "the `_node_id_` attribute
will have the special value `Primitive_node_id`" for a `C_PRIMITIVE_OBJECT`
written inline in ADL with no node id of its own). The sentinel is a literal
string, not coded id-/at-/ac- syntax, so a bare `NodeIdSyntax::of` check
would reject it; `with_node_id` short-circuits on an exact match against the
constant before falling back to `NodeIdSyntax::of` for every other value.

Three new tests: a real `at`-code set and read back through both
`CPrimitiveObject::node_id` and `CObject::node_id`; the sentinel itself
accepted (confirming `NodeIdSyntax::of` alone would have rejected it, so the
short-circuit is doing real work, not standing in for a case that already
passed); and a malformed value — neither a valid code nor the sentinel —
refused with `ParseError`, the same shape as the existing malformed-node-id
test for `CArchetypeRoot`.

**Not attempted.** `C_PRIMITIVE_OBJECT.assumed_value` — the default value
offered to template authoring and archetype-editor UIs — remains unmodelled;
it has no bearing on the conformance-checking path this crate implements and
was ranked below this finding in the same research pass for that reason.

## A-47 — `Terminology_code`/`Terminology_term` did not exist

**Severity: Low. Status: fixed.**

Found while researching BASE for classes this crate had never checked
against its own source, rather than assuming coverage from the identifiers
and foundation types it already has. `Terminology_code`
(`org.openehr.base.foundation_types.terminology_code.adoc`) is not
`CODE_PHRASE`: `CODE_PHRASE.terminology_id` is a structured
`TerminologyId`, while `Terminology_code.terminology_id` is a bare
namespace `String`, and `Terminology_code` additionally carries an optional
`terminology_version` and an optional `uri`. Neither it nor
`Terminology_term` — the term-text/concept-reference pairing built on it —
existed in this crate under any name.

**Why this one, on its own.** `Terminology_code` is the declared type of
`AUTHORED_RESOURCE.original_language`, `RESOURCE_DESCRIPTION_ITEM.language`,
and `TRANSLATION_DETAILS.language` (`org.openehr.base.resource.*.adoc`) —
three classes this crate does not model, and `S1.1`'s own package list
(`RM Data Types, Data Structures, Common, EHR, and Demographic`) does not
name the `resource` package they belong to, so building the three of them is
a separate scope decision this finding does not make. `Terminology_code`
itself is independently well-formed and useful on its own terms — it is a
correct, small addition regardless of whether the three classes above are
ever built — which is why it is recorded here rather than held back until
they are.

**Fixed** — `openehr::base::TerminologyCode` and `TerminologyTerm` added.
Neither class declares an invariant in its own BASE class definition (unlike
`CODE_PHRASE`'s `Code_string_valid`), so both constructors are infallible —
adding a non-empty-string check by analogy with `CODE_PHRASE` without a
cited invariant to require it would be exactly the kind of unverified claim
`W0.3` exists to catch. `uri` is carried as a plain, unvalidated `String`:
this crate has no BASE-level `Uri` type distinct from the Reference Model's
`DV_URI`, and building one was out of scope for this finding.

Five new tests: construction with and without the optional fields, a
`TerminologyTerm` pairing, and canonical-JSON round-tripping including that
absent optional fields are omitted from the JSON rather than written `null`.

**Not attempted.** `AUTHORED_RESOURCE`, `RESOURCE_DESCRIPTION`,
`RESOURCE_DESCRIPTION_ITEM`, and `TRANSLATION_DETAILS` remain entirely
unmodelled. Whether this crate should model them at all is an open scope
question this finding does not resolve, since `S1.1` does not commit the
crate to the `resource` package the way it does to Data Types, Data
Structures, Common, EHR, and Demographic.

## A-48 — `C_PRIMITIVE_OBJECT.assumed_value` had no field

**Severity: Low. Status: fixed.**

Found in the same AM research pass that produced `A-46`, and ranked below it
there for the reason repeated in this crate's own module documentation:
`assumed_value` — the default a template author or a form generator would
offer when data supplies none — has no bearing on
`validate_against_archetype`'s tree walk, which checks values *present* in a
real instance and never looks at an archetype's own defaults. It remained
unaddressed until now for that reason, not because it was forgotten.

`assumed_value: Any` (`org.openehr.am.aom2.c_primitive_object.adoc`) also
carries its own invariant, `Inv_valid_assumed_value: valid_value
(assumed_value)` — the value must conform to the same node's `constraint`.

**Fixed, with the invariant explicitly not enforced.** `PrimitiveValue`
added — `Boolean`, `Integer`, `Real` (via `base::Real`, not `f64`, for the
`D3.18d` reason), and one `Text` variant standing in for `C_STRING`,
`C_DATE`, `C_TIME`, `C_DATE_TIME`, `C_DURATION`, and `C_TERMINOLOGY_CODE`
alike, the same collapsing `crate::path::Scalar::Str` already makes for the
corresponding `DataValue`s. `CPrimitiveObject::with_assumed_value`/
`assumed_value()` attach and read it. `Inv_valid_assumed_value` is carried
unchecked, the same choice already made for `C_STRING`'s `pattern`
(`A-45`'s residual) — a `Boolean` assumed value attached to a `C_INTEGER`
constraint is accepted exactly as given, not refused. Checking it for real
would need the same per-kind conformance logic `am::validate`'s
`walk_primitive`/`check_temporal` already have, decoupled from the
`Ctx`/reporting machinery those are built around — a larger piece of work
than this finding's own scope, and not attempted here.

Five new tests: a matching-kind assumed value attached and read back; a
mismatched-kind one accepted rather than refused, confirming the
non-enforcement is real and not accidental; canonical-JSON round-tripping,
including that an absent `assumed_value` is omitted rather than written
`null`; and the untagged-enum ordering that lets a whole-number JSON literal
read as `Integer` rather than falling through to `Real`.

**Not attempted.** `Inv_valid_assumed_value` itself, as above. AOM2's other
`C_PRIMITIVE_OBJECT` function, `has_assumed_value()`, is not added — a
caller can already ask `assumed_value().is_some()`, and a second, redundant
accessor would be exactly the kind of duplicated logic this repository's own
history (`lib:A-33`) warns against maintaining in two places.

## A-49 — the ADL header readers used the wrong archetype-identifier grammar

**Severity: Medium. Status: fixed, residual documented.**

Found while implementing `ARCHETYPE_HRID` as its own type (AOM2's
`org.openehr.am.aom2.archetype_hrid.adoc`) and checking it against
`openEHR/adl-antlr`'s real grammar files, rather than assuming the type this
crate already had — `base::ArchetypeId` — was what the header actually
names. It is not. Both `adl14.g4`'s `archetype` rule and `adl2.g4`'s
`authored_archetype` rule name the header's own identifier `ARCHETYPE_HRID`,
a lexer token distinct from and richer than `ArchetypeId`'s grammar:

```text
ARCHETYPE_HRID       : ARCHETYPE_HRID_ROOT '.v' ARCHETYPE_VERSION_ID ;
ARCHETYPE_HRID_ROOT  : (NAMESPACE '::')? IDENTIFIER '-' IDENTIFIER '-' IDENTIFIER '.' LABEL ;
ARCHETYPE_VERSION_ID : DIGIT+ ('.' DIGIT+ ('.' DIGIT+ (('-rc'|'-alpha'|'-beta') ('.' DIGIT+)?)?)?)? ;
```

`ArchetypeId::from_str` accepts neither the optional `namespace::` prefix
nor a prerelease suffix (`-rc.4`, `-alpha`, `-beta`) on the version — both
committed this session in `adl14.rs`/`adl2.rs` (`428dfb2`, `161a193`), both
citing `ARCHETYPE_HRID` in their own error messages without checking the
text actually parsed to that grammar. A real archetype header using either
form would have been refused by a reader whose own module documentation
already named the grammar it should have accepted.

**Fixed** — `openehr::am::ArchetypeHrid` and `VersionStatus` added, parsed
against the grammar above (including its own laxity relative to AOM2's
class-level invariant, `Inv_release_version_validity`, which declares a
strict three-part version the grammar itself does not require — the same
`I2.15`-shaped departure this crate already made for `ArchetypeId`, made
explicit in `ArchetypeHrid`'s own module documentation rather than repeated
silently). `Adl14Header.archetype_id` and `Adl2Header.archetype_id` now hold
an `ArchetypeHrid`; eleven new tests cover the namespace prefix, the three
prerelease suffixes, the departure case, and four refusal shapes. All 13
pre-existing `adl14`/`adl2` tests pass unchanged, since every fixture they
use is plain classic-form text that both grammars accept identically.

**Residual, documented rather than silently left.** `specializes` on both
header types is unchanged — still `Option<ArchetypeId>`. ADL 1.4's
`specialization_section` names its parent with a third, different token,
`ARCHETYPE_REF` (namespace prefix allowed, no prerelease suffix, an
unbounded chain of `.DIGIT+` version segments); ADL 2's own
`specialize_section` allows *either* `ARCHETYPE_HRID` or `ARCHETYPE_REF`
(`cadl2.g4`: `archetype_ref: ARCHETYPE_HRID | ARCHETYPE_REF`).
`ArchetypeId` is closer to `ARCHETYPE_REF` than to `ARCHETYPE_HRID` but is
not exactly either — it lacks the namespace prefix both allow, and caps the
version at three parts where `ARCHETYPE_REF` does not. Reconciling
`ArchetypeId` itself against `ARCHETYPE_REF`, or building a true union type
for ADL 2's `archetype_ref` parser rule, is a separate piece of work: unlike
the header's own identifier, `ArchetypeId` is a `base` type used pervasively
across Reference Model data (`ARCHETYPED.archetype_id`), so widening it
is a larger, more consequential change than adding a new, narrowly-scoped
type was, and was not undertaken in this pass.

## A-50 — `C_COMPLEX_OBJECT` had nowhere to put a tuple constraint

**Severity: Medium. Status: fixed.**

Found while comparing this crate's `am::constraint` module against the full
class list `openEHR/specifications-AM`'s `docs/UML/classes/` directory names,
rather than against the subset of AOM2 this crate already claimed to model.
Several `am.aom2.constraint_model` classes have no counterpart here —
`SIBLING_ORDER`, `C_COMPLEX_OBJECT_PROXY`, `CONSTRAINT_STATUS`, and the
`C_SECOND_ORDER` family among them — and this finding is about one member of
that family specifically: `C_SECOND_ORDER`'s two concrete children,
`C_ATTRIBUTE_TUPLE` and `C_PRIMITIVE_TUPLE`, ranked above the others because
of what they attach to, not because they were the only gap found.

**Why this one, and why it ranks above `SIBLING_ORDER` or `RM_OVERLAY`,
the AOM2 research pass's other candidates.** `C_ATTRIBUTE_TUPLE` is not a rare
corner of the model. AOM2's own second-order-constraints section states
plainly that it "replaces all domain-specific constraint types defined in
ADL/AOM 1.4, including `C_DV_QUANTITY` and `C_DV_ORDINAL`"
(`openEHR/specifications-AM`,
`docs/AOM2/master04.3-constraint_model-second_order.adoc`) — the mechanism
every `DV_QUANTITY` archetype node uses to pair a unit with the magnitude
range that unit implies (`"deg F"` with `32.0..212.0`, `"deg C"` with
`0.0..100.0`, never the two crossed), and every `DV_ORDINAL` node uses to
pair a numeric value with its coded symbol. `DV_QUANTITY` and `DV_ORDINAL`
are two of the most common leaf types in the published archetype corpus.
Without this field, an archetype using the tuple form for either one could
not be represented in this crate's object model at all: not accepted and
checked, not accepted and reported unchecked, not even round-tripped through
JSON — `CComplexObject` had no field to deserialize the constraint into, so
it silently vanished on read, the same silent-loss shape `A-46` and `A-48`
each found in `C_PRIMITIVE_OBJECT`. `SIBLING_ORDER` by contrast only matters
inside a specialised archetype (`K15.11`–`K15.13`, not implemented) — a real
gap, but not reachable by anything this crate can build yet. `RM_OVERLAY` is
reachable today (it is an attribute of `ARCHETYPE` itself, not gated on
templates), but is a gap in a different class — `Archetype`, not
`CComplexObject` — and closing it is not this finding's scope; see **Not
attempted** below.

**Fixed.** `openehr::am::CPrimitiveTuple` and `CAttributeTuple` added to
`am::constraint`, and `CComplexObject::with_attribute_tuples` attaches them —
a builder rather than a `new` parameter, the same choice `A-46` and `A-48`
made for `C_PRIMITIVE_OBJECT`'s own late-added fields, since most callers
never use this attribute and `#[serde(default)]` on the new field keeps
JSON written before this existed readable. One structural invariant is
checked at construction: every row in `CAttributeTuple`'s `tuples` must
supply exactly as many values as `members` names attributes, cited directly
from AOM2's own text — `C_PRIMITIVE_TUPLE.members`' description states "each
member... corresponds to one of the `C_ATTRIBUTEs` referred to by the owning
`C_ATTRIBUTE_TUPLE`" (`openEHR/specifications-AM`,
`docs/UML/classes/org.openehr.am.aom2.c_primitive_tuple.adoc`) — a row naming
three values for a two-attribute tuple has a value with nothing to
correspond to. `CPrimitiveTuple::members` is refused empty for a
narrower reason: AOM2 marks it `1..1` where `C_ATTRIBUTE_TUPLE.members` and
`.tuples` are both `0..1`, and a Rust `Vec` has no `Void` to carry that
distinction, so the mandatory case is translated the way
`ArchetypeTerminology::new` already translates one elsewhere in this module —
refusing empty rather than letting it silently stand in for absent.

`am::validate::walk_complex` now visits `CComplexObject::attribute_tuples`
and reports each one `Unchecked`, naming the attributes it covers, rather
than the two other options: silently ignoring it (what happened before this
finding, by omission) or silently treating it as satisfied (what `K15.20`
forbids). Checking it for real would mean picking the one `C_PRIMITIVE_TUPLE`
row whose values match the instance's actual values across every named
attribute *at once* — a different shape of check than `walk_attribute`'s
per-attribute walk, and a larger piece of work than this finding's own scope.

Eight new tests: the units/magnitude example from AOM2's own
second-order-constraints document built and read back; the arity-mismatch
invariant refused, naming the reason; the `1..1` empty-members case refused;
the `0..1` empty-tuples case accepted; the builder's default (absent unless
attached) checked through both `CComplexObject` and `CObject`;
canonical-JSON round-tripping; and a fixture written as though from before
this field existed — literal JSON with no `attribute_tuples` key at all —
still deserializing, confirming `#[serde(default)]` is doing real work and
not merely present. `am::validate` gained one more: the units/magnitude
example wired into a real `EVALUATION`/`ELEMENT`/`DV_QUANTITY` walk,
confirming the report names
`"C_ATTRIBUTE_TUPLE co-varying constraint is not evaluated"` with
`"units, magnitude"` as the detail, and that no violation is raised for data
the tuple was never consulted against.

**Not attempted.** `C_ARCHETYPE_ROOT` does not gain the field, though AOM2
declares it a `C_COMPLEX_OBJECT` subtype and so inherits `attribute_tuples`
formally. This crate's own `CArchetypeRoot` already carries the matching
asymmetry for `attributes` — always empty, with no builder to populate it,
matching AOM2's own note that "In all uses within source archetypes and
templates, the `_children_` attribute is `Void`" (`openEHR/specifications-AM`,
`docs/UML/classes/org.openehr.am.aom2.c_archetype_root.adoc`) — so adding
`attribute_tuples` there alone, with no way to populate `attributes` either,
would model an inheritance relationship this crate does not otherwise
represent. `SIBLING_ORDER` remains unmodelled and, unlike this finding, is
genuinely gated on specialisation: its own class documentation states it
applies only "on a `C_OBJECT` within a container attribute in a specialised
archetype", which is `K15.11`–`K15.13`, not implemented. `RM_OVERLAY` is a
different shape of gap and this finding does not close it either: it is an
optional attribute of `ARCHETYPE` itself, the same level as `rules`
(`EXPR_CONSTRAINT`, also unmodelled) — reachable today, not gated on
specialisation or templates — and `Archetype` in `am::archetype` has no field
for either one. That is a separate, `ARCHETYPE`-level gap, not a
`C_COMPLEX_OBJECT`-level one, and is left for its own finding rather than
folded into this one. Actually evaluating a tuple constraint during
validation — matching an instance's values to one row — is deferred for the
same reason `Inv_valid_assumed_value` was in `A-48`: a larger piece of work,
decoupled from `walk_complex`'s existing per-attribute shape, and not
attempted here.

## A-51 — a soft terminology constraint was checked as though it were required

**Severity: Medium. Status: fixed, residual documented.**

Found while reading `C_TERMINOLOGY_CODE`'s own primary source
(`openEHR/specifications-AM`,
`docs/UML/classes/org.openehr.am.aom2.c_terminology_code.adoc`) to compare
this crate's `CPrimitive::TerminologyCode` variant against it — the same
per-class comparison that found `A-50` — rather than assuming the variant
already committed to this repository's history was complete because it had a
name and a citation-free existence.

**What was missing, and what it did in the meantime.** AOM2's
`C_TERMINOLOGY_CODE` carries a `constraint_status` attribute
(`CONSTRAINT_STATUS`: `required`, `extensible`, `preferred`, `example`) that
this crate had no field for at all. `openEHR/specifications-AM`,
`docs/ADL2/master04.5-cadl_primitive_types.adoc` states plainly what the
three non-`required` values mean: "Formally, all three of these statuses are
the same as a value constraint specifying only the RM type as being a
terminology code... which is to say, at the archetype level, validity of the
data instance is achieved by supplying *any terminology code*." An
`extensible`, `preferred`, or `example` terminology constraint is satisfied
by any coded value whatsoever — the whole reason ADL offers the three
statuses is to let an archetype suggest a value set without binding the
instance to it. With no field to carry `constraint_status`, `am::validate`'s
`walk_primitive` had no way to know a constraint was soft, and checked every
`C_TERMINOLOGY_CODE` as though it were `required`: a real archetype using
`extensible [ac2]` — the openEHR specification's own recommended pattern for
handling terminology gaps in a novel condition, named explicitly in
`master04.5-cadl_primitive_types.adoc`'s own soft-constraint section — would
have every conformant instance whose code is not already in the value set
reported as a `C_TERMINOLOGY_CODE` violation. That is a false verdict on
conformant clinical data, the same class of defect `A-01` found in three
quantity rules, not merely an absent field.

**Fixed.** `openehr::am::ConstraintStatus` added — `Required`, `Extensible`,
`Preferred`, `Example` — with `is_required()` mirroring AOM2's own
`constraint_required()` for the non-`Void` case (`Void`/`None` is read as
`Required` at the call site, matching AOM2's own stated default "in a
top-level archetype", the only kind this crate builds). `CPrimitive
::TerminologyCode` gained a `constraint_status: Option<ConstraintStatus>`
field, additive and `#[serde(default)]` so JSON written before this existed
still deserializes. `walk_primitive`'s `C_TERMINOLOGY_CODE` arm now checks
`constraint_status` first: anything but `Required` skips the `code_list`/
`ac`-code check entirely rather than reporting a violation, matching AOM2's
own stated semantics exactly rather than approximating them — and, per that
same semantics, is not reported `Unchecked` either, since a soft constraint's
outcome is fully determined (always satisfied by any code), not merely
unevaluated.

Four new tests: `ConstraintStatus::is_required` true only for `Required`;
canonical-JSON round-tripping including the field's omission when absent;
a fixture written as though from before `constraint_status` existed —
literal JSON with no such key — still deserializing; and, in `am::validate`,
an `extensible` constraint naming one code accepting an instance carrying a
completely different one, with neither a violation nor an unchecked entry,
confirming the fix is a real behavioural change to `walk_primitive` and not
merely a field that round-trips.

**Not attempted — the residual named in `CPrimitive::TerminologyCode`'s own
module documentation.** AOM2's `constraint` attribute is a single `String` —
one `at`-code, or one `ac`-code naming a value set — never a list; ADL's own
way of offering several alternative codes is several sibling `C_OBJECT`s
under one attribute, the same alternative-matching shape every other node
kind already uses via `CAttribute::children`. This variant's own
`code_list: Vec<String>` field has no counterpart in AOM2 at all, was not
re-derived from the primary source when it was first written, and predates
this pass. Correcting the shape — most likely removing `code_list` in favour
of the sibling-alternative pattern — is a breaking change to a type that
shipped in a published version (`openehr` 0.7.0 brought the Archetype Model
into scope), and deciding how to land a breaking AM change is `agents
/publishing.md`'s process, not a decision this finding makes unilaterally.
Recorded here rather than fixed silently or left for a future reader to
rediscover (`C0.9`).

## A-52 — `ARCHETYPE.rm_overlay` did not exist

**Severity: Low. Status: fixed.**

Found immediately after `A-51`, reading `ARCHETYPE`'s own class definition
(`openEHR/specifications-AM`,
`docs/UML/classes/org.openehr.am.aom2.archetype.adoc`) while checking the
`Archetype` struct against it attribute by attribute rather than assuming
the four attributes this crate already modelled — `archetype_id`,
`parent_archetype_id`, `definition`, `terminology` — were the whole class.
`rm_overlay: RM_OVERLAY` (`0..1`) had no counterpart at all: `RM_OVERLAY`,
`RM_ATTRIBUTE_VISIBILITY`, and `VISIBILITY_TYPE` did not exist in this crate
under any name, so an archetype declaring visibility or an alias for an
RM attribute outside its constrained structure would lose that information
silently on JSON read, the same shape of loss `A-46` and `A-50` each found —
`Archetype` had no field to deserialize it into.

**What this is not.** `rm_overlay` carries no conformance meaning: hiding an
attribute from an authoring tool, or aliasing it, does not change whether an
instance conforms, and `org.openehr.am.aom2.rm_overlay.adoc` names no
invariant connecting the two. This is authoring-tool metadata, and
`am::validate::validate_against_archetype` does not read it — the new
module's own documentation says so before it says anything else, the same
discipline `am::validate`'s own module header already applies to what it
does and does not check.

**Fixed.** `openehr::am::RmOverlay`, `RmAttributeVisibility`, and
`VisibilityType` added in a new `am::rm_overlay` module. `RmAttributeVisibility
::new` checks AOM2's own `Inv_alias_validity` (`alias /= Void implies
visibility /= Void`) — an alias with no stated visibility names an attribute
without saying anything a tool can act on. `RmAttributeVisibility::alias` is
typed `openehr::base::TerminologyCode`, matching AOM2's own attribute type
exactly rather than approximating it with a bare `String` — the first
consumer of the type `A-47` added for exactly this reason, since `A-47`
itself noted the three classes it was building the type *for*
(`AUTHORED_RESOURCE`, `RESOURCE_DESCRIPTION_ITEM`, `TRANSLATION_DETAILS`)
remained unmodelled; `RM_ATTRIBUTE_VISIBILITY` reaches it first.
`Archetype::with_rm_overlay` attaches one, `#[serde(default,
skip_serializing_if = "Option::is_none")]` keeping JSON written before this
existed both readable and unchanged in shape when the field is unused.

Six new tests: `Inv_alias_validity` refused and then satisfied once a
visibility accompanies the same alias; a visibility with no alias needing no
alias check at all; one overlay carrying two independent path statements;
canonical-JSON round-tripping; the builder's default (absent unless
attached) on `Archetype` itself; and a fixture written as though from before
`rm_overlay` existed — an `Archetype`'s own JSON with no such key — still
deserializing.

**Not attempted.** `rm_visibility`'s path keys are carried as written and not
checked against `crate::path::Node` or resolved in any way — the class's own
description says a path may be "at deeper non-constrained RM paths from an
object or the root", which by definition are paths this crate's own
constraint tree does not describe, so there is nothing in an `Archetype` to
validate a path against even in principle.

**A residual noticed in passing, checked in the next pass and cleared.**
`parent_archetype_id` is typed `Option<ArchetypeId>` here, but AOM2's own
attribute is a bare `String`, described as "may take the form of an
archetype interface identifier, i.e. the identifier up to the major version
only, or may be a full archetype identifier". Checked against
`openEHR/adl-antlr`'s own grammar (`src/main/antlr/adl/base_lexer.g4`):
`ARCHETYPE_REF: ARCHETYPE_HRID_ROOT '.v' INTEGER ('.' DIGIT+)*` — every form
of an archetype reference, "interface" included, requires `.v` followed by
at least the major version digit; there is no version-less form to be
narrower than. "Up to the major version only" means exactly what
`ArchetypeId::from_str` already accepts — one to three numeric version
components, one being the minimum — so `parent_archetype_id`'s typing is not
a new defect. The one real gap in the same identifier is already on record:
`ARCHETYPE_HRID_ROOT` allows an optional `NAMESPACE '::'` prefix
`ArchetypeId::from_str` does not, which is `A-49`'s own residual, not a new
one this parent-identifier check adds.

## A-53 — `C_COMPLEX_OBJECT_PROXY` did not exist under any name

**Update 2026-12-29.** The account below describes the original reader.
Validation now resolves references in flat archetypes and reports unresolved
targets as unchecked (`K15.41`, `A-188`).

**Severity: Medium. Status: fixed, residual documented.**

Found continuing the same per-class sweep of `am.aom2.constraint_model`
`A-50` started: `SIBLING_ORDER`, `CONSTRAINT_STATUS`, and
`C_COMPLEX_OBJECT_PROXY` were the classes that finding named as having no
counterpart here. `CONSTRAINT_STATUS` is closed — `A-51`'s own
`ConstraintStatus` is exactly it, confirmed by checking that AOM2 uses the
enumeration nowhere but `C_TERMINOLOGY_CODE.constraint_status`, so nothing
further is missing on that account. This finding is the second of the
remaining two, and the only one of them buildable without specialisation
support this crate does not have — `SIBLING_ORDER` remains open for the
reason `A-50` already gave it.

**What was missing.** `C_COMPLEX_OBJECT_PROXY` is `C_OBJECT`'s fourth
concrete descendant alongside `C_COMPLEX_OBJECT`, `C_PRIMITIVE_OBJECT`, and
`ARCHETYPE_SLOT` — a node that, instead of stating its own constraint tree,
names another node in the same archetype by path and means "the same
constraint as that one". `openEHR/specifications-AM`,
`docs/UML/classes/org.openehr.am.aom2.c_complex_object_proxy.adoc`: "A
constraint defined by proxy, using a reference to an object constraint
defined elsewhere in the same archetype." With no counterpart at all, an
archetype using a proxy node — the mechanism a real archetype uses to avoid
repeating an identical subtree, the same economy `C_ATTRIBUTE_TUPLE` gives
co-varying constraints — could not be represented, checked, or round-tripped
through JSON: `CObject` had no variant to deserialize it into, the same
silent-loss shape `A-50` found for `attribute_tuples`.

**Fixed.** `openehr::am::CComplexObjectProxy` added as a new `CObject::Proxy`
variant — `#[non_exhaustive]` on `CObject` means an external caller matching
only the four existing variants keeps compiling, by design (see the enum's
own documentation on that point), but every exhaustive match inside this
crate itself needed a new arm, and got one: `rm_type_name`, `node_id`,
`occurrences`, `attributes`, `attribute_tuples`, and `am::validate`'s own
`walk_object` dispatch. A node governed by a proxy is reported `Unchecked`,
naming `target_path`, rather than resolved — resolving it means looking up
another node in the *same archetype's own constraint tree* by archetype
path, a capability distinct from anything `crate::path::Node` does (that
walks Reference Model *data*, not an `am::constraint` tree) and not
attempted here.

**Not attempted — the residual named in `CComplexObjectProxy`'s own module
documentation.** AOM2 lets a proxy's `occurrences` be `Void`, meaning
`use_target_occurrences()`: use the target node's own occurrences instead of
stating any locally, the class's second defining feature alongside
`target_path` itself. Representing that needs `CObject::occurrences()` to
return `Option<&MultiplicityInterval>` rather than `&MultiplicityInterval`,
and every one of the four existing variants already commits to the
non-`Option` shape as published API. Changing it is the same kind of
breaking change `A-51` declined to make to `code_list` without going through
`agents/publishing.md`'s process, and is declined here for the same reason:
`CComplexObjectProxy::occurrences` is required, not optional, so a proxy
that would defer to its target cannot be built with this type as it stands.
Two open, undecided breaking changes to the same enum family — this one and
`A-51`'s — are now on record together rather than each looking like an
isolated shape choice.

Four new tests: an empty `target_path` refused; `rm_type_name`/`node_id`/
`occurrences`/`attributes`/`attribute_tuples` all reachable identically
through `CObject::Proxy` as they are through every other variant;
canonical-JSON round-tripping; and, in `am::validate`, a proxy governing a
real `ELEMENT` reported `Unchecked` with its `target_path` as the detail,
never as a silent pass.

## A-54 — `CObject::occurrences()` could not represent a deferred value

**Severity: Low. Status: fixed.** Closes `A-53`'s own residual.

**Deciding, rather than deferring again.** `A-51` and `A-53` each declined a
breaking fix to already-published API and recorded the decision as a
residual instead of making it — the same choice twice in a row, which is
itself worth noticing: leaving both open indefinitely is itself a decision,
just an unstated one. `agents/publishing.md`, read in full for the first
time this pass rather than assumed to gate source changes as well as
releases, turns out to describe only release *mechanics* — version tables,
publish ordering, a checklist — not a design-approval process, and this
repository's own history (`0.6.0`'s `f64`→`Real` migration, `0.4.0`'s
`PartialOrd` removal) already establishes that a breaking API change is an
ordinary commit here, version-bumped only when someone actually runs
`cargo publish`. That act needs credentials and manual confirmation neither
of these findings required; making the fix did not.

**The fix.** `CObject::occurrences()` now returns `Option<&MultiplicityInterval>`.
The four existing variants — `CComplexObject`, `CPrimitiveObject`,
`ArchetypeSlot`, `CArchetypeRoot` — are unaffected in every other respect:
their own struct fields stay `MultiplicityInterval`, not `Option`, and the
dispatcher simply wraps each in `Some`. Only `CComplexObjectProxy::occurrences`
itself becomes genuinely `Option<MultiplicityInterval>`, `None` now meaning
AOM2's own `use_target_occurrences()` — the residual `A-53` named. Two
construction-time checks in `CAttribute::single`/`container` read
`child.occurrences()` and needed a rule for a deferred child: AOM2 states one
directly, in `C_OBJECT.effective_occurrences()`'s own text — "If local
`occurrences` not set, always assume 0 as the lower bound" — cited and
applied to the `required`-count sum in `container`; the upper-bound checks in
both functions (`VACSO`, `VACMCU`) exclude a deferred child entirely, since
its effective upper bound depends on a target this crate does not resolve
and guessing one would be exactly the kind of unverified claim `W0.3` exists
to catch. `am::validate::walk_attribute`'s own occurrences check gained the
matching case: a deferred alternative is reported `Unchecked`, naming
`use_target_occurrences`, rather than causing a `match` to not compile or a
panic to reach a caller.

Two new tests: a proxy built with `None` occurrences reads
`use_target_occurrences() == true` and `occurrences() == None` through both
`CComplexObjectProxy` and `CObject`; and, in `am::validate`, a proxy with
deferred occurrences governing one matched instance node is unchecked
*twice* — once from `walk_object`'s own per-node handling (`A-53`), once
from the separate alternative-occurrences loop — confirmed as two distinct,
correctly-worded reports rather than one masking the other.

## A-55 — `CPrimitive::TerminologyCode::code_list` had no AOM2 counterpart

**Severity: Low. Status: fixed.** Closes `A-51`'s own residual, made for the
reason `A-54`'s own opening paragraph gives.

**The fix.** `code_list: Vec<String>` removed. `constraint: Option<String>`
now carries either kind of code AOM2's own single-valued `constraint`
attribute can — a required `at`-code or a value-set `ac`-code — distinguished
at check time by AOM2's own leader convention, `is_value_set_code`:
`a_code.starts_with (Value_set_code_leader)`, `Value_set_code_leader = "ac"`
(`openEHR/specifications-AM`,
`docs/UML/classes/org.openehr.am.aom2.adl_code_definitions.adoc`), not by
which of two Rust fields a caller happened to populate. `am::validate`'s
`C_TERMINOLOGY_CODE` arm was rewritten around that distinction: an `ac`-code
checks value-set membership as before; an `at`-code now checks exact
equality with the instance's own coded value, a check `code_list` never
correctly performed in the first place (it checked *membership in a list*,
which happened to coincide with equality only for a single-element list).
`archetype.rs`'s own `VACDF` sweep (`terminology_constraints`) is narrowed to
match: it used to treat every non-empty `constraint` as an `ac`-code needing
a value set, which was safe only because `constraint` was never anything
else; now that an `at`-code can appear there too, the sweep filters on the
same `"ac"` leader before demanding a value set for it, so an `at`-code
constraint is no longer wrongly refused for lacking one.

`AOM2`'s own convention for "no constraint" is an empty string, not `Void`
— this crate keeps translating that to `None` for the idiomatic reason
`constraint: Option<String>` already gave, but now also accepts `Some("")`
as the same case, defensively: `Deserialize` does not run this crate's own
constructors, so a foreign or hand-written payload may use either spelling
and both must be read the same way.

**Multiple alternative codes are unaffected in what they can express, only
in how.** `code_list: ["at1", "at2"]` on one node is now two sibling
`CObject::Primitive` alternatives under the same `C_ATTRIBUTE`, each with
its own single-code `constraint` — the shape `CAttribute::children` already
gives every other node kind for exactly this purpose (`A-50`'s own tuple
alternatives are a second instance of the same pattern). No expressive power
is lost; what changes is which part of the tree carries the alternation.

Two new tests: an `at`-code constraint checked for exact equality, both
directions (the matching code passes, a different one violates); and
`constraint: None` and AOM2's own `Some(String::new())` spelling both
reported unchecked with the same reason, proving the two are read as one
case rather than one being silently favoured.

## A-56 — `Inv_valid_assumed_value` was never checked

**Severity: Low. Status: fixed.** Closes `A-48`'s own residual.

**Why this one, now.** `A-48` deferred `Inv_valid_assumed_value` — AOM2's
own validity condition that `C_PRIMITIVE_OBJECT.assumed_value` conforms to
the same node's `constraint` — reasoning that "nothing calls this before a
template author or a form generator would, and neither exists in this
crate." That reasoning was about *runtime* consumers of an assumed value,
which is correct and remains true; it did not consider that the archetype
*itself* can be checked for internal consistency independent of any
consumer, the same way `VARDT`/`VATDF`/`VACDF`/`VATCD` already are. An
archetype whose own stated default cannot satisfy its own stated constraint
is malformed on its own terms, whether or not anything downstream ever asks
for the default.

**Where the check lives, and why not at the leaf.** `CPrimitiveObject
::with_assumed_value` builds one node in isolation and has no terminology in
scope — `Inv_valid_assumed_value` for a `C_TERMINOLOGY_CODE` naming an
`ac`-code needs the archetype's own value set, which only exists once a
`CComplexObject` and an `ArchetypeTerminology` are assembled together. So
the check is in `Archetype::check` (`am::archetype`), the same place
`VACDF` already needed the terminology for the same reason.
`CPrimitiveObject::with_assumed_value` itself is unchanged — still
infallible, still carries a mismatched value exactly as given, exactly as
its own documentation already said — because that is correct in isolation,
not merely undone.

**The check itself.** `assumed_value_conforms` — AOM2's own `valid_value`
— matches `(CPrimitive, PrimitiveValue)` pairs: `Boolean` against
`allow_true`/`allow_false`; `String` against `list` (empty means
unconstrained, matching every other kind's own convention); `Integer`/`Real`
against `list`/`range`, `Real` compared by `semantic_cmp` for the `D3.18d`
reason every other numeric comparison in this crate already gives;
`Terminology_code` against an exact `at`-code or, for an `ac`-code, the
terminology's own value set (`A-55`'s `"ac"`-leader convention, reused
rather than re-derived); the four temporal kinds by parsing
`PrimitiveValue::Text` via the relevant `base` type's own `FromStr` and
checking it against `range`. A kind mismatch — `PrimitiveValue::Boolean`
paired with `CPrimitive::Integer`, say — does not conform, full stop:
AOM2's `valid_value` has no notion of "close enough".

**`C_UNSUPPORTED` is excluded, not guessed at.** This crate cannot interpret
a constraint kind it does not model, so it makes no claim about whether an
assumed value conforms to one — neither "passes" (which would be
unverified) nor "fails" (which would refuse an archetype for a reason this
crate cannot actually establish). The same reasoning `VASID`/`VACSD` already
state for the two conditions this crate cannot check at all.

Five new tests: a matching, in-range assumed value accepted; an
out-of-range one refused, naming `Inv_valid_assumed_value`; a
kind-mismatched one — `Boolean` on `C_INTEGER` — refused at the archetype
even though `CPrimitiveObject` alone still carries it unchecked, confirming
the two levels genuinely disagree on purpose rather than one silently
overriding the other; a `Terminology_code` assumed value checked against a
real value set, both directions; and a `C_UNSUPPORTED` constraint's assumed
value building a conformant archetype regardless of what the value actually
is, confirming the exclusion is real rather than an accidental pass.

## A-57 — a side-effecting `debug_assert!` broke header parsing in release builds

**Severity: High. Status: fixed.**

**Found by the release process itself, not by a research pass.** Preparing
0.9.0 for publication, `agents/publishing.md`'s own checklist — `cargo test`
and `cargo clippy` clean, then CI on the actual commit — ran green on
everything except one job: `benchmarks still run / openehr`
(`cargo bench --benches -- --test`, `W0.35`'s smoke-test-only run). Two
tests failed there and nowhere else: `am::adl2::tests
::reads_meta_data_and_specialisation` and `am::adl14::tests
::skips_archetype_header_metadata`, both refusing a well-formed `(adl_version
=2.4.0; ...)` `meta_data` clause as `"unterminated (...) metadata"`.
Reproduced locally with the identical command before touching any code, per
`W0.3` — the failure was real, not a shared-runner artefact of the kind
`agents/publishing.md` already warns benchmark jobs can produce.

**The bug.** `adl_lexer::Lexer::skip_parenthesised` — used by both ADL 2 and
ADL 1.4's header readers (`am::adl2::parse_header`, `am::adl14::parse_header`,
`A-49`) to skip an optional `meta_data` block — opened with:

```rust
debug_assert!(matches!(self.next(), Some(Token::Symbol('('))));
```

`self.next()` advances the lexer — a side effect this function's own
correctness depends on, consuming the opening `(` before the loop below
starts counting nested parens. `debug_assert!`'s argument **is not evaluated
at all** when `debug-assertions` is off, which `cargo bench`'s profile — like
`cargo build --release`, and like any downstream consumer's own release
build — sets by default. In that build, `self.next()` is never called, the
opening `(` is never consumed, and the loop reads it again as a *nested*
paren — one extra level of depth with no closing paren to match it, so a
perfectly well-formed `meta_data` clause is refused as unterminated.

**Why nothing had caught it.** `cargo test` — every invocation of it in this
repository's own history, and CI's own `test` job — always builds in the
`dev` profile, where `debug_assert!` is live and the bug is invisible: the
side effect happens, the assertion passes, the function works. Only a
release-profile build exercises the broken path, and the only CI job that
builds one is `benchmarks still run`, which `W0.35`/`W0.36` deliberately do
not gate merges on ("run, never gated on") — so this had been red, unnoticed,
since the header readers were first added (`428dfb2`, `161a193`), through
every commit and every green `test` run since.

**Severity.** Both header readers are the only ADL entry points this crate
has (`K15.5`/`K15.8`, both still otherwise unimplemented, `A-40`), and
`meta_data` is not a rare clause — real published archetypes carry an
`adl_version`/`uid` block routinely (`openEHR-EHR-CLUSTER.device.v1.0.0.adls`,
cited in `am::cadl`'s own tests, opens with exactly this shape). A caller
building this crate into a release binary — the normal way to ship Rust —
would have every such header refused, silently, with no `test`-profile
signal ever suggesting a problem. Rated `High`: a defeated control, not a
gap in coverage — the function's own doctests and unit tests all pass, and
still do, in the one profile that does not exercise the bug.

**Fixed.** The opening token is consumed into a binding unconditionally;
`debug_assert!` checks only the already-computed value, which has no side
effect of its own to elide:

```rust
let opening = self.next();
debug_assert!(matches!(opening, Some(Token::Symbol('('))));
```

Verified both ways: `cargo bench --benches -- --test` (release profile) and
`cargo test` (dev profile) both pass, 389 of 389, where before the fix the
former failed exactly the two tests above and the latter passed all along —
confirming the fix closes the actual gap between the two rather than
changing behaviour either build already had right.

**No residual.** `grep -rl debug_assert --include="*.rs"` across all eighteen
crates returns exactly one file: `adl_lexer.rs`, the one fixed here. This
was not one instance of a pattern repeated elsewhere — it was the only
`debug_assert!` in the entire tree.

## A-58 — a `C_ATTRIBUTE_TUPLE` was carried but never evaluated

**Severity: Low. Status: fixed.** Closes `A-50`'s own residual.

**The gap.** `A-50` gave `CComplexObject` somewhere to put a
`C_ATTRIBUTE_TUPLE`/`C_PRIMITIVE_TUPLE` constraint and made `walk_complex`
visit it — but only to report it `Unchecked`, unconditionally, naming the
attributes it covers. Nothing resolved the instance's actual `units` and
`magnitude` (or `value`/`symbol`) and asked whether any permitted row
accepted them together. `A-50`'s own text named this explicitly as deferred:
"a larger piece of work, decoupled from `walk_complex`'s existing
per-attribute shape, and not attempted here." Left as it stood, a
`C_ATTRIBUTE_TUPLE` constraint could not fail — every instance, conformant or
not, produced the same unchecked report, which `K15.20` requires this crate
to never let read as a pass.

**Fixed.** `walk_complex` now calls a new `walk_attribute_tuple` for each
`CAttributeTuple` it visits. It:

1. Resolves each co-varying attribute (`tuple.members()`) to exactly one
   instance value via `Node::children`. An attribute that is not
   single-valued in the instance — absent, or repeating — cannot be resolved
   to one value to compare, so the whole tuple is reported `Unchecked`
   there, naming the unresolved attribute's own path and how many values it
   actually had. AOM2's own tuple examples (`units`/`magnitude`,
   `value`/`symbol`) are always single-valued attributes; this is not a
   shape the check guesses at.
2. Evaluates every row's every column by calling `walk_primitive` itself —
   the same function `walk_attribute` already uses for an ordinary
   `C_PRIMITIVE_OBJECT` — against a scratch `Ctx` whose result is inspected
   and discarded, rather than re-implementing the six primitive kinds'
   comparison rules a second time. `lib:A-33` is the standing reason a rule
   stays in exactly one place in this crate; a tuple's row is nothing more
   than several ordinary primitive constraints evaluated together.
3. Combines each column's three-valued outcome (`Conforms`/`Violates`/
   `Unchecked` — a new, function-local `TupleVerdict`, not `ConstraintStatus`,
   which is AOM2's own carried-in-the-archetype status rather than a computed
   verdict) into a row verdict by AND (`Violates` anywhere wins; `Unchecked`
   anywhere else keeps the row open), then into a tuple verdict by OR
   (`Conforms` anywhere wins; `Unchecked` anywhere else keeps the tuple open).
   Only when every row definitely violates does the tuple itself become a
   violation — the instance's values do not match any permitted combination.
4. An empty `tuples` list (AOM2 declares it `0..1`, so absence is legal) has
   no row to compare against at all, and stays `Unchecked` rather than
   becoming a guessed `Conforms` or `Violates` — this crate has no stated
   reading of what a tuple naming zero rows means for conformance, and is
   not inventing one here.

**Tests.** Four in `am::validate`, replacing the single always-unchecked test
`A-50` added: the zero-rows edge case (renamed
`an_attribute_tuple_with_no_rows_is_unchecked`, asserting the new message and
detail — the old test's doc comment described the pre-fix "nothing walks
into a tuple's own rows" behaviour, which this fix makes false in general,
true only for this specific degenerate input); a real matching row
(`an_attribute_tuple_matching_a_row_is_conformant`, `140 mm[Hg]` against
`mm[Hg]`/`kPa` rows — no violation, nothing unchecked); a real non-matching
set of rows (`an_attribute_tuple_matching_no_row_is_a_violation`, `120
cm[H2O]` against the same two rows — exactly one violation naming
`C_ATTRIBUTE_TUPLE`); and an unresolvable column
(`an_attribute_tuple_column_that_does_not_resolve_is_unchecked`, an
`accuracy` attribute `DV_QUANTITY` has no children for — unchecked, naming
the column's own path and `"0 value(s)"`).

**No residual.** Every branch `walk_attribute_tuple` can take — unresolvable
column, definite match, definite non-match, and the zero-rows edge case — has
a test exercising it.

## A-59 — `ARCHETYPE_SLOT.is_closed` had no counterpart

**Severity: Low. Status: fixed.**

Found while comparing this crate's `am::constraint` module against
`org.openehr.am.aom2.archetype_slot.adoc` directly, the same method `A-50`,
`A-52`, and `A-53` each used to find their own gaps, rather than assuming
this crate's existing `ArchetypeSlot` — added before this pass, and already
carrying `includes`/`excludes` — was complete because it had a name and two
of its three fields.

**The gap.** AOM2 declares `ARCHETYPE_SLOT` with three attributes —
`includes: List<ASSERTION> [0..1]`, `excludes: List<ASSERTION> [0..1]`, and
`is_closed: Boolean [1..1]` — plus one function, `any_allowed(): Boolean`,
`"True if no constraints stated, and slot is not closed."` This crate's
`ArchetypeSlot` had the first two and neither the third nor the function. An
archetype closing a slot — `"closed to further filling either in further
specialisations or at runtime"`, the class's own words for `is_closed` —
could not say so under any representation: not accepted and checked, not
accepted and carried unchecked, not even round-tripped through JSON, the
same silent-loss shape `A-46`/`A-48`/`A-50`/`A-52` each found in a different
class.

**Fixed.** `is_closed: bool` added, defaulting `false` — AOM2's own stated
default, so a slot left alone stays open, matching every existing fixture
and caller without change. `closed()` is a builder, one-directional like
`CComplexObjectProxy`'s own occurrence builder: there is no `open()`,
because `false` is already what building a slot and calling nothing extra
produces. `is_closed()` reads it back, and `any_allowed()` is `AOM2`'s own
function verbatim: `includes.is_empty() && excludes.is_empty() &&
!is_closed`. `#[serde(default)]` on the new field keeps JSON written before
this pass existed readable, the same choice `A-46`/`A-48`/`A-50` made for
their own late-added fields.

**Not enforced, and not able to be from where this crate currently
validates.** `am::validate::walk_object`'s existing `CObject::Slot` arm
reports every slot `Unchecked` regardless — added before this finding, for
a reason `is_closed` does not touch: which archetype, if any, fills a slot
is recorded on the *instance's* own `ARCHETYPED.archetype_id`, and
`crate::path::Node` — the interface every walk function in `am::validate`
reads instance data through — does not expose it at all. `is_closed`
answers a different question (is filling permitted here, at authoring or
specialisation time) than a filler check would (what, if anything, actually
filled it, at instance-validation time), so even resolving the `Node` gap
would not make this field enforceable by itself; the two are separate
pieces of work. Carrying it unchecked, rather than not representing it at
all, is the same choice `A-48` made for `assumed_value` before `A-56`
checked its own invariant three findings later.

**Tests.** Four, in `am::constraint`: the default-open case and each of the
three ways `any_allowed()` can become false — `closed()`, one inclusion
assertion, one exclusion assertion — checked separately, since folding them
into one assertion would hide which restriction actually flipped the
result; canonical-JSON round-tripping with the field set; and a fixture
written as though from before `is_closed` existed — literal JSON with no
such key at all — still deserialising, and reading as the AOM2-stated
default.

## A-60 — `ARCHETYPE_SLOT` could state `is_closed` and still never catch a violation of it

**Severity: Medium. Status: fixed.**

**The gap.** `A-59` gave `ArchetypeSlot` an `is_closed` field and its
`any_allowed()` function, but its own "Not enforced" section was explicit
about why that alone changed nothing observable: `am::validate::walk_object`
reports every `CObject::Slot` `Unchecked`, unconditionally, because which
archetype — if any — fills a slot is recorded on the *instance's* own
`ARCHETYPED.archetype_id`, and `crate::path::Node`, the interface every walk
function in `am::validate` reads instance data through, exposed no way to
read it. A closed slot the instance data filled anyway — the one case
`is_closed` exists to forbid — produced exactly the same report as an empty
one: `Unchecked`. Rated `Medium`, not `Low` like `A-59` itself, because this
is not a missing representation but a missing *check*: real non-conformant
data (a closed slot filled regardless) passed through
`validate_against_archetype` reported no differently from data this crate
genuinely cannot evaluate, which is the same understating-of-`false`
direction `A-45` was rated `Medium` for.

**Fixed, in two parts.**

1. **`Node::archetype_details()`**, in `crate::path`, added alongside the
   existing `Node::archetype_node_id()` it is modelled on — same match arms,
   same reasoning about which `Node` variants can answer and which cannot
   (a bare data value never can; `Locatable::archetype_details` already
   states `None` for the same reason on the RM side). `Entry`,
   `ItemStructure`, and `Event` — the three `Node` variants that wrap an enum
   rather than a `Locatable`-implementing struct directly — gained their own
   inherent `archetype_details()` dispatcher next to the `locatable()`
   dispatcher they already had, rather than routing through
   `.locatable().archetype_details()` as the existing `archetype_node_id()`
   code does: `archetype_details` is a [`Locatable`]-*provided* trait
   method, with no inherent counterpart on `LocatableAttrs` the way
   `archetype_node_id` has, so going through `.locatable()` does not resolve
   it. Caught by the compiler, not by a review — `E0599`, three times, one
   per enum.
2. **`walk_object`'s `CObject::Slot` arm** replaced with a new
   `walk_slot`, which resolves what filled the position (if anything) via
   the new accessor and reasons over the three constraints AOM2 actually
   states, without parsing a single assertion:
   - No filler at all (`archetype_details()` is `None`): the slot was left
     open. `is_closed`, `includes`, and `excludes` all restrict what may
     fill a slot; none of them restricts leaving it unfilled, which is
     occurrences' own job, checked separately by the attribute the slot
     sits under. Nothing to violate and nothing to leave unchecked.
   - A filler is present and `is_closed()`: definite violation, naming
     `ARCHETYPE_SLOT.is_closed`, regardless of what the filler is or
     whether `includes`/`excludes` might otherwise have allowed it — a
     closed slot forbids filling outright, so presence alone settles it.
   - A filler is present and `any_allowed()` (open, nothing stated):
     definite pass — an unrestricted slot's filler needs no further check,
     whatever it turns out to be.
   - A filler is present, open, but `includes` and/or `excludes` name an
     assertion: `Unchecked`, naming the filler's own archetype id as
     detail — this crate does not parse `ASSERTION` expressions (`K15.10`),
     so whether *this* filler actually satisfies *this* assertion remains
     genuinely unknown, and stays reported that way rather than guessed at
     either direction.

**Not attempted.** `includes`/`excludes` themselves remain unparsed strings;
this finding does not touch `K15.10`. A slot whose only restriction is
`is_closed` — the one AOM2 attribute expressible without any assertion
grammar at all — is now checked exactly as fully as `any_allowed()` already
let a fully open slot be; a slot restricted by `includes`/`excludes` is no
better checked than before `A-59`, only correctly distinguished from the
closed and unrestricted cases rather than folded into the same `Unchecked`
report all three used to share.

**Tests.** The single pre-existing slot test asserted a fixture — a plain
`ELEMENT` with no `archetype_details` at all — that this fix reveals was
never actually a *filled* slot to begin with, only ever the open-and-empty
case; it is replaced with four, one per outcome above:
`an_open_slot_left_unfilled_is_fully_conformant`,
`a_closed_slot_that_was_filled_anyway_is_a_violation`,
`an_unrestricted_open_slots_filler_is_fully_conformant`, and
`a_restricted_open_slots_filler_is_unchecked_not_silently_passed` (since replaced by `archetype_slots`, `K15.46`) — the last
of these is the only one still carrying the `K15.20` discipline the old,
single test's name claimed for all four cases at once. A shared `filled()`
helper in `am::validate`'s own test module builds an `Element` with
`archetype_details` set, the shape every "was this slot actually filled"
question in this finding turns on.

## A-61 — `ARCHETYPE_TERM.other_items` had no counterpart

**Severity: Low. Status: fixed.**

Found comparing `am::terminology` against
`org.openehr.am.aom2.archetype_term.adoc` directly, the same method
`A-50`/`A-52`/`A-53`/`A-59` each used to find their own gaps — this crate's
`TermDefinition` already modelled `code` (as the enclosing map's own key,
not a duplicated field — a reasonable choice, not a gap), `text`, and
`description`, and had for as long as the type existed, so it read as
complete. It was not: AOM2 states a fourth attribute, `other_items:
Hash<String, String> [0..1]`, described as a "Hash of keys and
corresponding values for other items in a term, e.g. provenance." Nothing
in this crate could hold one — not accepted and checked, not accepted and
carried unchecked, not even round-tripped through JSON — the same
silent-loss shape every one of the findings above found in a different
class.

**Fixed.** `other_items: BTreeMap<String, String>` added, defaulting empty.
`with_other_item(key, value)` is a builder, matching
`ArchetypeTerminology::with_binding`'s own one-entry-at-a-time shape for its
external bindings; `other_items()` reads the whole map back.
`#[serde(skip_serializing_if = "BTreeMap::is_empty", default)]` keeps JSON
written before this field existed both readable and unchanged in shape when
unused, the same choice `A-46`/`A-48`/`A-50`/`A-59` made for their own
late-added fields.

**Not enforced, deliberately.** AOM2 does not name a fixed set of
recognised keys for `other_items` — "e.g. provenance" is one example, not
an enumeration — so there is nothing to validate a key or value against.
This is the same position `am::terminology`'s own module documentation
already states for `ArchetypeTerminology`'s external bindings: "A binding
to SNOMED CT or LOINC names a terminology this crate cannot reach... those
are carried, reported as unchecked, and never reported as satisfied"
(`S1.10`, `K15.22`). `other_items` is carried on the same terms.

**Tests.** Three: absent by default and carried once attached via the
builder; canonical-JSON round-tripping, both bare and with entries, and
confirming `other_items` is omitted from the JSON entirely when empty
rather than written as `{}`; and a fixture written as though from before
this field existed — literal JSON with no `other_items` key at all — still
deserialising, reading as an empty map.

## A-62 — `am::cadl` refused three constructs its own types already modelled

**Severity: Medium. Status: fixed.**

**The gap.** `am::cadl`'s own module documentation grouped `ARCHETYPE_SLOT`
(`allow_archetype`), `C_ARCHETYPE_ROOT` (`use_archetype`), and
`C_COMPLEX_OBJECT_PROXY` (`use_node`) under one blanket refusal, reasoning
that `allow_archetype`'s own `include`/`exclude` clauses need the assertion
language `K15.10` covers and this parser does not — true, but stated as the
reason for refusing all three, when only one of them actually touches an
assertion at all. `c_archetype_root`'s own grammar
(`archetype_ref: ARCHETYPE_HRID | ARCHETYPE_REF`) and
`c_complex_object_proxy`'s (`ADL_PATH`, a single trailing token) need
nothing from `K15.10` — both types already existed in this crate (`A-50`,
`A-53`), already had constructors ready to take exactly what the grammar
offers, and archetypes using either construct were refused for a reason
that, on inspection, did not apply to them.

**Fixed, in three parts.**

1. **`use_archetype` → `C_ARCHETYPE_ROOT`**, fully. The only real obstacle
   was lexical, not grammatical: `ARCHETYPE_HRID`/`ARCHETYPE_REF` do not
   lex as one `Word` token in `cadl_lexer::Lexer` — its word-scanner stops
   at `-` (needed elsewhere, so `at`/`id`-codes and RM type names tokenize
   correctly), which splits `openEHR-EHR-CLUSTER.device.v1` into five
   tokens. Rather than adding a second, `-`-tolerant scanning rule only
   this one construct would use, `Lexer::text_since(start)` slices the
   original source between two offsets a caller has already bounded —
   `c_archetype_root`'s own grammar puts nothing but the reference between
   its leading `,` and the closing `]`, so "everything up to `]`" is exact
   for this call site, not a guess. `CArchetypeRoot::new` takes the
   reconstructed text as a plain `String` (it was never typed narrower
   than that — `A-49`'s own `ARCHETYPE_REF`-vs-`ArchetypeId` residual does
   not apply here), so no further validation is invented.
2. **`use_node` → `C_COMPLEX_OBJECT_PROXY`**, fully, including the case its
   own `occurrences` is absent. `Lexer::read_raw_path()` reads raw,
   un-tokenized text to the next whitespace — `ADL_PATH`'s own grammar
   (`base_lexer.g4`) contains no unescaped whitespace, so this is exact,
   not approximate, and simpler than tokenizing `/`-separated segments only
   to immediately re-join them. A new `parse_optional_occurrences`, distinct
   from the existing `parse_occurrences`, builds `None` rather than
   refusing an absent `occurrences` here specifically:
   `C_COMPLEX_OBJECT_PROXY.occurrences` is the one field in this crate an
   absence is *meaningful* for (`use_target_occurrences()`, `A-53`), not
   something to guess a value for or treat as an omission.
3. **`allow_archetype` → `ARCHETYPE_SLOT`**, for its unrestricted form only
   — occurrences stated or not, no `matches` clause. Two narrower refusals
   remain, each real: `closed` is refused because its own grammar
   production (`archetype_slot: ... (( c_occurrences? (...)? ) |
   SYM_CLOSED )`) carries no `c_occurrences` at all alongside `closed`, and
   `ArchetypeSlot` — unlike `CComplexObjectProxy` (`A-54`'s own scope
   decision) — stores occurrences as a plain, non-deferrable
   `MultiplicityInterval`, so there is no value to build one from without
   inventing one; `matches { include ... exclude ... }` is refused because
   `K15.10` genuinely applies there — each assertion is the full BEOM
   `boolean_expr` grammar (quantifiers, arithmetic, function calls), and
   this parser lexes no part of it.

**Not attempted.** `K15.10` itself — the BEOM expression grammar
`allow_archetype`'s `matches` clause needs — remains out of scope, as does
`closed`'s own occurrences gap; both are refused by name, not silently
accepted with an empty assertion list or a guessed multiplicity, exactly
the discipline the module documentation already states for every other
refusal in this parser.

**Tests.** The one pre-existing `allow_archetype` test asserted a fixture
that, under this fix, hits a different (also correct) refusal first —
"occurrences omitted" fires before the parser ever reaches the `matches`
clause it was written to exercise, since occurrences precedes `matches` in
the grammar and the old fixture stated neither. It is renamed and given
occurrences so the refusal it actually names fires. Five new tests:
`use_archetype` parsed into a `C_ARCHETYPE_ROOT`, using exactly the
`-`-split fixture that proves the slice reconstruction is exact;
`use_node` with no stated `occurrences`, confirming it builds `None`
rather than refusing; an unrestricted `allow_archetype` parsed into an
`ArchetypeSlot` with `any_allowed()` true — the case `A-60`'s
`walk_slot` can now fully check on data reached through real ADL text, not
only through direct Rust construction; and the `closed` and `matches`
refusals, each naming its own reason. Two more in `cadl_lexer`:
`text_since` reconstructing a `-`-split archetype reference, and
`read_raw_path` stopping at whitespace after skipping trivia, plus its
end-of-input case.

## A-63 — `CPrimitive::String::pattern` had no AOM2 counterpart

**Severity: Low. Status: fixed.**

Found while researching `A-62`: confirming exactly what `CONTAINED_REGEXP`
governs meant reading `org.openehr.am.aom2.c_string.adoc` directly rather
than assuming this crate's existing `pattern: Option<String>` field, sitting
beside `list: Vec<String>`, already matched it. It does not. `C_STRING`'s
own `constraint` attribute is a single `List<String>`: "a list of literal
strings and/or regular expression strings delimited by the '/' character."
There is no second attribute — `C_PRIMITIVE_OBJECT`, `C_STRING`'s direct
parent, declares only `assumed_value`, `is_enumerated_type_constraint`, and
`constraint` itself. This is exactly the shape `A-51`'s second pass found
in `TerminologyCode::code_list`: a field this crate invented alongside the
real one, with nothing in AOM2 to correspond to it.

**Why this one stayed hidden as long as it did.** `C_TEMPORAL.pattern_constraint`
— the four temporal `CPrimitive` variants' own `pattern` field — genuinely
*is* a separate AOM2 attribute, distinct from `constraint`
(`org.openehr.am.aom2.c_temporal.adoc`, with its own
`Pattern_validity` invariant). `CPrimitive::String`'s `pattern` was added
alongside those four, in the same finding, and inherited their shape by
resemblance rather than by checking `C_STRING`'s own class definition
separately — the four temporal types being right made the fifth read as
right too.

**Fixed.** `pattern` removed from `CPrimitive::String`; `list` now carries
literal and regex elements together, exactly as AOM2 states. `is_c_string_pattern`
(`am::constraint`) recognises the delimiter convention — `/…/` or `^…^`,
at least one character between them, matching `CONTAINED_REGEXP`'s own
grammar (`openEHR/adl-antlr`, `base_lexer.g4`) — and is the *only* place
that does: `am::validate::walk_primitive` and
`am::archetype::assumed_value_conforms` both call it rather than
re-deriving the rule (`lib:A-33`). Conformance behaviour is unchanged, not
merely the representation: a value matching a literal element still leaves
the node `Unchecked` if a pattern element is also present in the same
list, the same choice this crate already made when the two lived in
separate fields, not silently upgraded to `Conforms` now that they share
one.

**Not attempted.** Actually compiling and applying a regex element remains
`K15.18`, unaffected by this finding — a pattern element is still carried,
not evaluated. `am::cadl` does not gain the ability to *write* a pattern
element into `list`: `CONTAINED_REGEXP` lexing is still unimplemented
there, listed in the parser's own module documentation with corrected
wording rather than removed, since the gap it names is real and unchanged
by this fix.

**Tests.** The one existing `C_STRING` pattern test is renamed and its
fixture folded (`list: vec![r"/\d+/".to_owned()]` in place of a separate
`pattern: Some(...)`), proving the same outcome. Two new: a literal element
that matches leaves the node unchecked anyway when a pattern element sits
beside it in the same list (the behavioural continuity claim above,
checked rather than asserted); and a literal-only list with no regex
element rejects an unmatched value as a definite violation, exactly as
before this finding, confirming the ordinary case is untouched.

## A-64 — `am::cadl` could not parse a primitive's own assumed value

**Severity: Low. Status: fixed.**

Found continuing `A-40`'s own residual — extending `am::cadl`'s coverage
— by reading `cadl2_primitives.g4` directly rather than assuming the
parser's existing eight primitive readers were complete because each
already handled its own list/range shape. They were not: every one of
`c_boolean`, `c_string`, `c_integer`, `c_real`, `c_date`, `c_time`,
`c_date_time`, and `c_duration` states an optional `'; ' <value>` suffix in
its own grammar production (`assumed_boolean_value`, `assumed_string_value`,
…), and `c_terminology_code` states its own distinct form, `[ac3; at5]`.
`am::cadl` recognised none of the nine — the eight generic ones were never
attempted, and the ac-code form was refused explicitly, naming exactly what
was missing. `CPrimitiveObject::with_assumed_value` (`A-48`) has existed to
receive one since before this parser's own primitive readers did.

**Fixed.** `parse_inline_primitive` and its nine per-kind readers now
return the constraint *and* an `Option<PrimitiveValue>` together. Eight
kinds share one shape: `parse_assumed_boolean`/`_string`/`_integer`/`_real`
each read the trailing `';' <value>` directly, and `parse_assumed_temporal`
does the same generically for all four temporal kinds through the existing
`temporal_primitive!` macro — one new function reused four times, not four
new ones (`lib:A-33`). `c_terminology_code`'s own `[ac3; at5]` is read
inside `parse_terminology_code_primitive` itself, since it is a second code
*inside* the brackets rather than a value trailing them, and the grammar's
own note — "can only occur after an ac-code not after the single at-code" —
is enforced as a refusal, not silently accepted or left for
`Inv_valid_assumed_value` (`A-56`) to catch three findings later. Both call
sites `parse_inline_primitive` has (the wrapped `rm_type_id[id] matches
{...}` form and the unwrapped shorthand under `c_objects`) attach the
returned value via `with_assumed_value` when present.

**Tests.** Six: one table-driven test covering the five kinds that are
actually reachable end-to-end (`Boolean`, `String`, `Integer`, `Real`, and
the wrapped form generally) plus a matching test for the unwrapped
shorthand, confirming the second call site reaches the same code; the
`[ac3; at5]` case attaching the assumed at-code; and the grammar's own
refusal — an assumed value after a bare at-code — confirmed refused rather
than silently accepted with the second code ignored.

**Residual, found while writing this finding's own tests, not fixed here.**
The four temporal kinds could not be included in the table-driven test:
every attempt to parse a plain `Date`/`Time`/`Date_time`/`Duration` literal
— with or without an assumed value — failed to lex at all. Tracked
separately as `A-65`, since it is a distinct, pre-existing defect this
finding's own changes do not cause and do not fix; `parse_assumed_temporal`
is added to the temporal macro on the same terms as its five working
siblings, correct by the same reasoning, but genuinely untestable
end-to-end until `A-65` is closed.

## A-65 — no ISO8601 literal can be lexed by `am::cadl` at all

**Severity: Medium. Status: fixed.**

**Found while writing `A-64`'s own tests**, not by a fuzzer or a report: a
plain `Date[id2] occurrences matches {1} matches {2024-01-01}`, no assumed
value involved, fails with `"expected ISO8601_DATE, found `2024`"`.
Reproduced directly against `parse_definition`, isolated from every other
change in `A-64`'s own commit, and confirmed the same failure predates it —
this is not a regression `A-64` introduced.

**The bug.** `cadl_lexer::Lexer::next`'s word-scanner stops at the first
character that is neither alphanumeric, `_`, nor a mid-word `.` — `-` and
`:` fall through to `SYMBOLS` (needed for archetype identifiers and
interval/negative-number syntax elsewhere in this same lexer) rather than
continuing a word. An ISO8601 date (`2024-01-01`), time (`12:30:00`), or
duration (`P1Y2M`) all contain at least one of those two characters, and a
date additionally *starts* with a digit, so `Lexer::next` never reaches the
word-scanning branch at all for one — it lexes `"2024"` as `Token::Integer`
via `read_number`, then `-` as `Token::Symbol('-')`, splitting one literal
into several tokens. `expect_temporal`'s `expect_word` call — the single
point every temporal reader goes through — fails on the very first token of
any real literal, unconditionally.

**Severity.** Rated `Medium`, not `Low`: this is total, not partial, and
`A-45`'s own reasoning for rating the *absence* of temporal `CPrimitive`
variants `Medium` applies again here — "nearly all [real archetypes]
constrain at least one date or time field." The four temporal kinds'
dispatch table, macro-generated readers, and now (`A-64`) their
assumed-value handling all exist and compile, giving every appearance of
support that has never once actually parsed a real literal.

**Why nothing had caught it before now.** No test in this crate ever
constructed a `Date`/`Time`/`Date_time`/`Duration` cADL fixture and called
`parse_definition` on it — `A-64`'s own table-driven assumed-value test is
the first to have tried, and it failed immediately, before ever reaching
the assumed-value code the test was written to exercise.

**Fixed.** `Lexer::read_iso8601` — comparable in shape to `A-62`'s own
`text_since`/`read_raw_path` additions, not a patch to the existing
word-scanner — reads a maximal run of ISO8601-shaped characters (digits,
`-:+?,`, and the letters `TZPYMWDHS` in either case, folding every
temporal fragment's own alphabet into one character class since the real
grammar validation happens in `T::from_str` regardless) directly from the
source, bypassing the ordinary tokenizer entirely. A `.` is consumed only
when immediately followed by a digit — never when followed by a second
`.` — so a `..` range separator is left for the ordinary tokenizer rather
than swallowed into the literal, the same ambiguity this lexer's own
`REAL`-vs-`DotDot` number-scanning already resolves for plain numbers.
`expect_temporal` and `parse_assumed_temporal` (`A-64`) both call it in
place of `expect_word`; `T::from_str` still does 100% of the actual
grammar validation, exactly as before — this is a lexical boundary fix,
not a new parser.

There is no ambiguity for `read_iso8601` to get wrong that `Self::next`
would also face: it is reached only from `expect_temporal`, itself called
only where AOM2's own grammar already says a temporal literal comes next
(`c_date`/`c_time`/`c_date_time`/`c_duration`'s own productions), never
from the ordinary token stream a plain `C_INTEGER`/`C_REAL` also flows
through.

**Tests.** Five in `cadl_lexer`: all four literal shapes (plus a
partial/unknown date, `19??-01`) read whole in one call; the `..`
boundary; the `;`/`}` boundary; and end-of-input. Two in `am::cadl`: the
`a_wrapped_primitives_assumed_value_is_attached` table (`A-64`) gains its
previously-excluded `Date` case back, and a new
`a_temporal_primitive_of_each_kind_is_parsed` exercises `Time` (a
discrete value), `Date_time` (a ranged `|lower..upper|`), and `Duration`
end-to-end through `parse_definition`, so every one of the four kinds the
shared `temporal_primitive!` macro generates has been proven to parse a
real literal at least once.

## A-66 — `am::cadl` refused every `ARCHETYPE_SLOT` assertion and `C_STRING` regex

**Severity: Medium. Status: fixed.**

**Found continuing `A-40`'s own residual**, the same afternoon `A-63`
found `CPrimitive::String::pattern` had no AOM2 counterpart: `A-62` had
scoped `am::cadl`'s own `allow_archetype` support around the boundary
`K15.10`'s own residual states — "each assertion is the full BEOM
`boolean_expr` grammar, and this parser lexes none of it" — which is true,
but overstates what actually stands in the way of the one assertion shape
every real `ARCHETYPE_SLOT` this repository has found in the wild
actually uses: `constraint_expr`'s own `bound_path SYM_MATCHES
CONTAINED_REGEXP` alternative (`base_expressions.g4`), not the full
`boolean_expr` recursive grammar (quantifiers, arithmetic, function
calls). `CONTAINED_REGEXP` is a single lexical token — `{/…/}` or
`{^…^}` — not a grammar this parser would need to parse in any richer
sense than "find the matching delimiter." The same token is also, per
`A-63`'s own finding, the one thing standing between `am::cadl` and
writing a regex element into `CPrimitive::String::list` at all: nothing
in the parser could produce one, so every `C_STRING` constraint this
parser built was necessarily literal-only.

**Fixed, in three parts.**

1. **`Lexer::try_read_contained_regexp`**, a new raw scan alongside
   `A-65`'s own `read_iso8601`: peeks for a `'{'` whose next non-trivia
   character is `/` or `^` (the only shape `CONTAINED_REGEXP` can be —
   nothing else in this grammar starts a brace-delimited block that way,
   so the dispatch is exact, not a guess), then scans the delimited body
   honouring `\/`/`\^` escapes, stopping at the matching unescaped
   delimiter or refusing (`Err(())`) at a newline or the end of input
   first. Returns `Ok(None)`, consuming nothing, for an ordinary `'{'` —
   the caller falls back to its own `{c_objects}`/`{"literal"}` handling.
   Positioned right after the closing delimiter, not after the outer `}`:
   `CONTAINED_REGEXP`'s own optional `'; ' STRING` assumed value and its
   mandatory closing `'}'` are both ordinary tokens, left for the caller's
   own tokenizer (`finish_contained_regexp`) rather than more raw
   scanning.
2. **`parse_slot_assertion`** implements exactly `bound_path SYM_MATCHES
   CONTAINED_REGEXP` — `read_raw_path` (`A-62`) for the path, `expect
   "matches"`, then the regexp — and reconstructs the whole assertion's
   own source text by slicing (`Lexer::text_since`, `A-62`'s own choice
   for `use_archetype`'s reference) rather than re-serialising the parsed
   pieces, since `ArchetypeSlot::including`/`excluding` still only carry
   an assertion, never evaluate it (`K15.10`'s own residual, untouched by
   this finding). `archetype_slot` itself now parses `matches { include
   ... exclude ... }`, correctly handling `assertion+` — one or more per
   keyword, not exactly one — by looping until the next `include`,
   `exclude`, or the closing `}`.
3. **`c_attribute_def`** gains the other half of `constraint_expr`'s own
   alternative: `c_attribute`'s `SYM_MATCHES CONTAINED_REGEXP` shorthand,
   built as an unwrapped `C_PRIMITIVE_OBJECT` (`CPrimitiveObject
   ::PRIMITIVE_NODE_ID`) whose `CPrimitive::String::list` holds the
   pattern with its own delimiters intact — the same single-list shape
   `A-63` gave the type, and the same unwrapped-primitive construction
   `c_objects`'s own shorthand already used, now shared through a new
   `unwrapped_primitive_object` helper rather than duplicated a second
   time (`lib:A-33`).

**Not attempted.** The full BEOM `boolean_expr` grammar remains
unimplemented; an assertion using `and`/`or`/`not`, a quantifier, a
function call, or even `constraint_expr`'s own `'{'
c_inline_primitive_object '}'` alternative (a quoted string in place of a
regex) is refused by name, not silently accepted or guessed at. `closed`
remains refused for the reason `A-62` already gave. `am::validate`'s own
`walk_slot` (`A-60`) is unchanged: a restricted slot's filler is still
`Unchecked`, since carrying an assertion's text is not the same as
evaluating it.

**Tests.** Five in `cadl_lexer` for `try_read_contained_regexp` directly:
both delimiter forms; an escaped delimiter kept inside the body; a plain
`{` correctly returning `None` with nothing consumed; no closing
delimiter (including one hidden behind a real newline) refused; and an
empty body refused. Six in `am::cadl`: the attribute shorthand building an
unwrapped `C_STRING`; its own assumed value attached; the `^…^` delimiter
form; an unterminated regex refused, naming the malformation; an
`ARCHETYPE_SLOT` with two `include` assertions and one `exclude` (proving
`assertion+`, not exactly one, and the keyword switch, in one fixture);
and the renamed `a_slot_assertion_using_a_quoted_string_instead_of_a_regex_is_refused`
— the pre-existing "restricted slot refused" test, whose old fixture
(`matches {}`, empty) now parses successfully under this fix and so no
longer demonstrates a real boundary, replaced with a fixture that
genuinely still is one.

## A-67 — `am::cadl` refused `C_ATTRIBUTE_TUPLE` outright

**Severity: Medium. Status: fixed.**

**Found continuing `A-40`'s own residual**, the same pass that closed
`A-66`: `am::cadl`'s own module documentation already named
`C_ATTRIBUTE_TUPLE` as a real, deliberate gap — "this crate's own
`crate::am::CAttributeTuple` exists (`A-50`), but wiring ADL's own tuple
syntax into it is separate parser work not attempted here" — and `A-58`
had gone further still, giving `am::validate::walk_complex` real
conformance evaluation for a tuple an archetype *already held in memory*
carried. Between the two, nothing in this crate could ever produce a
`CAttributeTuple` by reading ADL text: the type existed, the evaluator
existed, and the one thing missing was the parser to connect them.

**Fixed.** `cadl2.g4`'s own grammar:

```text
c_attribute_def: c_attribute | c_attribute_tuple ;
c_attribute_tuple : '[' rm_attribute_id (',' rm_attribute_id)* ']'
    SYM_MATCHES '{' c_primitive_tuple (',' c_primitive_tuple)* '}' ;
c_primitive_tuple : '[' c_primitive_tuple_item (',' c_primitive_tuple_item)* ']' ;
c_primitive_tuple_item: '{' c_inline_primitive_object '}' | CONTAINED_REGEXP ;
```

`c_attribute_def` dispatches on a leading `[` — nothing in `c_attribute`
(`ADL_PATH | rm_attribute_id`) starts with one, so the choice is exact,
not a guess — to a new `c_attribute_tuple`, which reads the co-varying
attribute names (each built `CAttribute::single`, `MANDATORY`: the
grammar states no `c_existence`/`c_cardinality` of its own for one, and
every AOM2 tuple example is single, mandatory values, which is the whole
reason a tuple exists rather than two independent attributes) and each
row via `c_primitive_tuple`. A row's own items
(`c_primitive_tuple_item`) reuse `A-66`'s own `CONTAINED_REGEXP` handling
for the bare-regex alternative, and `parse_inline_primitive(lexer, None)`
— already built for `c_objects`'s own unwrapped shorthand — for the
`'{' c_inline_primitive_object '}'` alternative, since a tuple row item
is always unwrapped: the grammar gives it no room for a wrapping
`rm_type_id` at all. Both now share one `unwrapped_primitive` helper
with `c_objects`'s own inline shorthand and `c_attribute`'s own
`CONTAINED_REGEXP` shorthand, rather than three separate constructions of
the same `PRIMITIVE_NODE_ID`-tagged `CPrimitiveObject` (`lib:A-33`).
`c_complex_object` and its own duplicated tail in `c_regular_object`
(already an acknowledged, pre-existing duplication, not one this finding
introduces or removes) both now collect `attribute_tuples` alongside
`attributes` from the same `c_attribute_def+` loop, attaching them via
`CComplexObject::with_attribute_tuples`.

**Not attempted, and a real limitation left by the grammar itself, not by
this parser's own scope.** A tuple row's items are always the unwrapped
shorthand, and `parse_inline_primitive(lexer, None)`'s own dispatch
cannot tell a `C_INTEGER` interval from a `C_REAL` one without a wrapping
`rm_type_id` to ask (a limitation this parser already states and refuses
by name elsewhere, not new here). AOM2's own canonical `{units,
magnitude}` example pairs a unit string with a magnitude *range*
(`"deg F"` with `32.0..212.0`) — exactly the shape that hits this
ambiguity — so that specific example still cannot be parsed end to end,
not because tuple syntax is unimplemented, but because of a separate,
pre-existing, and correctly-still-refused limitation. A tuple pairing a
unit with a discrete magnitude *value* instead parses cleanly.

**Tests.** Six: the pre-existing refusal test is retitled and its
assertion corrected to name the real reason it now fails
(`a_c_attribute_tuple_with_an_unwrapped_interval_item_hits_a_different_refusal`
— the interval ambiguity above, not "tuple syntax not implemented", which
is no longer true); a genuinely successful two-row, discrete-valued tuple
parsed end to end and its shape inspected
(`a_c_attribute_tuple_with_discrete_values_is_parsed`); a `CONTAINED_REGEXP`
tuple item; and a malformed tuple (wrong row arity) refused by name, not
silently accepted or dropped.

## A-68 — `CPrimitiveObject.is_enumerated_type_constraint` had no counterpart

**Severity: Low. Status: fixed.**

Noticed in passing while re-reading `C_PRIMITIVE_OBJECT`'s own class
definition for `A-63` (confirming what `Inv_valid_assumed_value` and
`assumed_value`'s own shape actually were) rather than assuming this
crate's existing `CPrimitiveObject` — `node_id`, `assumed_value`, all
already present — had every attribute the class declares. It did not:
`is_enumerated_type_constraint: Boolean [0..1]`, "True if this object
represents a constraint on an enumerated type from the reference model,
where the latter is assumed to be based on a primitive type, generally
Integer or String," had no counterpart under any name. An archetype
stating it — common for RM attributes like `ACTION.state`'s own coded
state machine, exactly the "enumerated type... based on... String" case
the class's own description names — could not carry that fact through
this crate at all: not accepted and checked, not accepted and carried
unchecked, not even round-tripped through JSON.

**Fixed.** `is_enumerated_type_constraint: Option<bool>` added, defaulting
`None` — AOM2's own `Void`, not `false`, since `0..1` means the attribute
may be entirely unstated, and collapsing that into a boolean default would
assert something no archetype actually said.
`with_is_enumerated_type_constraint()`/`is_enumerated_type_constraint()`
attach and read it, the same builder shape `with_assumed_value` already
uses; `#[serde(skip_serializing_if = "Option::is_none", default)]` keeps
JSON written before this field existed both readable and unchanged in
shape when unused, the same choice `A-46`/`A-59`/`A-61` made for their own
late-added fields.

**Not enforced, deliberately.** Nothing in this crate checks the flag
against anything, because nothing here has a Reference Model enumeration
table to check it against — the same position already taken for
`assumed_value`'s own `Inv_valid_assumed_value`, until `A-56` built one
specifically for that invariant. No comparable invariant exists for
`is_enumerated_type_constraint` to close the same way.

**Tests.** Three: absent by default and carried once attached via the
builder; canonical-JSON round-tripping, both bare and set, confirming the
field is omitted entirely when unset rather than written as `null`; and a
fixture written as though from before this field existed — literal JSON
with no `is_enumerated_type_constraint` key at all — still deserialising
to `None`.

## A-69 — `Archetype.archetype_id` was the wrong identifier type

**Severity: Low. Status: fixed.**

**Found continuing the AOM2 class-by-class comparison** that found `A-59`,
`A-61`, and `A-68` — `ARCHETYPE`'s own class definition
(`org.openehr.am.aom2.archetype.adoc`) states `archetype_id:
ARCHETYPE_HRID [1..1]`. This crate's `Archetype.archetype_id` was
`base::ArchetypeId` instead: "the classic `rm_originator-rm_name-rm_entity
.domain_concept.version` form... what `ARCHETYPED.archetype_id` carries on
Reference Model data" (`ArchetypeHrid`'s own module documentation) — the
*runtime* identifier a `C_ARCHETYPE_ROOT` or `ARCHETYPED` attribute
references an archetype BY, not the *authoring-time* identifier an
archetype states about ITSELF in its own header. `A-49` built
`ArchetypeHrid` specifically because `ArchetypeId::from_str` rejects two
things `ARCHETYPE_HRID`'s own grammar allows — a `namespace::` prefix and
a `-rc`/`-alpha`/`-beta` prerelease suffix — and fixed the ADL header
readers (`Adl14Header`/`Adl2Header`) to use it. `Archetype` itself, the
actual AOM2 object model type `am::cadl` and the header readers both feed
into eventually, was never updated to match: a real archetype using
either a namespace or a prerelease version in its own header could be
*read* by this crate (the header parses) but never *held* — nothing past
the header could represent what was just read.

**Fixed.** `archetype_id: ArchetypeHrid` (was `ArchetypeId`) on
`Archetype`; `Archetype::new`'s own parameter and `archetype_id()`'s
return type follow. `ArchetypeHrid::specialisations()` — the same
`-`-splitting `ArchetypeId::specialisations` already does for its own
`domain_concept`, applied to `concept_id` instead, since `LABEL`'s own
grammar admits `-` in a concept id on the same terms — means
`specialisation_depth()` needed no logic change at all, only the type it
delegates to. `am::validate`'s own `ArchetypeViolation.archetype_id` and
every walk function's `archetype_id` parameter (nine signatures) are
retyped the same way — mechanical, not a behaviour change: none of them
ever called an `ArchetypeId`-specific method on the value, only stored or
re-passed it. `check()`'s `VARDT` check moves from `ArchetypeId::rm_entity`
to `ArchetypeHrid::rm_class`, the same field under AOM2's own name for it.

**The one real design question this surfaced.** `walk_archetype_root`
verifies a repository answered the identifier a `C_ARCHETYPE_ROOT` asked
for (`K15.26`) by comparing `resolved.archetype().archetype_id()` — now an
`ArchetypeHrid` — against `filler_id`, an `ArchetypeId` parsed from
`CArchetypeRoot.archetype_ref` (a reference, correctly `ArchetypeId`-shaped
and left untouched — `ArchetypeRepository::resolve` still takes
`&ArchetypeId`, since a repository lookup is keyed by the runtime
reference form, not the resolved archetype's own richer identity). The two
types no longer compare directly. Fixed by comparing text:
`ArchetypeHrid::physical_id` (what `Display` already uses) and
`ArchetypeId`'s own `Display` share one textual convention —
`rm_publisher-rm_package-rm_class.concept_id.vVERSION` — by construction
(`ArchetypeHrid`'s grammar is a strict superset of `ArchetypeId`'s), so the
comparison is exact for every identifier `ArchetypeId::from_str` could
have accepted in the first place, which `filler_id` is guaranteed to be
(the parse two lines above already refused anything richer). Not a new
approximation — the same equality the two-`ArchetypeId` comparison already
expressed, now spelled out because the types differ instead of matching by
construction.

**Not touched, and confirmed rather than assumed unnecessary.**
`parent_archetype_id` stays `Option<ArchetypeId>` — `A-52`'s own residual
already checked this specifically ("`parent_archetype_id`'s typing is not
a new defect") against `ARCHETYPE_REF`'s grammar, a third, narrower form
than `ARCHETYPE_HRID`, and found `ArchetypeId` adequate but for the same
namespace-prefix gap `A-49` already tracks. `ArchetypeRepository::resolve`
and `CArchetypeRoot.archetype_ref` (a plain `String`, `A-62`) are
reference forms, not the archetype's own declared identity, and stay as
they are.

**Tests.** Two: an archetype built with a namespaced identifier and one
built with a prerelease-suffixed identifier — both refused outright before
this fix, since `Archetype::new` could not even accept the parsed value —
now held and read back correctly; and `specialisation_depth` counting
`concept_id` segments for both an unspecialised and a specialised
identifier, confirming the delegation still works with the new type.
Every pre-existing test in `am::archetype` and `am::validate` — 437 unit
tests across the whole crate — passed unchanged, with no fixture edits
needed anywhere: the refactor was type-checked end to end by the compiler
rather than discovered incomplete by a failing assertion.

## A-70 — a differential-form attribute was refused as a `VOKU` duplicate named `""`

**Severity: Medium. Status: fixed.**

**Found by running, not reading.** The first run of an external corpus
through `am::cadl::parse_definition` (`openehr/spec/corpus.md`; the
`openEHR/adl-archetypes` repository at `093c77ea`, 1,379 `.adls` files)
refused `openEHR-EHR-OBSERVATION.redefine_cardinality.v1.0.0.adls` — a
valid, reference-suite archetype — with `invalid C_COMPLEX_OBJECT:
VOKU (got "")`. Its whole definition is one line:

```
OBSERVATION[id1.1] matches {
    /data/events cardinality matches {2..8; ordered}
}
```

That is `c_attribute`'s `ADL_PATH` alternative (`cadl2.g4`: `c_attribute:
(ADL_PATH | rm_attribute_id) c_existence? c_cardinality? …`), and AOM2's
`C_ATTRIBUTE.differential_path` — "path to the parent object of this
attribute (i.e. doesn't include the name of this attribute). Used only for
attributes in differential form, specialised archetypes"
(`org.openehr.am.aom2.c_attribute.adoc`). It is how every specialised ADL 2
archetype states only what it redefines. `c_attribute_def`'s own
documentation said `ADL_PATH` "is not implemented; every attribute name
this parser accepts is a plain word" — true, but the parser did not
*refuse* a path. `Lexer::next`'s fallback arm turns any unrecognised
character into a one-character `Word`, `expect_word` accepted `/` as an
attribute name, `data` became a second attribute, `/` a third — and
`CComplexObject::new` reported the two `/`s as a `VOKU` duplicate. A valid
archetype refused, and refused naming a rule it did not break, which is
the exact shape `K15.6` (refuse by name) exists to prevent. `CAttribute`
had no `differential_path` field at all, so even a correct parse had
nowhere to put the parent path.

**Fixed.** `CAttribute.differential_path: Option<String>`, with
`with_differential_path()` (refusing an empty path or one ending in `/`,
except `/` itself, which names the root object) and `differential_path()`;
`#[serde(default, skip_serializing_if = "Option::is_none")]`, so an
attribute written directly under its owner serialises exactly as before.
`Lexer::peek_raw_path` — `read_raw_path` without consuming — lets
`c_attribute_def` look at the whitespace-bounded text ahead and choose
exactly: it contains `/` (an `ADL_PATH` never has whitespace inside it, a
bare `rm_attribute_id` never has `/`), or it is a word. A path is split at
its last `/`: the tail is the attribute, the head the parent
(`items[id2]/value` keeps its predicate in the parent part; `/events`
has parent `/`). Either way the name must be an `IDENTIFIER`
(`archetype_hrid::is_identifier`, now `pub(super)` so the rule has one
home), or the attribute is refused *as* a bad name — the lexer's fallback
can no longer reach `CAttribute`. `C_COMPLEX_OBJECT`'s `VOKU` check is
keyed on (parent, name): `/data[id2]/events` and `/data[id3]/events` are
attributes of two objects, not one attribute twice.

**Carried, not resolved.** A differential attribute belongs to the object
its parent path names, not to the one it is written under; walking there
is flattening (`K15.11`), which does not exist here. `am::validate` now
reports such an attribute *unchecked*, naming the parent path as its
detail, and returns before reading `rm_attribute_name` under the enclosing
node — where `items` under an EVALUATION finds nothing and would report an
`Existence` violation that is not there. The alternative, silently
checking the wrong object, is the class of defect `A-36` and `A-28`
already record for the RM side.

**Effect on the corpus.** `.adls` files parsed: 178 before, 206 after; the
`VOKU` category disappeared entirely rather than shrinking, which is the
number that says the diagnosis was complete. The run also found four
Latin-1 files that `read_to_string` had reported as "no definition
section" — a runner defect, not a parser one — now decoded lossily and
counted as their own line; and it left three candidate findings recorded in
`openehr/spec/corpus.md`, not here, because each needs the grammar read
first (`W0.19`).

**Tests.** Nine: `CAttribute`'s default, round trip, and refusals;
`VOKU` distinguishing and still catching duplicates under one parent;
`peek_raw_path` leaving the text in place; the corpus file's own shape,
a relative path with a predicate, a root-level path, and a non-identifier
name refused by name; and `am::validate` reporting the differential
attribute unchecked with no violation.

## A-71 — the model could not carry an unstated `occurrences`, so the parser refused most real nodes

**Severity: Medium. Status: fixed. BREAKING.**

**Found by the numbers, not by reading.** The first external corpus run
(`corpus.md`, run 1) refused 1,739 of 1,972 real archetype definitions,
and 1,197 of those refusals — two thirds — were one stated limitation:
"occurrences omitted; this parser does not implement AOM2's
`effective_occurrences()` inference for a non-root node". The limitation
was documented, refused by name (`K15.6`), and counted in `A-40`; what the
count showed is that it is not a corner. Omitting `occurrences` is what a
published archetype node normally does.

**The defect is in the model, not only the parser.** AOM2's
`C_OBJECT.occurrences` is `0..1`: "only set if it overrides the parent
archetype in the case of specialised archetypes, or else the occurrences
inferred from the underlying reference model existence and/or cardinality
of the containing attribute" (`org.openehr.am.aom2.c_object.adoc`), with
`effective_occurrences()` defined for the unset case. This crate's
`CComplexObject`, `CPrimitiveObject`, `ArchetypeSlot`, and `CArchetypeRoot`
each required a `MultiplicityInterval` — only `CComplexObjectProxy` could
carry `None`, and only because `A-54` needed it for
`use_target_occurrences()`. So an AOM2 instance with an unstated
`occurrences` could not be built at all (`K15.1`, `K15.4`), and a round
trip through this crate would have had to invent one (`K15.3`) — which is
also why the parser refused rather than inferred: there was nowhere to put
"not stated", and filling in a value would have destroyed the distinction
specialisation conformance depends on (`K15.13`: "set" means "overrides").

**Fixed.** `occurrences: Option<MultiplicityInterval>` on all four types,
`#[serde(default, skip_serializing_if = "Option::is_none")]` so an unstated
one is absent on the wire and JSON written before this change still reads;
the four constructors take `Option` (**breaking**, the same shape `A-54`
gave the proxy; wrap an existing argument in `Some`), and
`CComplexObject::occurrences()` returns `Option<&MultiplicityInterval>`.
`CObject::effective_occurrences(owner)` implements AOM2's rule: the stated
value if any; else lower `0` and upper the owner's cardinality upper bound
if the owner has one; else the Reference Model multiplicity — which this
crate has no table of, so it applies the rule its `CAttribute` constructors
already commit to (an attribute built without a cardinality is
single-valued, multiplicity `1`) and `K15.32` says so. `None` only for a
proxy that states nothing, whose value lives at a target this crate does
not resolve. `MultiplicityInterval::from_zero_to` builds the inferred
interval infallibly. `am::cadl` carries an omitted `occurrences` as `None`
(the root still defaults to exactly one: AOM2 fixes it there, and it has
no owning attribute); `am::validate` checks the effective value, so an
unstated node under a `0..2` container that appears three times is an
`Occurrences` violation and one that appears never is not. `K15.32` is
the requirement, written before the code (`W0.19`).

**Effect on the corpus** is recorded in `corpus.md`, run 2, not here.

**Residual, stated rather than hidden.** The single-or-container decision
is still syntactic (`am::cadl`'s own module documentation): a real
`items matches {` with no `cardinality` clause is built as a single-valued
attribute, so its unstated children infer `0..1` where AOM2, with the
Reference Model in hand, would infer `0..*`. That was already true of the
`Cardinality` check before this finding; it now also shapes an inferred
`occurrences`. The fix is a Reference Model multiplicity table, which is
the same missing piece, and is tracked as this residual, not as a new
finding.

**Tests.** Six: `effective_occurrences` arm by arm, including the proxy's
`None`; the wire form absent when unstated and present when stated, for
all four types; the parser carrying an omitted value and the root's
default; the real `openEHR-EHR-CLUSTER.device.v1.0.0` definition — the
fixture that had asserted a named refusal since `A-62` — now parsed whole;
and validation against the inferred value.

## A-72 — an unwrapped interval's kind was refused as undecidable; the grammar decides it

**Severity: Medium. Status: fixed.**

**Found by corpus run 2** (`corpus.md`): once `A-71` let real archetypes
past the `occurrences` refusal, the largest refusal left was `A-67`'s own:
"an unwrapped interval's primitive kind (`C_INTEGER` vs `C_REAL`) cannot be
told apart without a wrapping `rm_type_id`" — 184 files across both
extensions, 120 of them the CKM 2013 and NEHTA 2014 clinical corpora, on
constructs as ordinary as `magnitude matches {|0.0..1000.0|}`.

**The stated reason was wrong.** `odin_values.g4` (the grammar
`cadl2_primitives.g4` imports its values from) says

```
integer_interval_value : '|' SYM_GT? integer_value '..' SYM_LT? integer_value '|' | … ;
integer_value          : ( '+' | '-' )? INTEGER ;
real_interval_value    : '|' SYM_GT? real_value    '..' SYM_LT? real_value    '|' | … ;
real_value             : ( '+' | '-' )? REAL ;
```

and `base_lexer.g4` makes `INTEGER : DIGIT+` and `REAL : DIGIT+ '.' DIGIT+`
distinct tokens. `|0..100|` *is* a `C_INTEGER` and `|0.0..100.0|` *is* a
`C_REAL`, by the same token distinction this parser had applied to an
unwrapped single value (`Token::Integer` vs `Token::Real`) since `A-63`.
`A-67` documented the refusal carefully and tested it; what it did not do
was read the grammar rule it was refusing, which is the `W0.3` failure in
its parser form — a limitation asserted rather than verified.

**Fixed.** `Lexer::peek_interval_bound` looks past the opening `|` and any
run of relop or sign symbols to the first bound's token, without consuming,
and returns it with the raw text from that point. `parse_inline_primitive`
dispatches an `Integer` bound to `parse_integer_primitive` and a `Real`
bound to `parse_real_primitive`, exactly as it already did for a bare
value. Two refusals remain and both are by name: a bound whose raw text
begins like an ISO 8601 literal (four digits then `-`, two then `:`, or
`P`) is an unwrapped *temporal* interval, whose kind among date, time,
date-time, and duration this parser does not decide unwrapped; and a bound
mixing the kinds (`|0..100.0|`) is refused by the integer parser as the
grammar refuses it. `C_ATTRIBUTE_TUPLE` rows, which the grammar gives no
room for a wrapping type name, get the same decision through the shared
helper, so AOM2's canonical `[{"mm[Hg]"}, {|0..300|}]` now parses.

**Effect on the corpus** is recorded in `corpus.md`, run 3.

**Tests.** Two: the tuple fixture that had asserted `A-67`'s refusal now
asserts its second item is a `C_INTEGER` range; and the corpus file's own
`|0..100|; 10` as a `C_INTEGER` with its assumed value, `|0.0..100.0|` as a
`C_REAL`, a negative lower bound, and the three refusals (mixed kinds, a
date bound, a duration bound, and a string bound) each by name.

## A-73 — a closed `ARCHETYPE_SLOT` stayed refused after the reason for refusing it was gone

**Severity: Low. Status: fixed.**

**Found by corpus run 2**, thirteen files, and by re-reading `A-62`'s own
reason in the light of `A-71`. `allow_archetype CLUSTER[id10] closed` was
refused by name because the grammar's `SYM_CLOSED` alternative carries no
`c_occurrences`, and `ArchetypeSlot` could hold only a stated
`MultiplicityInterval`: "there is no value to build one from without
guessing" (`am::cadl`'s own module documentation, `A-62`). That was true.
`A-71` made `occurrences` an `Option` on every `C_OBJECT`, `ArchetypeSlot`
included, and `K15.32` says what `None` means and how it is inferred — so
the ground for the refusal disappeared, and the refusal did not. A
limitation whose reason has been removed is a stale claim, and the corpus
is what noticed.

**Fixed.** `closed` builds `ArchetypeSlot::new(rm_type_name, node_id,
None).closed()` and consumes nothing further, as the grammar's alternative
has nothing further. `am::validate` already enforces `is_closed` against
whatever filled the slot (`A-60`), so a closed slot read from ADL text is
now checked rather than refused before it could be. The module
documentation's `ARCHETYPE_SLOT` bullet, which had explained the refusal
by `ArchetypeSlot`'s non-deferrable occurrences, now explains the change.

**Tests.** The test that asserted the named refusal now asserts the parse:
closed, occurrences unstated, no assertions, the node id kept.

## A-74 — the relop interval spelling failed on its `=`, not by name

**Severity: Low. Status: fixed.**

**Found by corpus run 3**, the run after `A-72`: with unwrapped intervals
reaching the reader for the first time, 106 files failed as "expected a
real number, found `=`" or "expected an integer, found `=`". The text
behind every one is `|>=0.0|` or `|>=0|` — a `DV_QUANTITY` magnitude
constrained to be non-negative, 263 occurrences across 134 files, the
single most common interval in the clinical corpus. `odin_values.g4`
gives each numeric kind three interval spellings:

```
'|' SYM_GT? v '..' SYM_LT? v '|'      a range
'|' relop? v '|'                      one bound, or a point
'|' v SYM_PLUS_OR_MINUS v '|'         a tolerance
```

`am::cadl` read the first, listed the other two as refused in its module
documentation, and did not refuse the second by name: the range reader
took the `>` as the range's own optional open lower bound, then met `=`
where it expected a number. A true statement in the documentation and a
refusal naming a symptom in the code — `K15.6` asks that the *construct*
be named at its offset, and a reader of "found `=`" learns nothing about
what the parser does not do.

**Fixed.** `parse_numeric_interval`, one function for both numeric kinds,
parameterised on the bound reader (`expect_signed_integer` or
`expect_signed_real`), reads the opening bar, an optional `>` or `<`, an
optional `=`, and the first bound, then decides by the next token: a
closing bar makes it a relop form (`>` gives a lower bound open above,
`<` an upper bound open below, `=` the inclusion, no relop a point
`v..v`); `..` makes it the range, with `>` as before; `+` makes it the
tolerance spelling, refused by name, as is a relop followed by `..`.
`Interval::new` already represented a half-open interval — the parser had
simply never asked it to.

**Effect on the corpus** is in `corpus.md`, run 3, together with `A-72`
and `A-73`.

**Tests.** One, over the corpus spelling and each of its neighbours:
`|>=0.0|`, `|>0|`, `|<=10|`, `|<10|`, `|5|`, the unchanged `|>0..10|`, and
the two named refusals.

## A-75 — temporal `*_CONSTRAINT_PATTERN` and unwrapped temporal literals were not read

**Severity: Medium. Status: fixed.**

**Found continuing the corpus's own candidate list** (`corpus.md`, run 1's
candidates 1 and 5, closed together because they share one cause): AOM2's
`C_DATE`, `C_TIME`, `C_DATE_TIME`, and `C_DURATION` each admit a
`*_CONSTRAINT_PATTERN` alternative — `yyyy-mm-??`, `??:??:??`,
`yyyy-mm-ddThh:mm:ss`, a bare `PnYnMnD` letter pattern — ahead of a value,
list, or interval in their own grammar rule
(`cadl2_primitives.g4`/`base_lexer.g4`). An earlier session's modelling
pass gave every `CPrimitive` temporal variant a `pattern: Option<String>`
field for exactly this, with `am::validate` already reporting a node
governed by one *unchecked* rather than applying it — but nothing in
`am::cadl` ever built one. Separately, `c_inline_primitive_object` — the
unwrapped shorthand `c_objects` reads directly, `attr matches { … }` with
no `Date[id]` wrapper — gives all nine kinds equal standing in its own
grammar rule, but this parser's `starts_inline_primitive` only recognised
five of them; a real corpus file's `duration_attr1 matches {PT0S}`
mis-tokenized "PT0S" as an RM type name and was refused as "expected `[`,
found `}`".

**Fixed.** [`Lexer::peek_iso8601`] is [`Lexer::read_iso8601`] without
consuming — the same maximal run of ISO 8601-shaped characters
(`is_iso8601_char`, widened to include `X`/`x` for the pattern's `XX`/`xx`
wildcard), left in place so a caller can classify it before committing to
reading it, mirroring [`Lexer::peek_raw_path`] (`A-70`). Four pattern
validators (`is_date_pattern` and its three siblings) check each grammar
rule's own field shapes directly — `is_pattern_field` for the doubled-letter
or `??`/`XX`/`xx` fields every kind but the year shares, and
`matches_optional_letters` for the duration pattern's ordered, each-once
optional letters — rather than through a regex engine this crate does not
depend on (`plan.md`'s own open decision on `K15.10` is exactly why one
isn't reached for here either). Each `temporal_primitive!`-generated
parser tries its own pattern first, still allowing the trailing `; <value>`
assumed form the grammar permits after any alternative.

For the unwrapped half, `classify_temporal` decides which of the four
kinds a candidate run is — **structurally**, by `-`/`:` presence and
`P`/`-P` prefix, before consulting that kind's own value or pattern check
— and `starts_inline_primitive`/`parse_inline_primitive`'s `None` arm both
consult it. This function's first shape tried each kind's `T::from_str` in
a fixed order instead, and its own test caught the bug that shape had: a
bare date value like `"2024-06-15"` also satisfies `DateTime::from_str`
(a date known to the day, time part absent — `crate::base::DateTime`'s own
partial-value reasoning, `D3.18d` one type family over), so it was silently
reclassified as `C_DATE_TIME`. Deciding the kind from the text's own shape
first removed the ambiguity rather than picking a priority order among
four checks that can each be individually correct and still disagree.

A genuine RM type name is not put at risk by any of this: `classify_temporal`
requires the *whole* maximal `is_iso8601_char` run to satisfy a real value
or pattern check, not merely to start with a temporal-shaped letter.
`PARTICIPATION`'s own run stops at `"P"` (the next character, `A`, is not
in the character set), and neither `Duration::from_str("P")` nor
`is_duration_pattern("P")` accepts it — the latter by design, see `A-75`'s
own test and `is_duration_pattern`'s documentation for why a bare `"P"` is
excluded even though the grammar's own optional fields would otherwise
allow it vacuously.

**Effect on the corpus** is in `corpus.md`, run 4.

**Tests.** Nine, including a direct table of each pattern validator against
its own real and adjacent-but-wrong shapes, the corpus's own duration and
date-time fixtures, `peek_iso8601` leaving text in place, and the
`DateTime`-misclassification regression. The mutation-testing job (run
locally; `agents/auditing.md`) found five further gaps in this same change:
two `||`/`&&` boundary conditions reachable by no prior test, and an
infinite-loop mutation in `matches_optional_letters`'s original
counter-based shape that no assertion could ever catch — fixed by
rewriting it over a single shared iterator (`Iterator::any`/`Iterator::all`)
with no counter to mutate into a loop that never terminates, the same
"remove the loop's ability to hang" fix `A-70` made for a parser loop.

## A-76 — a genuine RM class named like a primitive kind was read as the primitive

**Severity: Medium. Status: fixed.**

**Found reproduced while fixing `A-75`.** Corpus run 1 recorded, as its
second candidate, "not yet reproduced by a test": `primitive_kind` matched
a wrapped `rm_type_id` against its nine known names —
`Boolean`/`String`/`Integer`/`Real`/`Date`/`Time`/`Date_time`/`Duration`/
`Terminology_code` — case-insensitively, on the stated ground that real
archetypes are not perfectly consistent about capitalising
`Terminology_code`. Chasing `A-75`'s own new "d is not a valid ISO8601_DATE"
corpus refusal (still present after that fix) led to
`Reference/ISO_13606/Spanish_MOH/ADL_14/CEN-EN13606-CLUSTER.Muestra.v1.adls`:
`DATE[id3] occurrences matches {0..1} matches { date existence matches {1}
matches {yyyy-mm-dd} }` — `DATE` here is ISO 13606's own RM class, a
`C_COMPLEX_OBJECT` with one attribute, `date`. `"DATE".eq_ignore_ascii_case
("Date")` is true, so this crate treated it as the `Date` primitive kind
instead, tried to parse the attribute keyword `date` as that primitive's
own value, and failed on the first character that did not fit — a refusal
this crate caused by misreading the construct, not a limitation of an
unimplemented one, which is exactly the distinction `K15.6` exists to
preserve.

**Fixed.** `primitive_kind` now matches exactly. Checked against the whole
corpus first, not assumed: no file, in any casing of any of the nine
names, wraps a genuine primitive constraint at all — every real archetype
this parser has been run against uses the unwrapped shorthand
(`c_inline_primitive_object`, `A-75`'s own subject) instead. The stated
reason for case-insensitivity — inconsistent `Terminology_code` casing —
was itself unverified against a corpus (`W0.3`) and the corpus available
now does not support it; if a real inconsistency turns up later, the fix
belongs at the specific name, not as a blanket case fold across all nine.

**Effect on the corpus** is in `corpus.md`, run 5.

**Tests.** One: the exact corpus construct, parsed as a `C_COMPLEX_OBJECT`
named `DATE` with its attribute intact, alongside the correctly cased
`Date[id]` still building the primitive.

## A-77 — a negative unwrapped number had no dispatch at all

**Severity: Low. Status: fixed.**

**Found examining corpus run 5's own new candidate.** `DV_ORDINAL`'s
canonical `[value, symbol]` tuple constrains an ordinal scale by pairing
each numeric value with its coded meaning — AOM2's own worked example for
`C_ATTRIBUTE_TUPLE` — and a scale that includes zero or a negative rank
writes `[{-3}, {[at49]}]`. Both corpus copies of
`openEHR-EHR-CLUSTER.symptom.v1` do exactly this, and both were refused:
"expected a primitive value, found `-`".

The cause was structural, not a missing case for negative numbers
specifically. `Self::next`'s own tokenizer treats `-` as a `Symbol`
(`SYMBOLS` includes it, `cadl_lexer.rs`) on its own — a negative literal's
sign and its digits are two tokens, not one, unlike a positive literal
(`read_number` only starts on a digit). `expect_signed_integer` and
`expect_signed_real` already knew how to *read* one, consuming the sign
themselves; nothing decided *whether* to call them. `c_primitive_tuple_item`
calls `parse_inline_primitive(lexer, None)` unconditionally — no
`starts_inline_primitive` gate at all — so the `Symbol('-')` reached
`parse_inline_primitive`'s own `None` match with no arm for it, falling to
"expected a primitive value". A plain `attr matches {-3}` (not in a tuple)
would have failed one layer earlier, at `starts_inline_primitive`, as
"expected an RM type name" — no corpus file happens to use that shape, but
the fix covers both paths for the same reason.

**Fixed.** `Lexer::peek_after_sign` peeks past a leading `+`/`-` to the
token the ordinary tokenizer would read next — `Token::Integer`/
`Token::Real` for a number, whatever else is there otherwise — without
consuming either, the two-token lookahead the existing one-token `peek`
cannot give. `starts_inline_primitive` gains a disjunct for it;
`parse_inline_primitive`'s `None` arm gains a `Symbol('-')` case that
dispatches to `parse_integer_primitive`/`parse_real_primitive`, which
already consume the sign correctly via `expect_signed_integer`/
`expect_signed_real`. A negative *duration* (`-PT1H`, `ISO8601_DURATION`'s
own leading `-'?'` per `base_lexer.g4`) is unaffected: `classify_temporal`
already recognises it through the temporal check both call sites run
first, so the new `-` case is reached only for a genuine number.

**Effect on the corpus** is in `corpus.md`, run 6: two files, both closed.

**Tests.** Three: the corpus's own tuple shape with a negative, zero, and
positive item across three rows; a plain negative integer and real via
`c_objects` directly; and the two distinct refusals a genuinely malformed
`-` still produces, depending on which of the two call sites reaches it
first (`-"x"` never starts an inline primitive at all; `{-true}` inside a
tuple row reaches `parse_inline_primitive`'s own "expected a number after
`-`").

## A-78 — a comma decimal sign in a fractional second was refused

**Severity: Medium. Status: fixed.**

**Found running the JSON half of `tasks.md`'s external-corpus item**
(`tests/json_corpus.rs`, `EHRbase/openEHR_SDK`'s own reference test
compositions, Apache-2.0): 21 of 57 real canonical-JSON fixtures write a
date-time like `2019-01-14T18:36:49,294+00:00` — a comma before the
fractional second — and every one of them failed to deserialize, as
"second is not two digits". `Time::from_str` split the body on `.` alone;
for a comma-separated fraction, `body.split(':')` then saw `"49,294"` as
one six-character "second" component, which is never two digits, whatever
it contains.

The ground for refusing it was never checked against the actual grammar.
`openEHR/adl-antlr`'s `base_lexer.g4` states plainly:
`fragment SECOND_DEC_SEP : '.' | ',' ;` — both signs are the ISO 8601
tokens openEHR's own ADL grammar names, not a looser "ISO 8601 is
permissive" this crate could have chosen to ignore.

**Fixed.** `Time::from_str` finds the first `.` *or* `,` rather than only
`.`, and `Duration::from_str`'s designator scanner accepts either
character as part of a seconds component, validating the digits by
replacing `,` with `.` only for the transient `f64` parse that checks the
number is well-formed — `out.seconds` itself keeps whatever character was
actually written. Neither type's `Display` reconstructs from the parsed
digits; both write the original input text verbatim (`self.text`,
already true before this fix), so `D3.10`'s "preserve the lexical form
exactly" is satisfied by construction — accepting `,` could not have
weakened it. `am::cadl`'s own ISO 8601 raw scan already included `,` in
its character set (for an unrelated reason, `odin_values.g4`'s list
continuation), so the ADL-side parser gained the same acceptance with no
separate change: it hands the same raw text to the same `FromStr` impls
this fix corrects.

**New requirement, `D3.10b`**, states the rule this crate had silently
gotten wrong, citing the grammar fragment directly.

**Tests.** Two: a comma-separated time and date-time, checked for the
correct parsed digits and the exact original text on `Display`, plus the
refusals a widened accept-set could have accidentally admitted (no digits
after the sign, two decimal signs for one fraction); and the `Duration`
equivalent, plus the fractional-non-seconds refusal (`P1,5D`) still firing
regardless of which decimal sign was used.

## A-79 — `TEMPLATE_ID` refused whitespace the specification never asked it to

**Severity: Medium. Status: fixed.**

**Found continuing the same corpus run.** `TEMPLATE_ID`'s own doc comment
already stated the risk precisely: openEHR gives the type's lexical form
as "to be determined", so "inventing a stricter grammar would reject
valid identifiers from conformant tools" — and then invented one anyway,
refusing any value containing whitespace. `EHRbase`'s corpus falsifies
exactly that concern: 8 of 57 fixtures name a real template
`Virologischer Befund` — a genuine, spaces-included German clinical
template name — and every one of them was refused before this fix, not
for being malformed, but for matching a rule this crate added on its own
initiative.

**Fixed.** The whitespace check is removed from `TemplateId::from_str`;
only emptiness is refused, which is the one floor the type's own
reasoning ever supported ("accepting anything at all, including an empty
string, would let a missing template id look like a present one").
`I2.16`'s text is corrected in place — the requirement itself said "and
free of whitespace", not only the code — with a dated note recording why,
per `C0.5`: the id is never renumbered for a text correction, and the old
wrong text is not simply deleted.

**Tests.** One: a template id containing whitespace round-trips through
`FromStr`/`Display` exactly like any other text this type stores
verbatim, alongside the existing empty-string refusal; the crate-level
doctest on `TemplateId` itself now demonstrates acceptance rather than
refusal.

## A-81 — a non-English rubric is reported as a violation, not unchecked

**Severity: Medium. Status: fixed.**

**Found running the JSON corpus's own third pass** — after `A-78` and
`A-79` closed, the fixtures that still fail `validate()` rather than
`serde_json` were read one invariant at a time
(`openehr/spec/json_corpus.md`). `Value_is_rubric` fired on `EHRbase`'s
own `my_spanish_template_v0_COMPOSITION_EXAMPLE.json`, which declares
`language: {terminology_id: ISO_639-1, code_string: es}` and writes its
`COMPOSITION.category` as `{"value": "evento", "defining_code": {…,
"code_string": "433"}}` — Spanish for "event", openEHR's own English
rubric for code `433`.

`DvCodedText::check_openehr_rubric` compares `value` against
`terminology::Group::rubric`, whose own doc comment already says plainly:
"The **English** rubric, as it appears in `DV_CODED_TEXT.value`." The
table has one language. Nothing in the check knows, or asks, what
language the enclosing record declares, so a Spanish rubric is compared
against an English string, disagrees, and is reported as a violation.

**This is not merely an incomplete data table — it contradicts `D3.7`'s
own already-stated principle.** `D3.7` requires reporting *not checked*
as an outcome distinct from *valid*, specifically because "reporting an
unchecked external code as valid would be a claim about a terminology the
crate cannot see." The same reasoning runs the other way: reporting a
*violation* for a code the crate cannot check in the record's actual
language is a claim about a terminology the crate cannot see, just phrased
as a refusal instead of an acceptance. A Spanish-language clinical record
using openEHR's own terminology correctly is told it is wrong.

**Fixed and verified 2026-11-19.** `validation::Context` carries the enclosing
composition language through the walk. A `DV_CODED_TEXT`'s own declared
language takes precedence; otherwise the composition language applies.
`DvCodedText::check_openehr_rubric_in` returns *unchecked* for every language
except `ISO_639-1::en`, the only rubric data this crate actually carries.
Direct tests assert Spanish and an unknown language are unchecked, English
`"evento"` is still a violation, and a coded text's Spanish declaration
overrides an English composition. The shared store fixture then proves the
Spanish composition commits and the English negative control is refused on
both live SQLite and PostgreSQL 18.

## A-82 — two refusals correct in substance, wrong in name

**Severity: Low. Status: fixed.**

**Corpus run 1's own third candidate, unfixed for six runs.** `corpus.md`
named it on day one: `` `CIMI` is not a valid id-, at-, or ac-code `` for an
id-less `use_archetype`, and `` expected an RM type name, found `*` `` for
ADL 1.4's `matches {*}` wildcard — "both are right to refuse; both could
say what the writer actually did." Every run from 1 through 6 repeated
"open" with no next action, because neither half is a parsing defect:
both constructs are genuinely outside the ADL 2 grammar this parser
implements, so the refusal itself was never wrong, only its name.

**Checked against the real grammars before writing either message**,
not assumed from this file's own six-run-old wording, which turned out to
be stale for the second case: `openEHR/openEHR-antlr4`'s `Cadl2Parser.g4`
gives `cComplexObjectDef: ( defaultValue | cAttributes defaultValue? )`,
no `'*'` alternative anywhere; `Cadl14Parser.g4` gives `cComplexObjectDef:
cAttribute+ | '*'` — the wildcard is real, but only in ADL 1.4, one grammar
generation this parser does not implement (module documentation,
`am::cadl`). The corpus's own current wording for this case is `expected
an attribute name, found `\*`` — not `RM type name` as candidate 3
originally said — so the fix names what the parser today actually says,
verified against a live corpus run rather than the six-run-old
description.

**Fixed, in two places, both message-only — no fixture that used to
refuse now parses, and none that used to parse now refuses.**

- `expect_use_archetype_node_id` (`am::cadl`), used only by
  `c_archetype_root`'s own `[ID_CODE, archetype_ref]`: on a `NodeIdSyntax`
  failure, clones the lexer (cheap — both its fields are `&str`, and the
  clone is why `Lexer` now derives it) to look ahead, without consuming
  the real lexer's position, for the comma ADL 2's grammar requires
  before the archetype reference. No comma anywhere before the closing
  `]` means the id code was never there to begin with — ADL 1.5's own
  shorthand — and the message says so by name; a comma that *does* follow
  means `code` was meant as an id code and simply is not one, and the
  original, still-correct message is kept.
- `c_complex_object` and its own duplicated tail inside `c_regular_object`
  (`A-40`'s residual — two copies of the same loop, not refactored here)
  both check for a bare `Symbol('*')` as the first token of a `matches {`
  body before calling `c_attribute_def`, which has no way to recognise it
  as anything but a malformed attribute name.

**Tests.** Four: the two id-code cases (a genuine ADL 1.5 no-code archetype
reference names the missing code; a malformed-but-comma-followed code
keeps the generic message) and the two wildcard cases (the top-level
`c_complex_object` path and the nested `c_regular_object` duplicated-tail
path both name the ADL 1.4 construct). Re-ran the full corpus
(`corpus.md`, run 7) to confirm the totals are unchanged — 969/1,379
`.adls` parsed, 33/593 `.adl`, byte-for-byte run 6's — which is the
expected result of a message change, not a parsing one.

**Mutation-tested (`cargo mutants --in-diff`, this diff): found, and
fixed, the exact hang this file already documents the shape of.** The
lookahead loop's first draft was a `loop { match probe.next() { ... } }`
with the terminating arm `Some(Token::Symbol(']')) | None => break false`
— cargo-mutants deleted that arm and the run hung for its own timeout
rather than failing, the identical shape CI run 33775455452 already found
in `expect_archetype_ref`'s loop (`am::cadl`'s own module documentation,
above `parse_slot_assertion`). Rewritten as a `while let Some(token) =
probe.next()`, whose exit condition is running out of tokens — not an arm
inside the body a mutation can remove — matching `expect_archetype_ref`'s
own already-documented technique exactly. `--re
'expect_use_archetype_node_id'` over the whole function afterward: 2
mutants, both caught, 0 missed, 0 timeouts.

## A-83 — UTC comparison ordered the written dates first

**Found and fixed 2026-11-19.** Comparing `2024-03-01T00:15:00+05:45`
with `2024-02-29T18:30:00Z` returned `Greater`. The two denote the same
instant. The same early return could give a definite order to a local
and an offset-bearing date-time even though `D3.14` requires an
indeterminate result. The public Reference Model version-history lookup
uses this comparison to decide which versions existed at the requested time.

The same comparator retained only three fractional digits. `.5009` therefore
compared equal to `.500`, despite the former being later. The corrected key
keeps the fraction as decimal digits, removes only insignificant trailing
zeros, and handles leap second `60` separately from the following minute.

`iso8601::tests::date_times_compare_across_utc_day_boundaries` failed on
the original comparator, then passed on the correction. It covers equality
after a leap-day rollover, reversed calendar order, fractional seconds,
mixed precision, a missing offset, and a leap second, in both directions.

## A-85 — the temporal scanner swallowed cADL list commas

**Severity: Medium. Status: fixed.**

**Found by the production-only coverage pass.** The first external contract
suite for `am::cadl::parse_definition` supplied two `C_DATE` values exactly as
`cadl2_primitives.g4` permits: `2024-01-01, 2024-02-02`. The lexer handed
`2024-01-01,` to `Date::from_str`, so the parser refused the first value before
its list loop could consume the comma. `is_iso8601_char` admitted every comma
unconditionally because `D3.10b` also permits comma as the fractional-second
decimal sign. Those are two grammar roles, not one token class.

**Fixed under `K15.33`.** `peek_iso8601` now consumes comma only when the text
around it makes a fractional second: a time or date-time fraction followed by
the value boundary or a complete timezone, or a duration fraction followed by
`S`. Otherwise scanning stops and the ordinary tokenizer returns the comma to
the primitive-list loop. This distinguishes no-whitespace date, full-time,
date-time, and duration lists while retaining `10:30:00,5`, an offset-bearing
date-time fraction, and `PT1,5S`. The inherently ambiguous
`10:30:00,11` remains the single time value whose fraction is `.11`, following
the temporal token's maximal valid spelling; a full second list value is
structurally distinguishable by its following colon.

**Tests.** `tests/cadl_contract.rs` drives the public parser from outside the
crate over both roles, so the production lexer and parser lines count toward
`W0.41`. The colocated lexer boundary test enumerates the exact token split,
including compact lists and comma-decimal values with `Z`, colon and compact
offsets. The two tests have different jobs: the former proves public behavior;
the latter makes a future boundary regression local to the scanner.

## A-86 — a qualified lab result is judged against its range as if exact

**Severity: High. Status: fixed 2026-11-26.**

**Found 2026-11-25 by an external clinical-safety audit; reproduced the same
day** with `DvQuantity::new(4.0, "mg/L").with_magnitude_status(…)
.with_normal_range(Interval::closed(3 mg/L, 5 mg/L))` and `is_abnormal()`:

| value | `is_abnormal()` | what the value establishes |
| --- | --- | --- |
| exactly 4 mg/L | `Some(false)` | inside |
| `< 4 mg/L` | `Some(false)` | could be below 3 — **indeterminate** |
| `> 4 mg/L` | `Some(false)` | could be above 5 — **indeterminate** |
| `< 2 mg/L` | `Some(true)` | wholly below 3 — outside (correct, by luck) |
| `< 6 mg/L` | `Some(true)` | could be 4 — **indeterminate** |

`DvQuantity` preserves the qualifier (`D3.22`) but `is_abnormal` negates
`Interval::contains` of the bare magnitude. A result below a detection limit is
a real result (`D3.22`'s own rationale), and this reports it as normal.

**Checked and not a defect.** The audit also listed `4 mL` against a mg/L range
answering `Some(true)` and said `D3.14a` prose describes the opposite. It does
not: `D3.14a` states "not comparable ⇒ not contained", so "abnormal" there is
the specified fail-closed answer. Whether *abnormal* is the right thing to
show for an incomparable unit is a design question the tri-state below would
settle, not an error against the text.

**Fixed 2026-11-26** against the new `D3.14b`.

- **The assessment.** `DvOrdered::range_position` answers `Inside`,
  `Outside`, or `Indeterminate(Qualified | Approximate | Incomparable)`. It is
  decided over every value the qualifier admits, by `quantity::position_in`:
  `<`, `<=`, `>` and `>=` are rays, `~` is `Approximate`, and a bound that
  cannot be ordered against the value is `Incomparable`.
- **The boolean.** `is_abnormal` is `!= Inside`, so it fails closed:
  `< 4` against 3–5 now answers `Some(true)` (it was `Some(false)`).
- **The validator.** The `D3.24b` check uses the same answer and is
  contradicted only by a decided position.
- **What is kept.** The qualifier, units, range and flag are untouched.
  `DvQuantity`, `DvCount` and the four temporal types consult their qualifier.
  Ordinal, scale and proportion have none.
- **Behaviour changes.** Every `~` value with a range is now `Indeterminate`
  (the maintainer's decision, 2026-11-26),
  so its `is_abnormal` is `Some(true)`. A unit-test that asserted `~2026-07-31`
  inside the year 2026 was changed to say so. An incomparable value beside an
  `N` flag is no longer a `D3.24b` violation.
- **Evidence.** `tests/range_position.rs`, seven tests. Mutation of
  `position_in`: 15 mutants, 14 caught, 1 unviable. It found two missing cases,
  which were added.
- **Found in passing, fixed the same day.** Deleting any of the `Count`,
  `Ordinal`, `Scale` or `Proportion` arms in `check_ordered`'s
  `Range_is_simple` endpoint match survived mutation. No test gave a reference
  range one of those endpoint types (4 mutants, pre-existing).
  `validation::tests::range_is_simple_names_every_ordered_kind_an_endpoint_can_be`
  covers them, and all 13 `check_ordered` mutants are caught.

**Was open until** a range assessment can say inside / outside / indeterminate, with
a reason, decided over the whole set of values the qualifier allows; the
original comparator, units, range and supplied flag stay recorded
independently; the validator's `D3.24b` check and any display use the same
answer; and tests cover exact endpoints, qualified bounds that overlap, wholly
outside, incomparable units, and no range. Unit *conversion* stays outside the
RM library (`01-scope.md`).

---

## A-87 — an untyped party decodes as the record subject

**Severity: Low. Status: open.**

**Found 2026-11-27** while testing `openehr-axa`'s handling of damaged stored
rows (`db:D-28`). A version's committer was overwritten in SQLite, behind the
store, and the revision history read back:

| stored committer | decoded as on 2026-11-27 |
| --- | --- |
| `{}` | `PARTY_SELF` |
| `[]` | `PARTY_SELF` |
| `"x"`, `1`, `null` | refused |
| `{"_type":"NOPE"}` | refused: not a `PARTY_PROXY` class |

`PartyProxy` is abstract, so a document that names one should carry `_type`.
When it does not, the library infers the variant from the fields present
(`rm/common.rs:697`): `relationship` means `PARTY_RELATED`, `name` or
`identifiers` mean `PARTY_IDENTIFIED`, and **anything else is
`PARTY_SELF`**. An empty object has nothing else, and the original reader also accepted
an empty array as the wire struct because its fields all had defaults.

For a committer this is a misattribution, not a gap: a damaged row says the
patient made the change. Nothing in this tree writes a party without `_type`,
so only damage or a foreign writer reaches it.

**Array decoding fixed 2026-11-28** (`M5.12`). The party reader requires a
JSON object before inferring the class. The regression
`canonical_json::party_proxy_rejects_arrays` covers empty arrays and positional
fields. The HTTP test
`a_status_revision_history_over_a_damaged_row_is_500_not_a_partial_list`
also checks that an empty array in the stored committer yields HTTP 500.

**Stored attribution fixed 2026-11-28** (`db:PR12.25`). Composition version
reads, composition history, and status revision history now require a stored
committer to carry an explicit party class. An empty object in the database
returns HTTP 500 on all three routes. The HTTP regression is
`a_stored_committer_that_does_not_decode_is_500_and_quotes_nothing`.

**Still open for library input.** An empty object still denotes the anonymous subject under
`M5.12`. Refusing it would change the documented contract for producers
that omit `_type`.

## A-88 — one depth budget refused the rendering of an accepted query

**Severity:** Medium. **Requirement:** `Q12.15`, `Q12.15c`.

The limit added against stack exhaustion counted every parenthesis and every
tree level against one budget of 128. `SELECT c FROM E e OR E e …` at the
limit parsed, rendered with one parenthesis per level, and was then refused.
The CI fuzz job found it before release; 0.12.0 never carried it to crates.io.
The counter also restarted for each chain inside parentheses, so a tree could
be much higher than 128.

**Fixed 2026-12-03.** Height is computed as each node is built and refused past
128; parentheses are counted separately, per `FROM` clause and per class
predicate; recursion keeps its own counter. At the combined limits the December 3 test needed about 3 MiB in an
unoptimised build and under 512 KiB with optimisation. The test allowed
8 MiB in debug builds, concealing the cost on a 2 MiB worker thread.

**Follow-up 2026-12-29.** The parser now keeps pending containment operators
and condition groups in vectors. Each group preserves its left operands
and their heights. Pending `NOT` and containment operators still share the
depth limit with function arguments and path predicates. The stack test
now parses, renders and reparses the combined limits on a 2 MiB thread in
debug and a 1 MiB thread in release. Both passed locally. No nesting limit
was lowered.


## A-89 — the in-memory historical read follows insertion order

**Severity:** Medium. **Requirement:** `V8.6`.

With version 1 committed at 09:10 and its successor at 09:05,
`VersionedObject::version_at_time(09:15)` answers version 2 and
`SqliteStore::version_at_time` answers version 1. The library walks backwards
through insertion order; the stores take the greatest eligible instant
(`db:H5.13`). From an external audit (Codex, 2026-12-03); reproduced
2026-12-04.

**Fixed 2026-12-04**, released in 0.13.0. `V8.6` now says the greatest eligible
instant, and among equal instants the later tree position. The library takes
that; the shared candidate resolver breaks ties on the whole tree position,
where it had used the trunk number alone. Held by
`openehr_store::conformance::run_historical_agreement`, which failed on SQLite
before the change. A behaviour change in a published library.

## A-90 — display text dropped a result's qualifier and precision

**Severity:** High. **Requirement:** `D3.14b`, `D3.18e`. From an external audit (Antigravity, 2026-11-30), `AG-07, AG-18`.

`DataValue::display_value` rendered `< 0.01 ng/mL` as `0.01 ng/mL`, and `1.50 mg` as `1.5 mg`; proportions lost precision the same way.

The qualifier and the recorded digits are kept. Held by `rm::data_types::tests::display_value_preserves_magnitude_status_and_measured_precision` and `proportion_display_value_preserves_measured_precision`.

**Fixed 2026-11-30**, in 0.12.0. Register entry written 2026-12-05 (`W0.4`), from the external audit's remediation record, checked against the tree and its tests; the failure on unfixed code was not re-run.

## A-91 — redaction left clinical text outside element values

**Severity:** Medium. **Requirement:** `X11.20`–`X11.25`. From an external audit (Antigravity, 2026-11-30), `AG-09`.

Masking covered `ELEMENT.value`, leaving `feeder_audit`, `INSTRUCTION.narrative` and timing readable.

Those are stripped or masked under the rule, and the scope is stated. Held by `security::redact::tests::an_archetype_root_rule_also_withholds_instruction_narrative_timing_and_feeder_audit`. Runtime `name` values, which the audit also named, were not checked for this entry.

**Fixed 2026-11-30**, in 0.12.0. Register entry written 2026-12-05 (`W0.4`), from the external audit's remediation record, checked against the tree and its tests; the failure on unfixed code was not re-run.

## A-92 — a foreign access policy decoded as an empty one

**Severity:** High. **Requirement:** `X11.3`, `X11.3a`. From an external audit (Antigravity, 2026-11-30), `AG-17`.

A non-string `scheme` read as absent and unknown fields were dropped, so a policy this crate cannot evaluate became the empty reference policy.

Both are refused. Held by `security::access::tests::non_string_scheme_and_unknown_untagged_fields_are_refused`.

**Fixed 2026-11-30**, in 0.12.0. Register entry written 2026-12-05 (`W0.4`), from the external audit's remediation record, checked against the tree and its tests; the failure on unfixed code was not re-run.

## A-93 — stripping tags from a chain still verified

**Severity:** High. **Requirement:** `X11.13`. From an external audit (Antigravity, 2026-11-30), `AG-19`.

`Chain::verify` answered `Verified` if any entry was tagged, so a rewritten and untagged suffix passed.

`ChainStatus::MissingTag`. Held by `security::audit_chain::tests::stripping_tags_from_a_keyed_chain_never_verifies`.

**Fixed 2026-11-30**, in 0.12.0. Register entry written 2026-12-05 (`W0.4`), from the external audit's remediation record, checked against the tree and its tests; the failure on unfixed code was not re-run.

## A-94 — a nested query could overflow the stack

**Severity:** High. **Requirement:** `Q12.15`. From an external audit (Antigravity, 2026-11-30), `AG-21`.

The AQL parser recursed without bound, reachable over HTTP before authorisation.

A depth limit of 128. Held by `aql::tests::deeply_nested_or_chained_queries_fail_cleanly_instead_of_overflowing_the_stack`. `A-88` later corrected how the limit counts.

**Fixed 2026-11-30**, in 0.12.0. Register entry written 2026-12-05 (`W0.4`), from the external audit's remediation record, checked against the tree and its tests; the failure on unfixed code was not re-run.

## A-95 — corrupt base64 decoded as a shorter payload

**Severity:** Medium. **Requirement:** `D3.29`. From an external audit (Antigravity, 2026-11-30), `AG-22`.

The decoder stopped at the first `=` and accepted trailing text, bad padding and non-zero pad bits.

All are refused (RFC 4648 §3.5). Held by `rm::data_types::encapsulated::tests::base64_round_trips_including_padding_lengths`.

**Fixed 2026-11-30**, in 0.12.0. Register entry written 2026-12-05 (`W0.4`), from the external audit's remediation record, checked against the tree and its tests; the failure on unfixed code was not re-run.

## A-96 — an unnamed digest algorithm was assumed

**Severity:** Low. **Requirement:** `D3.26`. From an external audit (Antigravity, 2026-11-30), `AG-23`.

`verify_integrity` assumed SHA-256 when none was recorded, so a sound SHA-512 digest could report as tampered.

It answers `UnsupportedAlgorithm`. Held by the integrity-outcome tests in `rm::data_types::encapsulated`.

**Fixed 2026-11-30**, in 0.12.0. Register entry written 2026-12-05 (`W0.4`), from the external audit's remediation record, checked against the tree and its tests; the failure on unfixed code was not re-run.

## A-100 — a repeated member was resolved instead of refused

**Severity:** Medium. **Requirement:** `J9.16`, `db:PR12.26`. **Found** 2026-12-08,
re-checking a backlog note of 2026-09-06 which said serde already refused
duplicate keys everywhere. It was true of the derived readers it had tried.

Accepted, keeping the last: `{"value":"A","value":"B"}` for `HIER_OBJECT_ID` and
the other identifier classes, `OBJECT_ID` and `UID_BASED_ID`;
`{"read_groups":["a"],"read_groups":["everyone"]}` for access-control settings;
a repeated key in the Archetype Model's terminology and overlay maps; and a query
parameter sent twice to `POST /query/aql`.

Nothing here read the two copies differently, so no bypass inside this
repository is known. The risk is a second reader of the same bytes, a gateway or
a validator, that keeps the first.

Held by the `J9.16` tests in `base::serde_support` and
`openehr-axa`'s `a_query_parameter_named_twice_is_refused`. Not covered: a map
attribute added later with the standard `Deserialize` would keep the last again,
and nothing checks for that.

**Fixed 2026-12-08.** Versions through 0.14.0 accept these.

## A-101 — attributes of the model were dropped between reading and writing

**Severity:** High. **Requirement:** `J9.17`, `D3.22a`. **Found** 2026-12-08 by
comparing the published model's attributes with the Rust types, and confirmed by
reading and writing documents.

A `DV_PROPORTION` of "> 5%" was written back as "5%". Accuracy was lost from
`DV_PROPORTION`, `DV_DATE`, `DV_TIME`, `DV_DATE_TIME` and `DV_DURATION`, and a
feeder system's `other_details` entirely. Nothing was reported: `J9.9` lets a
reader ignore a member it does not know, and these looked like such members. The
published 0.14.0 reads this way. What was stored after such a read does not hold
these attributes, and they cannot be recovered from it; that was inferred from
the reader, not run through a store.

**Fixed 2026-12-08**, released in 0.15.0. The standing check is
`openehr-assets/tests/rm_attributes.rs`: it builds a document for each class from
`assets/rm-1.1.0-model.json` and reads and writes it. With this fix removed it
fails naming the nine attributes. It checks that each attribute is present, not
that its value is unchanged. `validate()` does not walk `feeder_audit`, so
`other_details` is carried and not validated.
