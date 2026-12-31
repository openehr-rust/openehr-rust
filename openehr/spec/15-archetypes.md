# 15. Archetypes, templates, and knowledge artefacts

Requirement prefix: `K15`.

## Why this section exists

Until 2026-08-26 the crate's scope said the opposite of this section. `S1.4`
excluded the Archetype Model outright, and gave a reason worth keeping:

> An archetype is a constraint language with its own parser and its own
> conformance rules; implementing a partial one would let "valid" mean "the
> parts I understood were satisfied".

**That reason did not stop being true when the decision reversed.** `S1.4` is
withdrawn (`C0.19`), not deleted, and this section is written to answer the
argument it made rather than to ignore it. The answer is `K15.6`, `K15.9`,
`K15.17`, and `K15.24`: everywhere a construct is not implemented, an artefact
is incomplete, or a repository is unreachable, the result is an explicit refusal
and never a pass. A partial constraint engine is still prohibited. What changed
is that the refusal now lives inside an implementation instead of standing in
for one.

**43 are implemented, and 13 of the 56 archetype requirements are not**
(`K15.32`–`K15.56` were each satisfied in the change that added them).
`K15.1`–`K15.4` — the AOM2 object model — landed as `openehr::am` on
2026-08-26; `K15.18`–`K15.23` — validating a Reference Model instance against
an archetype, as a separate verdict from Reference-Model validation, never a
partial pass — landed as `openehr::am::validate` on 2026-08-30;
`K15.24`–`K15.27` — a repository abstraction, and resolving a
`C_ARCHETYPE_ROOT` filler through one, `openehr` itself performing no I/O
(`K15.25`) — landed as `openehr::am::repository` and
`validate_with_repository` the same day; and `K15.6`–`K15.7` — the refusal
discipline — were held to and tested on 2026-09-03, once `openehr::am::cadl`
existed to be held to them (`A-62`–`A-67`). All four with tests named in the
[conformance matrix](conformance-matrix.md). Since 2026-12-30 a whole ADL 2 file is read (`K15.49`), its `rules` are carried
but not evaluated (`K15.50`), and ADL 1.4 files, template expansion and OPT 1.4
are handled in part (`K15.51`–`K15.53`), each refusing what it cannot convert.
Flattening is partial too: an archetype is merged with its
parents, and what cannot be merged is refused (`K15.43`, `K15.44`).
`validate_with_repository` does that first. An `ARCHETYPE_SLOT` is
checked against its own `is_closed` rule through the instance's
`ARCHETYPED.archetype_id`, which `crate::path::Node::archetype_details`
exposes since `A-60`, and against its `include` and `exclude` (`K15.46`). So the crate can now tell you
whether a `COMPOSITION` conforms to an archetype you built, already have,
or can retrieve through a repository you supply, and still cannot tell you
whether it conforms to a *published* archetype whose parents it cannot merge, or
that states `rules`. [`audit.md`](audit.md) **A-40** keeps the remaining
gap visible until the code closes it (`C0.9`), and `K15.30` is what stops the
documentation from moving
before the code does.

## Vocabulary

| Term | Means here |
| --- | --- |
| **AOM2** | the openEHR Archetype Object Model, release 2 — the object model an archetype parses into |
| **ADL 2** | Archetype Definition Language 2, the authored source form of an AOM2 archetype |
| **ADL 1.4** | the earlier syntax, in which most of the published clinical corpus is still written |
| **flat archetype** | a specialised archetype with its parents' constraints merged in |
| **template** | an artefact that specialises archetypes and fills their slots for a local purpose |
| **operational template (OPT)** | the fully flattened, self-contained artefact a runtime validates against |
| **CKM** | the openEHR Clinical Knowledge Manager, the repository the published corpus is governed in |

## 15.1 The object model

- **K15.1** The crate MUST implement AOM2 as Rust types — `ARCHETYPE`,
  `C_COMPLEX_OBJECT`, `C_ATTRIBUTE`, the `C_OBJECT` descendants,
  `C_PRIMITIVE_OBJECT` and its constraint kinds, `ARCHETYPE_SLOT`,
  `ARCHETYPE_TERMINOLOGY`, and the resource descriptors — with
  construction-time invariant checking, on the same terms `S1.1` sets for the
  Reference Model.
- **K15.2** The crate MUST name the AOM release it targets, in the way `S1.16`
  names RM 1.1.0, and MUST carry an artefact's declared version rather than
  enforcing it. An archetype authored against an older AM is readable, and what
  it declares is preserved so a caller can decide.

  **Corrected 2026-12-29.** The September review overlooked
  `am::AM_RELEASE`, which has named 2.3.0 since `fe01c63`. The matrix test
  checks the target and preservation of an artefact's own versions.
  [Release provenance](releases.md) records a separate gap. Some sources
  were read from an unpinned branch, so declaring the target does not
  establish conformance to every detail of that release.
- **K15.3** Every AOM2 type MUST round-trip losslessly through the
  serialisations the crate accepts (§9 governs the JSON form). `S1.13` applies
  unchanged: not interpreting a construct is not a licence to lose it.
- **K15.4** An AOM2 instance MUST be constructible in memory without a parser.
  A caller that builds constraints programmatically — a test, a generator, a
  tool — MUST NOT be forced through ADL text, and the parser MUST NOT be the
  only way to reach a valid model.
- **K15.32** **An unstated `occurrences` MUST stay unstated, and MUST be
  inferred only by AOM2's own rule.** `C_OBJECT.occurrences` is `0..1` in
  AOM2: "only set if it overrides the parent archetype in the case of
  specialised archetypes, or else the occurrences inferred from the
  underlying reference model existence and/or cardinality of the containing
  attribute" (`org.openehr.am.aom2.c_object.adoc`). Every `C_OBJECT` type
  MUST be able to carry it absent (`K15.1`); a parser MUST NOT fill it in
  (`K15.3`: a round trip must not invent what the author omitted; `K15.13`:
  specialisation conformance reads "set" as "overrides") and MUST NOT refuse
  the omission, which most published archetype nodes make. Where a value is
  needed — validation (`K15.18`), the cardinality agreement checks of
  `C_ATTRIBUTE` — it MUST come from `effective_occurrences()`: lower bound
  `0`; upper bound the owning `C_ATTRIBUTE.cardinality`'s upper bound if
  one is set, else the Reference Model multiplicity of the owning attribute.
  When no cardinality is stated, `K15.39` determines the multiplicity. A
  single-valued attribute has upper bound `1`, and a container has no
  upper bound. Added 2026-09-03
  (`A-71`), after the first external corpus run found the parser's refusal
  of an omitted `occurrences` to be two thirds of every refusal it made
  (`corpus.md`). Validation does not use that `1` against data: `K15.38`.

  For a `use_node`, a local count MUST override the target's. Without one,
  validation and flattening MUST take the target's effective count from
  **its own** attribute, even when the reference belongs to a different
  container. Resolving the count MUST leave the source tree unchanged
  ([AOM2 §4.5.9](https://specifications.openehr.org/releases/AM/Release-2.3.0/AOM2.html#_c_complex_object_proxy_class),
  `use_target_occurrences`). Clarified 2026-12-29.
- **K15.38** **What an attribute constraint leaves unstated MUST be left to the
  Reference Model.** AOM2 sets `existence` "only if it overrides the underlying
  reference model or parent archetype" (`org.openehr.am.aom2.c_attribute.adoc`).

  - `CAttribute` MUST carry an unstated `existence` as absent, and a parser MUST
    NOT fill it in (`K15.3`).
  - Validation (`K15.18`) MUST NOT report an attribute as missing because an
    archetype mentions it, nor limit a container to one member because no
    `cardinality` was written. Whether the record keeps the Reference Model's own
    rule is the other verdict (`K15.19`).
  - A stated `existence` MUST be checked at both bounds: `{0}` prohibits.
  - `occurrences` counts objects "in the data, under the owning attribute", so a
    required child MUST be reported whether or not the attribute is present,
    unless the attribute's own absence was.
  - An attribute with no child constraints MUST allow any value (`any_allowed`).

  Limits, and so declared: the types here do not keep an empty container apart
  from an absent one. A stated `cardinality` is checked against an empty one only
  for `CLUSTER.items`, which the Reference Model requires. Added 2026-12-24
  (`A-173`–`A-176`).
- **K15.39** **Whether an attribute is a container MUST NOT depend on a
  `cardinality` being written.** AOM2 keeps `C_ATTRIBUTE.is_multiple` apart from
  the optional `cardinality`.

  - A parser MUST take it from the Reference Model where the archetype does not
    say, for every class and attribute of openEHR's own model, inherited ones
    included. The `cardinality` MUST stay absent (`K15.3`).
  - A child of such a container MAY repeat, and its unstated `occurrences` has
    no upper bound (`K15.32`).
  - Elsewhere an attribute holds one value unless it states a `cardinality`, and
    a child whose upper bound is above 1 is refused (`VACSO`).

  Limits, and so declared: a class of another model is not known. Nor is the
  class at the end of a longer differential path, which flattening finds
  (`K15.11`). There `content`, `data` and `reason` are read as single-valued:
  each is a container in one class and not in another. Added 2026-12-24.
- **K15.40** **An ordering marker MUST be carried on the node it is written
  before** (`C_OBJECT.sibling_order`). `before [id3]` and `after [id3]` place the
  nodes a specialised archetype adds or redefines among those of its parent.

  - A marker holds for each node that follows, up to the next marker. Only the
    first MUST carry it, as written (`K15.3`).
  - `Archetype` MUST refuse one that cannot be right whatever the parent holds
    (`VSSM`): in an archetype that is not specialised; naming a code deeper than
    the archetype; or naming a code of the archetype's own depth that is not a
    redefined node beside the marker.
  - It places nodes in the flattened archetype. AOM2 gives it no meaning for a
    record, so validation MUST NOT read it.

  Limits, and so declared: whether the parent has the node is not known without
  the parent, so `VSSM` is checked in part here and in full when the two are
  merged, which is also when the order is applied (`K15.43`). Nor is a marker
  refused for being under an attribute that is not an ordered container. Added
  2026-12-24.
- **K15.41** **A node of a record MUST be checked against the constraint that is
  meant for it.**

  - A node with the code of a constraint is checked against that one. Siblings in
    an OPT 1.4 may share a code, told apart by their names. Each MUST then be
    tried as for a data value below, and each keeps its own count (`A-194`, added
    2026-12-31).
  - The root of an archetype carries that archetype's identifier in place of a
    code ([Architecture Overview](https://specifications.openehr.org/releases/BASE/latest/architecture_overview.html),
    *Archetype-enabling of Reference Model Data*). It MUST be matched to a filled
    slot that names the archetype, at any version with the same major number; or
    else, where a repository has its parents, to one that names the nearest of them
    (amended 2026-12-24); or else to an open slot for its class. It MUST be checked
    against its own archetype, which asks for all that its parents do.
    A node whose `archetype_node_id` is an archetype's identifier is such a root,
    with `archetype_details` or without (`A-195`, added 2026-12-31). That it
    ought to have them is the Reference Model's rule, and another verdict (`K15.19`).
  - A `use_node` in a flat archetype MUST apply the target object's class,
    attributes, and tuples at the reference's own path. Resolve its absolute
    path in the current archetype, including when that archetype is a slot
    filler. Each step MUST identify one child. A step without a code is
    sufficient only where the attribute has exactly one child.
    The target MUST be a complex object of the reference's class or a
    subclass (`VUNT`, `VUNP`). A proxy cannot target another proxy.
    Where the target cannot be resolved, report the affected content and
    any deferred count as unchecked (`K15.20`). Added 2026-12-29.
  - A data value carries neither. It MUST be checked against the alternatives for
    the class nearest its own: one for `DV_CODED_TEXT` holds a coded text, though
    another allows any `DV_TEXT` (`A-181`). Where several are for that class each
    MUST be tried, and one it satisfies is enough. It is a violation only when it
    breaks them all.
  - A node's count MUST include the nodes beside it that redefine it: one limit
    covers `id2` and its `id2.1`. A member that fits several alternatives
    counts only once towards their shared limit. If it can only be one of
    those alternatives, its contribution to that count is certain.
  - A constraint on a class MUST accept a class that inherits from it, for every
    class of openEHR's own model. The root is no exception.
  - Where the record does not settle which constraint a node is meant for, and
    the verdict depends on it, the node MUST be reported unchecked (`K15.20`).

  Limits, and so declared: an archetype in a slot filled with another one may
  specialise it. Without a repository, or where one does not have its parents, that
  is not known, and is reported unchecked. Whether the
  record's root names the archetype it is checked against is left to the caller.
  Added 2026-12-24 (`A-177`, `A-179`, `A-180`).
- **K15.56** The parameter of a generic type MUST be checked against what the record
  holds: the bounds of `DV_INTERVAL<DV_COUNT>`, the range of a `REFERENCE_RANGE`,
  and the data of an `EVENT`, or of each event of a `HISTORY`. A node holding
  another class breaks `Rm_type_name_matches`, and is not matched to that
  alternative (`K15.41`). A record does not state the parameter, so an interval
  with no bounds passes. Any other generic type MUST be reported unchecked
  (`K15.20`). Added 2026-12-31.
- **K15.42** **A specialised archetype MUST NOT pass a record by itself.** It
  states only what it changes, so what its parent asks is unknown until the two
  are merged (`K15.11`).

  - Validation MUST report its root unchecked, and any node the parent may define:
    one with a code less deep than the archetype, the root of another archetype,
    or a value none of its own alternatives accept.
  - What the archetype states itself MUST still be checked.
  - A caller with a flattened form MUST be able to say so (`Archetype::as_flat`),
    and is then answered as for any other archetype. The crate cannot check that
    claim. Added 2026-12-24 (`A-178`).

## 15.2 Parsing

- **K15.5** The crate MUST parse **ADL 2** into the AOM2 model: header,
  specialisation, language, description, definition, rules, terminology, and
  annotations.

  Still not implemented, in this sense. Since 2026-12-24 the four sections an
  `Archetype` is built from each have a reader (`K15.35`), so an ADL 2 file
  can become one. Since 2026-12-30 `am::parse_adl2` reads a file
  as a whole (`K15.49`), with the `rules` forms `K15.50` lists. A `template`
  file, and any other form of rule, is refused.

  What the first two readers do, as recorded when each was added:
  `am::adl2::parse_header` reads an ADL 2 archetype's `archetype` and
  `specialize` lines only (either spelling, `specialise` too, since
  `A-153`) — an identifier and an optional parent, nothing
  that reaches `language`, `definition`, `terminology`, or any other
  section — and does not build an `Archetype`. `am::cadl::parse_definition`
  reads `definition`'s own grammar rule, `c_complex_object`
  (`openEHR/adl-antlr`, `cadl2.g4`) — the constraint tree itself, refusing
  what it does not implement by name (`K15.6`, `K15.7`). As of 2026-09-04
  (`A-62`–`A-67`, `A-72`–`A-77`) that is every node kind
  (an ordering marker since `K15.40`; a generic `rm_type_id`,
  `DV_INTERVAL<DV_COUNT>`, since `A-150`), and every
  primitive form but the `+/-` interval spelling
  (an unwrapped *temporal* interval is read since `A-149`), `default_value`, and more than
  one disjoint numeric or temporal range (see the module's own
  documentation for the exact boundary and why each one is drawn where it
  is). A temporal `*_CONSTRAINT_PATTERN` (`yyyy-mm-??`, `??:??:??`) is now
  read for all four kinds, wrapped or unwrapped (`A-75`), and validation applies
  it (`K15.55`; a duration pattern narrowed by `/` and a range or value,
  `PWD/|PT0S..P50W|`, keeps both, and a temporal interval takes the relop
  form `|>=PT0S|`, `A-148`); a wrapped `rm_type_id` is matched against a primitive kind
  name exactly, not case-insensitively, so a genuine RM class spelled like
  one — `DATE`, ISO 13606's own type — is read as the `C_COMPLEX_OBJECT`
  it is (`A-76`); and a negative unwrapped number (`{-3}`, a
  `C_ATTRIBUTE_TUPLE` item) is read, its sign no longer undispatched
  (`A-77`). It reads
  `definition` alone.
- **K15.6** **A construct the parser does not implement MUST be a refusal that
  names it** (`S1.12`), attributed to its position in the source. It MUST NOT be
  skipped, defaulted, or carried as an opaque blob that later reads as "no
  constraint". This requirement is the whole reason the exclusion in `S1.4`
  could be withdrawn; a parser that recovers by ignoring what it did not
  understand produces exactly the silent pass `S1.4` predicted.

  **Declared departure** *(added 2026-12-23, `A-169`)*: a real number with a
  leading zero, `007.5`, MUST be refused by name, though ADL's grammar allows
  it. `Real` holds the text of a JSON number, which cannot have one. Dropping
  the zeros would keep the value and change the digits the author wrote, which
  `D3.18d` promises to preserve. An integer is held as a number, not as text,
  so `007` is read as 7.
- **K15.7** The parser MUST NOT resynchronise by skipping to the next section
  after an error. Partial parses are not returned.
- **K15.54** `parse_definition` MUST read `matches {*}` as no constraint, on an
  object and on an attribute. ADL 2 deprecates the form and recommends that
  "parsers silently accept" it (*"Any" Constraints*). `matches`, `is_in` and `∈`
  MUST be read as one keyword. A primitive with no constraint, `String[id3]`, MUST
  be one of its own kind that allows any value. A `Terminology_code` with none is
  reported unchecked. Added 2026-12-31 (`A-199`).
- **K15.55** Validation MUST apply a temporal constraint pattern, beside any range,
  as ADL 2 *Constraints on Dates, Times and Durations* defines it. In a date or
  time, a letter requires the part, `??` allows it and `XX` forbids it; a final `Z`
  requires the value to end in `Z`. In a duration the letters are the units the
  value may be written with, so `P0Y` breaks `PWD`, and its sign is not
  constrained. A pattern ADL 2 does not allow, such as `yyyy-??-dd`, MUST be
  reported unchecked (`K15.20`). Added 2026-12-31.
- **K15.33** A comma in a temporal primitive constraint MUST be assigned to
  exactly one grammar role: a comma between values is the cADL list delimiter,
  while a comma between whole and fractional seconds is the ISO 8601 decimal
  sign (`D3.10b`). `parse_definition` MUST accept both roles for `C_TIME`,
  `C_DATE_TIME`, and `C_DURATION`, MUST accept comma-separated `C_DATE` values,
  and MUST NOT require whitespace where the following value's syntax
  distinguishes the two roles. The lexer MUST leave a list delimiter for the
  primitive-list parser rather than swallowing it into the preceding temporal
  literal (`A-85`).
- **K15.34** `parse_definition` MUST bound how deeply objects nest, and refuse a
  deeper source with an error rather than recurse into it. The bound is 64
  object blocks below the root. A stack overflow cannot be caught and ends the
  process (`db:T11.9`), and archetype text can come from outside it. `S1.15`
  is about deserialization and does not cover this parser (`A-98`). The same
  bound, 64 blocks, applies to the ODIN of `K15.35`.

  What a definition costs once read MUST be bounded too (`A-200`, added
  2026-12-31). References that each stand for two others double at every step, so
  a short text can ask for more than memory holds.

  - Flattening and template expansion MUST refuse to write references out into
    more than 100,000 objects, or more than 64 deep. The largest of the 75 real
    templates of corpus run 23 has fewer than 1,200.
  - Validation MUST NOT check more than 200,000 objects inside a choice between
    alternatives that is itself inside another. What is left is reported
    unchecked (`K15.20`), at the same place each time (`K15.23`).
- **K15.35** `am::parse_language` and `am::parse_terminology` MUST each read one
  ADL 2 section, given as the text after its keyword, into the class AOM2 gives
  it. What they read MUST be whole: anything the ODIN of the section says that
  the class cannot hold is a refusal by name at its offset (`K15.6`), including
  ODIN's numbers, dates, intervals, typed objects and paths, an attribute the
  class does not have, and a `terminology_extracts` block. A key or attribute
  given twice MUST be refused (`VOKU`), not resolved to the last one. String
  escapes MUST be decoded, and one ODIN does not define refused. The rules
  AOM2 states on the terminology MUST be reported at the entry that broke them:
  `VOLT`, `VTLC`, `VTVSID`, `VTVSMD`, `VTVSUQ`, and for the language section
  `VDEOL`.

  Not checked, and so declared: `VTSD`, `VTTBK` and `VTCBK` (whether a
  binding's key and target exist), and `VOTM`, which needs both sections: a
  caller compares `ArchetypeTerminology::languages` with
  `ResourceLanguages::translations`. ADL 1.4's `ontology` section is a
  different structure and is refused, not converted (`K15.9`). Added 2026-12-24.
- **K15.36** `Archetype` MUST require a term definition where AOM2 does and
  nowhere else, and MUST say what it could not decide.

  - The **root** has a concept code, `id1` or `at0000` with one `.1` for each
    level of specialisation, and it is defined (`VARCN`). The archetype's depth
    is that code's, not a count of hyphens in its name.
  - A **node** needs a definition if it is under a container attribute
    (`VATID`). `K15.39` says which attributes are containers, and its limits
    apply.
  - An **`at`-code or `ac`-code a term constraint names** needs a definition
    (`VATDF`, `VACDF`), those in a tuple's rows included. An `ac`-code need not
    have a value set: its members can be in an external terminology or a parent.
  - A node or `at`-code **less specialised than the archetype** was introduced
    by an ancestor, whose terminology is not in hand. It is not decided.

  `Archetype::undefined_codes` MUST list every code that was let through
  undefined, and `am::validate` MUST report a constraint naming an `ac`-code
  with no value set here as unchecked, neither passed nor violated (`K15.20`).
  Added 2026-12-24 (`A-170`, `A-171`).
- **K15.37** `am::parse_description` MUST read one ADL 2 `description` section
  into `RESOURCE_DESCRIPTION`, on the terms `K15.35` sets: whole, or refused by
  name at its offset. It MUST refuse:

  - a missing or empty `original_author` or `lifecycle_state`
    (`Original_author_valid`, `Lifecycle_state_valid`);
  - an item with no `language` or no `purpose`, or listed under a language that
    is not its own;
  - a `copyright` inside an item. ADL 1.4 has one there; AOM2 moves it, by a rule
    that compares every language's, which is a converter's work (`K15.8`). The
    refusal MUST say where ADL 2 puts it.

  Types follow the BASE classes, not ADL 2's own example, which breaks them
  ([ambiguities](ambiguities.md)). `resource_package_uri` alone MAY be written as
  a string or a URI: openEHR does both and the text is the same.

  A description is metadata. A caller that builds an `Archetype` MAY keep it when
  the description is refused, and MUST then report the refusal.

  Not checked, and so declared: `Description_valid` (whether each language is the
  original or a translation), which needs the `language` section; and whether a
  `lifecycle_state` is one of the names the specification calls typical. Added
  2026-12-24.
- **K15.47** `am::parse_annotations` MUST read one ADL 2 `annotations` section
  into `RESOURCE_ANNOTATIONS` on the terms of `K15.35`. When the section
  is present it MUST contain exactly one `documentation` group, with string
  values keyed successively by language, path and tag. Empty maps survive.
  Unknown groups (including `items`), repeated keys and values of the wrong
  shape MUST be refused at their byte offsets.

  [ADL 2 §7.14](https://specifications.openehr.org/releases/AM/Release-2.3.0/ADL2.html#_annotations_section)
  permits both archetype paths and Reference Model paths. The reader keeps
  the keys as written after ODIN decoding. It checks neither whether a path
  resolves nor whether the language is declared. The group and its
  multiplicity follow [BASE, RESOURCE_ANNOTATIONS](https://specifications.openehr.org/releases/BASE/development/resource.html#_resource_annotations_class).
  A caller MAY retain an archetype when this metadata is refused and MUST
  then report the refusal. Added 2026-12-29.
- **K15.48** `am::parse_component_terminologies` MUST read one ADL 2
  `component_terminologies` section into a map of `ARCHETYPE_TERMINOLOGY`
  values keyed by archetype identifier, on the terms of `K15.35`. When the
  section is present it MUST contain `component_terminologies = <...>` with
  unique, non-empty archetype identifier keys, and each entry MUST be checked
  by the same rules as `parse_terminology`. `terminology_extracts`, unknown
  top-level attributes, repeated keys, empty keys, and malformed entries MUST
  be refused at their byte offsets (`K15.6`, `K15.7`). Added 2026-12-30.
- **K15.49** `am::parse_adl2` MUST read a whole ADL 2 archetype document into
  an `Adl2Document` holding the built `Archetype`, its `language` section, and
  any optional `description`, `annotations`, and `component_terminologies`
  sections (`K15.35`, `K15.37`, `K15.47`, `K15.48`). Section keywords MUST be
  recognised only at column zero. A `rules` section MUST be read as `K15.50`
  says. Repeated sections, missing required
  sections (`language`, `definition`, `terminology`), and any other section or
  archetype error MUST be refused with no partial result (`K15.7`). A
  `description` or `annotations` that is refused constrains no record: the
  archetype MUST be kept without it, and the refusal MUST be reported at its
  offset in `refused_metadata` (`K15.37`, `K15.47`). Added 2026-12-30, amended
  2026-12-31.
- **K15.50** `am::parse_rules` MUST parse the core ADL 2 `rules` statement and
  expression grammar (`base_expressions.g4`): tagged and untagged assertions,
  variable assignments (`$x := ...`), typed variable declarations
  (`$x: Type [:= ...]`), logical operators (`implies`, `or`, `xor`, `and`,
  `not`), comparisons (`=`, `/=`, `!=`, `<`, `<=`, `>`, `>=`), arithmetic
  (`+`, `-`, `*`, `/`, `%`, `^`), `exists`, quantifiers (`for_all`,
  `there_exists`), paths, variables, constants, literals, and function calls,
  with nesting bounded to 64 (`K15.34`). The bound is on the tree: each operator of
  a chain such as `1 + 1 + 1` is a level, a call is two, and the parameters of a
  type are bounded too (`A-201`). Parsed rules MUST round-trip
  losslessly in `Archetype` JSON (`K15.3`). Unimplemented constructs such as
  `matches` constraint expressions MUST be refused by name at their byte offset
  (`K15.6`, `K15.7`). While rule evaluation (`K15.10`) is unimplemented,
  `am::validate` MUST report any archetype carrying non-empty rules as
  *unchecked* (`K15.20`). Added 2026-12-30.
- **K15.52** `am::convert_adl14` MUST read a whole ADL 1.4 archetype (header,
  `concept`, `language`, optional `description`, `definition` and `ontology`) into
  a `ConvertedAdl14`: the AOM2 `Archetype`, its `ResourceLanguages`, its optional
  `ResourceDescription`, and a `ConversionProvenance` with
  `source_syntax: "ADL 1.4"`, the lowercase SHA-256 `source_digest` of the exact
  input, and each change made, in order (`K15.8`). The root code of the definition
  MUST be the `concept`. Added 2026-12-30, and rewritten 2026-12-31 for files as
  they are published (`A-198`).

  The definition is cADL 1.4, which a cADL 2 reader misreads. Its text says, and
  the conversion MUST keep:

  | ADL 1.4 | AOM2 |
  | --- | --- |
  | an object under a container with no `occurrences` | `occurrences` of `1..1`, which is ADL 1.4's default. AOM2 infers a lower bound of 0 |
  | an object with no code | the same. ADL 2 requires a code |
  | `matches {*}` | no constraint |
  | `[local::at1, at2]`, `C_DV_QUANTITY <…>`, `1\|[local::at1], …` | as `C_CODE_PHRASE`, `C_DV_QUANTITY` and `C_DV_ORDINAL` in `K15.53` |
  | `occurrences` under a single-valued attribute, slots, `{"a", ...}` | as in `K15.53` |
  | a specialised archetype | flat (`Archetype::is_flat`): ADL 1.4 writes it whole |
  | the `items` wrappers, `constraint_definitions` and `constraint_bindings` of the `ontology` | ADL 2's `term_definitions` and `term_bindings`, under the same codes |
  | `copyright` in a description item | the description's, for the original language. Another language's goes to the item's `other_details`, unless it is the same |
  | `other_contributors` in the `other_details` of a translation | the translation's `other_contributors`, one for each line |
  | a description item with no `purpose` | an empty one |

  The rules for `copyright` and `other_contributors` are AOM2's own (*Changes from
  Previous Versions*). It also recommends that `conversion_details` hold the
  `source_model`, the `tool` and the `time`. The conversion MUST state the first
  two. It reads no clock, so the `time` is the caller's to keep.

  **A declared departure.** ADL 1.4 also says that an `existence` that is not
  stated is `1..1`. The conversion MUST leave it unstated, which is what the
  Reference Model says of the attribute. openEHR's own artefacts do not read it as
  the text does: the library's ADL 2 editions of these archetypes leave it out, and
  each of the 1,789 uses of `ELEMENT.value` in the OPT 1.4 templates of corpus run
  23 has an `existence` of `0..1`. An `ELEMENT` with a `null_flavour` and no value would
  otherwise be refused.

  An `invariant` or `revision_history` section, any other domain type, an
  assertion of a slot in another form, and a slot with no code MUST be refused by
  name, at the byte offset (`K15.9`).

- **K15.8** The crate MUST parse **ADL 1.4** archetypes and convert them to
  AOM2, because the published corpus is largely still written in it and a
  library that cannot read the corpus cannot validate against it. A converted
  archetype MUST record its provenance — source syntax, source text digest, and
  the conversion the crate performed — so that a 1.4-derived constraint is
  distinguishable from an authored ADL 2 one at every later step.

  Implemented in part, as `am::convert_adl14` (`K15.52`), since 2026-12-30: 563 of
  the 593 published files of corpus run 25 are converted.
  What follows was written before it. `am::adl14::parse_header` reads an ADL 1.4 archetype's `archetype` and
  `concept` lines only — an identifier and a term code, nothing that reaches
  `definition`, `terminology`, or any other section — and does not build an
  `Archetype`, which needs both. It is useful for identifying and cataloguing
  `.adl` source, and it is not a step toward this requirement: satisfying
  `K15.8` needs the full cADL and ODIN grammars this function does not parse,
  which `spec/audit.md` **A-40**'s residual already scopes at several weeks
  of work. Recorded here so the addition cannot later be misread as partial
  progress on `K15.8` itself.
- **K15.9** Where a 1.4 construct has no faithful AOM2 equivalent, conversion
  MUST fail naming the construct. An approximate conversion is prohibited: it
  produces an archetype that no author wrote and no reviewer approved.
- **K15.10** The crate MUST parse the assertion language used in `rules` and in
  slot fillers, and MUST define the subset it evaluates. An artefact whose
  assertions fall outside that subset MUST be refused **for validation
  purposes** (`K15.17`) rather than validated with those assertions ignored.
  Carrying them losslessly is still required (`K15.3`). For slots the subset is
  `K15.46`'s. For `rules` it is empty: they are read (`K15.50`), and an archetype
  that has any is reported unchecked.
- **K15.45** **A regular expression MUST be matched as ADL 2 §4.5 defines it, or
  reported as not read.** The forms are `.`, sets, groups, `|`, `*`, `+`, `?`,
  `{m,n}`, `\d`, `\D`, `\s` and `\S`.

  - It covers the whole of the text, and case matters.
  - A `C_STRING` value MUST be one that a literal or an expression in the list
    allows. Equality with the spelling of an expression does not by itself
    match it. This also applies to assumed values.
  - An expression with any other form of Perl's (an anchor, `\w`, a lazy count),
    or one too large, MUST leave the value unchecked with the reason, unless
    another item allows it.
  - Matching MUST NOT take time exponential in the text or the expression. Both can
    come from outside.

  Limits, and so declared: `\d` is `0` to `9` only, `.` includes a line break, and
  whether one expression is narrower than another is not worked out. Added
  2026-12-24.
- **K15.46** **An archetype that fills a slot MUST be one the slot lets in** (ADL 2
  §4.3, *Formal Semantics*).

  - `include` or `exclude` alone is a recommendation, and forbids nothing.
  - As a pair one of them MUST be `/.*/`. Then only what the other includes may
    fill the slot, or nothing that it excludes.
  - The identifier is matched with the version the record states, and with its major
    number alone, so `\.v1` takes `v1.0.3`.
  - Any other pair, an assertion on something else than `archetype_id/value`, or an
    expression not read, MUST be reported unchecked.
  - With a repository, the content MUST also be checked against the archetype that
    fills the slot.
  - Merging refuses a filler the parent's slot does not let in (`VARXS`).

  Limits, and so declared: without a repository the content is not checked, and the
  verdict is about this archetype alone. A specialised archetype that changes a
  slot's assertions is not merged (`K15.43`). Added 2026-12-24.

## 15.3 Specialisation and flattening

- **K15.11** The crate MUST implement AOM2 flattening: a specialised archetype
  combined with its ancestors into a flat archetype whose constraints are the
  ones a runtime applies.
- **K15.12** Flattening MUST refuse when an ancestor is unavailable. A flat
  archetype built from an incomplete lineage is a constraint set nobody
  authored, and it is indistinguishable from a complete one once built.
- **K15.13** The crate MUST check **specialisation conformance**: a specialised
  archetype narrows its parent and never widens it. A specialisation that widens
  MUST be reported as a defect in the artefact, not silently flattened.
- **K15.43** **Merging an archetype with its parent MUST give the whole result or
  none.** `am::flatten` takes the two, and the parent MUST be flat already, so a
  lineage is merged from the top down (`K15.12`).

  - What the child does not state is inherited. A node that redefines one of
    the parent's replaces it if the parent's occurs at most once, or if it is the
    only one to redefine it and itself occurs at most once. Otherwise it stands
    beside it. A node it excludes stays, with nothing below it.
  - Nodes are placed by their ordering markers (`K15.40`), and otherwise beside
    the node they redefine, or last.
  - When several optional alternatives replace one optional container member
    (`0..1`), at most one member of the record MAY match them in total
    ([AOM2, VSONCO](https://specifications.openehr.org/releases/AM/Release-2.3.0/AOM2.html#_c_object_class)).
    The flat attribute MUST retain the replaced code in
    `exclusive_redefinitions`, a library extension omitted when empty.
    Subsequent merges and JSON round trips MUST preserve it. Validation
    MUST count each alternative and its further redefinitions towards this
    limit, independently of unrelated siblings. It reports `Occurrences`
    at the replaced path, or an unchecked result when the count is uncertain.
    Added 2026-12-29.
  - A merged reference MUST resolve to one compatible complex object in
    the result (`K15.41`). Refuse a reference to another reference
    (`VUNP`) or a target of an incompatible class (`VUNT`). When replacing
    a reference with an inline object, check conformance to the target's
    class as well as the reference's class (`VSUNT`). Preserve any count
    inferred from the target's stated cardinality (`K15.32`).
  - An inherited reference follows the target's specialisation
    ([ADL 2 §9.5.6](https://specifications.openehr.org/releases/AM/Release-2.3.0/ADL2.html#_internal_reference_proxy_object_redefinition)).
    At each coded step, keep the original code if present. If it has
    disappeared, the merger MUST follow a unique redefinition in that
    attribute and write the resulting path to the flat form. The path in
    the parent MUST remain unchanged. An ambiguous step is unsupported.
    This applies only to paths that identified a target in the parent.
  - Excluding a target also excludes a reference that uses its count.
    Where the reference states its own positive upper bound or permits
    unbounded repetition, the merger MUST preserve the original object's
    content constraints at the reference, including its class and tuples,
    and resolve any nested references inside it against the flat tree
    (expanding nested locally counted references to excluded targets as
    well). Write the object inline with the reference's code and local
    count. Refuse a cyclic reference, an unresolvable nested target, or
    any other case that cannot be preserved (`K15.13`). Added 2026-12-29.
  - The result MUST hold every rule an unspecialised archetype does, over all of
    its codes, and its terminology MUST define them in each language that both
    archetypes have.
  - A child that widens its parent, or changes what the parent does not have, MUST
    be refused, with the AOM2 rule and the path (`K15.13`).
  - A case this crate cannot decide or cannot state MUST be refused by its reason,
    apart from a defect.

  Limits, and so declared. These are refused as not supported, though each may be
  valid: a slot whose `include` or `exclude` assertions change; a change inside an archetype used by name; two constraints whose
  order is not known, such as two different regular expressions; nodes that
  replace one the parent counts, where neither the individual limits nor
  the optional alternatives rule can express the shared count; a
  `use_node` with several possible replacement targets; a locally counted
  reference whose excluded target was already excluded in the parent or
  forms a reference cycle; a node with no code; and a parent with
  Reference Model overlays. A path in the child that adds an attribute the parent does not state is
  accepted, though one of openEHR's own examples calls that a fault
  ([ambiguities](ambiguities.md)). No repository is read: the caller finds the
  parent, or uses `K15.44`. Added 2026-12-24.

  ADL 2 §9.5.6 excludes explicit retargeting to a different object from
  the language. The merger continues to refuse this edit as unsupported.
  `VSUNT` permits a proxy to redefine a proxy, so this MUST NOT be
  reported as a change of meta-type (`VSONT`).
- **K15.44** **An archetype MUST be merged with its whole lineage or not at all.**
  `am::flatten_with_repository` takes each parent from the repository, up to one
  that is flat, and merges them from the top down (`K15.12`).

  - Each parent MUST be the one named, by `K15.26`'s rule, and one level less
    deep than its child, so a lineage that names itself is refused and does not
    loop.
  - A parent whose provenance is not established is refused unless the caller opts
    in, and the result names each one used so (`K15.26`).
  - The error MUST name the archetype at fault, which may be a parent.
  - `validate_with_repository` MUST check a record against the merged archetype,
    for the one it is given and for each filler. Where that fails, the report says
    why, and `K15.42` applies: the root is unchecked, and never a pass.

  Limits, and so declared: the merge is done again for each call and each filler
  in the record. Added 2026-12-24.

## 15.4 Templates and operational templates

- **K15.14** The crate MUST expand a template: resolve each `ARCHETYPE_SLOT`
  against the artefact that fills it, apply the template's own overlays, and
  produce a flat, self-contained result.
- **K15.15** The crate MUST produce and consume an **operational template**
  (OPT2) — the flattened artefact with its terminology included — and OPT2 is
  the crate's normative internal form for validation input.
- **K15.16** The crate MUST ingest the legacy **OPT 1.4** operational template,
  converting to the internal form under `K15.8`'s provenance rule and `K15.9`'s
  refusal rule. Deployed openEHR systems emit it today; a validator that cannot
  read what the tooling produces validates nothing in practice.
- **K15.17** **A template MUST NOT weaken what it constrains.** Expansion MUST
  check that every overlay narrows the archetype it applies to, and MUST refuse
  a template that widens one. The narrowing direction is the property that makes
  an operational template safe to validate against at all.

- **K15.51** `am::expand_template` MUST expand a template `Archetype` against
  an `ArchetypeRepository` into a self-contained `OperationalTemplate` (OPT2,
  `K15.14`, `K15.15`, `K15.17`). Expansion MUST flatten the template with its
  full lineage (refusing any widening overlay, `K15.17`), expand internal
  `use_node` proxies inline, each with the count the reference had (`K15.32`),
  strip `sibling_order` markers, and recursively resolve every
  `C_ARCHETYPE_ROOT` filler through the repository, embedding its constraint
  tree and gathering its flattened `ArchetypeTerminology` into
  `component_terminologies`. An expanded filler MUST have its archetype's class.

  A prohibited attribute (`existence matches {0}`), a prohibited object
  (`occurrences matches {0}`) and a closed `ARCHETYPE_SLOT` MUST be kept, with
  nothing beneath the first two. This departs from OPT2 §3.3, which removes them:
  what no constraint mentions is allowed (`K15.38`), so removing a prohibition
  lifts it (`K15.17`, `A-190`). A record MUST get the same verdict from a template
  as from its archetype with the same repository.

  Cycles, RM type mismatches, unverified provenance
  without caller opt-in (`K15.26`), and fillers carrying rules, root
  `attribute_tuples`, or inline attribute overlays MUST be refused with
  `TemplateError`. `OperationalTemplate` MUST round-trip through JSON
  (`K15.15`), and `am::validate_against_opt` MUST validate records offline
  against embedded fillers and their `component_terminologies` (`K15.23`),
  reporting any filler whose terminology is absent as *unchecked* (`K15.20`).
  Added 2026-12-30.

- **K15.53** `am::parse_opt14_xml` MUST parse an OPT 1.4 XML `<template>`
  document into an `IngestedOpt14` holding the `template_id`, the converted
  `OperationalTemplate`, and `ConversionProvenance` (`source_syntax:
  "OPT 1.4 XML"`, lowercase SHA-256 hex `source_digest` of the exact input
  text, and what the conversion changed or left out, `K15.8`, `K15.16`). The
  shape it reads is openEHR's ITS-XML: `Template.xsd`, `OpenehrProfile.xsd` and
  `Archetype.xsd`. Added 2026-12-30, rewritten 2026-12-31 (`A-193`).

  **Everything a template states MUST be converted exactly, carried and reported
  unchecked, or refused by name at its byte offset (`K15.9`).** An element the
  reader does not know MUST be refused, since it may be a constraint. What
  constrains no record (the description, annotations, view, template defaults)
  is left out, and the provenance MUST say so.

  | OPT 1.4 | Becomes |
  | --- | --- |
  | `C_COMPLEX_OBJECT`, `C_PRIMITIVE_OBJECT` and the eight primitives | the same in AOM2 |
  | `C_ARCHETYPE_ROOT` | the same, its terms and bindings in `component_terminologies`. An archetype embedded twice has one terminology: the first words for a code are kept and the provenance names the code |
  | `C_CODE_PHRASE` | a `CODE_PHRASE` whose terminology and codes are both constrained. A terminology named without a version is any version of it |
  | `C_DV_QUANTITY`, `C_DV_ORDINAL`, `C_DV_SCALE` | one alternative for each list entry, so that a range is held to its own unit and a value to its own symbol |
  | `C_CODE_REFERENCE`, `CONSTRAINT_REF`, a `C_DV_QUANTITY` that names only a property | carried, and unchecked: another artefact says what they allow (`K15.22`) |
  | `ARCHETYPE_SLOT` | the same, for assertions of the form `archetype_id/value matches {/…/}` |
  | anything else | refused |

  Three things ADL 1.4 says mean otherwise in AOM2, and a copy would change the
  verdict:

  - `occurrences` under a single-valued attribute has no meaning of its own: "this
    is already defined by the attribute `existence`" (ADL 1.4, *Occurrences*). It
    MUST be left out, but for `0..0`, which prohibits.
  - Every assertion of a slot "must be met" (ADL 1.4, *Archetype Slots*). ADL 2
    binds a pair only (`K15.46`), so an `include` alone MUST gain an `exclude` of
    everything, and an `exclude` alone an `include` of everything.
  - An open list of strings (`list_open`) forbids nothing.

  The XML reader MUST cap element nesting at 64, decode the entities XML defines
  and character references, and refuse a document type declaration and malformed
  XML.

## 15.5 Validating data against an archetype

- **K15.18** The crate MUST validate a Reference Model instance against an
  operational template: node identity and archetype path, occurrences,
  cardinality, existence, primitive value constraints, internal terminology
  codes, and slot fills.
- **K15.19** **Reference-Model validation and archetype validation MUST be
  reported as separate verdicts.** "This is not a valid `COMPOSITION`" and "this
  is a valid `COMPOSITION` that does not conform to this template" are different
  facts about a document, and a caller repairs them differently. `L10.2` is
  amended to say so.
- **K15.20** **No partial pass.** If any constraint in the template uses a
  construct the crate does not implement, or names an artefact that could not be
  resolved, the affected node MUST be reported as *unchecked*, and the overall
  verdict MUST NOT be *conformant*. An unchecked node is not a passing node.
  Likewise an attribute that the node's class does not have, such as
  `EVENT.offset`, a function: a record holds none, which says nothing about what
  the archetype asks of it (`A-196`, added 2026-12-31).
- **K15.21** A violation MUST name the archetype path, the archetype or template
  id, and the constraint that failed, and MUST NOT include node content
  (`X11.7`), on the same terms `L10.4` and `L10.5` set for Reference-Model
  violations.
- **K15.22** External terminology bindings remain unresolved: `S1.10` still
  governs, so a binding to SNOMED CT or LOINC MUST be reported as **unchecked**,
  never as satisfied. Internal `at`- and `ac`-codes are checked against the
  artefact's own terminology, which the crate has in hand.
- **K15.23** Validation MUST be deterministic and offline: given the same
  instance and the same operational template, the verdict MUST NOT depend on
  network state, wall-clock time, or retrieval order. A clinical verdict that
  cannot be reproduced cannot be audited.

## 15.6 Retrieval

- **K15.24** The crate MUST define a repository abstraction — resolve an
  artefact by identifier, resolve a slot filler, and answer *not found* — and
  every validation entry point MUST take its artefacts from one.
- **K15.25** **`openehr` MUST NOT perform network or filesystem I/O.**
  Retrieval implementations, CKM included, live in a separate crate that depends
  on `openehr` and carries the obligations every crate here carries — the licence
  expression, the `LICENSE.md`, and the README terms of `W0.22`–`W0.24`, declared
  in [`../../spec/index.md`](../../spec/index.md) before it lands.

  The library stays deterministic and offline (`K15.23`), and the `layering` CI
  job — which reads every manifest, dev-dependencies included, and fails when
  `openehr` depends outward — keeps it that way. A dependency implies a
  capability and readers reasonably infer one (`db:W16.4`); an `openehr` that
  pulled in an HTTP client would be claiming retrieval it does not do.
- **K15.26** A retrieved artefact MUST be verified to be the one requested —
  identifier and revision, as far as the request states them, so `v1` is answered
  by `v1.0.3` and `v1.0.2` is not (amended 2026-12-24, `A-183`) — and MUST be cached with its provenance: source,
  revision, retrieval time, and content digest. An artefact whose provenance
  cannot be established MUST NOT be used for validation unless the caller opts
  in explicitly, and the verdict MUST record that it did.
- **K15.27** **A retrieval failure MUST NOT degrade to a pass.** Unreachable
  repository, missing artefact, digest mismatch, and ambiguous revision are each
  a refusal naming what happened. Nothing here may fall back to "validate what
  we could reach".

## 15.7 What this section does not bring into scope

- **K15.28** Authoring remains out of scope. The crate reads, converts,
  flattens, and applies artefacts; it does not edit them, and it does not
  publish to CKM or any other repository. A modelling tool is a different
  program with a different audience.
- **K15.29** `S1.5` is unchanged: AQL is still parsed and statically checked and
  still not executed. Archetype support supplies *constraints*, and executing a
  query needs a repository of versioned *data*, which this crate still does not
  have.

## 15.8 Until it is implemented

- **K15.30** While a requirement in this section is unsatisfied, every entry
  point that would implement it MUST return an explicit `Unsupported` error
  naming this section (`S1.12`), and **no documentation may state or imply that
  the crate validates against archetypes** (`C0.11`, `W0.3`). The conformance
  matrix is the single place that says what is true today; a README that runs
  ahead of it is the failure this whole tree is arranged to prevent.
- **K15.31** The order in which this section is closed is not specified here,
  but a partial implementation MUST NOT be described as archetype support.
  Parsing without validation is a parser, and the crate MUST say so.
