# Ambiguities register

**What this is.** SEC asked (thread #18, #19) that spec silences and
contradictions not be discarded once a project has worked around them —
this repository had been adjudicating them privately, inside its three audit
registers ([`audit.md`](audit.md), [`spec/audit.md`](../../spec/audit.md),
[`spec/databases/audit.md`](../../spec/databases/audit.md)), and reporting
none of it upstream. This file is the first half of closing that gap: one
place collecting the cases where the specification is silent, or disagrees
with itself, or disagrees with another openEHR repository claiming the same
authority — with the disposition this project gave each one and a citation
back to the fuller account.

**What this is not.** Not a new adjudication process, and not the second
half of the task that named it — filing one issue per entry against an
openEHR tracker is a maintainer action taken on the project's behalf
(`GOVERNANCE.md` §Machines do not decide, the same footing as posting to the
FerroEHR thread itself), not something run here. Each entry below says
**Filed upstream: not yet** until that happens; when it does, the entry
gains the issue link and this line changes, rather than either being
deleted or silently going stale.

**Scope.** Fourteen entries: the five named when this register was proposed,
two added 2026-12-12 from adjudications made since (the ISO 8601 compact
form, and a party with no `_type`), and seven about archetypes added 2026-12-24 —
not an attempt at the full count SEC's own framing implied. More belong
here as they turn up; a partial register that says so is the honest
starting point, not a reason to wait for a complete one that would take
much longer to assemble and be stale before it was finished (`W0.4`).

## The `TERM` repository disagrees with the computable one

**The specification, or what stands in for it, is inconsistent with
itself.** Two openEHR repositories both present themselves as *the*
openEHR terminology: `openEHR/terminology` (the older one, still online)
and `openEHR/specifications-TERM` (the current, machine-readable one). They
do not agree. The older copy gives code `435` for `episodic` where the
current one gives `451`, and omits `815|report|`, `816|restoration|`, and
`817|format conversion|` from the change types entirely.

**Disposition.** [`openehr::terminology`](../src/terminology.rs) transcribes
from `specifications-TERM`'s `computable/XML/en/openehr_terminology.xml`
(read 2026-07-31), named as the normative machine-readable artifact, and
says explicitly that it is *not* derived from the older repository, with
the specific codes that disagree recorded in the module's own
documentation — a crate seeded from the wrong copy would reject valid
instances and mint invalid ones. `openehr/spec/releases.md` carries the
provenance date; a re-vendor check would re-read `specifications-TERM`,
never the older repository.

**Filed upstream:** not yet.

## `ARCHETYPE_HRID` vs `ARCHETYPE_REF` vs this crate's own `ArchetypeId`

**The specification uses three different tokens for what looks like one
concept.** ADL's own grammars distinguish an archetype header's own
identifier (`ARCHETYPE_HRID` — `adl14.g4`'s `archetype` rule, `adl2.g4`'s
`authored_archetype` rule) from the identifier a *specialization* names for
its parent (`ARCHETYPE_REF` in ADL 1.4's `specialization_section`; ADL 2's
own `specialize_section` accepts *either* token,
`archetype_ref: ARCHETYPE_HRID | ARCHETYPE_REF`). The two are not
interchangeable: `ARCHETYPE_HRID` allows an optional `namespace::` prefix
and a bounded, three-part version with prerelease suffixes;
`ARCHETYPE_REF` allows the same namespace prefix but an *unbounded* chain
of `.DIGIT+` version segments and no prerelease suffix. This project's own
pre-existing `base::ArchetypeId` type is close to neither — it lacks the
namespace prefix both grammars allow, and caps the version at three parts
where `ARCHETYPE_REF` does not — found while implementing `ARCHETYPE_HRID`
as its own type and checking the claim against `openEHR/adl-antlr`'s real
grammar files rather than assuming the type this crate already had was what
the header actually names (`lib:A-49`).

**Disposition.** `openehr::am::ArchetypeHrid` was added as its own type,
parsed against `ARCHETYPE_HRID`'s exact grammar, and both `Adl14Header` and
`Adl2Header` now hold one rather than an `ArchetypeId`. Reconciling
`ArchetypeId` itself against `ARCHETYPE_REF`, or building a true union type
for ADL 2's `archetype_ref` rule, was explicitly **not** undertaken in the
same pass: `ArchetypeId` is a `base` type used pervasively across Reference
Model data (`ARCHETYPED.archetype_id`), so widening it is a larger,
separate, more consequential change than adding a narrowly-scoped new type
was. `specializes` on both header types is therefore unchanged —
`Option<ArchetypeId>` — and does not yet accept the wider `ARCHETYPE_REF`
form. The residual is documented rather than silently left, in `lib:A-49`
itself.

**Filed upstream:** not yet.

## `C_STRING`'s regex-in-list shape had no counterpart in this crate

**A field this crate invented reads as spec, when it is not.**
`org.openehr.am.aom2.c_string.adoc` gives `C_STRING` exactly one
constraint attribute: a single `List<String>`, "a list of literal strings
and/or regular expression strings delimited by the `/` character." This
crate's own `CPrimitive::String` instead carried two separate fields —
`list: Vec<String>` and `pattern: Option<String>` — inherited by
resemblance from the four `C_TEMPORAL` variants, where a *separate*
`pattern_constraint` genuinely is its own AOM2 attribute with its own
`Pattern_validity` invariant. `C_STRING`'s own class definition was never
checked separately, so the fifth type read as right because the other four
were (`lib:A-63`).

**Disposition.** `pattern` was removed from `CPrimitive::String`; `list`
now carries literal and regex elements together, exactly as AOM2 states.
`am::constraint::is_c_string_pattern` recognises the delimiter convention
(`/…/` or `^…^`, matching `CONTAINED_REGEXP`'s own grammar in
`openEHR/adl-antlr`'s `base_lexer.g4`) and is the *only* place that does.
One interpretive decision beyond the type change, not mandated by AOM2
either way: when a literal element in the list matches a value but a
pattern element also sits in the same list, the node stays `Unchecked`
rather than being promoted to `Conforms` — the same choice this crate made
when the two lived in separate fields, kept rather than silently changed
now that they share one. Actually compiling and applying a regex element
is unaffected by this and remains open (`K15.18`).

**Filed upstream:** not yet.

## `is_modifiable`'s evaluation time against a reactivating commit

**The specification says an `EHR` may be deactivated and that a
deactivated `EHR`'s content becomes read-only, but is silent on the
ordering question a real commit sequence raises**: if a single
`CONTRIBUTION` both reactivates a deactivated `EHR` (setting
`EHR_STATUS.is_modifiable` back to `true`) and commits new content in the
same change set, is the content refused because the `EHR` *was* deactivated
at the start of the operation, or admitted because it *is not* deactivated
by the time the rule is checked? Thread #5 found the sequencing bug in
implementations that check the flag's value from before the same
contribution's own reactivation; thread #6 published the adjudication with
citations, and reported the distinct `versions` typing defect it surfaced
upstream to FerroEHR's own tracker as their `#2674` (this project's own
tracking of the sequencing question itself is FerroEHR's `#2673`).

**Disposition, revised 2026-09-12 against what was actually built.** The
adjudication above ("evaluated against the state the contribution leaves the
`EHR` in") turned out to overclaim foresight no store here has: nothing
commits every version of a `CONTRIBUTION` as one atomic unit, so a check
cannot look ahead to a reactivation the same contribution has not committed
yet. **Implemented as `db:H5.17`**
([`spec/databases/05-versioning-and-history.md`](../../spec/databases/05-versioning-and-history.md)):
a content commit is refused when the `EHR`'s current `EHR_STATUS` has
`is_modifiable = false`, and the check re-reads `is_modifiable` **fresh on
every commit**, never a value cached earlier in the same request or
contribution. This still resolves the sequencing bug thread #5 found — a
reactivation committed earlier in the same contribution is seen by the very
next content commit, whichever order a caller made the two calls in — without
requiring the store to know, in advance, what the rest of the contribution
will do. The caller-visible obligation this leaves: a caller reactivating and
adding content in one contribution must commit the reactivating `EHR_STATUS`
version *before* the content it is meant to admit. `SqliteStore`'s own
private `ehr_is_modifiable` is the implementation;
`openehr_store::conformance::run_is_modifiable_gate` is the conformance test,
covering both orderings, run against `openehr-sqlite` in CI.
`openehr-axa` serves `GET` and, since 2026-12-07, `PUT …/ehr_status`
(`db:S1.25`); the guarantee is the store's and holds without them.

**Filed upstream:** not this project's own tracking (`#2673`) — filed by
thread #6 already, hence a number to cite rather than a gap to fill.

## `VERSIONED_OBJECT`'s `versions` is typed a List but described as a Set

**The Reference Model types a version container's contents as an ordered
collection while its own prose describes set semantics** — no two versions
share an identifier, and nothing in the model's intent depends on list
position beyond commit order, which a `List` can express but does not by
itself guarantee against a duplicate. FerroEHR reported this upstream
as `#2674`, surfaced while adjudicating the `is_modifiable` sequencing
question above (thread #6).

**Disposition.** This crate follows the Reference Model's literal typing
rather than taking an independent position: `VersionedObject<T>::versions`
is `Vec<Version<T>>`, and order is treated as significant — `all_versions`
returns oldest first (`db:H5.12`, already tested against
`openehr-sqlite`), which only makes sense of a `List`, not a `Set`. No
independent de-duplication guarantee beyond what the commit rules already
enforce (a duplicate or mis-parented version is refused at commit,
`db:H5.8`) has been added on the strength of this ambiguity; the type
itself is not widened or narrowed pending FerroEHR's own upstream report
being resolved.

**Filed upstream:** not this project's own tracking — FerroEHR's `#2674`
already exists; this entry cites it rather than duplicating it.

## ISO 8601's compact form: "should be supported", and refused here

**BASE recommends the extended form and asks that both be accepted.** BASE
Release 1.2.0, *Foundation Types* §6.2 (read 2026-12-12) says it is "strongly
recommended that the 'extended' form of date and time strings be used when
writing and displaying data, rather than the compact form", and then that
"both forms should be supported", for straight-through processing of legacy
data. §6.5.1's validity functions list `YYYYMMDD` and `hhmmss` as valid
forms beside the extended ones. That is a *should*, not a *must*. Nothing
read here says whether a canonical-JSON reader is a system the *should*
applies to. Real producers do write the compact form: EHRbase's reference
test corpus has `DV_DATE.value` `"20190114"` in three ordinary fixtures
([`json_corpus.md`](json_corpus.md), run 1).

**Disposition.** Refused, by decision: `D3.13a` requires the extended form,
on the ground that accepting the compact family would make a bare `2024`
ambiguous. This crate therefore departs from a BASE recommendation, and
`A-02` carries it as open, by decision. Whether the eight-digit date and the
six-digit time could be accepted without that ambiguity is the open question
`A-02` records, and it is the owner's decision.

**Filed upstream:** not yet. The question to ask is whether the "should" of
§6.2 binds a reader of canonical JSON, or only a system ingesting legacy
data.

## A party with no `_type`

**`PARTY_PROXY` is abstract, and a document can name one without saying
which.** The JSON pages of ITS-JSON read 2026-12-12 (the component overview
and its index of schemas) state no rule for an object of an abstract type
that carries no `_type`. Its overview README returned 404, and the schemas
themselves were not read, so this is "not found where looked", not "the
specification is silent".

**Disposition.** `M5.12`: a reader infers the class. `relationship` means
`PARTY_RELATED`, `name` or `identifiers` mean `PARTY_IDENTIFIED`, and
anything else, an empty object included, is `PARTY_SELF`. Arrays are
refused. The cost is `A-87`: a damaged or foreign committer `{}` reads as
the record's subject. The service refuses that for stored committers
(`db:PR12.25`); the library still accepts it, because refusing would change
the contract for producers that omit `_type`.

**Filed upstream:** not yet. The question is whether `_type` is mandatory on
every value of an abstract type, and if not, what a reader infers.

## Which nodes need a term definition

**ADL 2 and AOM2 disagree about alternatives.** Several nodes under one
single-valued attribute are alternatives to each other. ADL 2 §4.3 says a term
definition is mandatory for "the identifiers of nodes defined under container
attributes, and multiple alternative nodes under single-valued attributes".
AOM2 §4.2 requires one only for nodes under container attributes, and says it
is optional for the children of a single-valued attribute. Both were read from
`openEHR/specifications-AM` at `5423f25`, 2026-12-24.

**Disposition.** `K15.36` follows AOM2, whose document owns the validity rule
(`VATID`). Following ADL 2 would refuse 82 more files of the public corpus
(`corpus.md`, run 12). `Archetype::undefined_codes` lists such a node, so a
caller that wants the stricter reading can apply it.

**Filed upstream:** not yet. The question is which of the two sentences is
meant.

## A container with no `cardinality` written

**ADL 2 and AOM2 disagree.** ADL 2 §4.3 says "there is no default cardinality,
since if none is shown, the relevant attribute is assumed to be single-valued",
and that this holds "even for smarter parsers that can access the reference
model". AOM2 gives `C_ATTRIBUTE` an `is_multiple` flag apart from its optional
`cardinality`, and infers a child's occurrences from the "RM multiplicity of the
owning attribute" when no cardinality is set. openEHR's own archetypes follow
AOM2: 25 files of the public corpus leave it out of a container and give a child
an upper bound above 1, among them the feature example `use_node_occurrences`.
Archie, openEHR's reference implementation, reports no cardinality error when
none is stated (`RmMultiplicityValidator`, read 2026-12-24).

**Disposition.** Validation follows AOM2 (`K15.38`): refusing a sound record
because its archetype left a keyword out is the worse error. So does the parser
(`K15.39`), which knows openEHR's own containers and reads those 25 files. It
refused them (`VACSO`) through 0.18.0.

**Filed upstream:** not yet. The question is whether ADL 2's sentence still
stands.

## What a `description` section may hold

**ADL 2's own example breaks the classes it illustrates.** ADL 2 §7.8 writes an
author's `["date"] = <2003-08-03>`, an ODIN date, and `original_resource_uri` as
one string. BASE types `original_author` as `Hash<String, String>` and
`original_resource_uri` as `Hash<String, String>`, keyed by meaning. Separately,
`resource_package_uri` is a `String` and the same example writes one, while
openEHR's test archetype `full_meta_data` writes an ODIN URI. Read from
`openEHR/specifications-AM` at `5423f25` and the BASE class definitions,
2026-12-24.

**Disposition.** `K15.37` follows the classes and refuses the first two by name.
No file of the public corpus writes either. For `resource_package_uri` both
spellings are read, since the text is the same.

**Filed upstream:** not yet. The question is whether the example or the class is
to be corrected.

## An unstated constraint strength in a specialised archetype

**AOM2 gives two answers in one class.** `C_TERMINOLOGY_CODE.constraint_status`
says that when it is `Void` "in a specialised (source) archetype, the meaning is
to inherit the value from the corresponding node in the parent". The note on
`effective_constraint_status`, a few lines on, says that for an instance that
"redefines another such instance in the flat parent", "no stated
`constraint_status` means `required`". Read from `openEHR/specifications-AM` at
`5423f25`, 2026-12-24.

**Disposition.** They differ only where the parent's constraint is
`extensible`, `preferred` or `example`: one reading leaves any code valid, the
other does not. `am::flatten` refuses that case as not supported (`K15.43`) rather
than choose. No file of the public corpus writes a strength.

**Filed upstream:** not yet. The question is which of the two holds.

## A path to an attribute the parent does not state

**openEHR's own examples disagree.** AOM2's `VDIFP` asks that a differential path
exist in the flat parent. Two of its test archetypes for a fault,
`VDIFP_path_not_in_parent` and `VDIFP_non_matching_path`, use a path whose last
attribute the parent does not constrain. Archetypes marked `PASS` do the same, for
example through `/data[id2]/events[id3]/state`.

**Disposition.** `am::flatten` asks that every node on the path exist, and accepts
an attribute the parent leaves open: adding a constraint there narrows it. So the
two examples above merge (`corpus.md`, run 16).

**Filed upstream:** not yet. The question is whether the last attribute of the
path must be constrained by the parent.

## A slot's `include` on its own

**ADL 2 says two things.** §4.3 says that an `include` or an `exclude` "present on
its own … is understood as a recommendation", and does not constrain. Its section on
filling slots shows an `include` alone and says that it allows those archetypes "and
no others".

**Disposition.** The first is the one headed *Formal Semantics*, so an `include` alone
forbids nothing (`K15.46`). A record is not told that it goes against the advice.

**Filed upstream:** not yet. The question is which of the two holds.

## The code of an archetype that fills a slot

**AOM2 and ADL 2 disagree.** AOM2's `VARXID` asks that a filler's code specialise the
slot's, as `id2.1` does `id2`, and one test archetype is a fault for writing `id2`.
Every example of filling a slot in ADL 2 §9 writes the slot's own code, and so do ten
fillers in five archetypes of the public corpus.

**Disposition.** `am::flatten` accepts both, so that test archetype merges.

**Filed upstream:** not yet. The question is whether the slot's own code may be used.

---

Part of the [openEHR library specification](index.md).
