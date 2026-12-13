# 10. Validation

Requirement prefix: `L10`.

## Two gates

- **L10.1** Constructors MUST enforce the invariants of the class they build, so
  that data the program **builds** cannot be invalid.
- **L10.1a** Validation MUST enforce them on data the program **receives**.
  `serde` writes fields directly and never calls a constructor, so a document
  read from a wire has passed no gate but this one.
- **L10.1b** Documentation MUST state that a service which deserializes and
  stores without validating has no invariant checking at all, whatever its
  constructors do.
- **L10.1c** *(added 2026-12-12)* Every method of a type that derives
  `Deserialize` MUST return for **any** field values that deserialization
  accepts: never panic on a value only a constructor would have refused.
  Either the method is total (`validate()` reports the bad value, and the
  method answers `None` or fails closed), or deserialization itself refuses
  the values the method cannot read. `D3.30a` was the first instance; `A-116`
  found two more by reading every "# Panics — Never" that cited a constructor
  or a parser as its reason.

## What validation means, and what it does not

- **L10.2** *(amended 2026-08-26 — `S1.4` was withdrawn and the Archetype Model
  brought into scope by `S1.21`)* Validation has **two levels**, and a verdict
  MUST say which one produced it: Reference-Model validation (this section), and
  archetype validation against an operational template (§15, `K15.19`). The two
  MUST NOT be merged into one verdict — "not a valid `COMPOSITION`" and "a valid
  `COMPOSITION` that does not conform to this template" are repaired
  differently.

  **While §15 is unimplemented**, the crate offers Reference-Model validation
  only, and wherever it is offered the documentation MUST state that a passing
  composition can still violate its archetype. That sentence stays until the
  matrix says archetype validation exists — not until the specification says it
  should (`K15.30`, `C0.11`).
- **L10.3** Validation MUST collect every violation, not the first. A caller
  fixing a rejected composition wants the whole list; one violation per round
  trip turns a five-minute fix into five deployments.
- **L10.4** Every violation MUST name the path to the offending node, the RM
  class, and the invariant **using openEHR's own invariant name**, so a reader
  can find it in the class definition without a translation step.
- **L10.5** No violation may include node content (`X11.7`). Paths, class names,
  and invariant names only.
- **L10.5a** A violation MUST be attributed to the class whose invariant it
  actually breaks. An empty `LOCATABLE.name` breaks `DV_TEXT.Valid_value`, not
  `LOCATABLE.Name_valid` — openEHR's `Name_valid` is only `name /= Void` — and
  the wrong attribution sends a reader to the wrong class definition.

- **L10.9** A check the crate performs that openEHR does **not** state for that
  class is an **addition**, not a rename, and MUST be declared in the register
  below. `L10.4` cannot govern it: there is no openEHR name to use.

  The distinction is not pedantry. A rename is a defect — the same rule reported
  under a name the specification does not contain, so a reader cannot find it. An
  addition is a *strengthening*: a rule openEHR does not require, which this
  crate enforces anyway. Confusing the two makes both invisible, and it is what
  made the first sweep for `A-20` over-report by treating every unmatched name as
  wrong.

- **L10.10** An addition MUST NOT use a name openEHR uses for that class, even
  for a different rule, and SHOULD avoid a name openEHR uses anywhere, so that a
  future openEHR release cannot silently collide with it.

- **L10.11** *(added 2026-08-02)* An openEHR invariant the crate does **not**
  enforce MUST be declared in the register below, with the reason. A rule that
  is absent and undeclared is indistinguishable from one nobody noticed
  (`C0.14`).

  This is `L10.9`'s mirror. That one registers a rule openEHR does not state and
  the crate enforces anyway; this one registers a rule openEHR states and the
  crate does not. Both exist because the interesting cases are the ones where
  the crate and the specification differ, and a difference nobody wrote down
  reads as an oversight.

  The register MUST agree with the **Not enforced** group of
  [`assets/invariant-coverage.md`](../../assets/invariant-coverage.md), which is
  generated. `openehr-assets` fails the build when the two disagree, so neither
  can drift: a rule quietly abandoned appears in the report and not the
  register, and a rule quietly enforced appears in the register and not the
  report.
- **L10.12** *(added 2026-12-11, `A-108`)* A rule a data value's constructor
  enforces MUST be reported by `validate()` on a value that did not pass that
  constructor: `Unitary_validity`, `Percent_validity` and `Parts_finite` of
  `DV_PROPORTION`; `Value_valid` and `Formalism_valid` of `DV_PARSABLE`;
  `DV_IDENTIFIER.Id_valid`; `DV_SCALE.Value_finite`; `DV_PARAGRAPH.Items_valid`;
  `DV_TEXT.Formatting_valid`; and `CODE_PHRASE.Code_string_valid` for a coded
  text's `defining_code` and a term mapping's `target`. A `DV_TEXT` MUST reach
  its checks whether or not its value is empty. Not covered: a `CODE_PHRASE`
  held elsewhere (`L10.14`).
- **L10.13** *(added 2026-12-11, `A-109`)* The same holds for a structure:
  `validate()` MUST report `EHR.Directory_in_folders` when a folder list is
  present and `directory` is not its first member, `PARTY.Uid_mandatory`,
  `PARTY.Identities_valid`, `CONTACT.Addresses_valid`,
  `ACTIVITY.Action_archetype_id_valid`, `INSTRUCTION_DETAILS.Activity_path_valid`
  and `PARTY_IDENTIFIED.Name_valid`. An `EHR` with a `directory` and no folder
  list is RM 1.0 data and MUST NOT be reported.
- **L10.14** *(added 2026-12-11, `A-110`)* `CONTRIBUTION`, `REVISION_HISTORY` and
  `REVISION_HISTORY_ITEM` MUST implement `Validate`, reporting `Versions_valid`,
  `Audit_change_type_valid`, `Items_valid` and `Audit_valid`, and checking each
  audit they hold. `CODE_PHRASE.Code_string_valid` MUST be reported for the
  `language` and `territory` of a composition, the `language` and `encoding` of
  an entry, the `language` and `encoding` of a text, and the `charset`,
  `language` and `media_type` of an encapsulated value (`A-111`). The two
  algorithm codes of a `DV_MULTIMEDIA` are held to their terminology groups,
  which an empty code is not in.

- **L10.15** *(added 2026-12-13, `A-121`)* An interval read from a document
  MUST be held to `DV_INTERVAL.Limits_consistent` and to BASE `INTERVAL`'s
  `Lower_included_valid` and `Upper_included_valid` (an unbounded end is not
  included) wherever it is held: a `DV_INTERVAL` data value, a
  `DV_ORDERED`'s `normal_range` and each reference range,
  `PARTICIPATION.time`, and every demographic `time_validity`. A
  `DV_INTERVAL`'s bounds MUST be validated as the data values they are, and
  a `DV_STATE`'s value as the coded text it is. Bounds with no order break
  `Limits_consistent`, as they do at construction.
- **L10.16** *(added 2026-12-13, `A-122`)* `validate()` MUST report
  `FEEDER_AUDIT_DETAILS.System_id_valid` for an empty `system_id` in a feeder
  audit's `originating_system_audit` and `feeder_system_audit`, which
  `FeederAuditDetails::new` refuses.
- **L10.17** *(added 2026-12-13, `A-127`)* `FOLDER` MUST implement `Validate`,
  applying the `LOCATABLE` checks to the folder, validating the structure in
  its `details`, and checking every subfolder the same way.
- **L10.18** *(added 2026-12-13, `A-128`)* `validate()` on a `PARTY` MUST reach
  every part it holds — its identities, contacts and their addresses,
  relationships and, for a `ROLE`, capabilities — applying the `LOCATABLE`
  checks to each, and MUST validate every `ITEM_STRUCTURE` among them: the
  party's and a relationship's `details`, an identity's and an address's
  `details`, and a capability's `credentials`.
- **L10.19** *(added 2026-12-13, `A-129`)* `validate()` MUST apply the
  `LOCATABLE` checks to each `ACTIVITY` of an `INSTRUCTION`, MUST check an
  `ISM_TRANSITION`'s `careflow_step` as coded text and each `reason` as
  text, and MUST validate `INSTRUCTION_DETAILS.wf_details`, which the crate
  MUST also make readable.
- **L10.20** *(added 2026-12-13, `A-130`)* `DV_TEXT.Valid_value` MUST be reported
  for an empty `DV_TEXT`-typed attribute wherever it is held, including a
  `LINK`'s `meaning` and `type`, a `REFERENCE_RANGE`'s `meaning`, and each of
  an `ACTOR`'s `languages`.
- **L10.21** *(added 2026-12-13, `A-131`)* A `DV_PARSABLE`, `DV_MULTIMEDIA` or
  `DV_IDENTIFIER` held outside `ELEMENT.value` MUST be checked as one: an
  `ACTIVITY`'s `timing`, an `INSTRUCTION`'s `wf_definition` (which the crate
  MUST make readable), an `ATTESTATION`'s `attested_view`, a feeder audit's
  item ids, and a `DV_MULTIMEDIA`'s own `uri` and `thumbnail`.
- **L10.22** *(added 2026-12-13, `A-132`)* `validate()` on a `VERSION` MUST
  check each of its attestations, and MUST check a duration held as a typed
  attribute (`INTERVAL_EVENT.width`, `HISTORY.period` and `duration`) as a
  `DV_DURATION`. Every public accessor in the Reference Model that returns a
  value `validate()` can check MUST be read by `validation.rs`, or be listed
  in `tests/validation_reach.rs` with the reason; that test MUST fail
  otherwise.
- **L10.23** *(added 2026-12-13, `A-134`)* `EVALUATION`, `INSTRUCTION` and
  `ACTION` MUST make their care-entry attributes readable and settable, as
  `OBSERVATION` does, and `validate()` MUST check the `protocol` of every care
  entry.
- **L10.24** *(added 2026-12-13, `A-135`)* `validate()` MUST check a feeder
  audit's `location`, `subject`, `provider` and `other_details`, which the crate
  MUST make readable and settable, as it MUST `ENTRY.workflow_id`. Every field
  holding a checkable value MUST have a public accessor of its own name, or be
  listed in `tests/validation_reach.rs` with how it is reached; that test MUST
  fail otherwise.
### Unenforced openEHR checks

Declared under `L10.11`. Ten of RM 1.1.0's 155 invariants, and none of them is
merely undone.

| Class | Invariant | Why not |
| --- | --- | --- |
| `COMPOSITION` | `Language_valid` | ISO 639 is not carried (`S1.18`) |
| `COMPOSITION` | `Territory_valid` | ISO 3166 is not carried (`S1.18`) |
| `DV_ENCAPSULATED` | `Charset_valid` | IANA character sets are not carried |
| `DV_ENCAPSULATED` | `Language_valid` | ISO 639 is not carried |
| `DV_MULTIMEDIA` | `Media_type_valid` | IANA media types are not carried |
| `DV_TEXT` | `Encoding_valid` | IANA character sets are not carried |
| `DV_TEXT` | `Language_valid` | ISO 639 is not carried |
| `ENTRY` | `Encoding_valid` | IANA character sets are not carried |
| `ENTRY` | `Language_valid` | ISO 639 is not carried |
| `EHR_ACCESS` | `Scheme_valid` | an `EHR_ACCESS` may record no policy (`S1.20`) |

Nine are one decision wearing five hats: the crate does not carry external code
sets, so it cannot check a code against one. `S1.18` declares that for
`COMPOSITION`, where openEHR names the code sets itself and `S1.10` therefore
does not cover it; the other seven are the same departure on other classes.

The tenth is `S1.20`.

**What is *not* in this register.** The four demographic-graph invariants of
`S1.19` are excluded rather than unenforced — the crate does not model the thing
they constrain — and appear in the report's *out of scope* group. The
distinction matters: an exclusion is answered by scope, an omission by this
table.

### Crate-added checks

Declared under `L10.9`. Each is a rule openEHR does not state for that class,
which this crate enforces anyway.

| Class | Name | Checks | Why it is added |
| --- | --- | --- | --- |
| `ARCHETYPED` | `Archetype_id_rm_entity_matches` | the archetype id's RM entity matches the class it annotates | an `OBSERVATION` carrying a `COMPOSITION` archetype id is a document nobody can query correctly |
| `COMPOSITION` | `Is_persistent_validity` | a persistent composition has no `context` | openEHR states this on `VERSIONED_COMPOSITION`; enforcing it where the data is caught it earlier |
| `CONTACT` | `Addresses_valid` | a contact has at least one address | a contact with no address is a record of nothing |
| `DV_AMOUNT` | `Accuracy_finite` | accuracy is a finite float | openEHR assumes real numbers; IEEE 754 has `NaN` and `±∞`, and a `NaN` accuracy compares false against everything |
| `DV_MULTIMEDIA` | `Integrity_check_matches` | the recorded digest matches the inline data | openEHR requires a check to name its algorithm (`Integrity_check_validity`) but never says the digest must be *right*. Reported under openEHR's name until `A-22`, which sent a reader to an invariant about something else |
| `DV_PARSABLE` | `Value_valid` | the value is non-empty | openEHR constrains `formalism` and `size` but not the value |
| `DV_PROPORTION` | `Parts_finite` | numerator and denominator are finite | as `DV_AMOUNT.Accuracy_finite` |
| `DV_URI` | `Uri_well_formed` | an RFC 3986 scheme, and no space or control character | openEHR's `DV_URI.Value_valid` is only `not value.is_empty`. This crate's constructor has always required more (`D3.30`), and until `A-36` nothing required it of a URI that arrived as JSON |
| `EVENT` | `Time_after_origin` | an event's time is at or after its history's origin | openEHR states the offset relation but not the ordering |
| `EVENT_CONTEXT` | `End_time_valid` | end time is at or after start time | a consultation that ended before it began |
| `INSTRUCTION` | `Narrative_valid` | the narrative is non-empty | the narrative is what a human reads when the structured form is not understood |
| `INTERVAL_EVENT` | `Width_non_negative` | width is not negative | an interval of negative duration |
| `ITEM_TAG` | `Target_path_not_empty` | a present `target_path` is not empty | omitting it tags the whole target; an empty string would be a second spelling of that, as `I2.24` refuses for `LOCATABLE_REF.path` |
| `ITEM_TABLE` | `Rows_regular` | every row has the same column count | openEHR requires rows of `ELEMENT`; a ragged table renders as a table and is not one |
| `ORIGINAL_VERSION` | `Data_valid` | data is present unless the lifecycle state is `deleted` | a version claiming `complete` and supplying nothing |
| `ORIGINAL_VERSION` | `Lifecycle_state_valid` | the state is in the openEHR group | openEHR states this on `VERSION`; reported on the concrete class the caller constructed |

Two of these — `Accuracy_finite` and `Parts_finite` — exist because openEHR is
written against mathematical reals and Rust is not. A specification that says
"accuracy is a real number" does not anticipate `NaN`, and a `NaN` that reaches a
clinical comparison is false against every bound including itself.

## The checks

- **L10.6** Validation MUST check, at minimum: `ELEMENT`'s value/null-flavour
  exclusivity (`R4.3`) and null-reason rule (`R4.4`); the null flavour's
  membership of the openEHR group (`R4.5`); `CLUSTER` non-emptiness (`R4.8`);
  `ITEM_TABLE` regularity (`R4.9`); `HISTORY` non-emptiness (`R4.11`) and event
  ordering against origin (`R4.13`); `INTERVAL_EVENT` width sign (`R4.15`);
  `LOCATABLE` node id and name (`M5.2`); `ARCHETYPED` class agreement (`M5.7`);
  `DV_CODED_TEXT` rubric agreement for openEHR codes (`D3.7`); `DV_QUANTITY`
  finiteness, units, and precision (`D3.19`, `D3.20`); `DV_PROPORTION`
  denominator and integrality (`D3.23`); `DV_MULTIMEDIA` content presence and
  integrity (`D3.26`); `PARTY_IDENTIFIED` basic validity (`M5.14`);
  `COMPOSITION.category` group membership (`E6.6`); `EVENT_CONTEXT.setting`
  group membership (`E6.11`); `ISM_TRANSITION.current_state` group membership
  (`E6.21`); and `DV_URI` well-formedness with `DV_EHR_URI` scheme (`D3.30`,
  `D3.31`), wherever a URI appears — as a `DATA_VALUE` **and** as a
  `LINK.target` on any `LOCATABLE` (`M5.9`), which is where one actually
  arrives from outside the process.
- **L10.7** Violation order MUST be stable across runs — depth-first, document
  order — so that a report diffed between two runs shows real change.
- **L10.8** Where a check cannot be performed, the result MUST be reported as
  *not checked* rather than as a pass (`D3.7`).
