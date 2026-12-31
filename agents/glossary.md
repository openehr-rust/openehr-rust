# Glossary of openEHR terms

For newcomers. Not normative: the openEHR
[specifications](https://specifications.openehr.org/) define these terms, and
[`openehr/spec/`](../openehr/spec/index.md) says what this implementation does.

The third column names the Rust type in the `openehr` crate, where there is one.
A type existing does not mean everything the specification says about the term is
implemented; the [conformance matrix](../openehr/spec/conformance-matrix.md) says
what is.

| Term | Meaning | Type |
| --- | --- | --- |
| Action | `ENTRY` recording something that was done. | `rm::ehr::Action` |
| ADL | Archetype Definition Language, the text form of an archetype. cADL is the part that states the constraints. ADL 1.4 and ADL 2 differ. |  |
| Admin entry | `ENTRY` for administration, such as an admission. | `rm::ehr::AdminEntry` |
| AQL | Archetype Query Language: queries addressed by archetype and path rather than by table. |  |
| Archetype | A published definition constraining the Reference Model for one clinical concept, written in ADL. | `am::Archetype` |
| Archetype node id | The code naming one constrained node, such as `at0004`; at an archetype root it is the archetype id. |  |
| Attestation | A signature-like statement by a named party about a version. | `rm::common::Attestation` |
| Audit details | Who changed something, when, and what kind of change it was. | `rm::common::AuditDetails` |
| Canonical JSON | openEHR's JSON form, with a `_type` field naming the class. Here it is stored byte for byte. |  |
| CKM | Clinical Knowledge Manager, where openEHR archetypes are published and reviewed. |  |
| Cluster | A named group of items inside an entry's data. | `rm::data_structures::Cluster` |
| Composition | The unit of the record that is committed and versioned: a document for one encounter or purpose. | `rm::ehr::Composition` |
| Contribution | One change set: the versions committed together, with one audit. | `rm::common::Contribution` |
| Data value | Any of the typed values a leaf can hold (`DV_QUANTITY`, `DV_DATE`, and so on). | `rm::data_types::DataValue` |
| EHR | One subject's record: identifiers pointing at its versioned contents. | `rm::ehr::Ehr` |
| EHR access | The access-control settings of one EHR. | `security::EhrAccess` |
| EHR status | Whose record it is, and whether it may be queried or modified. | `rm::ehr::EhrStatus` |
| Element | A leaf: one value, or a null flavour saying why there is none. | `rm::data_structures::Element` |
| Entry | A single clinical statement: observation, evaluation, instruction, action or admin entry. |  |
| Evaluation | `ENTRY` recording an assessment, such as a diagnosis or a risk. | `rm::ehr::Evaluation` |
| Folder | A way of grouping compositions without containing them. | `rm::ehr::Folder` |
| Instruction | `ENTRY` ordering something to be done. | `rm::ehr::Instruction` |
| Lifecycle state | Whether a version is complete, incomplete, or deleted. |  |
| Null flavour | The structured reason a value is absent. |  |
| Observation | `ENTRY` recording what was seen or measured, over time. | `rm::ehr::Observation` |
| Partial precision | A date known only to the year or month, kept as such and never filled in. |  |
| Party | A person or system referred to: the patient, an identified party, or a relative. | `rm::common::PartyProxy` |
| Path | A slash-separated address of a node inside a document, using attribute names and node ids. | `path::Path` |
| Reference Model (RM) | The fixed set of general classes every openEHR system shares. |  |
| Section | A heading that organises entries inside a composition. | `rm::ehr::Section` |
| Template | Archetypes combined and narrowed for a local use. An OPT is its compiled form. `openehr::am` expands templates and reads OPT 1.4, in part. |  |
| Version | One immutable state of a versioned object. A correction is a new version. | `rm::common::Version` |
| Versioned object | The container of all versions of one thing. | `rm::common::VersionedObject` |

Coming from HL7 FHIR? [`openehr-concepts.md`](openehr-concepts.md) maps the
vocabulary.
