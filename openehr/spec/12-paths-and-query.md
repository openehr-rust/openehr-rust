# 12. Paths and query

Requirement prefix: `Q12`.

## openEHR paths

- **Q12.1** The crate MUST parse openEHR paths of the form
  `/attribute[predicate]/attribute…`, with predicates in these forms:
  `[at0004]`, `[openEHR-EHR-OBSERVATION.x.v2]`, `['Systolic']`,
  `[at0004, 'Systolic']`, `[archetype_node_id='at0004']`,
  `[name/value='Systolic']`, `[2]`, and conjunctions with `and` or `,`.
  An equals sign inside a quoted name is part of the name, including in
  shorthand such as `['Lead=II']`.
- **Q12.2** A parse failure MUST report a byte offset into the original path
  text, including any leading whitespace. An invalid predicate term MUST
  point to its first non-whitespace byte. An empty term points to the
  following separator or closing bracket.
- **Q12.3** Quoted digits MUST be a name, not an index: `['3']` is an element
  named `3`.
- **Q12.4** Index predicates are **zero-based**. openEHR's own examples are
  inconsistent and implementations differ; this crate documents zero-based and
  means it, because every other index in it is zero-based and one crate with two
  conventions produces off-by-one errors that read as correct code.
- **Q12.5** `path_exists`, `path_unique`, `items_at_path`, and `item_at_path`
  MUST all be available, and `item_at_path` MUST **fail** on an ambiguous path
  rather than returning the first match. Taking the first of three repeated
  `ELEMENT`s silently returns one of three diagnoses.
- **Q12.6** A path naming an attribute the node's class does not have MUST
  resolve to no match rather than to a parse error: the path is well formed and
  this instance does not have it.
- **Q12.7** Navigation MUST cover the composition tree from `COMPOSITION` down
  to primitive attributes of a `DATA_VALUE`, including `value/magnitude`,
  `value/units`, `value/value`, and `defining_code`.

  *Note (2026-12-14).* `defining_code` is no longer a leaf: since `A-136` it is
  a `CODE_PHRASE`, reached on to `code_string` and `terminology_id/value` as
  openEHR writes it (`Q12.7d`); the store's executor still reads a path that
  stops at it as the code. The lettered requirements below (`Q12.7a`–`Q12.7m`)
  each extend this one to attributes a finding showed unreached, and `Q12.7k`
  makes `tests/navigation_reach.rs` the guard that the next one is found by a
  failing build rather than by reading.
- **Q12.7a** Navigation MUST reach the `DV_ORDERED` attributes —
  `normal_range`, `other_reference_ranges`, `normal_status` — and MUST continue
  through a `DV_INTERVAL` to `lower`, `upper`, the two `*_unbounded` flags and
  the two `*_included` flags, and through a `REFERENCE_RANGE` to `meaning` and
  `range`. A reference range is queried in practice — "results outside their own
  normal range" is a population query a clinician actually asks — and a path
  that stops at the value cannot express it.
- **Q12.7c** *(added 2026-12-13, `A-133`)* Navigation MUST reach the
  instruction workflow: an `INSTRUCTION`'s `activities` MUST yield each
  `ACTIVITY` (matched by its own node id, and leading to its `description` and
  `action_archetype_id`) and its `expiry_time`; an `ACTION`'s
  `ism_transition` (`current_state`, `transition`, `careflow_step`) and
  `instruction_details` (`activity_id`, `wf_details`); and `protocol` on every
  `CARE_ENTRY`, not only an `OBSERVATION`.
- **Q12.7d** *(added 2026-12-13, `A-136`)* A `CODE_PHRASE` — a coded text's
  `defining_code`, a value's `normal_status` — MUST be a node, navigable to
  `code_string`, `terminology_id` (and its `value`) and `preferred_term`, so that
  `…/defining_code/code_string` resolves as openEHR writes it. `Q12.7`'s
  "`defining_code`" leaf reads, at the end of a path, as the code string, for
  the store's executor and archetype validation alike.
- **Q12.7e** *(added 2026-12-13, `A-137`)* A composition's `context`, `composer`,
  `language` and `territory`, and an entry's `subject`, `provider`, `language` and
  `encoding`, MUST be navigable: an `EVENT_CONTEXT` to `start_time`, `end_time`,
  `setting`, `location` and `other_context`; a `PARTY_PROXY` to `name` (and a
  `PARTY_RELATED` to `relationship`). A `DV_DATE_TIME` held as a typed attribute
  (`time`, `origin`, `start_time`, `expiry_time`) MUST be a node with `value`;
  at the end of a path it reads as its text, as `Q12.7d` reads a code phrase.
- **Q12.7f** *(added 2026-12-13, `A-138`)* An `ELEMENT`'s `null_flavour` MUST
  resolve to its `DV_CODED_TEXT`, so that `null_flavour/defining_code/code_string`
  reaches the code, and its `null_reason` MUST be navigable. A path ending at
  `null_flavour` names a structure, which the store's executor refuses as it
  refuses `category`, rather than matching nothing.
- **Q12.7g** *(added 2026-12-13, `A-139`)* Every `LOCATABLE` node MUST answer
  `uid` (to a `UID_BASED_ID` with `value`), `archetype_node_id`, and
  `archetype_details` (to an `ARCHETYPED` with `archetype_id/value`,
  `template_id/value` and `rm_version`), so that `c/uid/value` and
  `c/archetype_details/template_id/value` resolve.
- **Q12.7h** *(added 2026-12-13, `A-140`)* An `INTERVAL_EVENT` MUST answer `width`
  (a `DV_DURATION` node with `value`), `math_function` and `sample_count`; a
  `POINT_EVENT` answers none of them. A duration at the end of a path reads as
  its text, as `Q12.7e` reads a date-time.
- **Q12.7i** *(added 2026-12-13, `A-141`)* Every `LOCATABLE` node MUST answer
  `links` (each `LINK` to `meaning`, `type` and `target/value`) and
  `feeder_audit` (to its two `FEEDER_AUDIT_DETAILS`, with `system_id`, `time`,
  `version_id`, `location`, `provider`, `subject` and `other_details`; its item
  ids; and its `original_content`). A `DV_IDENTIFIER` MUST answer `issuer`,
  `assigner` and `type` as well as `id`.
- **Q12.7j** *(added 2026-12-14, `A-142`)* A value's own attributes MUST be
  navigable on every class that has them: a `DV_PROPORTION`'s `type` and
  `precision`; a `DV_STATE`'s `value` and `is_terminal`; a `DV_PARSABLE`'s `value`
  and `formalism`; a `DV_MULTIMEDIA`'s `media_type`, `alternate_text` and `size`;
  a `DV_PARAGRAPH`'s `items`; and a `DV_TEXT`'s `language`, `encoding` and
  `formatting`.
- **Q12.7k** *(added 2026-12-14, `A-143`)* Every public accessor of a class a path
  can stand on MUST be answered by `Node::children` under its openEHR name, or be
  listed, with its reason, in `tests/navigation_reach.rs`, which fails on an
  accessor that is neither and on a listing that has outlived its reason. A
  quantified value's `magnitude_status`, a quantity's `units_system`,
  `units_display_name` and `accuracy`, a history's `period` and `duration`, and
  an ISM transition's `reason` are navigable.
- **Q12.7l** *(added 2026-12-14, `A-144`)* Participations and references MUST be
  navigable: a context's `participations` and an entry's `other_participations`
  (each to `function`, `mode` and `performer`); an entry's `workflow_id`, a care
  entry's `guideline_id`, instruction details' `instruction_id`, and a party's
  `external_ref` (each to `namespace`, `type` and `id/value`, and a
  `LOCATABLE_REF` to `path`); a party's `identifiers`; an activity's `timing` and
  an instruction's `wf_definition` (each to `value` and `formalism`).
- **Q12.7m** *(added 2026-12-14, `A-146`)* A text's `mappings` (each `TERM_MAPPING`
  to `target`, `match` and `purpose`) and `hyperlink` MUST be navigable on a plain
  and a coded text alike, and a coded text MUST answer every `DV_TEXT`
  attribute; a multimedia value's `compression_algorithm` and
  `integrity_check_algorithm` MUST be navigable.
- **Q12.7b** The `*_unbounded` flags MUST be navigable even though they are
  derived rather than stored (`base::interval`), and so MUST `is_integral` of a
  quantity and a proportion (`A-196`, added 2026-12-31). Whether the answer is looked up
  or computed is not something a path should have to know.
- **Q12.8** A parsed path MUST print in the long predicate form and MUST
  re-parse to an equal path. Rendering MUST preserve quotes that occur in a
  name or node id, including the apostrophe in `/items["Patient's reading"]`.

## AQL

- **Q12.9** The crate MUST parse `SELECT` (with `DISTINCT` and `TOP`), aliases,
  function calls, `FROM` with `CONTAINS` / `NOT CONTAINS` / `AND` / `OR` and
  parentheses, archetype and standard predicates, `WHERE` with the comparison
  operators and `AND` / `OR` / `NOT` / `EXISTS` / `MATCHES` / `LIKE`, `$`
  parameters, `ORDER BY` with `ASC` / `DESC` (or `ASCENDING` /
  `DESCENDING`, rendered short; amended 2026-12-19, `lib:A-160`), and
  `LIMIT` / `OFFSET`.
  In an identified path, a bracket inside a quoted predicate string is part
  of the string. The lexer MUST preserve the path text and MUST report an
  unclosed predicate at its opening bracket.
- **Q12.9a** *(amended 2026-12-17: the list now names every construct of
  the AQL grammar the crate refuses, `lib:A-155`; amended 2026-12-18 twice:
  three more added, `lib:A-156`, then the `VERSION` class and a root
  predicate removed, now modelled by `Q12.9g` and `Q12.9h`; amended
  2026-12-19: the `NULL` literal added, `lib:A-160`)* Constructs the
  crate does not model — `SELECT *`, `TOP … FORWARD` and `TOP …
  BACKWARD`, the `TERMINOLOGY` function (a terminology-function subquery)
  wherever it stands, `COUNT(*)`, `COUNT(DISTINCT …)`, a `URI` or
  `TERM_CODE` outside a string or a path predicate, an archetype predicate
  with a name (`[openEHR-EHR-FOLDER.generic.v1, 'root']`), and a parameter
  standing as the whole of a predicate (`[$archetype]`), and the `NULL`
  literal wherever a value may stand — MUST be
  **refused with an error naming this requirement**, never parsed-and-ignored.
  A partially-understood query that looks fully understood is the failure
  mode. Until the amendment `TERMINOLOGY(…)` parsed as an ordinary function
  call, and the other four were refused under reasons that named no
  requirement.
- **Q12.9g** *(added 2026-12-18, at the owner's request; until then
  refused under `Q12.9a`)* The crate MUST parse `VERSION` as a class in
  `FROM`, with an optional alias and AQL's `versionPredicate`:
  `[LATEST_VERSION]`, `[ALL_VERSIONS]` (keywords, in any case), or a
  standard condition. An archetype id is not a version predicate and MUST be
  refused: a `VERSION` is not archetyped, its content is. `LATEST_VERSION`
  and `ALL_VERSIONS` are predicates only on `VERSION`; on any other class
  they are read as the start of a condition. Parsing is not executing: an
  executor that does not read versions refuses the class by name
  (`db:P6.24`). The most common refusal in the 250 queries quoted in
  EHRbase's sources (28) was this class.
- **Q12.9h** *(added 2026-12-18, at the owner's request; refused under
  `Q12.9a` from `lib:A-156` until then)* The crate MUST parse AQL's
  `identifiedPath: IDENTIFIER pathPredicate? (SYM_SLASH objectPath)?`: a
  predicate on the alias a path starts from, archetype, node-id or standard,
  with or without steps after it (`c[openEHR-EHR-COMPOSITION.x.v1]/uid`,
  `o[at0001]`, `c[name/value = $n]/uid`), in a column, in `WHERE`, under
  `EXISTS`, and in `ORDER BY`. The predicate is part of the path's tree,
  not of its text, and renders back in place. An archetype id it names MUST
  be returned by `archetype_ids()` — the list an authorisation check reads
  (`Q12.13`) — wherever the path stands, including inside another
  predicate's condition; a parameter it uses MUST be returned by
  `parameters()`. A `/` after the predicate MUST be followed directly by a
  step. The second most common refusal in EHRbase's queries (24).
- **Q12.9i** *(added 2026-12-18, `lib:A-157`)* A string literal's escapes
  MUST be read as AQL's lexer defines them (`AqlLexer.g4`, `STRING`): a
  backslash and one of `' " ? a b f n r t v` or a backslash, with C's
  meanings; a backslash, `u` and four hex digits, that code point; and one
  to three octal digits (three only when the first is `0`–`3`), that code
  point. A backslash before anything else, a short or non-hex `u` escape,
  and a surrogate MUST be refused at the backslash. A rendering writes the
  value back so that it reads as the same string.
- **Q12.9j** *(added 2026-12-19, `lib:A-163`)* A query MUST be refused,
  at the misplaced word and with an error naming this requirement, when
  `ORDER BY` follows `LIMIT` or `OFFSET` (AQL's clauses "must occur in
  the order shown": `SELECT`, `FROM`, `WHERE`, `ORDER BY`, `LIMIT`), or
  when it writes `TIMEWINDOW`, which SPECQUERY-20 removed from the language.
  Both used to be refused as "unexpected trailing input", which was true and
  told the author nothing; EHRbase's integration-test queries write both.
  Anything else after a complete query is still trailing input.
- **Q12.9f** *(added 2026-12-17, `lib:A-154`)* A comment MUST be read as
  whitespace. AQL's lexer (`AqlLexer.g4`, `COMMENT`) defines one as two
  dashes followed by a space and the rest of the line, or by a line break
  or the end of the query; nothing else is a comment, so `--5` remains two
  signs and a number (`Q12.9b`), and `--` inside a string, a path
  predicate, or an archetype id is text. A rendering carries no comment.
- **Q12.9b** *(amended 2026-08-21 — was a limitation, now a rule)* A numeric
  literal MAY carry a leading `-`, and the crate MUST parse one. `-1` and `-2.5`
  are values. An integer operand MUST represent every signed 64-bit integer
  exactly, including `-9223372036854775808`. An integer outside that range
  MUST produce a parse error at its first digit.

  **This was a stated limitation until 2026-08-21**, and the reason it stayed
  one is the reason the amendment is worth reading: `-` is also the character
  that separates the parts of an archetype id, so a sign could not simply be
  added to the number scanner. `A-27` recorded the decision as unmade.

  The decision, now made: **the sign is resolved by the parser, at a position
  where an operand is expected — never by the number scanner.** The lexer gains
  `-` as an ordinary symbol and nothing else changes there. An archetype id
  cannot be affected, because `openEHR-EHR-COMPOSITION.encounter.v1` begins with
  a letter and is therefore scanned as a **word**, which absorbs its own
  hyphens and never reaches the symbol branch. A `-` only ever stands alone
  where a word did not claim it.

  What follows from resolving it in the parser rather than the lexer:

  - `WHERE o/value/magnitude > -2.5` is a comparison against minus two point
    five — a base excess, a temperature difference, a scale scored below zero.
  - `MATCHES {-1, 0, 1}` is a three-element set, because `MATCHES` parses its
    values as operands like everything else.
  - `> -openEHR-EHR-COMPOSITION.encounter.v1` is an **error**, because a sign
    must be followed by a number. It is refused rather than read as anything.

- **Q12.9e** *(added 2026-08-21)* A rendered numeric literal MUST lex back as
  the **same kind** of literal. A real that renders without a decimal point is a
  real that comes back an integer.

  A decimal literal that overflows to infinity MUST produce a parse error at
  its first digit. Finite values, including subnormal values, MUST round-trip
  through the renderer.

  `format!("{v}")` writes `0` for `0.0` and `-0` for `-0.0`, and this lexer
  reads a run of digits with no `.` as an integer — so `Number(0.0)` round
  tripped to `Integer(0)`, a type change, which `Q12.15`'s tree equality
  forbids. It had been true since the renderer was written and was invisible
  until `Q12.9b` allowed a sign, because `-0.0` is the first value where the
  *text* also differs: `-0` reparses as `Integer(0)` and renders `0`.

  Display and not `Debug`: `Debug` for `f64` may use exponent form for extreme
  values, and `e` is not in this number scanner, so `1e300` would lex as `1`
  followed by a word. Display writes the full decimal expansion and never does
  that.

- **Q12.9d** *(added 2026-08-21)* `LIMIT` and `OFFSET` MUST refuse a signed
  literal, and MUST say so.

  They take a count, not a value, and `Q12.9b` makes `-5` lexically
  well-formed where it previously was not — so what used to be refused
  incidentally, as `unexpected character`, now has to be refused deliberately.
  A `LIMIT` that clamped `-5` to `0` would return an empty result set that looks
  like an answer (`db:P6.15`).

- **Q12.9c** *(amended 2026-12-11; until then a declared limitation, `A-30`)*
  A bracketed predicate MUST be the archetype shorthand
  (`c[openEHR-EHR-COMPOSITION.encounter.v1]`), the node-id shorthand, or a
  full condition. The node-id shorthand is AQL's `nodePredicate`: an `at` or
  `id` code (`at0001`, `at0001.1`, `id5`), alone or followed by a comma and
  a quoted name or a parameter. `c[at0001]` MUST be read as
  `c[archetype_node_id = 'at0001']`, and `c[at0001, 'x']` as
  `c[archetype_node_id = 'at0001' AND name/value = 'x']` — the same tree, so
  rendering writes the long form. *(Amended 2026-12-18, `lib:A-158`.)* The
  grammar also combines them (`nodePredicate AND nodePredicate`, `OR`), so
  inside a predicate's condition a node id standing alone as an operand —
  before `]`, `,`, `)`, `AND` or `OR` — MUST be read the same way:
  `c[at0001 or at0002, 'x']` is `c[archetype_node_id = 'at0001' OR
  archetype_node_id = 'at0002' AND name/value = 'x']`. In `WHERE` a node id
  remains a path.

  A node id MUST NOT be reported as an archetype id, and any other bare word in
  brackets MUST be refused: `archetype_ids()` is what the authorisation check
  of `Q12.13` reads, and a word promoted to an archetype id there is a
  permission decision about something that does not exist. The code must be
  lower case, as the grammar's `AT_CODE` and `ID_CODE` write it; the other
  forms of `nodePredicate` (a term code or an archetype id after the comma) are
  refused.

- **Q12.10** The crate MUST NOT execute AQL (`S1.5`), and no API may return
  anything shaped like a result set.
- **Q12.11** Keywords MUST be case-insensitive.
- **Q12.12** A parse failure MUST report a byte offset.
- **Q12.13** The archetype ids, aliases, and parameters a query touches MUST be
  enumerable **before** it runs. That is what an authorisation check needs.
- **Q12.14** *(amended 2026-12-19, `lib:A-163`: the `AS`-name case)* A
  static check MUST report a path rooted at an alias that `FROM`
  does not bind. This includes paths inside nested function arguments in
  `SELECT` and `WHERE` and every operand of a `MATCHES` set. When the root
  is a `SELECT` column's `AS` name, the report MUST say so: an `AS` name
  labels a result column and does not root a path, and `WHERE uid = …` after
  `AS uid` is the SQL habit that writes it.
  This is the error AQL's syntax makes easiest to write — rename
  a class alias and miss one `SELECT` column — and hardest to see, because such
  a query is syntactically perfect and returns nothing.
- **Q12.15** *(amended 2026-08-21)* A parsed query MUST render to text that
  re-parses to an **equal** query — the same tree, not merely one that parses.

  "Equivalent" was the original word and it was too weak to be checkable. The
  `FROM` renderer emitted `(a CONTAINS b OR c)` for `Or(Contains(a, b), c)`, and
  that text re-parses cleanly into `Contains(a, Or(b, c))` — *a containing
  either b or c*, where the caller wrote *either (a containing b) or c*. Both
  are valid queries over different records, so "it re-parses" was satisfied and
  the caller's query had still been rewritten. See [`audit.md`](audit.md)
  **A-37**.

- **Q12.15a** *(added 2026-08-21)* The renderer MUST emit whatever parentheses
  the grammar needs to reproduce the tree it was given.

  `FROM` puts `CONTAINS`, `AND` and `OR` at one precedence level. Each
  takes the rest of its group as its right operand. Only a compound **left**
  operand needs parentheses. For example, `(EHR e CONTAINS COMPOSITION c)
  OR SECTION s` retains its grouping, while `EHR e CONTAINS (COMPOSITION c
  OR SECTION s)` renders as `EHR e CONTAINS COMPOSITION c OR SECTION s`.

- **Q12.15c** *(added 2026-12-03, stack budget amended 2026-12-29)* The parser MUST refuse a query whose `FROM`
  tree or condition tree is more than 128 nodes high, or whose grouping
  parentheses nest more than 128 deep, so that untrusted text cannot exhaust
  the stack. It MUST bound the two **separately**: a rendering carries
  parentheses its author did not write (`Q12.15a`), and one shared budget
  refused the rendering of a query it had accepted, breaking `Q12.15`
  (`A-88`). At the limits the parser MUST parse, render and reparse within
  1 MiB of stack in an optimised build and 2 MiB in an unoptimised build.
  Exercise the limits together, including a grouped class predicate at the
  end of a grouped `FROM` chain. The renderer adds at most one level of
  parentheses per tree level, so every accepted query's rendering is accepted.

- **Q12.15b** *(added 2026-08-21)* Lexing a string literal MUST preserve it
  exactly, and rendering one MUST escape whatever the lexer treats as special.

  The lexer copied the literal one **byte** at a time into a `String`, widening
  each UTF-8 byte to its own `char`: `'Müller'` lexed to `'MÃ¼ller'`, and a
  `WHERE` against it matched nobody. The query parsed, checked clean, and was
  about a different string — there was nothing for a caller to notice. Scanning
  by byte is still correct, because the only bytes the lexer examines are ASCII
  delimiters and an ASCII byte never occurs inside a multi-byte sequence; what
  was wrong was copying by byte.

  Rendering escapes `'` and `\` and nothing else, because the lexer's rule is
  "a backslash introduces the next character literally" rather than a C-style
  table — so a rendered `\n` would mean the letter `n`.
