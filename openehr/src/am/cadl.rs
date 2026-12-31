//! A minimal cADL parser: `definition`'s own grammar rule, `c_complex_object`,
//! and nothing else.
//!
//! # This is not `K15.5`, and does not claim to be
//!
//! `K15.5` requires the crate to parse **ADL 2** into the AOM2 model in full:
//! header, specialisation, language, description, definition, rules,
//! terminology, and annotations. [`parse_definition`] reads only the
//! `definition` section's own body — one `c_complex_object`
//! (`openEHR/adl-antlr`, `cadl2.g4`) — and cannot build an [`crate::am::Archetype`],
//! which also needs `terminology` (a node id `[at0004]` means nothing without
//! the term it names) and, to be checked at all, the rest of the header.
//! `spec/audit.md`'s **A-40** residual already scopes the full grammar at
//! several weeks of work; this is the smallest slice of it that is real —
//! not a toy subset invented for this parser, but the actual grammar for the
//! actual constraint tree, with the actual node kinds this crate does not yet
//! model refused by name rather than silently accepted or dropped.
//!
//! # What this parser refuses, and why each one is a real boundary
//!
//! Every refusal below names the construct; none is a silent skip
//! (`K15.6`), and none resynchronises past what it could not parse
//! (`K15.7`) — a `CadlError` stops the parse where it happens.
//!
//! - **`C_ATTRIBUTE_TUPLE`** (`[units, magnitude] matches { [...], ... }`)
//!   is implemented (`A-67`), wired to [`crate::am::CAttributeTuple`]
//!   (`A-50`). Its own row items (`c_primitive_tuple_item`) are always the
//!   unwrapped shorthand — the grammar gives a tuple row no room for a
//!   wrapping `rm_type_id` — so an interval item like `{|0..300|}` relies
//!   on the unwrapped interval's kind being decided by its first bound's
//!   token (`A-72`, a few bullets below), which it is.
//! - **`C_ARCHETYPE_ROOT`** (`use_archetype`) and **`C_COMPLEX_OBJECT_PROXY`**
//!   (`use_node`) are fully implemented: the former's `archetype_ref`
//!   (`ARCHETYPE_HRID` or `ARCHETYPE_REF`) is reconstructed by slicing the
//!   source between two token boundaries rather than lexed atomically (see
//!   [`super::cadl_lexer::Lexer::text_since`]'s own documentation for why),
//!   and the latter's trailing `ADL_PATH` is read as raw, un-tokenized text
//!   up to the next whitespace ([`super::cadl_lexer::Lexer::read_raw_path`]).
//! - **`ARCHETYPE_SLOT`** (`allow_archetype`) is implemented for the
//!   unrestricted form and for `include`/`exclude` assertions shaped
//!   `bound_path SYM_MATCHES CONTAINED_REGEXP` (`A-66`) — the shape every
//!   real `ARCHETYPE_SLOT` assertion this repository has found actually
//!   uses, and for `closed` (`A-73`): its grammar production carries no
//!   `c_occurrences` at all, which was a refusal while
//!   [`crate::am::ArchetypeSlot`] could only hold a stated interval and is
//!   a plain `None` since `A-71` made `occurrences` optional on every
//!   `C_OBJECT`. An assertion
//!   richer than the one shape above — a boolean operator, a quantifier, a
//!   function call, or even the same `constraint_expr`'s own
//!   `'{' c_inline_primitive_object '}'` alternative — is refused by name
//!   ([`parse_slot_assertion`]'s own
//!   documentation): the full BEOM `boolean_expr` grammar (`K15.10`) is not
//!   implemented, and this crate makes no claim to have implemented more of
//!   it than the one slice that is real.
//! - **A real number with a leading zero** (`007.5`) — ADL allows one and a
//!   JSON number, which is what [`crate::base::Real`] holds, does not. A
//!   declared departure (`K15.6`, `A-169`).
//! - **`default_value`** (`_default = <...>`) — needs the ODIN grammar,
//!   which this parser does not implement any part of.
//! - **A `C_STRING` regex** (`CONTAINED_REGEXP`, `{/…/}` or `{^…^}`) is now
//!   recognised (`A-66`), both as `c_attribute`'s own shorthand — an
//!   unwrapped `C_STRING` whose `list` holds the delimited pattern
//!   (`A-63`'s single-list shape) — and inside an `ARCHETYPE_SLOT`
//!   assertion above.
//! - **A temporal `*_CONSTRAINT_PATTERN`** (`yyyy-mm-??`, `??:??:??`,
//!   `yyyy-mm-ddThh:mm:ss`, `PnYnMnD`) is now recognised for all four
//!   kinds (`A-75`), wrapped or unwrapped, carried as
//!   [`crate::am::CPrimitive::Date::pattern`] and its siblings —
//!   **carried, not applied**: [`crate::am::validate`] reports a node
//!   governed by one unchecked until a real pattern-matching
//!   implementation exists.
//! - **More than one `C_INTEGER`/`C_REAL`/temporal range** (`|0..10|,
//!   |20..30|`) — [`crate::am::CPrimitive::Integer`] and its siblings hold
//!   one `Option<Interval<_>>` each, not a list of them; AOM2 itself allows
//!   several disjoint ranges, and representing that is a shape change to
//!   those variants this parser does not make on its own.
//! - **An unwrapped interval's kind is decided, not refused** (`A-72`).
//!   `A-67` refused `attr matches {|0..100|}` as undecidable between
//!   `C_INTEGER` and `C_REAL` without a wrapping type name; `odin_values.g4`
//!   decides it by token — `integer_interval_value` is built from `INTEGER`
//!   bounds, `real_interval_value` from `REAL` — so this parser reads the
//!   first bound's token ([`super::cadl_lexer::Lexer::peek_interval_bound`])
//!   and dispatches. A bound mixing the kinds (`|0..100.0|`) is refused by
//!   name, as the grammar refuses it. An **unwrapped temporal interval**
//!   (`|2024-01-01..2024-12-31|`, `|PT0S..PT1H|`) takes its kind (date,
//!   time, date-time, or duration) from its first bound's shape, as an
//!   unwrapped temporal value does (`A-149`; refused by name before).
//! - **The `+/-` interval spelling** (`|5 +/- 1|`) is refused by name; the
//!   range (`|lower..upper|`, either end optionally open with `>`/`<`) and
//!   the relop form (`|>=0.0|`, `|<10|`, `|5|`; `A-74`) are both read, for
//!   numbers and, since `A-148`, for the four temporal kinds (`|>=PT0S|`). No
//!   corpus file uses `+/-`; 134 use `|>=0.0|`. A duration pattern narrowed
//!   by a range or a value (`PWD/|PT0S..P50W|`, `c_duration` alone) is read
//!   too (`A-148`).
//! - **`matches {*}`** is read as no constraint, on objects and attributes, though
//!   it is not in `cadl2.g4`. ADL 2 deprecates it and recommends that parsers
//!   accept it (`A-199`).
//!
//! # Some literals need their own lexer scan
//!
//! `2024-01-01`, `12:30:00`, and `P1Y2M` all contain `-`/`:`, which
//! [`super::cadl_lexer::Lexer`]'s ordinary word-scanner treats as `Symbol`s
//! (needed for archetype identifiers and interval syntax elsewhere), so
//! none of the four temporal kinds could be parsed at all until `A-65`
//! added [`super::cadl_lexer::Lexer::read_iso8601`] — a second, dedicated
//! scan reached only from [`expect_temporal`],
//! where a temporal literal is grammatically expected, never from the
//! ordinary tokenizer, so there is no ambiguity with a plain
//! `INTEGER`/`REAL` for it to resolve.
//!
//! `CONTAINED_REGEXP` (`{/…/}`, `{^…^}`) needs the same treatment for a
//! different reason: its body may contain almost any character —
//! `,`, `"`, even a bare `{` — none of which the ordinary tokenizer could
//! ever treat as part of one token. `A-66` added
//! [`super::cadl_lexer::Lexer::try_read_contained_regexp`], reached from
//! both `c_attribute_def`'s own shorthand and
//! [`parse_slot_assertion`], each already
//! committed to expecting one by grammar position before calling it —
//! `try_`, not `expect_`, only because a bare `{` is ambiguous with an
//! ordinary `{c_objects}` block until the character after it is seen.
//!
//! # Occurrences: stated, or carried unstated — never guessed
//!
//! AOM2's `C_OBJECT.occurrences` is `0..1`; `Void` means
//! `effective_occurrences()` — lower bound `0`, upper bound the owning
//! `C_ATTRIBUTE`'s cardinality upper bound if it has one, else the
//! Reference Model's own multiplicity for that attribute. Every
//! [`crate::am::CObject`] variant stores `occurrences` as
//! `Option<MultiplicityInterval>` (`A-71`, `K15.32`; before it, only
//! [`crate::am::CComplexObjectProxy`] could, `A-54`), and this parser
//! carries an omitted one as `None` — neither refused, as it was before
//! `A-71`, nor filled in, since a round trip must not invent what the
//! author omitted (`K15.3`) and specialisation reads "set" as "overrides"
//! (`K15.13`). [`crate::am::CObject::effective_occurrences`] infers the
//! value from the owning attribute when asked. Two nodes are different: the
//! definition's own root, which AOM2 fixes at exactly one and which has no
//! owning attribute, is stated as [`crate::am::ROOT_OCCURRENCES`] when
//! omitted; and a `use_node`'s `None` means `use_target_occurrences()`, a
//! deferral to the target in the flat definition (`K15.32`).
//! The corpus run that motivated this (`openehr/spec/corpus.md`) found the
//! old refusal to be two thirds of every refusal over 1,972 real files.
//!
//! # Container or single
//!
//! An attribute whose text states `cardinality matches {...}` is a container.
//! One that does not is a container if openEHR's Reference Model makes it one
//! ([`CAttribute::multiple`], `K15.39`), and otherwise single-valued. ADL 2 says
//! a missing `cardinality` always means a single value; AOM2 and openEHR's own
//! archetypes do not (`spec/ambiguities.md`). A child of a single-valued
//! attribute that states an upper bound above 1 is refused (`VACSO`).
//!
//! A class of another model is not in the table, so its attributes are
//! single-valued unless they say otherwise. So is `content`, `data` or `reason`
//! on a longer differential path: each is a container in one class and not in
//! another, and which class it is only flattening can tell (`K15.11`).

use super::archetype_hrid::is_identifier;
use super::cadl_lexer::{Lexer, Token};
use super::rm_containers::{is_always_a_container, is_container};
use super::{
    ArchetypeSlot, CArchetypeRoot, CAttribute, CAttributeTuple, CComplexObject,
    CComplexObjectProxy, CObject, Cardinality, MultiplicityInterval, NodeIdSyntax,
    ROOT_OCCURRENCES, SiblingOrder,
};
use crate::am::{CPrimitive, CPrimitiveObject, CPrimitiveTuple, ConstraintStatus, PrimitiveValue};
use crate::base::{Date, DateTime, Duration, Interval, Real, SemanticOrd, Time};
use core::str::FromStr;

/// A failure to parse cADL — a construct outside this parser's scope (see
/// the module documentation for the boundary), or malformed text.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("cADL error at offset {offset}: {reason}")]
pub struct CadlError {
    /// Byte offset into the source where parsing stopped.
    pub offset: usize,
    /// What was expected, or what was found and is not supported.
    pub reason: String,
}

impl CadlError {
    pub(super) fn at(offset: usize, reason: impl Into<String>) -> Self {
        Self {
            offset,
            reason: reason.into(),
        }
    }
}

/// Parses a `definition` section's own body — one `c_complex_object` — into
/// a [`CComplexObject`]. See the module documentation for exactly what this
/// does and does not implement, and why.
///
/// # Errors
///
/// Returns [`CadlError`] naming the offset and the construct, at the first
/// point the source uses anything outside this parser's scope, or is
/// malformed. Never a partial tree (`K15.7`).
///
/// # Examples
///
/// ```
/// use openehr::am::parse_definition;
///
/// let definition = parse_definition(
///     r#"OBSERVATION[id1] matches {
///         data matches {
///             HISTORY[id2] matches {
///                 events cardinality matches {1..*; unordered} matches {
///                     EVENT[id3] occurrences matches {0..1}
///                 }
///             }
///         }
///     }"#,
/// )?;
/// assert_eq!(definition.rm_type_name(), "OBSERVATION");
/// assert_eq!(definition.node_id(), Some("id1"));
/// assert_eq!(definition.attributes()[0].rm_attribute_name(), "data");
///
/// // Outside this parser's scope: refused by name, never skipped (`K15.6`).
/// let default_value = "CLUSTER[id1] matches { _default = <1> }";
/// assert!(parse_definition(default_value).is_err_and(|e| e.reason.contains("default_value")));
/// // Malformed: the refusal names where reading stopped.
/// let unclosed = parse_definition("CLUSTER[id1] matches {").unwrap_err();
/// assert_eq!(unclosed.offset, "CLUSTER[id1] matches {".len());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn parse_definition(source: &str) -> Result<CComplexObject, CadlError> {
    let mut lexer = Lexer::new(source);
    let root = c_complex_object(&mut lexer, true)?;
    if !lexer.at_end() {
        return Err(CadlError::at(
            lexer.offset(),
            "unexpected content after the definition's root object",
        ));
    }
    Ok(root)
}

// ---------------------------------------------------------------------
// Token-level helpers
// ---------------------------------------------------------------------

pub(super) fn expect_symbol(lexer: &mut Lexer<'_>, want: char) -> Result<(), CadlError> {
    let offset = lexer.offset();
    match lexer.next() {
        Some(Token::Symbol(c)) if c == want => Ok(()),
        Some(other) => Err(CadlError::at(
            offset,
            format!("expected `{want}`, found {other}"),
        )),
        None => Err(CadlError::at(
            offset,
            format!("expected `{want}`, found end of input"),
        )),
    }
}

pub(super) fn consume_symbol_if(lexer: &mut Lexer<'_>, want: char) -> bool {
    if matches!(lexer.peek(), Some(Token::Symbol(c)) if c == want) {
        lexer.next();
        true
    } else {
        false
    }
}

fn expect_dotdot(lexer: &mut Lexer<'_>) -> Result<(), CadlError> {
    let offset = lexer.offset();
    match lexer.next() {
        Some(Token::DotDot) => Ok(()),
        Some(other) => Err(CadlError::at(
            offset,
            format!("expected `..`, found {other}"),
        )),
        None => Err(CadlError::at(offset, "expected `..`, found end of input")),
    }
}

pub(super) fn peek_keyword(lexer: &mut Lexer<'_>, want: &str) -> bool {
    matches!(lexer.peek(), Some(Token::Word(w)) if w.eq_ignore_ascii_case(want))
}

/// Reads `matches` in any of its three spellings, where one comes next.
pub(super) fn take_matches(lexer: &mut Lexer<'_>) -> bool {
    let found = ["matches", "is_in", "∈"]
        .into_iter()
        .any(|word| peek_keyword(lexer, word));
    if found {
        lexer.next();
    }
    found
}

fn expect_matches(lexer: &mut Lexer<'_>) -> Result<(), CadlError> {
    if take_matches(lexer) {
        return Ok(());
    }
    expect_keyword(lexer, "matches")
}

fn expect_keyword(lexer: &mut Lexer<'_>, want: &str) -> Result<(), CadlError> {
    let offset = lexer.offset();
    match lexer.next() {
        Some(Token::Word(w)) if w.eq_ignore_ascii_case(want) => Ok(()),
        Some(other) => Err(CadlError::at(
            offset,
            format!("expected `{want}`, found {other}"),
        )),
        None => Err(CadlError::at(
            offset,
            format!("expected `{want}`, found end of input"),
        )),
    }
}

pub(super) fn expect_word(lexer: &mut Lexer<'_>, what: &'static str) -> Result<String, CadlError> {
    let offset = lexer.offset();
    match lexer.next() {
        Some(Token::Word(w)) => Ok(w),
        Some(other) => Err(CadlError::at(
            offset,
            format!("expected {what}, found {other}"),
        )),
        None => Err(CadlError::at(
            offset,
            format!("expected {what}, found end of input"),
        )),
    }
}

/// `rm_type_id: ALPHA_UC_ID ( '<' rm_type_id (',' rm_type_id)* '>' )?`.
///
/// `A-150`: the generic form (`DV_INTERVAL<DV_COUNT>`, `LIST<DV_TEXT>`) is
/// read and kept whole, with no spaces, as AOM2's own `rm_type_name` keeps
/// it. It was refused by name before, in 108 corpus files. The parameters are
/// read in a loop, not by recursion, so no nesting depth can overflow the
/// stack (`A-98`'s lesson); `open` counts the brackets still open, and a
/// `<` is accepted only straight after a name, so `A<B><C>` is refused.
pub(super) fn expect_rm_type_id(lexer: &mut Lexer<'_>) -> Result<String, CadlError> {
    let mut name = expect_word(lexer, "an RM type name")?;
    let mut open = 0_usize;
    let mut after_name = true;
    loop {
        if after_name && consume_symbol_if(lexer, '<') {
            open += 1;
            name.push('<');
        } else if open == 0 {
            return Ok(name);
        } else if after_name && consume_symbol_if(lexer, ',') {
            name.push(',');
        } else {
            expect_symbol(lexer, '>')?;
            name.push('>');
            open -= 1;
            after_name = false;
            continue;
        }
        name.push_str(&expect_word(lexer, "an RM type name")?);
        after_name = true;
        // `C_DV_QUANTITY < property = <…> list = <…> >` is ADL 1.4's
        // embedded ODIN block for a domain type, not a type parameter: a
        // `<` then a name then `=`. Before `A-150` it was refused under
        // the generic-parameter message, a wrong name (`K15.6`); this names
        // it (36 corpus files).
        if matches!(lexer.peek(), Some(Token::Symbol('='))) {
            return Err(CadlError::at(
                lexer.offset(),
                "ADL 1.4's embedded ODIN block for a domain type (`C_DV_QUANTITY < property = <…> >`) \
                 is not implemented by this parser",
            ));
        }
    }
}

pub(super) fn expect_node_id(lexer: &mut Lexer<'_>) -> Result<String, CadlError> {
    let offset = lexer.offset();
    let code = expect_word(lexer, "an id-, at-, or ac-code")?;
    if NodeIdSyntax::of(&code).is_none() {
        return Err(CadlError::at(
            offset,
            format!("`{code}` is not a valid id-, at-, or ac-code"),
        ));
    }
    Ok(code)
}

/// [`expect_node_id`], specialised to `use_archetype`'s own
/// `'[' ID_CODE ',' archetype_ref ']'` shape, so its refusal names the
/// right problem rather than a technically-true but unhelpful one.
///
/// ADL 1.5's `use_archetype` omits the id code entirely —
/// `[CIMI-CORE-CLUSTER.something.v1]`, no comma anywhere before the
/// closing `]` — and this lexer's word-scanner stops at `-`
/// ([`Lexer::text_since`]'s own documentation), so the first word read
/// here is `CIMI`, which [`NodeIdSyntax::of`] correctly rejects. Reporting
/// that verbatim ("`CIMI` is not a valid id-, at-, or ac-code") is
/// accurate and useless: `CIMI` was never meant to be one. Corpus run 1
/// found this by name (candidate 3, `openehr/spec/corpus.md`) and it stayed
/// open through run 6 unfixed.
///
/// The fix distinguishes the two cases by looking for the comma ADL 2's
/// grammar requires: a clone of the lexer scans ahead (cheap — both its
/// fields are `&str`) to the next top-level `,` or `]` without consuming
/// the real lexer's position, since deciding which message to write must
/// not itself change what gets parsed.
fn expect_use_archetype_node_id(lexer: &mut Lexer<'_>) -> Result<String, CadlError> {
    let offset = lexer.offset();
    let code = expect_word(lexer, "an id-, at-, or ac-code")?;
    if NodeIdSyntax::of(&code).is_none() {
        // `while let`, not `loop`/`match`, for the same reason
        // `expect_archetype_ref`'s own lookahead loop just above is one:
        // the loop's *own* exit condition is running out of tokens, not an
        // arm inside it that a mutation could delete — cargo-mutants
        // deleting `Some(']') | None => break false` here once hung the
        // whole run for its full timeout instead of failing (found testing
        // this very function, mirroring CI run 33775455452's own finding).
        let mut probe = lexer.clone();
        let mut has_comma = false;
        while let Some(token) = probe.next() {
            if matches!(token, Token::Symbol(',')) {
                has_comma = true;
                break;
            }
            if matches!(token, Token::Symbol(']')) {
                break;
            }
        }
        if has_comma {
            return Err(CadlError::at(
                offset,
                format!("`{code}` is not a valid id-, at-, or ac-code"),
            ));
        }
        return Err(CadlError::at(
            offset,
            "expected an id code before the archetype reference, found none -- \
             ADL 1.5's `use_archetype` omits it; this parser implements ADL 2's \
             `use_archetype rm_type_id '[' ID_CODE ',' archetype_ref ']'`",
        ));
    }
    Ok(code)
}

pub(super) fn expect_signed_integer(lexer: &mut Lexer<'_>) -> Result<i64, CadlError> {
    let offset = lexer.offset();
    let negative = consume_symbol_if(lexer, '-');
    if !negative {
        consume_symbol_if(lexer, '+');
    }
    match lexer.next() {
        Some(Token::Integer(n)) => n
            .parse::<i64>()
            .map(|v| if negative { -v } else { v })
            .map_err(|_| CadlError::at(offset, format!("`{n}` does not fit an INTEGER"))),
        Some(other) => Err(CadlError::at(
            offset,
            format!("expected an integer, found {other}"),
        )),
        None => Err(CadlError::at(
            offset,
            "expected an integer, found end of input",
        )),
    }
}

/// `real_value`, accepting an `INTEGER`-shaped token too (`|0..100.0|`'s
/// `0`) — `REAL` strictly requires a `.`, but nothing about a whole-number
/// bound in a real-valued range is meaningless, and refusing it would
/// refuse real archetype text over a lexical technicality this parser does
/// not need to enforce.
fn expect_signed_real(lexer: &mut Lexer<'_>) -> Result<Real, CadlError> {
    let offset = lexer.offset();
    let negative = consume_symbol_if(lexer, '-');
    if !negative {
        consume_symbol_if(lexer, '+');
    }
    let text = match lexer.next() {
        Some(Token::Real(n) | Token::Integer(n)) => n,
        Some(other) => {
            return Err(CadlError::at(
                offset,
                format!("expected a real number, found {other}"),
            ));
        }
        None => {
            return Err(CadlError::at(
                offset,
                "expected a real number, found end of input",
            ));
        }
    };
    let text = if negative { format!("-{text}") } else { text };
    match Real::from_str(&text) {
        Ok(real) => Ok(real),
        Err(_) => Err(CadlError::at(
            offset,
            format!(
                "`{text}` has a leading zero, which ADL allows in a REAL and this parser \
                 refuses: no JSON number has one, and dropping it would change the text \
                 (K15.6)"
            ),
        )),
    }
}

/// What a constructor built, or its refusal placed at `offset` and named.
///
/// Every node this parser builds goes through here. Some constructors check what
/// the parser has already checked (a node id read by [`expect_node_id`], say), so
/// their refusal cannot happen today. One function for all of them means the
/// refusal is written once and is run by the ones that can refuse, instead of an
/// arm at each call that no input reaches (`W-23`).
pub(super) fn built<T, E: std::fmt::Display>(
    offset: usize,
    kind: &str,
    result: Result<T, E>,
) -> Result<T, CadlError> {
    match result {
        Ok(node) => Ok(node),
        Err(error) => Err(CadlError::at(offset, format!("invalid {kind}: {error}"))),
    }
}

/// Refuses a sub-parser that answered `Ok` and read nothing.
///
/// Both callers loop on their sub-parser until `}`, so one that did not advance
/// would be asked about the same text forever. Neither can do that today:
/// cargo-mutants reached it by replacing a body with a constant, and the job hung
/// for its full timeout instead of failing (CI run 33775455452). Its own function
/// so that a test can hand it a parser that stood still (`W-23`).
pub(super) fn expect_progress(before: usize, after: usize, what: &str) -> Result<(), CadlError> {
    if after == before {
        return Err(CadlError::at(before, format!("{what} consumed no input")));
    }
    Ok(())
}

// ---------------------------------------------------------------------
// c_complex_object, c_attribute, c_objects
// ---------------------------------------------------------------------

/// `c_complex_object: rm_type_id '[' (ROOT_ID_CODE|ID_CODE) ']' c_occurrences?
/// ( SYM_MATCHES '{' c_attribute_def+ default_value? '}' )? ;`
fn c_complex_object(lexer: &mut Lexer<'_>, is_root: bool) -> Result<CComplexObject, CadlError> {
    let rm_type_name = expect_rm_type_id(lexer)?;
    expect_symbol(lexer, '[')?;
    let node_id = expect_node_id(lexer)?;
    expect_symbol(lexer, ']')?;
    let occurrences = parse_occurrences(lexer, is_root)?;

    let (attributes, attribute_tuples) = object_body(lexer, &rm_type_name)?;

    CComplexObject::new(rm_type_name, Some(node_id), occurrences, attributes)
        .map(|c| c.with_attribute_tuples(attribute_tuples))
        .map_err(|e| CadlError::at(lexer.offset(), format!("invalid C_COMPLEX_OBJECT: {e}")))
}

/// `( SYM_MATCHES '{' c_attribute_def+ default_value? '}' )?`, the attributes of an
/// object of class `owner`.
fn object_body(
    lexer: &mut Lexer<'_>,
    owner: &str,
) -> Result<(Vec<CAttribute>, Vec<CAttributeTuple>), CadlError> {
    let (mut attributes, mut tuples) = (Vec::new(), Vec::new());
    if !starts_body(lexer) {
        return Ok((attributes, tuples));
    }
    expect_symbol(lexer, '{')?;
    while !consume_symbol_if(lexer, '}') {
        if peek_keyword(lexer, "_default") {
            return Err(CadlError::at(
                lexer.offset(),
                "default_value (`_default = <...>`) is not implemented by this parser",
            ));
        }
        match c_attribute_def(lexer, owner)? {
            AttributeDef::Attribute(attribute) => attributes.push(attribute),
            AttributeDef::Tuple(tuple) => tuples.push(tuple),
        }
    }
    Ok((attributes, tuples))
}

/// Whether `matches` or `is_in` comes next with constraints after it, and reads
/// that word. `matches {*}`, ADL 1.4's way to say that anything will do, is read
/// whole and has none: "it is recommended that parsers silently accept this form"
/// (ADL 2, *Any Type Constraint*; `A-199`).
fn starts_body(lexer: &mut Lexer<'_>) -> bool {
    if !take_matches(lexer) {
        return false;
    }
    let mut ahead = lexer.clone();
    let any = ['{', '*', '}']
        .into_iter()
        .all(|symbol| consume_symbol_if(&mut ahead, symbol));
    if any {
        *lexer = ahead;
    }
    !any
}

/// Reads `c_occurrences?`, applying the rule the module documentation
/// states: the root defaults to [`ROOT_OCCURRENCES`] when absent — AOM2
/// fixes it at exactly one and there is no owning attribute to infer from
/// — and any other node with it absent is carried as `None`, AOM2's own
/// `Void`, for [`crate::am::CObject::effective_occurrences`] to infer from
/// the owning attribute when asked (`A-71`, `K15.32`). Nothing is guessed
/// here: the stated/unstated distinction survives the parse.
fn parse_occurrences(
    lexer: &mut Lexer<'_>,
    is_root: bool,
) -> Result<Option<MultiplicityInterval>, CadlError> {
    let stated = parse_optional_occurrences(lexer)?;
    Ok(match (stated, is_root) {
        (None, true) => Some(ROOT_OCCURRENCES),
        (stated, _) => stated,
    })
}

/// `multiplicity: INTEGER | '*' | INTEGER '..' ( INTEGER | '*' ) ;`
pub(super) fn parse_multiplicity(lexer: &mut Lexer<'_>) -> Result<MultiplicityInterval, CadlError> {
    let offset = lexer.offset();
    let (lower, upper) = match lexer.next() {
        Some(Token::Symbol('*')) => (0, None),
        Some(Token::Integer(n)) => {
            let lower: u32 = n.parse().map_err(|_| {
                CadlError::at(offset, format!("`{n}` does not fit a multiplicity bound"))
            })?;
            if matches!(lexer.peek(), Some(Token::DotDot)) {
                lexer.next();
                let upper_offset = lexer.offset();
                match lexer.next() {
                    Some(Token::Symbol('*')) => (lower, None),
                    Some(Token::Integer(u)) => {
                        let upper: u32 = u.parse().map_err(|_| {
                            CadlError::at(
                                upper_offset,
                                format!("`{u}` does not fit a multiplicity bound"),
                            )
                        })?;
                        (lower, Some(upper))
                    }
                    Some(other) => {
                        return Err(CadlError::at(
                            upper_offset,
                            format!("expected an integer or `*`, found {other}"),
                        ));
                    }
                    None => {
                        return Err(CadlError::at(
                            upper_offset,
                            "expected an integer or `*`, found end of input",
                        ));
                    }
                }
            } else {
                (lower, Some(lower))
            }
        }
        Some(other) => {
            return Err(CadlError::at(
                offset,
                format!("expected a multiplicity (an integer, `*`, or a range), found {other}"),
            ));
        }
        None => {
            return Err(CadlError::at(
                offset,
                "expected a multiplicity, found end of input",
            ));
        }
    };
    MultiplicityInterval::new(lower, upper).map_err(|e| CadlError::at(offset, e.to_string()))
}

/// `existence: INTEGER | INTEGER '..' INTEGER ;` — no `*`.
pub(super) fn parse_existence(lexer: &mut Lexer<'_>) -> Result<MultiplicityInterval, CadlError> {
    let offset = lexer.offset();
    let lower_i = expect_signed_integer(lexer)?;
    let lower = u32::try_from(lower_i)
        .map_err(|_| CadlError::at(offset, "an existence bound must not be negative"))?;
    let interval = if matches!(lexer.peek(), Some(Token::DotDot)) {
        lexer.next();
        let upper_offset = lexer.offset();
        let upper_i = expect_signed_integer(lexer)?;
        let upper = u32::try_from(upper_i)
            .map_err(|_| CadlError::at(upper_offset, "an existence bound must not be negative"))?;
        MultiplicityInterval::new(lower, Some(upper))
    } else {
        MultiplicityInterval::new(lower, Some(lower))
    };
    interval.map_err(|e| CadlError::at(offset, e.to_string()))
}

/// `cardinality: multiplicity ( multiplicity_mod multiplicity_mod? )? ;`
pub(super) fn parse_cardinality(lexer: &mut Lexer<'_>) -> Result<Cardinality, CadlError> {
    let interval = parse_multiplicity(lexer)?;
    let mut cardinality = Cardinality::new(interval);
    for _ in 0..2 {
        if !consume_symbol_if(lexer, ';') {
            break;
        }
        let offset = lexer.offset();
        match lexer.next() {
            Some(Token::Word(w)) if w.eq_ignore_ascii_case("ordered") => {
                cardinality = cardinality.ordered();
            }
            Some(Token::Word(w)) if w.eq_ignore_ascii_case("unordered") => {}
            Some(Token::Word(w)) if w.eq_ignore_ascii_case("unique") => {
                cardinality = cardinality.unique();
            }
            Some(other) => {
                return Err(CadlError::at(
                    offset,
                    format!("expected `ordered`, `unordered`, or `unique`, found {other}"),
                ));
            }
            None => {
                return Err(CadlError::at(
                    offset,
                    "expected `ordered`, `unordered`, or `unique`, found end of input",
                ));
            }
        }
    }
    Ok(cardinality)
}

/// The two kinds of child a `C_COMPLEX_OBJECT`'s own `matches {...}` block
/// can name — `c_attribute_def: c_attribute | c_attribute_tuple ;` — kept
/// distinct here because [`CComplexObject`] itself holds them in two
/// separate fields (`attributes`, `attribute_tuples`), not one list.
enum AttributeDef {
    Attribute(CAttribute),
    Tuple(CAttributeTuple),
}

/// `c_attribute_def: c_attribute | c_attribute_tuple ;` — a leading `[`
/// means the tuple form, dispatched to [`c_attribute_tuple`]: nothing in
/// `c_attribute` (`ADL_PATH | rm_attribute_id`) starts with `[`, so this
/// is exact, not a guess.
///
/// `c_attribute: (ADL_PATH | rm_attribute_id) c_existence? c_cardinality?
/// ( SYM_MATCHES ( '{' c_objects '}' | CONTAINED_REGEXP) )? ;`. An
/// `ADL_PATH` is an attribute in differential form — `/data/events
/// cardinality matches {2..8; ordered}` in a specialised archetype — and is
/// one whitespace-bounded run containing `/`, which a bare
/// `rm_attribute_id` never is; so the choice is exact. The path is split at
/// its last `/`: the tail is the attribute, the head is AOM2's
/// `differential_path` (`A-70`).
///
/// Before `A-70` the lexer's own fallback made `/` a one-character "word"
/// and this parser accepted it as an attribute name, so a differential
/// path mis-parsed into several attributes and was refused later as a
/// `VOKU` duplicate — a refusal naming the wrong thing (`K15.6`). Now a
/// name that is not an `IDENTIFIER` is refused by name here.
fn c_attribute_def(lexer: &mut Lexer<'_>, owner: &str) -> Result<AttributeDef, CadlError> {
    let before = lexer.offset();
    let def = c_attribute_def_inner(lexer, owner)?;
    // Both callers loop on this function until `}`.
    expect_progress(before, lexer.offset(), "a C_ATTRIBUTE definition")?;
    Ok(def)
}

/// Refuses an attribute name that is not an `rm_attribute_id`, by name (`K15.6`).
pub(super) fn expect_attribute_name(offset: usize, name: &str) -> Result<(), CadlError> {
    if !is_identifier(name) {
        return Err(CadlError::at(
            offset,
            format!(
                "`{name}` is not an attribute name (an identifier: a letter, then letters, digits, `_`)"
            ),
        ));
    }
    Ok(())
}

fn c_attribute_def_inner(lexer: &mut Lexer<'_>, owner: &str) -> Result<AttributeDef, CadlError> {
    if matches!(lexer.peek(), Some(Token::Symbol('['))) {
        return c_attribute_tuple(lexer).map(AttributeDef::Tuple);
    }
    let offset = lexer.offset();
    // The split *is* the test for a path: `rsplit_once('/')` answers `None`
    // for a bare name, so there is no separate "contains `/`" guard that a
    // mutation could turn into `true` and quietly give every plain
    // attribute a differential path of `/` (found by cargo-mutants on the
    // first shape of this code).
    let (differential_path, attr_name) =
        match lexer.peek_raw_path().and_then(|raw| raw.rsplit_once('/')) {
            Some((parent, name)) => {
                let (parent, name) = (parent.to_owned(), name.to_owned());
                // Consume what was peeked: the whole whitespace-bounded run.
                let _ = lexer.read_raw_path();
                // `/events` is an attribute of the root object itself, whose
                // path is `/`; `items[id2]/value` is relative to the enclosing
                // object and keeps its predicates in the parent part.
                let parent = if parent.is_empty() {
                    "/".to_owned()
                } else {
                    parent
                };
                (Some(parent), name)
            }
            None => (None, expect_word(lexer, "an attribute name")?),
        };
    expect_attribute_name(offset, &attr_name)?;

    let existence = if peek_keyword(lexer, "existence") {
        lexer.next();
        expect_matches(lexer)?;
        expect_symbol(lexer, '{')?;
        let e = parse_existence(lexer)?;
        expect_symbol(lexer, '}')?;
        Some(e)
    } else {
        // Unstated means the Reference Model decides (`K15.38`). It is not
        // filled in, as `occurrences` is not: this once said `MANDATORY`, and
        // every optional attribute an archetype mentioned became required
        // (`A-173`).
        None
    };

    let cardinality = if peek_keyword(lexer, "cardinality") {
        lexer.next();
        expect_matches(lexer)?;
        expect_symbol(lexer, '{')?;
        let c = parse_cardinality(lexer)?;
        expect_symbol(lexer, '}')?;
        Some(c)
    } else {
        None
    };

    let mut children = Vec::new();
    if starts_body(lexer) {
        let regexp_offset = lexer.offset();
        match lexer.try_read_contained_regexp() {
            // `c_attribute`'s own shorthand: `SYM_MATCHES CONTAINED_REGEXP`
            // in place of `SYM_MATCHES '{' c_objects '}'`, constraining the
            // attribute's single value directly by regex rather than
            // naming a wrapped `C_STRING` node — built as exactly that
            // node anyway (`CPrimitive::String { list: [pattern] }`, `A-63`'s
            // own single-list shape), the same unwrapped-primitive shape
            // `c_objects`'s own shorthand already produces.
            Ok(Some(pattern)) => {
                let constraint = CPrimitive::String {
                    list: vec![pattern.to_owned()],
                };
                let assumed = finish_contained_regexp(lexer)?.map(PrimitiveValue::Text);
                children = vec![unwrapped_primitive_object(constraint, assumed)];
            }
            Ok(None) => {
                expect_symbol(lexer, '{')?;
                children = c_objects(lexer)?;
                expect_symbol(lexer, '}')?;
            }
            Err(()) => {
                return Err(CadlError::at(
                    regexp_offset,
                    "malformed CONTAINED_REGEXP: no closing delimiter found before a newline or \
                     the end of input",
                ));
            }
        }
    }

    // `/items` is written on the root object, so its owner is this one. Any
    // other differential path names an object that only flattening finds.
    let multiple = match differential_path.as_deref() {
        None | Some("/") => is_container(owner, &attr_name),
        Some(_) => is_always_a_container(&attr_name),
    };
    let result = match cardinality {
        Some(cardinality) => {
            CAttribute::container(attr_name.clone(), existence, cardinality, children)
        }
        None if multiple => CAttribute::multiple(attr_name.clone(), existence, children),
        None => CAttribute::single(attr_name.clone(), existence, children),
    };
    let result = result.and_then(|attribute| match differential_path {
        Some(parent) => attribute.with_differential_path(parent),
        None => Ok(attribute),
    });
    built(offset, &format!("C_ATTRIBUTE `{attr_name}`"), result).map(AttributeDef::Attribute)
}

/// `c_attribute_tuple : '[' rm_attribute_id ( ',' rm_attribute_id )* ']'
/// SYM_MATCHES '{' c_primitive_tuple ( ',' c_primitive_tuple )* '}' ;`
///
/// Each co-varying attribute is built `CAttribute::single`, with neither —
/// the grammar states no `c_existence`/`c_cardinality` of its own for one,
/// and AOM2's own tuple examples (`{units, magnitude}`,
/// `{value, symbol}`) are always single, mandatory values, which is the
/// whole reason a tuple exists rather than two independent attributes.
fn c_attribute_tuple(lexer: &mut Lexer<'_>) -> Result<CAttributeTuple, CadlError> {
    let offset = lexer.offset();
    expect_symbol(lexer, '[')?;
    let mut members = Vec::new();
    loop {
        let name_offset = lexer.offset();
        let name = expect_word(lexer, "an RM attribute name")?;
        // `A-168`: checked as `c_attribute`'s name is. It was not, so
        // `[/, magnitude]` built a tuple over an attribute called `/`.
        expect_attribute_name(name_offset, &name)?;
        members.push(built(
            name_offset,
            "C_ATTRIBUTE",
            CAttribute::single(name, None::<MultiplicityInterval>, Vec::new()),
        )?);
        if !consume_symbol_if(lexer, ',') {
            break;
        }
    }
    expect_symbol(lexer, ']')?;
    expect_matches(lexer)?;
    expect_symbol(lexer, '{')?;
    let mut rows = Vec::new();
    loop {
        rows.push(c_primitive_tuple(lexer)?);
        if !consume_symbol_if(lexer, ',') {
            break;
        }
    }
    expect_symbol(lexer, '}')?;

    built(
        offset,
        "C_ATTRIBUTE_TUPLE",
        CAttributeTuple::new(members, rows),
    )
}

/// `c_primitive_tuple : '[' c_primitive_tuple_item ( ','
/// c_primitive_tuple_item )* ']' ;`
fn c_primitive_tuple(lexer: &mut Lexer<'_>) -> Result<CPrimitiveTuple, CadlError> {
    let offset = lexer.offset();
    expect_symbol(lexer, '[')?;
    let mut items = Vec::new();
    loop {
        items.push(c_primitive_tuple_item(lexer)?);
        if !consume_symbol_if(lexer, ',') {
            break;
        }
    }
    expect_symbol(lexer, ']')?;
    built(offset, "C_PRIMITIVE_TUPLE", CPrimitiveTuple::new(items))
}

/// `c_primitive_tuple_item: '{' c_inline_primitive_object '}' |
/// CONTAINED_REGEXP ;` — the same two shapes, and the same reasoning,
/// `c_attribute_def`'s own `CONTAINED_REGEXP` shorthand already
/// implements above; the real grammar's own comment states why a tuple
/// row's regex item is written this way rather than as a `C_STRING`:
/// "the only workable solution to match a regex unambiguously appears to
/// be to match with enclosing `{}`... as a `C_OBJECT` alternative, not as
/// a `C_STRING`."
fn c_primitive_tuple_item(lexer: &mut Lexer<'_>) -> Result<CPrimitiveObject, CadlError> {
    let regexp_offset = lexer.offset();
    match lexer.try_read_contained_regexp() {
        Ok(Some(pattern)) => {
            let constraint = CPrimitive::String {
                list: vec![pattern.to_owned()],
            };
            let assumed = finish_contained_regexp(lexer)?.map(PrimitiveValue::Text);
            Ok(unwrapped_primitive(constraint, assumed))
        }
        Ok(None) => {
            expect_symbol(lexer, '{')?;
            let (constraint, assumed) = parse_inline_primitive(lexer, None)?;
            expect_symbol(lexer, '}')?;
            Ok(unwrapped_primitive(constraint, assumed))
        }
        Err(()) => Err(CadlError::at(
            regexp_offset,
            "malformed CONTAINED_REGEXP: no closing delimiter found before a newline or the end \
             of input",
        )),
    }
}

/// Builds the `C_PRIMITIVE_OBJECT` an unwrapped shorthand produces —
/// [`CPrimitiveObject::PRIMITIVE_NODE_ID`], no rm-type-name of its own —
/// the one shape shared by `c_objects`'s own inline-primitive shorthand,
/// `c_attribute`'s `CONTAINED_REGEXP` shorthand, and each
/// `c_primitive_tuple_item` in a `C_ATTRIBUTE_TUPLE` row (`lib:A-33`: one
/// place, not three, for a repeated construction).
fn unwrapped_primitive(
    constraint: CPrimitive,
    assumed: Option<PrimitiveValue>,
) -> CPrimitiveObject {
    let mut object = CPrimitiveObject::new(
        "primitive",
        // Nothing in the source states a count, so none is filled in (`K15.32`).
        // This once said `MANDATORY`, and an archetype that only constrained an
        // optional attribute required it (`A-197`).
        None,
        constraint,
    )
    .with_node_id(CPrimitiveObject::PRIMITIVE_NODE_ID)
    .expect("PRIMITIVE_NODE_ID is always accepted by with_node_id");
    if let Some(value) = assumed {
        object = object.with_assumed_value(value);
    }
    object
}

/// [`unwrapped_primitive`], wrapped as the `CObject::Primitive` most call
/// sites actually need — a `C_ATTRIBUTE_TUPLE` row is the one exception,
/// which wants the bare `CPrimitiveObject` itself.
pub(super) fn unwrapped_primitive_object(
    constraint: CPrimitive,
    assumed: Option<PrimitiveValue>,
) -> CObject {
    CObject::Primitive(unwrapped_primitive(constraint, assumed))
}

/// The most object blocks that may nest below the root (`K15.34`).
///
/// The parser descends once per block, so an unbounded input overflows the
/// stack, which ends the process and cannot be caught. Before this bound, a
/// debug build on a 2 MiB thread aborted near 150 levels (`A-98`).
pub(super) const MAX_NESTING: usize = 64;

/// `c_objects: c_regular_object_ordered+ | c_inline_primitive_object ;`
fn c_objects(lexer: &mut Lexer<'_>) -> Result<Vec<CObject>, CadlError> {
    if starts_inline_primitive(lexer) {
        let (primitive, assumed) = parse_inline_primitive(lexer, None)?;
        return Ok(vec![unwrapped_primitive_object(primitive, assumed)]);
    }
    // The one place the descent recurses. A failed parse is abandoned whole
    // (`K15.7`), so the count only has to come back down on success.
    if lexer.depth >= MAX_NESTING {
        return Err(CadlError::at(
            lexer.offset(),
            format!("objects nested more than {MAX_NESTING} deep"),
        ));
    }
    lexer.depth += 1;
    let mut objects = Vec::new();
    loop {
        objects.push(c_regular_object_ordered(lexer)?);
        if matches!(lexer.peek(), Some(Token::Symbol('}'))) || lexer.peek().is_none() {
            break;
        }
    }
    lexer.depth -= 1;
    Ok(objects)
}

/// Whether raw text begins like an ISO 8601 literal rather than a number:
/// four digits then `-` (a date or date-time), two digits then `:` (a time),
/// or `P`/`-P` (a duration) — the opening shapes `base_lexer.g4`'s
/// `ISO8601_DATE`, `ISO8601_TIME`, `ISO8601_DATE_TIME`, and
/// `ISO8601_DURATION` share. A `0..100` bound has a `.` after its digits and
/// is a number.
fn looks_iso8601(raw: &str) -> bool {
    let digits = raw.bytes().take_while(u8::is_ascii_digit).count();
    let after = raw.as_bytes().get(digits).copied();
    (digits == 4 && after == Some(b'-'))
        || (digits == 2 && after == Some(b':'))
        || raw.starts_with('P')
        || raw.starts_with("-P")
}

/// Whether the next token can only begin `c_inline_primitive_object`
/// (`A-75` widened this to all nine kinds `c_inline_primitive_object`
/// actually names — `cadl2_primitives.g4`'s own grammar gives the
/// unwrapped shorthand no narrower a set than the wrapped form has; the
/// module documentation's older "`Boolean`/`String`/`Integer`/`Real`/
/// `Terminology_code` only" was this parser's limitation, not the
/// grammar's). A candidate temporal token is checked by
/// [`classify_temporal`] against the real value and pattern grammars for
/// all four kinds — never by prefix alone — so a `Word` that merely starts
/// with a temporal-shaped letter (`PARTICIPATION`, `TERMINOLOGY_CODE`)
/// still falls through to an ordinary RM type name; only `peek_iso8601`'s
/// own maximal run is offered to it, and that run stops at the first
/// character neither grammar could contain.
pub(super) fn starts_inline_primitive(lexer: &mut Lexer<'_>) -> bool {
    matches!(
        lexer.peek(),
        Some(Token::Str(_) | Token::Integer(_) | Token::Real(_) | Token::Symbol('[' | '|'))
    ) || peek_keyword(lexer, "true")
        || peek_keyword(lexer, "false")
        || peek_strength(lexer).is_some()
        || lexer.peek_iso8601().is_some_and(|raw| classify_temporal(raw).is_some())
        // `A-77`: a negative `integer_value`/`real_value` (`-3`, `-3.5`) —
        // `-PT1H`, the negative duration, is already covered by the
        // temporal check above, `classify_temporal`'s own `starts_with
        // ("-P")` arm; this one is only reached for a genuine negative
        // number.
        || matches!(lexer.peek_after_sign(), Some(Token::Integer(_) | Token::Real(_)))
}

/// The constraint strength that comes next, as in `{preferred [ac1]}` (ADL 2,
/// *Soft Terminology Constraint*). The published grammar has no rule for it.
///
/// A class name begins with a capital letter, so none is one of these words. Read
/// as a class, `preferred [ac1]` became a node of class `preferred` (`A-182`).
fn peek_strength(lexer: &mut Lexer<'_>) -> Option<ConstraintStatus> {
    let Some(Token::Word(word)) = lexer.peek() else {
        return None;
    };
    match word.as_str() {
        "required" => Some(ConstraintStatus::Required),
        "extensible" => Some(ConstraintStatus::Extensible),
        "preferred" => Some(ConstraintStatus::Preferred),
        "example" => Some(ConstraintStatus::Example),
        _ => None,
    }
}

/// Which of the four temporal `c_inline_primitive_object` kinds `raw` is —
/// a real literal or a `*_CONSTRAINT_PATTERN` (`A-75`).
///
/// The kind is decided **structurally** (`P`/`-P` prefix; then whether `-`
/// and `:` are present, present, or absent) before either the value or the
/// pattern grammar is consulted — not by trying all four kinds' `T::from_str`
/// in a fixed order, which was this function's first shape and was wrong: a
/// `DateTime::from_str` accepts a bare date with no time part
/// (`crate::base::DateTime`'s own "date known to the month, not the day"
/// reasoning, one type family over from `D3.18d`), so a plain `C_DATE`
/// value like `"2024-06-15"` was silently reclassified as `C_DATE_TIME` —
/// found by this function's own test, not by the corpus. Once the shape
/// picks a kind, that kind's own `T::from_str` (already exercised by
/// [`expect_temporal`]) or pattern validator must still accept `raw`, so an
/// ordinary RM type name whose maximal [`is_iso8601_char`](super::cadl_lexer)
/// run merely looks temporal — `PARTICIPATION` truncates to `"P"` — is
/// still refused: see [`is_duration_pattern`]'s own documentation for why a
/// bare `"P"` in particular does not pass.
fn classify_temporal(raw: &str) -> Option<TemporalDispatch> {
    let has_colon = raw.contains(':');
    let has_dash = raw.contains('-');
    let dispatch = if raw.starts_with('P') || raw.starts_with("-P") {
        TemporalDispatch::Duration
    } else if has_colon && has_dash {
        TemporalDispatch::DateTime
    } else if has_colon {
        TemporalDispatch::Time
    } else if has_dash {
        TemporalDispatch::Date
    } else {
        return None;
    };
    let recognised = match dispatch {
        TemporalDispatch::Duration => Duration::from_str(raw).is_ok() || is_duration_pattern(raw),
        TemporalDispatch::DateTime => DateTime::from_str(raw).is_ok() || is_date_time_pattern(raw),
        TemporalDispatch::Time => Time::from_str(raw).is_ok() || is_time_pattern(raw),
        TemporalDispatch::Date => Date::from_str(raw).is_ok() || is_date_pattern(raw),
    };
    recognised.then_some(dispatch)
}

/// [`classify_temporal`]'s answer: which unwrapped `parse_*_primitive`
/// function actually owns `raw`.
enum TemporalDispatch {
    Date,
    Time,
    DateTime,
    Duration,
}

/// `YEAR_PATTERN: 'yyyy' | 'YYYY' | 'yyy' | 'YYY'` (`base_lexer.g4`) — the
/// one pattern field with no `??`/`XX`/`xx` wildcard alternative and a
/// three-or-four-character width, unlike every other field below.
fn is_year_pattern(s: &str) -> bool {
    matches!(s, "yyyy" | "YYYY" | "yyy" | "YYY")
}

/// `MONTH_PATTERN`/`DAY_PATTERN`/`HOUR_PATTERN`/`MINUTE_PATTERN`/
/// `SECOND_PATTERN` (`base_lexer.g4`) all share one shape: the field
/// letter doubled, either case, or a generic two-character wildcard
/// (`??`, `XX`, `xx`) — `letter` is `b'm'`, `b'd'`, `b'h'`, or `b's'`
/// (month and minute share `b'm'`, which is the grammar's own choice, not
/// a simplification here).
fn is_pattern_field(s: &str, letter: u8) -> bool {
    let lower = [letter, letter];
    let upper = [letter.to_ascii_uppercase(); 2];
    s.as_bytes() == lower || s.as_bytes() == upper || matches!(s, "??" | "XX" | "xx")
}

/// `DATE_CONSTRAINT_PATTERN: YEAR_PATTERN '-' MONTH_PATTERN '-' DAY_PATTERN`.
fn is_date_pattern(s: &str) -> bool {
    let mut parts = s.split('-');
    let (Some(y), Some(m), Some(d), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    is_year_pattern(y) && is_pattern_field(m, b'm') && is_pattern_field(d, b'd')
}

/// `TIME_CONSTRAINT_PATTERN: HOUR_PATTERN ':' MINUTE_PATTERN ':'
/// SECOND_PATTERN TZ_PATTERN?`. `TZ_PATTERN`'s `'±' ('hh'|'HH') …` form is
/// not implemented (`±` is not ASCII and no corpus file this parser has
/// seen uses it); its `'Z'` alternative is, since [`Duration`]'s siblings
/// already read `Z` as a bare UTC marker elsewhere in this crate.
fn is_time_pattern(s: &str) -> bool {
    let mut parts = s.splitn(3, ':');
    let (Some(h), Some(mi), Some(rest)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    if !is_pattern_field(h, b'h') || !is_pattern_field(mi, b'm') {
        return false;
    }
    let seconds = rest.strip_suffix('Z').unwrap_or(rest);
    is_pattern_field(seconds, b's')
}

/// `DATE_TIME_CONSTRAINT_PATTERN: DATE_CONSTRAINT_PATTERN 'T'
/// TIME_CONSTRAINT_PATTERN`.
fn is_date_time_pattern(s: &str) -> bool {
    s.split_once('T')
        .is_some_and(|(date, time)| is_date_pattern(date) && is_time_pattern(time))
}

/// `DURATION_CONSTRAINT_PATTERN: 'P' [yY]?[mM]?[Ww]?[dD]? ( 'T'
/// [hH]?[mM]?[sS]? )?` — every field optional, so validity is "each
/// character present names a field this pattern has not already named,
/// and the fields appear in the grammar's own order", which
/// [`matches_optional_letters`] checks directly rather than as a regular
/// expression this crate would need a dependency to run (`plan.md`'s own
/// open decision on `K15.10`, the reason no regex engine is in this
/// crate's dependency graph at all).
fn is_duration_pattern(s: &str) -> bool {
    let Some(rest) = s.strip_prefix('P') else {
        return false;
    };
    let (date_part, time_part) = match rest.split_once('T') {
        Some((d, t)) => (d, Some(t)),
        None => (rest, None),
    };
    // A bare `P` (both parts absent) is not refused by the grammar's own
    // productions, but is never what a real archetype means, and rejecting
    // it is what keeps a truncated RM type name like `PARTICIPATION` —
    // whose own maximal `is_iso8601_char` run is exactly `"P"` — from
    // being offered to this function as a false positive at all.
    if date_part.is_empty() && time_part.is_none() {
        return false;
    }
    matches_optional_letters(date_part, &['y', 'm', 'w', 'd'])
        && time_part.is_none_or(|t| matches_optional_letters(t, &['h', 'm', 's']))
}

/// Whether every character of `s`, lower-cased, matches one of `letters`
/// in order — each letter available at most once, none out of sequence.
/// `""` matches vacuously (every field in the caller's group is legally
/// absent); a character that is not in `letters`, or repeats one already
/// consumed, does not. This is the whole of `DURATION_CONSTRAINT_PATTERN`'s
/// per-group grammar (`[yY]?[mM]?[Ww]?[dD]?`, or `[hH]?[mM]?[sS]?`)
/// expressed without a regex engine.
///
/// One shared iterator over `letters`, advanced by `any` rather than a
/// hand-rolled counter: the first shape of this function tracked position
/// with a `while … { next += 1; }` skip loop, and a single mutation of
/// that `+=` hung the mutation-testing job for its full timeout instead of
/// failing a test (`A-70`'s own lesson about a parser loop, one level
/// down — no test can make an *infinite* loop assert anything, so the
/// fix has to remove the loop's ability to fail to terminate, not add a
/// test).
fn matches_optional_letters(s: &str, letters: &[char]) -> bool {
    let mut remaining = letters.iter();
    s.chars().all(|c| {
        remaining
            .by_ref()
            .any(|&letter| letter == c.to_ascii_lowercase())
    })
}

/// `c_regular_object_ordered: sibling_order? c_regular_object ;`
/// `sibling_order: ( SYM_AFTER | SYM_BEFORE ) '[' ID_CODE ']' ;` (`K15.40`)
fn c_regular_object_ordered(lexer: &mut Lexer<'_>) -> Result<CObject, CadlError> {
    let offset = lexer.offset();
    let place = if peek_keyword(lexer, "after") {
        SiblingOrder::after
    } else if peek_keyword(lexer, "before") {
        SiblingOrder::before
    } else {
        return c_regular_object(lexer);
    };
    lexer.next();
    expect_symbol(lexer, '[')?;
    let sibling = expect_node_id(lexer)?;
    expect_symbol(lexer, ']')?;
    let order = built(offset, "SIBLING_ORDER", place(sibling))?;
    Ok(c_regular_object(lexer)?.with_sibling_order(order))
}

/// `c_regular_object: c_complex_object | c_archetype_root |
/// c_complex_object_proxy | archetype_slot | c_regular_primitive_object ;`
fn c_regular_object(lexer: &mut Lexer<'_>) -> Result<CObject, CadlError> {
    if peek_keyword(lexer, "use_archetype") {
        return c_archetype_root(lexer);
    }
    if peek_keyword(lexer, "use_node") {
        return c_complex_object_proxy(lexer);
    }
    if peek_keyword(lexer, "allow_archetype") {
        return archetype_slot(lexer);
    }

    let offset = lexer.offset();
    let rm_type_name = expect_rm_type_id(lexer)?;
    expect_symbol(lexer, '[')?;
    let node_id = expect_node_id(lexer)?;
    expect_symbol(lexer, ']')?;

    if let Some(kind) = primitive_kind(&rm_type_name) {
        let occurrences = parse_occurrences(lexer, false)?;
        let (mut constraint, mut assumed) = (kind.any(), None);
        if starts_body(lexer) {
            expect_symbol(lexer, '{')?;
            (constraint, assumed) = parse_inline_primitive(lexer, Some(kind))?;
            expect_symbol(lexer, '}')?;
        }
        let mut object = built(
            offset,
            "C_PRIMITIVE_OBJECT",
            CPrimitiveObject::new(rm_type_name, occurrences, constraint).with_node_id(node_id),
        )?;
        if let Some(value) = assumed {
            object = object.with_assumed_value(value);
        }
        return Ok(CObject::Primitive(object));
    }

    // `c_complex_object`'s own tail: the type and the code were read above, to
    // decide between a primitive and a complex object.
    let occurrences = parse_occurrences(lexer, false)?;
    let (attributes, attribute_tuples) = object_body(lexer, &rm_type_name)?;
    let complex = CComplexObject::new(rm_type_name, Some(node_id), occurrences, attributes)
        .map(|c| c.with_attribute_tuples(attribute_tuples))
        .map_err(|e| CadlError::at(offset, format!("invalid C_COMPLEX_OBJECT: {e}")))?;
    Ok(CObject::Complex(complex))
}

/// Reads text up to (not including) the next `]`, trimmed — `archetype_ref:
/// ARCHETYPE_HRID | ARCHETYPE_REF`'s own source, reconstructed by slicing
/// rather than by tokenizing (see [`Lexer::text_since`]'s own module
/// documentation for why). `c_archetype_root`'s grammar puts nothing else
/// between the reference and the closing bracket, so "everything up to
/// `]`" is exact for this one call site, not a guess.
///
/// # Errors
///
/// Returns [`CadlError`] if `]` is the very next token — an archetype
/// reference naming nothing.
fn expect_archetype_ref(lexer: &mut Lexer<'_>) -> Result<String, CadlError> {
    let start = lexer.offset();
    // `while let`, not `loop`/`match`: end of input ends this loop by the
    // loop's own shape, not by an arm that can be deleted. cargo-mutants
    // deleted the `']' | None => break` arm of the previous `loop` and the
    // test run hung for its full 300 s timeout instead of failing (CI run
    // 33775455452) — a parser loop must terminate on *any* mutation of its
    // body, or a survivor shows up as a timeout nobody reads.
    while let Some(token) = lexer.peek() {
        if matches!(token, Token::Symbol(']')) {
            break;
        }
        lexer.next();
    }
    let text = lexer.text_since(start).trim();
    if text.is_empty() {
        return Err(CadlError::at(
            start,
            "expected an archetype reference (ARCHETYPE_HRID or ARCHETYPE_REF), found `]`",
        ));
    }
    Ok(text.to_owned())
}

/// Reads `c_occurrences?` without defaulting an absent one — unlike
/// [`parse_occurrences`], where every non-root absence is refused.
/// `C_COMPLEX_OBJECT_PROXY.occurrences` is the one `C_OBJECT` field in this
/// crate an absence is meaningful for: `None` is AOM2's own `Void`, meaning
/// `use_target_occurrences()` (`crate::am::CComplexObjectProxy::new`'s own
/// documentation), not something to guess a value for or refuse.
fn parse_optional_occurrences(
    lexer: &mut Lexer<'_>,
) -> Result<Option<MultiplicityInterval>, CadlError> {
    if peek_keyword(lexer, "occurrences") {
        lexer.next();
        expect_matches(lexer)?;
        expect_symbol(lexer, '{')?;
        let m = parse_multiplicity(lexer)?;
        expect_symbol(lexer, '}')?;
        Ok(Some(m))
    } else {
        Ok(None)
    }
}

/// `c_archetype_root: SYM_USE_ARCHETYPE rm_type_id '[' ID_CODE ','
/// archetype_ref ']' c_occurrences? ;`
fn c_archetype_root(lexer: &mut Lexer<'_>) -> Result<CObject, CadlError> {
    let offset = lexer.offset();
    expect_keyword(lexer, "use_archetype")?;
    let rm_type_name = expect_rm_type_id(lexer)?;
    expect_symbol(lexer, '[')?;
    let node_id = expect_use_archetype_node_id(lexer)?;
    expect_symbol(lexer, ',')?;
    let archetype_ref = expect_archetype_ref(lexer)?;
    expect_symbol(lexer, ']')?;
    let occurrences = parse_occurrences(lexer, false)?;

    let root = CArchetypeRoot::new(rm_type_name, archetype_ref, occurrences)
        .and_then(|root| root.with_node_id(node_id));
    Ok(CObject::ArchetypeRoot(built(
        offset,
        "C_ARCHETYPE_ROOT",
        root,
    )?))
}

/// `c_complex_object_proxy: SYM_USE_NODE rm_type_id '[' ID_CODE ']'
/// c_occurrences? ADL_PATH ;`
fn c_complex_object_proxy(lexer: &mut Lexer<'_>) -> Result<CObject, CadlError> {
    let offset = lexer.offset();
    expect_keyword(lexer, "use_node")?;
    let rm_type_name = expect_rm_type_id(lexer)?;
    expect_symbol(lexer, '[')?;
    let node_id = expect_node_id(lexer)?;
    expect_symbol(lexer, ']')?;
    let occurrences = parse_optional_occurrences(lexer)?;
    let path_offset = lexer.offset();
    let target_path = lexer.read_raw_path().ok_or_else(|| {
        CadlError::at(
            path_offset,
            "expected a target ADL_PATH, found end of input",
        )
    })?;

    let proxy = built(
        offset,
        "C_COMPLEX_OBJECT_PROXY",
        CComplexObjectProxy::new(rm_type_name, Some(node_id), occurrences, target_path),
    )?;
    Ok(CObject::Proxy(proxy))
}

/// Consumes the tail of a `CONTAINED_REGEXP` after
/// [`Lexer::try_read_contained_regexp`] has already read its own delimited
/// body: an optional `';' STRING` assumed value, then the mandatory
/// closing `'}'`. Both are ordinary tokens, read through the lexer's own
/// tokenizer rather than more raw scanning.
pub(super) fn finish_contained_regexp(lexer: &mut Lexer<'_>) -> Result<Option<String>, CadlError> {
    let mut assumed = None;
    if consume_symbol_if(lexer, ';') {
        let offset = lexer.offset();
        match lexer.next() {
            Some(Token::Str(s)) => assumed = Some(s),
            Some(other) => {
                return Err(CadlError::at(
                    offset,
                    format!("expected a string literal, found {other}"),
                ));
            }
            None => {
                return Err(CadlError::at(
                    offset,
                    "expected a string literal, found end of input",
                ));
            }
        }
    }
    expect_symbol(lexer, '}')?;
    Ok(assumed)
}

/// Maps [`Lexer::try_read_contained_regexp`]'s two failure shapes onto a
/// [`CadlError`] naming which one fired — shared between `c_attribute_def`
/// and `parse_slot_assertion`, the two call sites that need a
/// `CONTAINED_REGEXP` and disagree about nothing past this point.
pub(super) fn expect_contained_regexp<'a>(
    lexer: &mut Lexer<'a>,
    context: &'static str,
) -> Result<&'a str, CadlError> {
    let offset = lexer.offset();
    match lexer.try_read_contained_regexp() {
        Ok(Some(pattern)) => Ok(pattern),
        Ok(None) => Err(CadlError::at(
            offset,
            format!(
                "expected a CONTAINED_REGEXP (`{{/…/}}` or `{{^…^}}`) {context} — a richer form is \
                 not implemented by this parser"
            ),
        )),
        Err(()) => Err(CadlError::at(
            offset,
            "malformed CONTAINED_REGEXP: no closing delimiter found before a newline or the end \
             of input",
        )),
    }
}

/// The one assertion shape this parser implements: `bound_path SYM_MATCHES
/// CONTAINED_REGEXP` (`constraint_expr` in `base_expressions.g4`) — the
/// shape every real `ARCHETYPE_SLOT` assertion this repository has found
/// actually uses (`archetype_id/value matches {/…/}`), and the narrowest
/// slice of `K15.10`'s own BEOM expression grammar that is real rather
/// than invented for this parser. Anything richer — a boolean operator, a
/// quantifier, a function call — is refused by
/// [`expect_contained_regexp`], not silently accepted or dropped.
///
/// The whole assertion's own source text is what `ArchetypeSlot::including`/
/// `excluding` carry (it is read when an archetype fills the slot,
/// `K15.46`), reconstructed by slicing rather than by re-serialising the
/// parsed pieces — the same choice `expect_archetype_ref` makes for
/// `use_archetype`'s own reference.
fn parse_slot_assertion(lexer: &mut Lexer<'_>) -> Result<String, CadlError> {
    let start = lexer.offset();
    let path_offset = lexer.offset();
    lexer.read_raw_path().ok_or_else(|| {
        CadlError::at(
            path_offset,
            "expected an assertion path, found end of input",
        )
    })?;
    expect_matches(lexer)?;
    expect_contained_regexp(lexer, "after `matches` in an ARCHETYPE_SLOT assertion")?;
    finish_contained_regexp(lexer)?;
    Ok(lexer.text_since(start).trim().to_owned())
}

/// `archetype_slot: SYM_ALLOW_ARCHETYPE rm_type_id '[' ID_CODE ']'
/// (( c_occurrences? ( SYM_MATCHES '{' c_includes? c_excludes? '}' )? ) |
/// SYM_CLOSED ) ;`, `c_includes: SYM_INCLUDE assertion+ ;`,
/// `c_excludes: SYM_EXCLUDE assertion+ ;`.
///
/// `closed` is refused: its own grammar production carries no
/// `c_occurrences` at all, and every `C_OBJECT` variant this parser builds
/// except [`CComplexObjectProxy`] stores occurrences as a plain,
/// non-deferrable `MultiplicityInterval` (`A-54`'s own scope decision) —
/// [`ArchetypeSlot`] among them — so there is no way to build one for a
/// closed slot without inventing a value this parser has no grammar to
/// take it from. `matches { include ... exclude ... }` is built for the
/// one assertion shape [`parse_slot_assertion`] implements; a richer one
/// is refused there, by name, not silently accepted.
fn archetype_slot(lexer: &mut Lexer<'_>) -> Result<CObject, CadlError> {
    let offset = lexer.offset();
    expect_keyword(lexer, "allow_archetype")?;
    let rm_type_name = expect_rm_type_id(lexer)?;
    expect_symbol(lexer, '[')?;
    let node_id = expect_node_id(lexer)?;
    expect_symbol(lexer, ']')?;

    // `SYM_CLOSED`: the grammar's own alternative carries no `c_occurrences`
    // and no assertions. Refused until `A-71` made `occurrences` an
    // `Option` on every `C_OBJECT` — there was no value to build a slot
    // from without guessing one; now `None` is what the grammar says
    // (`A-73`), and `effective_occurrences` infers it like any other node.
    if peek_keyword(lexer, "closed") {
        lexer.next();
        let slot = ArchetypeSlot::new(rm_type_name, node_id, None);
        return Ok(CObject::Slot(
            built(offset, "ARCHETYPE_SLOT", slot)?.closed(),
        ));
    }

    let occurrences = parse_occurrences(lexer, false)?;
    let mut slot = built(
        offset,
        "ARCHETYPE_SLOT",
        ArchetypeSlot::new(rm_type_name, node_id, occurrences),
    )?;

    if take_matches(lexer) {
        expect_symbol(lexer, '{')?;
        loop {
            if consume_symbol_if(lexer, '}') {
                break;
            }
            let including = if peek_keyword(lexer, "include") {
                lexer.next();
                true
            } else if peek_keyword(lexer, "exclude") {
                lexer.next();
                false
            } else {
                return Err(CadlError::at(
                    lexer.offset(),
                    match lexer.peek() {
                        Some(other) => {
                            format!("expected `include`, `exclude`, or `}}`, found {other}")
                        }
                        None => {
                            "expected `include`, `exclude`, or `}`, found end of input".to_owned()
                        }
                    },
                ));
            };
            // `assertion+`: one or more, stopping only at the next keyword
            // or the closing `}` — not at a fixed count.
            loop {
                let before = lexer.offset();
                let assertion = parse_slot_assertion(lexer)?;
                // Nothing below advances the lexer.
                expect_progress(before, lexer.offset(), "an ARCHETYPE_SLOT assertion")?;
                slot = if including {
                    slot.including(assertion)
                } else {
                    slot.excluding(assertion)
                };
                if peek_keyword(lexer, "include")
                    || peek_keyword(lexer, "exclude")
                    || matches!(lexer.peek(), Some(Token::Symbol('}')))
                {
                    break;
                }
            }
        }
    }

    Ok(CObject::Slot(slot))
}

// ---------------------------------------------------------------------
// c_inline_primitive_object and its per-kind productions
// ---------------------------------------------------------------------

/// The nine kinds `c_inline_primitive_object` names.
///
/// An enum and not the name, so that [`parse_inline_primitive`] matches every
/// kind there is and needs no arm for a name that is none of them (`W-23`).
#[derive(Clone, Copy)]
pub(super) enum PrimitiveKind {
    Boolean,
    String,
    Integer,
    Real,
    Date,
    Time,
    DateTime,
    Duration,
    TerminologyCode,
}

impl PrimitiveKind {
    /// The constraint that any value of this kind meets: `String[id3]`, with
    /// nothing after it (`A-199`).
    const fn any(self) -> CPrimitive {
        let pattern = None;
        match self {
            Self::Boolean => CPrimitive::Boolean {
                allow_true: true,
                allow_false: true,
            },
            Self::String => CPrimitive::String { list: Vec::new() },
            Self::Integer => CPrimitive::Integer {
                list: Vec::new(),
                range: None,
            },
            Self::Real => CPrimitive::Real {
                list: Vec::new(),
                range: None,
            },
            Self::Date => CPrimitive::Date {
                range: Vec::new(),
                pattern,
            },
            Self::Time => CPrimitive::Time {
                range: Vec::new(),
                pattern,
            },
            Self::DateTime => CPrimitive::DateTime {
                range: Vec::new(),
                pattern,
            },
            Self::Duration => CPrimitive::Duration {
                range: Vec::new(),
                pattern,
            },
            Self::TerminologyCode => CPrimitive::TerminologyCode {
                constraint: None,
                constraint_status: None,
            },
        }
    }
}

/// The `CPrimitive` kind a wrapped `rm_type_id` names, if it is one of the
/// nine foundation-type names this parser recognises (`org.openehr.base
/// .foundation_types`) — matched **exactly**, not case-insensitively.
///
/// It was case-insensitive until the corpus found why that is wrong:
/// `Reference/ISO_13606/Spanish_MOH/ADL_14/CEN-EN13606-CLUSTER.Muestra.v1.adls`
/// wraps a genuine RM class spelled `DATE[id3]` (ISO 13606's own type, not
/// openEHR's) around a `C_COMPLEX_OBJECT` with its own attributes;
/// `"DATE".eq_ignore_ascii_case("Date")` treated it as the primitive
/// instead, and the attempt to parse its first child attribute as a
/// `c_inline_primitive_object` value failed as "`d` is not a valid
/// `ISO8601_DATE`" — a real corpus refusal caused by this crate, not a
/// limitation of it (`corpus.md`'s own second candidate, open since run 1;
/// this is what closed it). No file in the corpus wraps a genuine
/// primitive constraint in *any* casing of these nine names at all — every
/// real archetype uses the unwrapped shorthand — so exact matching costs
/// nothing measured and removes a real misparse.
fn primitive_kind(rm_type_name: &str) -> Option<PrimitiveKind> {
    Some(match rm_type_name {
        "Boolean" => PrimitiveKind::Boolean,
        "String" => PrimitiveKind::String,
        "Integer" => PrimitiveKind::Integer,
        "Real" => PrimitiveKind::Real,
        "Date" => PrimitiveKind::Date,
        "Time" => PrimitiveKind::Time,
        "Date_time" => PrimitiveKind::DateTime,
        "Duration" => PrimitiveKind::Duration,
        "Terminology_code" => PrimitiveKind::TerminologyCode,
        _ => return None,
    })
}

/// `c_inline_primitive_object: c_integer | c_real | c_date | c_time |
/// c_date_time | c_duration | c_string | c_terminology_code | c_boolean ;`
///
/// `rm_type_hint`: `Some` for the wrapped form (`c_regular_primitive_object`,
/// dispatched by the RM type name already read), `None` for the unwrapped
/// shorthand under `c_objects` (dispatched by token shape instead — see
/// [`starts_inline_primitive`], reached with `None` for any of the nine
/// kinds `c_inline_primitive_object` names, dispatched by token shape — an
/// unwrapped interval's kind is its first bound's token (`A-72`), an
/// unwrapped temporal literal or pattern is [`classify_temporal`]'s own
/// answer (`A-75`)).
///
/// The second element of the returned pair is the trailing assumed value
/// (`'; ' <value>`), every one of the eight kinds' own grammar production
/// (`cadl2_primitives.g4`) states as an optional suffix — except
/// `c_terminology_code`, whose `[ac3; at5]` is a second code inside its own
/// brackets rather than a value trailing them, read in
/// `parse_terminology_code_primitive` itself.
pub(super) fn parse_inline_primitive(
    lexer: &mut Lexer<'_>,
    rm_type_hint: Option<PrimitiveKind>,
) -> Result<(CPrimitive, Option<PrimitiveValue>), CadlError> {
    // A `match` on the kind, not a chain of `if` guards: a guard can be
    // mutated to `true` and route every kind to one parser.
    if let Some(kind) = rm_type_hint {
        return match kind {
            PrimitiveKind::Boolean => parse_boolean_primitive(lexer),
            PrimitiveKind::String => parse_string_primitive(lexer),
            PrimitiveKind::Integer => parse_integer_primitive(lexer),
            PrimitiveKind::Real => parse_real_primitive(lexer),
            PrimitiveKind::Date => parse_date_primitive(lexer),
            PrimitiveKind::Time => parse_time_primitive(lexer),
            PrimitiveKind::DateTime => parse_date_time_primitive(lexer),
            PrimitiveKind::Duration => parse_duration_primitive(lexer),
            PrimitiveKind::TerminologyCode => parse_terminology_code_primitive(lexer),
        };
    }
    // `A-75`: a temporal literal or pattern is checked before any
    // token-shaped dispatch below, since its own leading digits would
    // otherwise already match `Token::Integer`/`Token::Real`
    // (`Lexer::next`'s ordinary tokenizer has no notion of `-` or `:`
    // continuing a number) and its leading letters would otherwise fall
    // through to "expected a primitive value".
    if let Some(dispatch) = lexer.peek_iso8601().and_then(classify_temporal) {
        return match dispatch {
            TemporalDispatch::Date => parse_date_primitive(lexer),
            TemporalDispatch::Time => parse_time_primitive(lexer),
            TemporalDispatch::DateTime => parse_date_time_primitive(lexer),
            TemporalDispatch::Duration => parse_duration_primitive(lexer),
        };
    }
    match lexer.peek() {
        Some(Token::Str(_)) => parse_string_primitive(lexer),
        Some(Token::Symbol('[')) => parse_terminology_code_primitive(lexer),
        Some(Token::Real(_)) => parse_real_primitive(lexer),
        Some(Token::Integer(_)) => parse_integer_primitive(lexer),
        // `A-72`: the kind of an unwrapped interval is its first bound's
        // token kind — `INTEGER` for `integer_interval_value`, `REAL` for
        // `real_interval_value` (`odin_values.g4`) — not an ambiguity a
        // wrapping type name has to settle, which is what `A-67` wrongly
        // stated. A bound that begins like an ISO 8601 literal (digits
        // then `-` or `:`, or `P`) is a temporal interval, and since
        // `A-149` its kind is decided the way an unwrapped temporal value's
        // is (`classify_temporal`, `A-75`): by the first bound's own shape.
        Some(Token::Symbol('|')) => match lexer.peek_interval_bound() {
            Some((_, raw)) if looks_iso8601(raw) => {
                match Lexer::new(raw).peek_iso8601().and_then(classify_temporal) {
                    Some(TemporalDispatch::Date) => parse_date_primitive(lexer),
                    Some(TemporalDispatch::Time) => parse_time_primitive(lexer),
                    Some(TemporalDispatch::DateTime) => parse_date_time_primitive(lexer),
                    Some(TemporalDispatch::Duration) => parse_duration_primitive(lexer),
                    None => Err(CadlError::at(
                        lexer.offset(),
                        "an interval bound that begins like an ISO 8601 literal is not a \
                         valid date, time, date-time, or duration",
                    )),
                }
            }
            Some((Token::Integer(_), _)) => parse_integer_primitive(lexer),
            Some((Token::Real(_), _)) => parse_real_primitive(lexer),
            Some((other, _)) => Err(CadlError::at(
                lexer.offset(),
                format!("expected an integer or real bound after `|`, found {other}"),
            )),
            None => Err(CadlError::at(
                lexer.offset(),
                "expected an interval bound after `|`, found end of input",
            )),
        },
        // `A-77`: a negative number's own `-` tokenizes on its own
        // (`Symbol('-')`), so the ordinary one-token dispatch above never
        // sees `Token::Integer`/`Token::Real` for it directly —
        // `peek_after_sign` is the two-token lookahead that decides which
        // one it is without consuming, mirroring `starts_inline_primitive`'s
        // own check just above it.
        Some(Token::Symbol('-')) => match lexer.peek_after_sign() {
            Some(Token::Integer(_)) => parse_integer_primitive(lexer),
            Some(Token::Real(_)) => parse_real_primitive(lexer),
            Some(other) => Err(CadlError::at(
                lexer.offset(),
                format!("expected a number after `-`, found {other}"),
            )),
            None => Err(CadlError::at(
                lexer.offset(),
                "expected a number after `-`, found end of input",
            )),
        },
        _ if peek_strength(lexer).is_some() => parse_terminology_code_primitive(lexer),
        _ if peek_keyword(lexer, "true") || peek_keyword(lexer, "false") => {
            parse_boolean_primitive(lexer)
        }
        Some(other) => Err(CadlError::at(
            lexer.offset(),
            format!("expected a primitive value, found {other}"),
        )),
        None => Err(CadlError::at(
            lexer.offset(),
            "expected a primitive value, found end of input",
        )),
    }
}

/// Reads an optional trailing `';' <value>` — `assumed_boolean_value`,
/// `assumed_string_value`, … in `cadl2_primitives.g4`, the same shape every
/// primitive kind but `C_TERMINOLOGY_CODE` shares (see
/// [`parse_inline_primitive`]'s own documentation).
fn parse_assumed_boolean(lexer: &mut Lexer<'_>) -> Result<Option<PrimitiveValue>, CadlError> {
    if !consume_symbol_if(lexer, ';') {
        return Ok(None);
    }
    let offset = lexer.offset();
    match lexer.next() {
        Some(Token::Word(w)) if w.eq_ignore_ascii_case("true") => {
            Ok(Some(PrimitiveValue::Boolean(true)))
        }
        Some(Token::Word(w)) if w.eq_ignore_ascii_case("false") => {
            Ok(Some(PrimitiveValue::Boolean(false)))
        }
        Some(other) => Err(CadlError::at(
            offset,
            format!("expected `true` or `false`, found {other}"),
        )),
        None => Err(CadlError::at(
            offset,
            "expected `true` or `false`, found end of input",
        )),
    }
}

fn parse_boolean_primitive(
    lexer: &mut Lexer<'_>,
) -> Result<(CPrimitive, Option<PrimitiveValue>), CadlError> {
    let (mut allow_true, mut allow_false) = (false, false);
    loop {
        let offset = lexer.offset();
        match lexer.next() {
            Some(Token::Word(w)) if w.eq_ignore_ascii_case("true") => allow_true = true,
            Some(Token::Word(w)) if w.eq_ignore_ascii_case("false") => allow_false = true,
            Some(other) => {
                return Err(CadlError::at(
                    offset,
                    format!("expected `true` or `false`, found {other}"),
                ));
            }
            None => {
                return Err(CadlError::at(
                    offset,
                    "expected `true` or `false`, found end of input",
                ));
            }
        }
        if !consume_symbol_if(lexer, ',') {
            break;
        }
    }
    let assumed = parse_assumed_boolean(lexer)?;
    Ok((
        CPrimitive::Boolean {
            allow_true,
            allow_false,
        },
        assumed,
    ))
}

fn parse_assumed_string(lexer: &mut Lexer<'_>) -> Result<Option<PrimitiveValue>, CadlError> {
    if !consume_symbol_if(lexer, ';') {
        return Ok(None);
    }
    let offset = lexer.offset();
    match lexer.next() {
        Some(Token::Str(s)) => Ok(Some(PrimitiveValue::Text(s))),
        Some(other) => Err(CadlError::at(
            offset,
            format!("expected a string literal, found {other}"),
        )),
        None => Err(CadlError::at(
            offset,
            "expected a string literal, found end of input",
        )),
    }
}

fn parse_string_primitive(
    lexer: &mut Lexer<'_>,
) -> Result<(CPrimitive, Option<PrimitiveValue>), CadlError> {
    let mut list = Vec::new();
    loop {
        let offset = lexer.offset();
        match lexer.next() {
            Some(Token::Str(s)) => list.push(s),
            Some(other) => {
                return Err(CadlError::at(
                    offset,
                    format!("expected a string literal, found {other}"),
                ));
            }
            None => {
                return Err(CadlError::at(
                    offset,
                    "expected a string literal, found end of input",
                ));
            }
        }
        if !consume_symbol_if(lexer, ',') {
            break;
        }
    }
    let assumed = parse_assumed_string(lexer)?;
    Ok((CPrimitive::String { list }, assumed))
}

fn parse_assumed_integer(lexer: &mut Lexer<'_>) -> Result<Option<PrimitiveValue>, CadlError> {
    if !consume_symbol_if(lexer, ';') {
        return Ok(None);
    }
    Ok(Some(PrimitiveValue::Integer(expect_signed_integer(lexer)?)))
}

fn parse_integer_primitive(
    lexer: &mut Lexer<'_>,
) -> Result<(CPrimitive, Option<PrimitiveValue>), CadlError> {
    let constraint = if matches!(lexer.peek(), Some(Token::Symbol('|'))) {
        let range = parse_integer_interval(lexer)?;
        if matches!(lexer.peek(), Some(Token::Symbol(','))) {
            return Err(CadlError::at(
                lexer.offset(),
                "more than one C_INTEGER range is not representable by this crate's own \
                 CPrimitive::Integer (one Option<Interval<i64>>)",
            ));
        }
        CPrimitive::Integer {
            list: Vec::new(),
            range: Some(range),
        }
    } else {
        let mut list = Vec::new();
        loop {
            list.push(expect_signed_integer(lexer)?);
            if !consume_symbol_if(lexer, ',') {
                break;
            }
        }
        CPrimitive::Integer { list, range: None }
    };
    let assumed = parse_assumed_integer(lexer)?;
    Ok((constraint, assumed))
}

pub(super) fn parse_integer_interval(lexer: &mut Lexer<'_>) -> Result<Interval<i64>, CadlError> {
    parse_numeric_interval(lexer, expect_signed_integer)
}

/// The integer and real interval spellings of `odin_values.g4`, which differ
/// only in the bound's own token:
///
/// ```text
/// '|' SYM_GT? v '..' SYM_LT? v '|'      a range, either end optionally open
/// '|' relop? v '|'                      one bound (`A-74`): `|>=0.0|`, `|<10|`, or `|5|`
/// '|' v SYM_PLUS_OR_MINUS v '|'         refused by name — not implemented
/// ```
///
/// Before `A-74` only the first was read, and the second — `|>=0.0|`, the
/// spelling 134 corpus files use for a non-negative magnitude — failed
/// inside the range reader as "expected a real number, found `=`", a
/// refusal naming a symptom, not the construct (`K15.6`).
fn parse_numeric_interval<T: SemanticOrd + Clone>(
    lexer: &mut Lexer<'_>,
    read_bound: fn(&mut Lexer<'_>) -> Result<T, CadlError>,
) -> Result<Interval<T>, CadlError> {
    let offset = lexer.offset();
    expect_symbol(lexer, '|')?;
    // `>` opens either a relop (`|>v|`, `|>=v|`) or a range's excluded
    // lower bound (`|>v..w|`); which one is settled by what follows `v`.
    let gt = consume_symbol_if(lexer, '>');
    let lt = !gt && consume_symbol_if(lexer, '<');
    let eq = (gt || lt) && consume_symbol_if(lexer, '=');
    let first = read_bound(lexer)?;
    let build = |interval: Result<Interval<T>, crate::error::ParseError>| {
        interval.map_err(|e| CadlError::at(offset, e.to_string()))
    };
    if consume_symbol_if(lexer, '|') {
        return build(if gt {
            Interval::new(Some(first), None, Some(eq), None)
        } else if lt {
            Interval::new(None, Some(first), None, Some(eq))
        } else {
            Interval::new(Some(first.clone()), Some(first), Some(true), Some(true))
        });
    }
    if lt || eq {
        return Err(CadlError::at(
            lexer.offset(),
            "a relop interval (`|<v|`, `|<=v|`, `|>=v|`) takes exactly one bound; expected `|` after it",
        ));
    }
    if matches!(lexer.peek(), Some(Token::Symbol('+'))) {
        return Err(CadlError::at(
            lexer.offset(),
            "the `|v +/- w|` interval spelling is not implemented by this parser",
        ));
    }
    expect_dotdot(lexer)?;
    let upper_excluded = consume_symbol_if(lexer, '<');
    let upper = read_bound(lexer)?;
    expect_symbol(lexer, '|')?;
    build(Interval::new(
        Some(first),
        Some(upper),
        Some(!gt),
        Some(!upper_excluded),
    ))
}

fn parse_assumed_real(lexer: &mut Lexer<'_>) -> Result<Option<PrimitiveValue>, CadlError> {
    if !consume_symbol_if(lexer, ';') {
        return Ok(None);
    }
    Ok(Some(PrimitiveValue::Real(expect_signed_real(lexer)?)))
}

fn parse_real_primitive(
    lexer: &mut Lexer<'_>,
) -> Result<(CPrimitive, Option<PrimitiveValue>), CadlError> {
    let constraint = if matches!(lexer.peek(), Some(Token::Symbol('|'))) {
        let range = parse_real_interval(lexer)?;
        if matches!(lexer.peek(), Some(Token::Symbol(','))) {
            return Err(CadlError::at(
                lexer.offset(),
                "more than one C_REAL range is not representable by this crate's own \
                 CPrimitive::Real (one Option<Interval<Real>>)",
            ));
        }
        CPrimitive::Real {
            list: Vec::new(),
            range: Some(range),
        }
    } else {
        let mut list = Vec::new();
        loop {
            list.push(expect_signed_real(lexer)?);
            if !consume_symbol_if(lexer, ',') {
                break;
            }
        }
        CPrimitive::Real { list, range: None }
    };
    let assumed = parse_assumed_real(lexer)?;
    Ok((constraint, assumed))
}

pub(super) fn parse_real_interval(lexer: &mut Lexer<'_>) -> Result<Interval<Real>, CadlError> {
    parse_numeric_interval(lexer, expect_signed_real)
}

/// `c_terminology_code: '[' ( AC_CODE ( ';' AT_CODE )? | AT_CODE ) ']' ;`, after
/// an optional strength ([`peek_strength`]).
///
/// The assumed value is read here rather than through
/// [`parse_assumed_boolean`]'s siblings: it is a second code *inside* the
/// brackets, not a value trailing them, and the grammar's own note is
/// explicit that it "can only occur after an ac-code not after the single
/// at-code" — enforced below rather than accepted and left for
/// `Inv_valid_assumed_value` (`A-56`) to catch later.
fn parse_terminology_code_primitive(
    lexer: &mut Lexer<'_>,
) -> Result<(CPrimitive, Option<PrimitiveValue>), CadlError> {
    let constraint_status = peek_strength(lexer);
    if constraint_status.is_some() {
        lexer.next();
    }
    expect_symbol(lexer, '[')?;
    let offset = lexer.offset();
    let code = expect_word(lexer, "an at- or ac-code")?;
    if NodeIdSyntax::of(&code).is_none() {
        return Err(CadlError::at(
            offset,
            format!("`{code}` is not a valid at- or ac-code"),
        ));
    }
    let mut assumed = None;
    if consume_symbol_if(lexer, ';') {
        if !code.starts_with("ac") {
            return Err(CadlError::at(
                offset,
                "an assumed at-code (`[acN; atN]`) may only follow an ac-code, not a bare \
                 at-code — cadl2_primitives.g4's own note",
            ));
        }
        let at_offset = lexer.offset();
        let at_code = expect_word(lexer, "an assumed at-code")?;
        if !at_code.starts_with("at") || NodeIdSyntax::of(&at_code).is_none() {
            return Err(CadlError::at(
                at_offset,
                format!("`{at_code}` is not a valid at-code"),
            ));
        }
        assumed = Some(PrimitiveValue::Text(at_code));
    }
    expect_symbol(lexer, ']')?;
    Ok((
        CPrimitive::TerminologyCode {
            constraint: Some(code),
            constraint_status,
        },
        assumed,
    ))
}

/// Reads one ISO8601-shaped literal via [`Lexer::read_iso8601`] and parses
/// it via `T`'s own `FromStr` — the distinction between a real literal and
/// a malformed one is made entirely by whether `T::from_str` accepts it,
/// this function's own scan being a lexical boundary, not a grammar
/// (`A-65`, `read_iso8601`'s own documentation for why a dedicated scan
/// exists at all rather than the ordinary `Word`/`Integer` tokenizing every
/// other literal in this parser uses).
fn expect_temporal<T: FromStr>(lexer: &mut Lexer<'_>, what: &'static str) -> Result<T, CadlError> {
    let offset = lexer.offset();
    let Some(text) = lexer.read_iso8601() else {
        return Err(match lexer.peek() {
            Some(other) => CadlError::at(offset, format!("expected {what}, found {other}")),
            None => CadlError::at(offset, format!("expected {what}, found end of input")),
        });
    };
    T::from_str(text).map_err(|_| CadlError::at(offset, format!("`{text}` is not a valid {what}")))
}

/// Reads an optional trailing `';' <value>` for a temporal kind —
/// `assumed_date_value`/`assumed_time_value`/… in `cadl2_primitives.g4`,
/// the same shape [`parse_assumed_boolean`]'s siblings share. The text is
/// kept, not a re-serialised `T`: [`PrimitiveValue::Text`] stands in for
/// every non-numeric kind alike ([`PrimitiveValue`]'s own module
/// documentation), and validating through `T::from_str` without discarding
/// the original text is cheaper than parsing and reformatting.
fn parse_assumed_temporal<T: FromStr>(
    lexer: &mut Lexer<'_>,
    what: &'static str,
) -> Result<Option<PrimitiveValue>, CadlError> {
    if !consume_symbol_if(lexer, ';') {
        return Ok(None);
    }
    let offset = lexer.offset();
    let Some(text) = lexer.read_iso8601() else {
        return Err(match lexer.peek() {
            Some(other) => CadlError::at(offset, format!("expected {what}, found {other}")),
            None => CadlError::at(offset, format!("expected {what}, found end of input")),
        });
    };
    T::from_str(text)
        .map_err(|_| CadlError::at(offset, format!("`{text}` is not a valid {what}")))?;
    Ok(Some(PrimitiveValue::Text(text.to_owned())))
}

fn temporal_point<T: crate::base::SemanticOrd + Clone>(
    value: T,
    offset: usize,
) -> Result<Interval<T>, CadlError> {
    match Interval::point(value) {
        Ok(interval) => Ok(interval),
        Err(e) => Err(CadlError::at(offset, e.to_string())),
    }
}

macro_rules! temporal_primitive {
    ($fn_list:ident, $fn_interval:ident, $fn_primitive:ident, $ty:ty, $what:literal, $variant:ident, $pattern_check:path, $pattern_range:literal) => {
        /// `A-148`: every spelling `odin_values.g4` gives a temporal
        /// interval that this parser reads for a number, through the same
        /// reader: a range, or one bound with a relop (`|>=PT0S|`, how nine
        /// corpus files say "not negative"). Before, only the range was read,
        /// and `|>=PT0S|` was refused as "expected `ISO8601_DURATION`, found
        /// `=`", a symptom rather than the construct.
        fn $fn_interval(lexer: &mut Lexer<'_>) -> Result<Interval<$ty>, CadlError> {
            parse_numeric_interval(lexer, |lexer| expect_temporal(lexer, $what))
        }

        fn $fn_primitive(
            lexer: &mut Lexer<'_>,
        ) -> Result<(CPrimitive, Option<PrimitiveValue>), CadlError> {
            // `A-75`: `c_date`'s own grammar (and its three siblings')
            // puts `*_CONSTRAINT_PATTERN` first among its alternatives,
            // ahead of a value, a list, or an interval — checked here on
            // the same terms, before anything below assumes the text
            // ahead is a value. `$pattern_check` validates the *whole*
            // raw run this peek captures, so a genuine value like
            // `"2024-01-01"` (digits, not the pattern's bare letters)
            // never matches it and falls through unchanged.
            if let Some(raw) = lexer.peek_iso8601()
                && $pattern_check(raw)
            {
                let raw = raw.to_owned();
                // Consume exactly the run just validated — `peek_iso8601`
                // and `read_iso8601` scan identically, so this cannot come
                // back shorter or empty.
                let _ = lexer.read_iso8601();
                // `A-148`: `c_duration`, and only `c_duration`, lets a
                // pattern be narrowed by a range or one value after a `/`:
                // `DURATION_CONSTRAINT_PATTERN ( '/' ( duration_interval_value
                // | duration_value ))?` (`cadl2_primitives.g4`). `PWD/|PT0S..P50W|`
                // is "weeks and days, up to fifty weeks". The other three
                // kinds' rules have no `/` alternative, so for them
                // `$pattern_range` is false and a `/` stays refused.
                //
                // `/` is not one of the lexer's `SYMBOLS` (paths use it), so
                // it arrives as the one-character word an unrecognised
                // character becomes.
                let slash = $pattern_range
                    && matches!(lexer.peek(), Some(Token::Word(ref w)) if w == "/");
                let range = if slash {
                    lexer.next();
                    if matches!(lexer.peek(), Some(Token::Symbol('|'))) {
                        vec![$fn_interval(lexer)?]
                    } else {
                        let value: $ty = expect_temporal(lexer, $what)?;
                        vec![temporal_point(value, lexer.offset())?]
                    }
                } else {
                    Vec::new()
                };
                let assumed = parse_assumed_temporal::<$ty>(lexer, $what)?;
                return Ok((
                    CPrimitive::$variant {
                        range,
                        pattern: Some(raw),
                    },
                    assumed,
                ));
            }
            let constraint = if matches!(lexer.peek(), Some(Token::Symbol('|'))) {
                let range = $fn_interval(lexer)?;
                if matches!(lexer.peek(), Some(Token::Symbol(','))) {
                    return Err(CadlError::at(
                        lexer.offset(),
                        concat!(
                            "more than one range is not representable by this crate's own ",
                            "CPrimitive::",
                            stringify!($variant),
                            " (one Option<Interval<_>>)"
                        ),
                    ));
                }
                CPrimitive::$variant {
                    range: vec![range],
                    pattern: None,
                }
            } else {
                let value: $ty = expect_temporal(lexer, $what)?;
                let mut range = vec![temporal_point(value, lexer.offset())?];
                while consume_symbol_if(lexer, ',') {
                    let value: $ty = expect_temporal(lexer, $what)?;
                    range.push(temporal_point(value, lexer.offset())?);
                }
                CPrimitive::$variant {
                    range,
                    pattern: None,
                }
            };
            let assumed = parse_assumed_temporal::<$ty>(lexer, $what)?;
            Ok((constraint, assumed))
        }
    };
}

temporal_primitive!(
    _unused_date_list,
    parse_date_interval,
    parse_date_primitive,
    Date,
    "ISO8601_DATE",
    Date,
    is_date_pattern,
    false
);
temporal_primitive!(
    _unused_time_list,
    parse_time_interval,
    parse_time_primitive,
    Time,
    "ISO8601_TIME",
    Time,
    is_time_pattern,
    false
);
temporal_primitive!(
    _unused_date_time_list,
    parse_date_time_interval,
    parse_date_time_primitive,
    DateTime,
    "ISO8601_DATE_TIME",
    DateTime,
    is_date_time_pattern,
    false
);
temporal_primitive!(
    _unused_duration_list,
    parse_duration_interval,
    parse_duration_primitive,
    Duration,
    "ISO8601_DURATION",
    Duration,
    is_duration_pattern,
    true
);

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::am::CObject;

    /// A symbol the grammar names is that symbol, not any symbol: `(` where
    /// `[` belongs is refused, and the message names both.
    #[test]
    fn a_wrong_bracket_is_refused_by_name() {
        let error = parse_definition("CLUSTER(id1]").unwrap_err();
        assert_eq!(error.offset, "CLUSTER".len());
        assert!(
            error.to_string().contains("expected `[`, found `(`"),
            "{error}"
        );
    }

    /// Each of these is refused for the reason the message names.
    ///
    /// The older refusal tables only assert `is_err()`, and every
    /// `allow_archetype` entry in them starts at the top level, where a slot is
    /// not a legal start: they fail at offset 15 for that reason and never
    /// reach the slot parser. Here each input sits under an attribute, where
    /// the construct is legal, and the message is checked, so the refusal
    /// asserted is the one the case was written for.
    #[test]
    fn refusals_under_an_attribute_name_the_defect() {
        let cases: &[(&str, &str)] = &[
            (
                "allow_archetype ITEM[id2] matches { include",
                "expected an assertion path, found end of input",
            ),
            (
                "allow_archetype ITEM[id2] matches { include ?",
                "expected `matches`, found end of input",
            ),
            (
                "allow_archetype ITEM[id2] matches { ? }",
                "expected `include`, `exclude`, or `}`, found `?`",
            ),
            (
                "allow_archetype ITEM[id2] matches { include a }",
                "expected `matches`, found `}`",
            ),
            (
                "allow_archetype ITEM[id2] matches { include archetype_id/value matches {/a/} exclude",
                "expected an assertion path, found end of input",
            ),
            (
                "allow_archetype ITEM[id2] matches { include archetype_id/value matches {/a",
                "malformed CONTAINED_REGEXP",
            ),
            (
                "Integer[id3] matches {",
                "expected an integer, found end of input",
            ),
            (
                "Integer[id3] matches {1; -",
                "expected an integer, found end of input",
            ),
            (
                "Boolean[id3] matches {",
                "expected `true` or `false`, found end of input",
            ),
            (
                "Boolean[id3] matches {tr",
                "expected `true` or `false`, found `tr`",
            ),
            ("String[id3] matches {\"abc", "expected a string literal"),
            (
                "Real[id3] matches {|1.0..2.0|, |3.0..4.0|} } } }",
                "more than one C_REAL range",
            ),
            (
                "Date[id3] matches {|2020-01-01..2021-01-01|, |2022-01-01..2023-01-01|} } } }",
                "CPrimitive::Date",
            ),
            (
                "Duration[id3] matches {|PT1H..PT2H|, |PT3H..PT4H|} } } }",
                "CPrimitive::Duration",
            ),
        ];
        for (tail, expected) in cases {
            let source = format!("X[id1] matches {{ items matches {{ {tail}");
            let message = parse_definition(&source).expect_err(&source).to_string();
            assert!(
                message.contains(expected),
                "{source:?}: wanted {expected:?}, got {message:?}"
            );
        }
    }

    /// The token-level helpers each have a "wrong token" and an "end of
    /// input" refusal; both are reached directly here.
    #[test]
    fn the_token_helpers_refuse_wrong_and_missing_tokens() {
        let err = |r: Result<(), CadlError>| r.unwrap_err().to_string();
        assert!(err(expect_dotdot(&mut Lexer::new("x"))).contains("`..`"));
        assert!(err(expect_dotdot(&mut Lexer::new(""))).contains("end of input"));
        assert!(err(expect_symbol(&mut Lexer::new(""), '{')).contains("end of input"));
        assert!(err(expect_symbol(&mut Lexer::new("x"), '{')).contains("expected `{`"));
        assert!(err(expect_keyword(&mut Lexer::new(""), "matches")).contains("end of input"));
        assert!(err(expect_keyword(&mut Lexer::new("x"), "matches")).contains("matches"));
        assert!(expect_word(&mut Lexer::new(""), "a name").is_err());
        assert!(expect_word(&mut Lexer::new("{"), "a name").is_err());
        assert!(expect_signed_integer(&mut Lexer::new("")).is_err());
        assert!(expect_signed_integer(&mut Lexer::new("-")).is_err());
        assert!(expect_signed_integer(&mut Lexer::new("99999999999999999999")).is_err());
        assert!(expect_signed_real(&mut Lexer::new("")).is_err());
        assert!(expect_signed_real(&mut Lexer::new("{")).is_err());
        assert!(parse_assumed_string(&mut Lexer::new(";")).is_err());
        assert!(parse_assumed_string(&mut Lexer::new("; 1")).is_err());
    }

    #[test]
    fn malformed_primitives_and_slots_are_refused() {
        let cases = [
            // two integer / real / temporal ranges
            "X[id1] matches { a matches {|0..1|, |2..3|} }",
            "X[id1] matches { a matches {|0.0..1.0|, |2.0..3.0|} }",
            "X[id1] matches { a matches {|2024-01-01..2024-12-31|, |2025-01-01..2025-12-31|} }",
            // dangling interval, sign, boolean, string, assumed value
            "X[id1] matches { a matches {|0..1|; }",
            "X[id1] matches { a matches {|-}",
            "X[id1] matches { a matches {true; }",
            "X[id1] matches { a matches {true; 1}",
            "X[id1] matches { a matches {\"a\"; }",
            "X[id1] matches { a matches {/x/; 1}",
            "X[id1] matches { a matches {/x/; ",
            "X[id1] matches { a matches {\"a\", }",
            "X[id1] matches { a matches {[at1, ",
            "X[id1] matches { a matches {[at1; ",
            "X[id1] matches { a matches {[atx]} }",
            "X[id1] matches { a matches {2024-",
            "X[id1] matches { a matches {PT",
            // slots
            "allow_archetype X[id1] matches { include }",
            "allow_archetype X[id1] matches { include a }",
            "allow_archetype X[id1] matches { include / }",
            "allow_archetype X[id1] matches { include archetype_id/value matches {/a/} exclude",
            "allow_archetype X[id1] matches { include archetype_id/value matches {/a/} ?",
            "allow_archetype X[id1] matches { include archetype_id/value matches {/a",
            "allow_archetype X[id1] matches { include archetype_id/value",
            "allow_archetype X[id1] matches { include archetype_id/value matches {",
            // malformed generic parameters (`A-150`), trailing content, defaults
            "LIST<DV_TEXT[id1]",
            "LIST<>[id1]",
            "LIST<DV_TEXT,>[id1]",
            "A<B><C>[id1]",
            "LIST<DV_TEXT",
            "C_DV_QUANTITY < property = <[openehr::125]> >",
            "X[id1] trailing",
            "X[id1] matches { a matches {1} } }",
            "X[id1] matches { a existence matches {1..} matches {Y[id2]} }",
            "X[id1] matches { a cardinality matches {*..",
            "X[id1] matches { a cardinality matches {0..*; unordered; } }",
            "X[id1] matches { a cardinality matches {0..*; } }",
            "X[id1] matches { a cardinality matches {0..*; ordered",
            "X[id1] matches { a cardinality matches {0..*; ",
            "X[id1] occurrences matches {*",
            "X[id1] occurrences matches {0..*",
            "X[id1] occurrences matches {1..2",
            "X[id1] matches { a matches {use_node} }",
            "X[id1] matches { a matches {use_node Y} }",
            "X[id1] matches { a matches {use_archetype} }",
            "X[id1] matches { (a, b) matches {[{1}, {2}]} }",
            "X[id1] matches { (a, b) matches {",
            "X[id1] matches { (a, b) }",
        ];
        for c in cases {
            assert!(parse_definition(c).is_err(), "should be refused: {c:?}");
        }
    }

    /// Every one of these is malformed in a distinct way, and each must be
    /// refused rather than parsed or panicked on. They exist to run the
    /// error arms of the parser (`W0.3`: an arm no test runs is a claim no
    /// one checked).
    #[test]
    fn malformed_definitions_are_refused() {
        let cases = [
            "DV_TEXT[id1] matches { value matches {1.. } }",
            "DV_TEXT[id1] matches { value matches {1.",
            "DV_TEXT[id1] occurrences matches {",
            "DV_TEXT[id1] occurrences matches {a}",
            "DV_TEXT[id1] occurrences matches {99999999999999999999}",
            "DV_TEXT[id1] occurrences matches {1..99999999999999999999}",
            "DV_TEXT[id1] occurrences matches {1..x}",
            "DV_TEXT[id1] occurrences matches {1..",
            "DV_TEXT[id1] occurrences matches {-1}",
            "X[id1] matches { items existence matches {0..-1} matches {Y[id2]} }",
            "X[id1] matches { items cardinality matches {0..*; ",
            "X[id1] matches { items cardinality matches {0..*; foo} matches {Y[id2]} }",
            "X[id1] matches { value matches {true, maybe} }",
            "X[id1] matches { value matches {true, ",
            "X[id1] matches { value matches {\"a\", 1} }",
            "X[id1] matches { value matches {1, 5..8} }",
            "X[id1] matches { value matches {1.5, 2.5..3.5} }",
            "X[id1] matches { value matches {|1..|} }",
            "X[id1] matches { value matches {|-",
            "X[id1] matches { value matches {|",
            "X[id1] matches { value matches {",
            "X[id1] matches { value matches {[at99999999999999999999",
            "X[id1] matches { value matches {[zz1]} }",
            "X[id1] matches { value matches {/abc",
            "X[id1] matches { value matches {/abc\n/} }",
            "X[id1] matches { _default = <1> }",
            "X[id1] matches { value matches {Y[id2] matches {",
            "use_node X /a/b",
            "use_node",
            "use_archetype X[openEHR-EHR-X.y.v1]",
            "allow_archetype X[id1] matches { include",
            "allow_archetype X[id1] matches { foo",
            "allow_archetype X[id1] matches { include matches {",
            "allow_archetype X[id1] matches { include",
            "",
            "[",
            "X[",
            "X[id1] matches",
            "X[id1] matches {",
            "X[id1] matches { a matches",
            "X[id1] matches { a matches {",
        ];
        for c in cases {
            assert!(parse_definition(c).is_err(), "should be refused: {c:?}");
        }
    }

    /// `W-23`: these two arms were excluded from coverage as unreachable, and
    /// both are reached by text an archetype can hold.
    #[test]
    fn a_number_and_a_duration_no_value_can_hold_are_refused() {
        let refusal = |value: &str| {
            let source = format!("ELEMENT[id1] matches {{ value matches {{ {value} }} }}");
            parse_definition(&source).unwrap_err().to_string()
        };
        // `REAL` in ADL allows a leading zero; a JSON number, which is what
        // `Real` holds, does not. Refused by decision (`K15.6`, `A-169`).
        for real in ["007.5", "|007.5..10.0|", "|1.0..007.5|"] {
            let message = refusal(real);
            assert!(message.contains("`007.5` has a leading zero"), "{message}");
        }
        // The refusal gives one reason, so no other real may reach it.
        for real in ["0.5", "0.0", "100.50", "1.5e-3", "1.0E+999"] {
            let source = format!("ELEMENT[id1] matches {{ value matches {{ {real} }} }}");
            assert!(parse_definition(&source).is_ok(), "should parse: {real}");
        }
        // 400 nines overflow `f64`, so the length is unknown and cannot be
        // shown equal to itself, which a one-value interval needs.
        let endless = format!("PT{}S", "9".repeat(400));
        for duration in [endless.clone(), format!("PT1S, {endless}")] {
            let message = refusal(&duration);
            assert!(message.contains("Limits_consistent"), "{message}");
        }
    }

    /// `A-168`: a tuple's attribute names are held to what `c_attribute`'s own
    /// name is, and refused by name at the name's own offset.
    #[test]
    fn a_tuple_over_something_that_is_not_an_attribute_name_is_refused() {
        for (name, offset) in [("/", 24), ("a.b", 24)] {
            let source = format!(
                "ELEMENT[id1] matches {{ [{name}, magnitude] matches {{ [{{1}}, {{1}}] }} }}"
            );
            let error = parse_definition(&source).unwrap_err();
            assert_eq!(error.offset, offset, "{error}");
            let message = error.to_string();
            assert!(
                message.contains(&format!("`{name}` is not an attribute name")),
                "{message}"
            );
        }
        let second = "ELEMENT[id1] matches { [units,/] matches { [{1}, {1}] } }";
        assert_eq!(parse_definition(second).unwrap_err().offset, 30);
    }

    /// `W-23`: both parser loops end because of this, and no input reaches it.
    #[test]
    fn a_sub_parser_that_stood_still_is_refused() {
        assert!(expect_progress(3, 4, "a thing").is_ok());
        let error = expect_progress(3, 3, "a thing").unwrap_err();
        assert_eq!(error.offset, 3);
        assert!(
            error.to_string().contains("a thing consumed no input"),
            "{error}"
        );
    }

    #[test]
    fn a_bare_root_with_no_attributes_is_any_allowed() {
        let root = parse_definition("DV_TEXT[id1]").unwrap();
        assert_eq!(root.rm_type_name(), "DV_TEXT");
        assert_eq!(root.node_id(), Some("id1"));
        assert!(root.attributes().is_empty());
    }

    #[test]
    fn a_nested_element_with_a_string_constraint() {
        let source = r#"
            CLUSTER[id1] matches {
                items cardinality matches {0..*} matches {
                    ELEMENT[id2] occurrences matches {0..1} matches {
                        value matches {
                            DV_TEXT[id3] occurrences matches {1} matches {
                                value matches {"a", "b"}
                            }
                        }
                    }
                }
            }
        "#;
        let root = parse_definition(source).unwrap();
        assert_eq!(root.rm_type_name(), "CLUSTER");
        let items = &root.attributes()[0];
        assert_eq!(items.rm_attribute_name(), "items");
        assert!(items.cardinality().is_some());
        let CObject::Complex(element) = &items.children()[0] else {
            panic!("expected a complex ELEMENT");
        };
        assert_eq!(element.node_id(), Some("id2"));
        let CObject::Complex(dv_text) = &element.attributes()[0].children()[0] else {
            panic!("expected a complex DV_TEXT");
        };
        let CObject::Primitive(leaf) = &dv_text.attributes()[0].children()[0] else {
            panic!("expected a primitive String value");
        };
        assert_eq!(
            leaf.constraint(),
            &CPrimitive::String {
                list: vec!["a".to_owned(), "b".to_owned()],
            }
        );
    }

    #[test]
    fn a_terminology_constraint_may_state_its_strength() {
        let read = |text: &str| {
            let source =
                format!("DV_CODED_TEXT[id1] matches {{ defining_code matches {{{text}}} }}");
            let root = parse_definition(&source).map_err(|error| error.to_string())?;
            let CObject::Primitive(code) = &root.attributes()[0].children()[0] else {
                panic!("expected a primitive for {text}");
            };
            let CPrimitive::TerminologyCode {
                constraint,
                constraint_status,
            } = code.constraint()
            else {
                panic!("expected a terminology code for {text}");
            };
            Ok::<_, String>((constraint.clone().unwrap(), *constraint_status))
        };
        for (word, status) in [
            ("", None),
            ("required ", Some(ConstraintStatus::Required)),
            ("extensible ", Some(ConstraintStatus::Extensible)),
            ("preferred ", Some(ConstraintStatus::Preferred)),
            ("example ", Some(ConstraintStatus::Example)),
        ] {
            for text in [
                format!("{word}[ac1]"),
                format!("Terminology_code[id2] matches {{{word}[ac1]}}"),
            ] {
                assert_eq!(read(&text), Ok(("ac1".to_owned(), status)), "{text}");
            }
        }
        assert!(read("preferred").is_err());
        assert!(read(r#"preferred "a""#).is_err());
    }

    #[test]
    fn a_quantity_with_a_real_range_and_a_terminology_code() {
        let source = r#"
            DV_QUANTITY[id1] matches {
                property matches {
                    Terminology_code[id2] occurrences matches {1} matches {[ac1]}
                }
                magnitude matches {
                    Real[id3] occurrences matches {1} matches {|0.0..1000.0|}
                }
                units matches {"mm[Hg]"}
            }
        "#;
        let root = parse_definition(source).unwrap();
        let property = &root.attributes()[0];
        let CObject::Primitive(code) = &property.children()[0] else {
            panic!("expected a primitive Terminology_code");
        };
        assert_eq!(
            code.constraint(),
            &CPrimitive::TerminologyCode {
                constraint: Some("ac1".to_owned()),
                constraint_status: None,
            }
        );
        let magnitude = &root.attributes()[1];
        let CObject::Primitive(real) = &magnitude.children()[0] else {
            panic!("expected a primitive Real");
        };
        assert_eq!(
            real.constraint(),
            &CPrimitive::Real {
                list: Vec::new(),
                range: Some(
                    Interval::closed("0.0".parse().unwrap(), "1000.0".parse().unwrap()).unwrap()
                ),
            }
        );
        // `units` uses the unwrapped shorthand: no `String[atN]` wrapper.
        let units = &root.attributes()[2];
        let CObject::Primitive(unwrapped) = &units.children()[0] else {
            panic!("expected an unwrapped primitive String");
        };
        assert_eq!(
            unwrapped.node_id(),
            Some(CPrimitiveObject::PRIMITIVE_NODE_ID)
        );
    }

    /// The trailing `'; ' <value>` every primitive kind but
    /// `Terminology_code` shares (`cadl2_primitives.g4`'s own
    /// `assumed_*_value` productions) — one case per kind, wrapped, so each
    /// confirms both the parse and that `with_assumed_value` (`A-48`) is
    /// actually reached rather than the value being read and discarded.
    /// `Date` stands in for all four temporal kinds, which share one macro
    /// (`temporal_primitive!`) and, since `A-65`, one lexer scan
    /// (`Lexer::read_iso8601`); the other three get their own end-to-end
    /// coverage in `a_temporal_primitive_of_each_kind_is_parsed` below.
    #[test]
    fn a_wrapped_primitives_assumed_value_is_attached() {
        let cases: &[(&str, &str, PrimitiveValue)] = &[
            ("Boolean", "true; false", PrimitiveValue::Boolean(false)),
            (
                "String",
                "\"a\", \"b\"; \"a\"",
                PrimitiveValue::Text("a".to_owned()),
            ),
            ("Integer", "|0..10|; 5", PrimitiveValue::Integer(5)),
            (
                "Real",
                "|0.0..10.0|; 5.0",
                PrimitiveValue::Real("5.0".parse().unwrap()),
            ),
            (
                "Date",
                "2024-01-01; 2024-06-15",
                PrimitiveValue::Text("2024-06-15".to_owned()),
            ),
        ];
        for (kind, body, want) in cases {
            let source = format!(
                "ELEMENT[id1] matches {{ value matches {{ {kind}[id2] occurrences matches {{1}} \
                 matches {{{body}}} }} }}"
            );
            let root = parse_definition(&source).unwrap();
            let CObject::Primitive(leaf) = &root.attributes()[0].children()[0] else {
                panic!("expected a primitive {kind}, source: {source}");
            };
            assert_eq!(
                leaf.assumed_value(),
                Some(want),
                "kind {kind}, source: {source}"
            );
        }
    }

    /// `A-65`: before `Lexer::read_iso8601` existed, none of these four
    /// kinds could parse a single literal — `Date`'s own coverage is above
    /// (a discrete value, via the assumed-value test); this covers a
    /// discrete `Time`, a ranged `Date_time`, and a `Duration`, so every
    /// kind the shared `temporal_primitive!` macro generates has been
    /// exercised at least once through the full `parse_definition` path.
    #[test]
    fn a_temporal_primitive_of_each_kind_is_parsed() {
        let cases: &[(&str, &str)] = &[
            ("Time", "12:30:00"),
            ("Date_time", "|2024-01-01T00:00:00..2024-12-31T23:59:59|"),
            ("Duration", "P1Y2M3DT4H5M6S"),
        ];
        for (kind, body) in cases {
            let source = format!(
                "ELEMENT[id1] matches {{ value matches {{ {kind}[id2] occurrences matches {{1}} \
                 matches {{{body}}} }} }}"
            );
            let root = parse_definition(&source).unwrap();
            let CObject::Primitive(leaf) = &root.attributes()[0].children()[0] else {
                panic!("expected a primitive {kind}, source: {source}");
            };
            assert_eq!(leaf.rm_type_name(), *kind);
        }
    }

    /// The unwrapped shorthand (`c_objects`'s own `parse_inline_primitive`
    /// call, `None` hint) reaches the same assumed-value path as the
    /// wrapped form above — a second call site, not a second
    /// implementation (`lib:A-33`).
    #[test]
    fn an_unwrapped_primitives_assumed_value_is_attached() {
        let source = r#"CLUSTER[id1] matches { units matches {"mm[Hg]", "kPa"; "mm[Hg]"} }"#;
        let root = parse_definition(source).unwrap();
        let CObject::Primitive(leaf) = &root.attributes()[0].children()[0] else {
            panic!("expected an unwrapped primitive String");
        };
        assert_eq!(
            leaf.assumed_value(),
            Some(&PrimitiveValue::Text("mm[Hg]".to_owned()))
        );
    }

    /// The unwrapped boolean shorthand reached through `c_objects` itself
    /// (`attr matches {true}`), not through a `C_ATTRIBUTE_TUPLE` row —
    /// the path `starts_inline_primitive`'s own `true`/`false` keyword
    /// checks actually gate. `A-75`'s mutation run found the `||` between
    /// them reachable by no test: every prior unwrapped-boolean test went
    /// through a tuple row's `c_primitive_tuple_item`, which calls
    /// `parse_inline_primitive` directly and never consults
    /// `starts_inline_primitive` at all.
    #[test]
    fn an_unwrapped_boolean_via_c_objects_is_a_c_boolean() {
        let source = "CLUSTER[id1] matches { flag matches {true} }";
        let root = parse_definition(source).unwrap();
        let CObject::Primitive(leaf) = &root.attributes()[0].children()[0] else {
            panic!("expected an unwrapped primitive Boolean");
        };
        assert_eq!(
            leaf.constraint(),
            &CPrimitive::Boolean {
                allow_true: true,
                allow_false: false
            }
        );
        let source = "CLUSTER[id1] matches { flag matches {false} }";
        let root = parse_definition(source).unwrap();
        let CObject::Primitive(leaf) = &root.attributes()[0].children()[0] else {
            panic!("expected an unwrapped primitive Boolean");
        };
        assert_eq!(
            leaf.constraint(),
            &CPrimitive::Boolean {
                allow_true: false,
                allow_false: true
            }
        );
    }

    /// `[ac3; at5]`: an ac-code's assumed at-code, the one assumed-value
    /// shape with its own grammar production rather than a trailing `;
    /// <value>` — read inside `parse_terminology_code_primitive` itself.
    #[test]
    fn an_ac_codes_assumed_at_code_is_attached() {
        let source = "ELEMENT[id1] matches { value matches { Terminology_code[id2] \
                       occurrences matches {1} matches {[ac1; at5]} } }";
        let root = parse_definition(source).unwrap();
        let CObject::Primitive(leaf) = &root.attributes()[0].children()[0] else {
            panic!("expected a primitive Terminology_code");
        };
        assert_eq!(
            leaf.constraint(),
            &CPrimitive::TerminologyCode {
                constraint: Some("ac1".to_owned()),
                constraint_status: None,
            }
        );
        assert_eq!(
            leaf.assumed_value(),
            Some(&PrimitiveValue::Text("at5".to_owned()))
        );
    }

    /// The grammar's own note: an assumed at-code may only follow an
    /// ac-code, never a bare at-code — `[at5; at6]` is refused, not
    /// silently accepted with the second code ignored.
    #[test]
    fn an_at_codes_own_assumed_value_is_refused_not_silently_ignored() {
        let source = "ELEMENT[id1] matches { value matches { Terminology_code[id2] \
                       occurrences matches {1} matches {[at5; at6]} } }";
        let err = parse_definition(source).unwrap_err();
        assert!(err.reason.contains("ac-code"), "{err}");
    }

    /// `c_attribute`'s own `SYM_MATCHES CONTAINED_REGEXP` shorthand: no
    /// wrapping `String[id]` node, the attribute's single child built
    /// directly as an unwrapped `C_STRING` whose `list` holds the pattern
    /// with its own delimiters intact (`A-63`'s single-list shape).
    #[test]
    fn an_attributes_contained_regexp_shorthand_builds_an_unwrapped_c_string() {
        let source = r"CLUSTER[id1] matches { units matches {/mm\[Hg\]|kPa/} }";
        let root = parse_definition(source).unwrap();
        let CObject::Primitive(leaf) = &root.attributes()[0].children()[0] else {
            panic!("expected an unwrapped primitive String");
        };
        assert_eq!(leaf.node_id(), Some(CPrimitiveObject::PRIMITIVE_NODE_ID));
        assert_eq!(
            leaf.constraint(),
            &CPrimitive::String {
                list: vec![r"/mm\[Hg\]|kPa/".to_owned()]
            }
        );
        assert_eq!(leaf.assumed_value(), None);
    }

    /// `CONTAINED_REGEXP`'s own optional `'; ' STRING` assumed value,
    /// carried through to the same `C_PRIMITIVE_OBJECT.assumed_value`
    /// (`A-48`) every other assumed-value form in this parser attaches to.
    #[test]
    fn a_contained_regexps_own_assumed_value_is_attached() {
        let source = r#"CLUSTER[id1] matches { units matches {/mm\[Hg\]|kPa/; "mm[Hg]"} }"#;
        let root = parse_definition(source).unwrap();
        let CObject::Primitive(leaf) = &root.attributes()[0].children()[0] else {
            panic!("expected an unwrapped primitive String");
        };
        assert_eq!(
            leaf.assumed_value(),
            Some(&PrimitiveValue::Text("mm[Hg]".to_owned()))
        );
    }

    /// A `^…^`-delimited regex (`CARET_REGEXP`, `base_lexer.g4`'s other
    /// delimiter form) is recognised on the same terms as `/…/`.
    #[test]
    fn a_caret_delimited_contained_regexp_is_recognised() {
        let source = r"CLUSTER[id1] matches { units matches {^mm\^Hg\^^} }";
        let root = parse_definition(source).unwrap();
        let CObject::Primitive(leaf) = &root.attributes()[0].children()[0] else {
            panic!("expected an unwrapped primitive String");
        };
        assert_eq!(
            leaf.constraint(),
            &CPrimitive::String {
                list: vec![r"^mm\^Hg\^^".to_owned()]
            }
        );
    }

    /// A `CONTAINED_REGEXP` with no closing delimiter before the end of
    /// input is refused, naming the malformation, not silently treated as
    /// an ordinary `{c_objects}` block (which would then fail with a much
    /// less specific error, or in the worst case at the wrong offset).
    #[test]
    fn an_unterminated_contained_regexp_is_refused_naming_it() {
        let source = "CLUSTER[id1] matches { units matches {/mm[Hg]kPa }";
        let err = parse_definition(source).unwrap_err();
        assert!(err.reason.contains("malformed CONTAINED_REGEXP"), "{err}");
    }

    /// The other real slice of `K15.10` this parser implements: an
    /// `ARCHETYPE_SLOT`'s own `include`/`exclude` assertions, each the one
    /// shape `parse_slot_assertion` supports. Two assertions under one
    /// `include` (`assertion+`, not exactly one) and one under `exclude`,
    /// so both the "more than one" loop and the keyword switch are
    /// exercised in the same fixture.
    #[test]
    fn an_archetype_slots_include_and_exclude_assertions_are_carried() {
        let source = "CLUSTER[id1] matches { items matches { allow_archetype CLUSTER[id2] \
                       occurrences matches {0..1} matches { \
                       include \
                       archetype_id/value matches {/openEHR-EHR-CLUSTER\\.device\\..*/} \
                       archetype_id/value matches {/openEHR-EHR-CLUSTER\\.exposure\\..*/} \
                       exclude \
                       archetype_id/value matches {/.*\\.experimental\\..*/} \
                       } } }";
        let root = parse_definition(source).unwrap();
        let CObject::Slot(slot) = &root.attributes()[0].children()[0] else {
            panic!("expected an ARCHETYPE_SLOT");
        };
        assert_eq!(slot.includes().len(), 2);
        assert_eq!(
            slot.includes()[0],
            "archetype_id/value matches {/openEHR-EHR-CLUSTER\\.device\\..*/}"
        );
        assert_eq!(slot.excludes().len(), 1);
        assert!(!slot.any_allowed());
        assert!(!slot.is_closed());
    }

    /// `A-71`, `K15.32`: an omitted `occurrences` is AOM2's own `Void`,
    /// carried as `None` — not refused (the rule before `A-71`), and not
    /// filled in by the parser either, since a round trip must not invent
    /// what the author omitted. `effective_occurrences` infers it from the
    /// owning attribute when asked: `0..1` under a single-valued attribute,
    /// `0..upper` under a container, `0..*` under one with no `cardinality`
    /// written (`K15.39`).
    #[test]
    fn occurrences_omitted_on_a_non_root_node_is_carried_unstated_and_inferred_from_its_owner() {
        let root =
            parse_definition("CLUSTER[id1] matches { items matches { ELEMENT[id2] matches { } } }")
                .unwrap();
        let items = &root.attributes()[0];
        assert_eq!(items.children()[0].occurrences(), None);
        assert_eq!(
            items.children()[0].effective_occurrences(items),
            Some(MultiplicityInterval::from_zero_to(None))
        );

        let root =
            parse_definition("ELEMENT[id1] matches { value matches { DV_TEXT[id2] matches { } } }")
                .unwrap();
        let value = &root.attributes()[0];
        assert_eq!(value.children()[0].occurrences(), None);
        assert_eq!(
            value.children()[0].effective_occurrences(value),
            Some(MultiplicityInterval::from_zero_to(Some(1)))
        );

        let root = parse_definition(
            "CLUSTER[id1] matches { items cardinality matches {0..3} matches { ELEMENT[id2] matches { } } }",
        )
        .unwrap();
        let items = &root.attributes()[0];
        assert_eq!(items.children()[0].occurrences(), None);
        assert_eq!(
            items.children()[0].effective_occurrences(items),
            Some(MultiplicityInterval::from_zero_to(Some(3)))
        );
        // The root itself: AOM2 fixes it at exactly one, and there is no
        // owning attribute to infer from, so the parser states it.
        assert_eq!(root.occurrences(), Some(&ROOT_OCCURRENCES));
    }

    /// The one assertion shape this parser still refuses: `constraint_expr`
    /// allows `'{' c_inline_primitive_object '}'` as an alternative to
    /// `CONTAINED_REGEXP`, and only the latter is implemented
    /// (`parse_slot_assertion`'s own documentation) — a quoted-string form
    /// is refused by name, not silently accepted as though it were a
    /// regex. Occurrences are stated so this refusal, not "occurrences
    /// omitted", is the one that fires.
    #[test]
    fn a_slot_assertion_using_a_quoted_string_instead_of_a_regex_is_refused() {
        let source = "CLUSTER[id1] matches { items matches { allow_archetype CLUSTER[id2] \
                       occurrences matches {0..1} matches { include \
                       archetype_id/value matches {\"literal\"} } } }";
        let err = parse_definition(source).unwrap_err();
        assert!(err.reason.contains("CONTAINED_REGEXP"), "{err}");
    }

    /// A closed slot's own grammar production carries no `c_occurrences`
    /// and no assertions. Until `A-71` gave [`crate::am::ArchetypeSlot`] an
    /// `Option` to hold that absence, this was refused by name (`A-62`);
    /// now (`A-73`) it is built closed, with occurrences unstated, and
    /// nothing after `closed` is consumed.
    #[test]
    fn a_closed_archetype_slot_is_parsed_closed_with_unstated_occurrences() {
        let source = "CLUSTER[id1] matches { items matches { allow_archetype CLUSTER[id2] \
                       closed } }";
        let root = parse_definition(source).unwrap();
        let CObject::Slot(slot) = &root.attributes()[0].children()[0] else {
            panic!("expected an ARCHETYPE_SLOT");
        };
        assert!(slot.is_closed());
        assert_eq!(slot.occurrences(), None);
        assert!(slot.includes().is_empty() && slot.excludes().is_empty());
        assert_eq!(slot.node_id(), "id2");
    }

    /// The one `ARCHETYPE_SLOT` form this parser does build: no `matches`
    /// clause at all, so `any_allowed()` is true and
    /// `am::validate::walk_slot` (`A-60`) can fully check whatever, if
    /// anything, fills it.
    #[test]
    fn an_unrestricted_archetype_slot_is_parsed() {
        let source = "CLUSTER[id1] matches { items matches { allow_archetype ELEMENT[id2] \
                       occurrences matches {0..1} } }";
        let root = parse_definition(source).unwrap();
        let CObject::Slot(slot) = &root.attributes()[0].children()[0] else {
            panic!("expected an ARCHETYPE_SLOT");
        };
        assert_eq!(slot.node_id(), "id2");
        assert!(!slot.is_closed());
        assert!(slot.any_allowed());
    }

    /// `c_archetype_root`'s `archetype_ref` is reconstructed by slicing the
    /// source, not by tokenizing it (`expect_archetype_ref`'s own
    /// documentation) — this is the fixture that proves the slice is exact
    /// across the `-`-separated `rm_publisher-rm_package-rm_class` prefix
    /// the lexer's own word-scanner splits into several tokens.
    #[test]
    fn a_use_archetype_is_parsed_into_a_c_archetype_root() {
        let source = "CLUSTER[id1] matches { items matches { \
                       use_archetype CLUSTER[id2, openEHR-EHR-CLUSTER.device.v1] \
                       occurrences matches {0..1} } }";
        let root = parse_definition(source).unwrap();
        let CObject::ArchetypeRoot(filled) = &root.attributes()[0].children()[0] else {
            panic!("expected a C_ARCHETYPE_ROOT");
        };
        assert_eq!(filled.node_id(), Some("id2"));
        assert_eq!(filled.archetype_ref(), "openEHR-EHR-CLUSTER.device.v1");
    }

    /// ADL 1.5's `use_archetype` omits the id code the ADL 2 grammar this
    /// parser implements requires — `CIMI-CORE-CLUSTER...` with no comma
    /// anywhere before the closing `]` — and the refusal must name *that*
    /// problem, not misreport `CIMI` as a badly-formed id code (corpus run
    /// 1, candidate 3; open through run 6, closed here).
    #[test]
    fn a_use_archetype_with_no_id_code_names_the_missing_code_not_cimi() {
        let source = "CLUSTER[id1] matches { items matches { \
                       use_archetype ITEM_GROUP[CIMI-CORE-CLUSTER.panel.v0] \
                       occurrences matches {0..1} } }";
        let err = parse_definition(source).unwrap_err();
        let message = err.to_string();
        assert!(
            message.contains("expected an id code before the archetype reference"),
            "unexpected message: {message}"
        );
        assert!(!message.contains("`CIMI`"), "still blaming CIMI: {message}");
    }

    /// The generic message survives for an id code that is simply
    /// malformed — a comma still follows it, so this is not the ADL 1.5
    /// no-id-code shape [`expect_use_archetype_node_id`] special-cases.
    #[test]
    fn a_use_archetype_with_a_malformed_id_code_keeps_the_generic_message() {
        let source = "CLUSTER[id1] matches { items matches { \
                       use_archetype ITEM_GROUP[banana, openEHR-EHR-CLUSTER.device.v1] \
                       occurrences matches {0..1} } }";
        let err = parse_definition(source).unwrap_err();
        let message = err.to_string();
        assert!(
            message.contains("`banana` is not a valid id-, at-, or ac-code"),
            "unexpected message: {message}"
        );
    }

    /// ADL 2 deprecates `matches {*}` and recommends that parsers accept it
    /// silently (`A-199`), on the root, on an object below it and on an attribute.
    #[test]
    fn matches_anything_is_no_constraint() {
        for (with, without) in [
            ("CLUSTER[id1] matches {*}", "CLUSTER[id1]"),
            (
                "CLUSTER[id1] matches { items matches { ELEMENT[id2] matches { * } } }",
                "CLUSTER[id1] matches { items matches { ELEMENT[id2] } }",
            ),
            (
                "ELEMENT[id1] matches { value matches {*} }",
                "ELEMENT[id1] matches { value }",
            ),
            (
                "DV_TEXT[id1] matches { value matches { String[id2] matches {*} } }",
                "DV_TEXT[id1] matches { value matches { String[id2] } }",
            ),
        ] {
            let with = parse_definition(with).unwrap();
            assert_eq!(with, parse_definition(without).unwrap());
        }
        // Only the whole of it: a `*` beside an attribute is not a constraint.
        for source in [
            "CLUSTER[id1] matches {* items}",
            "CLUSTER[id1] matches { items matches {*, *} }",
        ] {
            assert!(parse_definition(source).is_err(), "{source}");
        }
    }

    /// A primitive with nothing after it allows any value of its own kind. Each
    /// kind but `Boolean` was given a `C_BOOLEAN`, which no such value meets
    /// (`A-199`).
    #[test]
    fn a_primitive_with_no_constraint_is_of_its_own_kind() {
        for (name, tag) in [
            ("Boolean", "C_BOOLEAN"),
            ("String", "C_STRING"),
            ("Integer", "C_INTEGER"),
            ("Real", "C_REAL"),
            ("Date", "C_DATE"),
            ("Time", "C_TIME"),
            ("Date_time", "C_DATE_TIME"),
            ("Duration", "C_DURATION"),
            ("Terminology_code", "C_TERMINOLOGY_CODE"),
        ] {
            let source = format!("X[id1] matches {{ value matches {{ {name}[id2] }} }}");
            let json = serde_json::to_string(&parse_definition(&source).unwrap()).unwrap();
            assert!(
                json.contains(&format!("\"constraint\":{{\"_type\":\"{tag}\"")),
                "{json}"
            );
        }
    }

    /// `matches`, `is_in` and `∈` are one keyword (`SYM_MATCHES`).
    #[test]
    fn matches_may_be_spelled_three_ways() {
        let source = "CLUSTER[id1] matches { items existence matches {0..1} cardinality matches \
             {0..*; unordered} matches { ELEMENT[id2] occurrences matches {0..1} matches \
             { value matches { DV_TEXT[id3] matches { value matches { String[id4] matches \
             {\"a\"} } } } } allow_archetype CLUSTER[id5] matches { include \
             archetype_id/value matches {/a/} } } }";
        let expected = parse_definition(source).unwrap();
        for word in ["is_in", "∈"] {
            // A slot's assertion is kept as it is written, so its word stays.
            let spelled = source
                .replace("matches", word)
                .replace(&format!("value {word} {{/a/"), "value matches {/a/");
            assert_eq!(parse_definition(&spelled).unwrap(), expected, "{word}");
        }
    }

    /// `c_complex_object_proxy`'s trailing `ADL_PATH` is read as raw text up
    /// to the next whitespace ([`super::cadl_lexer::Lexer::read_raw_path`]),
    /// and its `occurrences` builds `None` — AOM2's own `Void` meaning
    /// `use_target_occurrences()` — rather than being refused, unlike every
    /// other node kind an absent `occurrences` refuses.
    #[test]
    fn a_use_node_with_no_stated_occurrences_defers_to_its_target() {
        let source = "CLUSTER[id1] matches { items matches { \
                       use_node ELEMENT[id2] /items[id9] } }";
        let root = parse_definition(source).unwrap();
        let CObject::Proxy(proxy) = &root.attributes()[0].children()[0] else {
            panic!("expected a C_COMPLEX_OBJECT_PROXY");
        };
        assert_eq!(proxy.node_id(), Some("id2"));
        assert_eq!(proxy.target_path(), "/items[id9]");
        assert_eq!(proxy.occurrences(), None);
    }

    /// `A-70`: `c_attribute`'s `ADL_PATH` alternative — an attribute in
    /// differential form, the way a specialised archetype states only what
    /// it redefines. The corpus file that surfaced this
    /// (`openEHR-EHR-OBSERVATION.redefine_cardinality.v1.0.0.adls`) has
    /// exactly this shape: a path, a cardinality, no children.
    #[test]
    fn a_differential_path_attribute_is_parsed_with_its_parent_path_split_off() {
        let source =
            "OBSERVATION[id1.1] matches { /data/events cardinality matches {2..8; ordered} }";
        let root = parse_definition(source).unwrap();
        let attr = &root.attributes()[0];
        assert_eq!(attr.rm_attribute_name(), "events");
        assert_eq!(attr.differential_path(), Some("/data"));
        assert!(attr.cardinality().is_some());
        assert!(attr.children().is_empty());
    }

    /// The other way round: a bare name has no differential path at all.
    /// cargo-mutants turned the first shape's "is this a path?" guard into
    /// `true`, giving every plain attribute a parent of `/`, and nothing
    /// asserted the absence.
    #[test]
    fn a_plain_attribute_has_no_differential_path() {
        let root = parse_definition(
            "CLUSTER[id1] matches { items cardinality matches {0..*} matches { \
                                     ELEMENT[id2] occurrences matches {0..1} } }",
        )
        .unwrap();
        assert_eq!(root.attributes()[0].rm_attribute_name(), "items");
        assert_eq!(root.attributes()[0].differential_path(), None);
    }

    #[test]
    fn a_relative_differential_path_keeps_its_predicates_in_the_parent_part() {
        let source = "CLUSTER[id1.1] matches { items[id2]/value matches { \
                       DV_QUANTITY[id0.16] occurrences matches {0..1} } }";
        let root = parse_definition(source).unwrap();
        let attr = &root.attributes()[0];
        assert_eq!(attr.rm_attribute_name(), "value");
        assert_eq!(attr.differential_path(), Some("items[id2]"));
        assert_eq!(attr.children().len(), 1);
    }

    #[test]
    fn a_root_level_differential_path_names_the_root_as_its_parent() {
        let root = parse_definition("CLUSTER[id1.1] matches { /items cardinality matches {1..*} }")
            .unwrap();
        assert_eq!(root.attributes()[0].differential_path(), Some("/"));
        assert_eq!(root.attributes()[0].rm_attribute_name(), "items");
    }

    /// Before `A-70` the lexer's fallback made `/` a one-character "word"
    /// and this parser accepted it as an attribute name, so `/data/events`
    /// became three attributes and failed later as a `VOKU` duplicate — a
    /// refusal naming the wrong thing (`K15.6`). A name that is not an
    /// identifier is now refused as one, and a path ending in `/` names no
    /// attribute at all.
    #[test]
    fn a_name_that_is_not_an_identifier_is_refused_by_name() {
        let err = parse_definition("CLUSTER[id1] matches { : matches {} }").unwrap_err();
        assert!(err.reason.contains("is not an attribute name"), "{err}");
        let err = parse_definition("CLUSTER[id1] matches { /data/ matches {} }").unwrap_err();
        assert!(err.reason.contains("is not an attribute name"), "{err}");
    }

    /// One wrapped primitive under `ELEMENT[id1]/value`, for the tests
    /// below that need the parsed `C_PRIMITIVE_OBJECT` itself.
    fn wrapped(kind: &str, body: &str) -> Result<CPrimitiveObject, CadlError> {
        let source = format!(
            "ELEMENT[id1] matches {{ value matches {{ {kind}[id2] occurrences matches {{1}} \
             matches {{{body}}} }} }}"
        );
        let root = parse_definition(&source)?;
        let CObject::Primitive(p) = &root.attributes()[0].children()[0] else {
            panic!("expected a C_PRIMITIVE_OBJECT");
        };
        Ok(p.clone())
    }

    /// The mutation-testing job (CI run 33775455452) found both of
    /// `parse_assumed_boolean`'s match guards reachable by no test: only
    /// `; false` was ever parsed, so `; true` refused, or `; maybe`
    /// accepted as `false`, went unnoticed.
    #[test]
    fn an_assumed_boolean_is_read_either_way_and_anything_else_is_refused() {
        assert_eq!(
            wrapped("Boolean", "true, false; true")
                .unwrap()
                .assumed_value(),
            Some(&PrimitiveValue::Boolean(true))
        );
        assert_eq!(
            wrapped("Boolean", "true, false; false")
                .unwrap()
                .assumed_value(),
            Some(&PrimitiveValue::Boolean(false))
        );
        let err = wrapped("Boolean", "true; maybe").unwrap_err();
        assert!(err.reason.contains("expected `true` or `false`"), "{err}");
    }

    /// Same run: no test parsed an integer *list*, so the `,` loop in
    /// `parse_integer_primitive` could be inverted unnoticed.
    #[test]
    fn an_integer_list_is_read_whole() {
        assert_eq!(
            wrapped("Integer", "1, 2, 3").unwrap().constraint(),
            &CPrimitive::Integer {
                list: vec![1, 2, 3],
                range: None
            }
        );
        assert_eq!(
            wrapped("Integer", "7").unwrap().constraint(),
            &CPrimitive::Integer {
                list: vec![7],
                range: None
            }
        );
    }

    /// Same run: `use_node`'s stated occurrences were only ever tested
    /// absent, so `parse_optional_occurrences` returning `None` for a
    /// stated one went unnoticed.
    #[test]
    fn a_use_nodes_stated_occurrences_are_kept() {
        let source = "CLUSTER[id1] matches { items cardinality matches {0..*} matches { \
                       use_node ELEMENT[id2] occurrences matches {0..3} /items[id9] } }";
        let root = parse_definition(source).unwrap();
        let CObject::Proxy(proxy) = &root.attributes()[0].children()[0] else {
            panic!("expected a C_COMPLEX_OBJECT_PROXY");
        };
        assert_eq!(
            proxy.occurrences(),
            Some(&MultiplicityInterval::new(0, Some(3)).unwrap())
        );
    }

    /// Same run: an assumed code that is well-formed but an `ac`-code, not
    /// an `at`-code — the second half of the check, which the malformed
    /// case alone never exercised.
    #[test]
    fn an_assumed_code_that_is_an_ac_code_is_refused_as_not_an_at_code() {
        let err =
            parse_definition("ELEMENT[id1] matches { value matches { [ac1; ac2] } }").unwrap_err();
        assert!(err.reason.contains("is not a valid at-code"), "{err}");
    }

    /// `A-67`: `C_ATTRIBUTE_TUPLE` syntax itself is now implemented, but a
    /// row's own items are always the unwrapped shorthand — the grammar
    /// gives `c_primitive_tuple_item` no room for a wrapping `rm_type_id`
    /// — so AOM2's own canonical `{units, magnitude}` example, whose
    /// magnitude column is a *range*, depends on the unwrapped interval's
    /// kind being decidable. Until `A-72` this test asserted the refusal
    /// `A-67` gave it; the grammar decides the kind by token
    /// (`odin_values.g4`), so it now asserts the parse: the row's second
    /// item is a `C_INTEGER` range.
    #[test]
    fn a_c_attribute_tuple_with_an_unwrapped_interval_item_is_parsed() {
        let source = r#"
            DV_QUANTITY[id1] matches {
                [units, magnitude] matches {
                    [{"mm[Hg]"}, {|0..300|}]
                }
            }
        "#;
        let root = parse_definition(source).unwrap();
        let tuple = &root.attribute_tuples()[0];
        let row = &tuple.tuples()[0];
        assert_eq!(
            row.members()[1].constraint(),
            &CPrimitive::Integer {
                list: Vec::new(),
                range: Some(Interval::closed(0, 300).unwrap())
            }
        );
    }

    /// `A-72`: the kind of an unwrapped interval is its first bound's token
    /// — `INTEGER` builds `integer_interval_value`, `REAL` builds
    /// `real_interval_value` (`odin_values.g4`) — so `|0..100|` is a
    /// `C_INTEGER` and `|0.0..100.0|` a `C_REAL`, with or without an assumed
    /// value, and a bound mixing the two is refused by name as the grammar
    /// refuses it. The corpus file that surfaced this
    /// (`openehr-TEST_PKG-WHOLE.assumed_values.v1.0.0.adls`) writes
    /// `integer_attr3 matches {|0..100|; 10}`.
    #[test]
    fn an_unwrapped_intervals_kind_is_decided_by_its_first_bounds_token() {
        let parse = |body: &str| {
            let root =
                parse_definition(&format!("WHOLE[id1] matches {{ attr matches {{{body}}} }}"))
                    .unwrap();
            let CObject::Primitive(p) = &root.attributes()[0].children()[0] else {
                panic!("expected a C_PRIMITIVE_OBJECT");
            };
            p.clone()
        };
        let integer = parse("|0..100|; 10");
        assert_eq!(
            integer.constraint(),
            &CPrimitive::Integer {
                list: Vec::new(),
                range: Some(Interval::closed(0, 100).unwrap())
            }
        );
        assert_eq!(integer.assumed_value(), Some(&PrimitiveValue::Integer(10)));
        let real = parse("|0.0..100.0|");
        assert!(
            matches!(real.constraint(), CPrimitive::Real { range: Some(_), .. }),
            "{real:?}"
        );
        let negative = parse("|-5..5|");
        assert!(matches!(
            negative.constraint(),
            CPrimitive::Integer { range: Some(_), .. }
        ));
        // Bounds that share a prefix with an ISO 8601 shape — four digits,
        // or two — are numbers all the same: `looks_iso8601` needs the
        // `-` or `:` too. cargo-mutants turned each `&&` and `==` in it
        // and nothing noticed until these two.
        assert!(matches!(
            parse("|1000..2000|").constraint(),
            CPrimitive::Integer { range: Some(_), .. }
        ));
        assert!(matches!(
            parse("|10..20|").constraint(),
            CPrimitive::Integer { range: Some(_), .. }
        ));
        // And the bare unwrapped value, which the same dispatcher reads
        // by the same token — never tested unwrapped before this.
        assert_eq!(
            parse("5").constraint(),
            &CPrimitive::Integer {
                list: vec![5],
                range: None
            }
        );
        assert!(matches!(
            parse("5.5").constraint(),
            CPrimitive::Real { range: None, .. }
        ));

        let err = parse_definition("WHOLE[id1] matches { attr matches {|0..100.0|} }").unwrap_err();
        assert!(err.reason.contains("expected an integer"), "{err}");
        // `A-149`: an unwrapped temporal interval takes its kind from its
        // first bound, as an unwrapped temporal value does.
        assert!(matches!(
            parse("|2024-01-01..2024-12-31|").constraint(),
            CPrimitive::Date { range, pattern: None } if range.len() == 1
        ));
        assert!(matches!(
            parse("|PT0S..PT1H|").constraint(),
            CPrimitive::Duration { range, pattern: None } if range.len() == 1
        ));
        assert!(matches!(
            parse("|09:00:00..17:00:00|").constraint(),
            CPrimitive::Time { range, pattern: None } if range.len() == 1
        ));
        assert!(matches!(
            parse("|>=2024-01-01T00:00:00Z|").constraint(),
            CPrimitive::DateTime { range, pattern: None } if range.len() == 1
        ));
        // A bound shaped like a date that is none of the four kinds.
        let err =
            parse_definition("WHOLE[id1] matches { attr matches {|2024-1x..2025|} }").unwrap_err();
        assert!(
            err.reason.contains("begins like an ISO 8601 literal"),
            "{err}"
        );
        let err =
            parse_definition(r#"WHOLE[id1] matches { attr matches {|"a".."b"|} }"#).unwrap_err();
        assert!(
            err.reason.contains("expected an integer or real bound"),
            "{err}"
        );
    }

    /// `A-74`: `odin_values.g4`'s second interval spelling, one bound with
    /// a relop — `|>=0.0|` is how 134 corpus files say "non-negative" —
    /// read as a half-open interval; a bare `|5|` is the point `5..5`;
    /// a relop followed by `..` and the `+/-` spelling are refused by
    /// name, not as "expected a real number, found `=`".
    #[test]
    fn a_relop_interval_is_read_as_one_open_ended_bound() {
        let range = |body: &str| {
            let root =
                parse_definition(&format!("WHOLE[id1] matches {{ attr matches {{{body}}} }}"))
                    .unwrap();
            let CObject::Primitive(p) = &root.attributes()[0].children()[0] else {
                panic!("expected a C_PRIMITIVE_OBJECT");
            };
            p.constraint().clone()
        };
        let CPrimitive::Real { range: Some(r), .. } = range("|>=0.0|") else {
            panic!()
        };
        assert_eq!(r.lower().map(ToString::to_string), Some("0.0".to_owned()));
        assert_eq!(r.lower_included(), Some(true));
        assert!(r.upper_unbounded());
        let CPrimitive::Integer { range: Some(r), .. } = range("|>0|") else {
            panic!()
        };
        assert_eq!(
            (r.lower(), r.lower_included(), r.upper()),
            (Some(&0), Some(false), None)
        );
        let CPrimitive::Integer { range: Some(r), .. } = range("|<=10|") else {
            panic!()
        };
        assert_eq!(
            (r.lower(), r.upper(), r.upper_included()),
            (None, Some(&10), Some(true))
        );
        let CPrimitive::Integer { range: Some(r), .. } = range("|<10|") else {
            panic!()
        };
        assert_eq!((r.upper(), r.upper_included()), (Some(&10), Some(false)));
        let CPrimitive::Integer { range: Some(r), .. } = range("|5|") else {
            panic!()
        };
        assert_eq!((r.lower(), r.upper()), (Some(&5), Some(&5)));
        // The range's own optional open lower bound is unchanged.
        let CPrimitive::Integer { range: Some(r), .. } = range("|>0..10|") else {
            panic!()
        };
        assert_eq!((r.lower_included(), r.upper()), (Some(false), Some(&10)));

        let err = parse_definition("WHOLE[id1] matches { attr matches {|>=0..10|} }").unwrap_err();
        assert!(err.reason.contains("relop interval"), "{err}");
        let err = parse_definition("WHOLE[id1] matches { attr matches {|5 +/- 1|} }").unwrap_err();
        assert!(err.reason.contains("+/-"), "{err}");
    }

    /// The pattern validators directly, each against its own real corpus
    /// spelling, its uppercase and `??`/`XX`/`xx` variants, and shapes that
    /// must fail: a genuine value (digits, not letters), a truncated
    /// prefix, and — for duration — the bare `"P"` that
    /// `matches_optional_letters`'s own vacuous-match risk would otherwise
    /// accept (`is_duration_pattern`'s own documentation).
    #[test]
    fn each_constraint_pattern_validator_matches_only_its_own_shape() {
        for good in ["yyyy-mm-dd", "YYYY-MM-DD", "yyyy-??-??", "yyy-XX-xx"] {
            assert!(is_date_pattern(good), "{good}");
        }
        for bad in ["2024-01-01", "yyyy-mm", "yy-mm-dd", "yyyy-mm-dd-dd", ""] {
            assert!(!is_date_pattern(bad), "{bad}");
        }
        for good in ["hh:mm:ss", "HH:MM:SS", "??:??:??", "hh:mm:ssZ"] {
            assert!(is_time_pattern(good), "{good}");
        }
        for bad in [
            "10:30:00",
            "hh:mm",
            "hh:mm:ss:ss",
            "",
            "hh:30:ss",
            "10:mm:ss",
        ] {
            assert!(!is_time_pattern(bad), "{bad}");
        }
        assert!(is_date_time_pattern("yyyy-??-??T??:??:??"));
        assert!(!is_date_time_pattern("2024-01-01T10:00:00"));
        assert!(!is_date_time_pattern("yyyy-mm-dd"));
        // Exactly one side valid — `A-75`'s mutation run found `&&`
        // mutated to `||` here reachable by no test, since every prior
        // case had both sides agree.
        assert!(!is_date_time_pattern("yyyy-mm-ddT10:30:00"));
        assert!(!is_date_time_pattern("2024-01-01T??:??:??"));
        for good in ["PY", "PYM", "PYMWD", "PTH", "PTHMS", "PYMWDTHMS"] {
            assert!(is_duration_pattern(good), "{good}");
        }
        for bad in ["PT0S", "P1Y", "P", "PDY", "PTSM"] {
            assert!(!is_duration_pattern(bad), "{bad}");
        }
    }

    /// `matches_optional_letters` directly: skipping past an unmatched
    /// candidate (needs the inner loop's own advance to actually run),
    /// consuming a match (needs the outer advance to actually run, or a
    /// repeated letter would wrongly re-match at the same position), case
    /// folding, an out-of-order letter, and one outside the list.
    #[test]
    fn matches_optional_letters_requires_strict_order_and_no_repeats() {
        let fields = ['y', 'm', 'w', 'd'];
        assert!(matches_optional_letters("", &fields));
        assert!(matches_optional_letters("y", &fields));
        assert!(matches_optional_letters("Y", &fields));
        // Skips `y` and `m` before matching `w` — the inner loop's own
        // advance, not the outer one, must run to reach it.
        assert!(matches_optional_letters("w", &fields));
        assert!(matches_optional_letters("d", &fields));
        assert!(matches_optional_letters("ymwd", &fields));
        assert!(!matches_optional_letters("dy", &fields));
        assert!(!matches_optional_letters("yy", &fields));
        assert!(!matches_optional_letters("x", &fields));
    }

    /// `A-75`: `c_date`'s (and its three siblings') own grammar puts
    /// `*_CONSTRAINT_PATTERN` first among its alternatives. Each kind,
    /// wrapped, with and without a trailing assumed value; a genuine value
    /// still parses as a value, not a pattern (`is_X_pattern` requires the
    /// letters, not digits).
    #[test]
    fn a_wrapped_constraint_pattern_is_carried_for_all_four_temporal_kinds() {
        let parse = |kind: &str, body: &str| {
            let root = parse_definition(&format!(
                "WHOLE[id1] matches {{ attr matches {{ {kind}[id2] matches {{{body}}} }} }}"
            ))
            .unwrap();
            let CObject::Primitive(p) = &root.attributes()[0].children()[0] else {
                panic!("expected a C_PRIMITIVE_OBJECT");
            };
            p.clone()
        };
        let date = parse("Date", "yyyy-mm-??");
        assert_eq!(
            date.constraint(),
            &CPrimitive::Date {
                range: Vec::new(),
                pattern: Some("yyyy-mm-??".to_owned())
            }
        );
        assert_eq!(date.assumed_value(), None);

        let time = parse("Time", "??:??:??; 10:30:00");
        assert_eq!(
            time.constraint(),
            &CPrimitive::Time {
                range: Vec::new(),
                pattern: Some("??:??:??".to_owned())
            }
        );
        assert_eq!(
            time.assumed_value(),
            Some(&PrimitiveValue::Text("10:30:00".to_owned()))
        );

        let date_time = parse("Date_time", "yyyy-??-??T??:??:??");
        assert_eq!(
            date_time.constraint(),
            &CPrimitive::DateTime {
                range: Vec::new(),
                pattern: Some("yyyy-??-??T??:??:??".to_owned())
            }
        );

        let duration = parse("Duration", "PYMWDTHMS");
        assert_eq!(
            duration.constraint(),
            &CPrimitive::Duration {
                range: Vec::new(),
                pattern: Some("PYMWDTHMS".to_owned())
            }
        );

        // A genuine value still parses as one, not swallowed by the
        // pattern check — `is_date_pattern` requires letters, and "2024"
        // is digits.
        let value = parse("Date", "2024-01-01");
        let CPrimitive::Date {
            range,
            pattern: None,
        } = value.constraint()
        else {
            panic!("expected a value, not a pattern: {:?}", value.constraint());
        };
        assert_eq!(range.len(), 1);
    }

    /// `A-150`: a generic `rm_type_id` is read whole, nested and with more
    /// than one parameter, as 108 corpus files write it
    /// (`DV_INTERVAL<DV_COUNT>[id5] matches {…}`).
    #[test]
    fn a_generic_rm_type_is_read_whole() {
        let child = |body: &str| {
            let root = parse_definition(&format!(
                "CLUSTER[id1] matches {{ items matches {{ {body} }} }}"
            ))
            .unwrap_or_else(|e| panic!("{body}: {e}"));
            root.attributes()[0].children()[0].rm_type_name().to_owned()
        };
        assert_eq!(
            child("DV_INTERVAL<DV_COUNT>[id2] matches { lower matches { DV_COUNT[id3] } }"),
            "DV_INTERVAL<DV_COUNT>"
        );
        assert_eq!(
            child("HASH < STRING , LIST<DV_TEXT> > [id2]"),
            "HASH<STRING,LIST<DV_TEXT>>"
        );
        // Nesting is a loop, not recursion: a deep name is read, not a crash.
        let deep = format!("{}X{}[id2]", "L<".repeat(500), ">".repeat(500));
        assert_eq!(child(&deep).len(), 500 * 3 + 1);
    }

    /// `A-148`: a duration pattern narrowed by a range or by one value, the
    /// shape fifteen corpus files use (`value matches {PWD/|PT0S..P50W|}`,
    /// `Reference/Nehta_2014_04_25/entry/observation/
    /// openEHR-EHR-OBSERVATION.gestation.v1.adls`), wrapped and unwrapped.
    /// The other three temporal kinds have no such alternative and still
    /// refuse the `/`.
    #[test]
    fn a_duration_pattern_narrowed_by_a_range_carries_both() {
        let primitive = |body: &str| {
            let root = parse_definition(&format!(
                "WHOLE[id1] matches {{ attr matches {{ {body} }} }}"
            ))
            .unwrap_or_else(|e| panic!("{body}: {e}"));
            let CObject::Primitive(p) = &root.attributes()[0].children()[0] else {
                panic!("expected a C_PRIMITIVE_OBJECT");
            };
            p.clone()
        };
        let interval = |lo: &str, hi: &str| {
            Interval::new(
                Some(lo.parse::<Duration>().unwrap()),
                Some(hi.parse::<Duration>().unwrap()),
                Some(true),
                Some(true),
            )
            .unwrap()
        };

        let wrapped = primitive("Duration[id2] matches {PWD/|PT0S..P50W|}");
        assert_eq!(
            wrapped.constraint(),
            &CPrimitive::Duration {
                range: vec![interval("PT0S", "P50W")],
                pattern: Some("PWD".to_owned()),
            }
        );
        // Unwrapped, as the corpus writes it, with an assumed value after.
        let unwrapped = primitive("PTS/|PT0S..PT300S|; PT10S");
        assert_eq!(
            unwrapped.constraint(),
            &CPrimitive::Duration {
                range: vec![interval("PT0S", "PT300S")],
                pattern: Some("PTS".to_owned()),
            }
        );
        assert_eq!(
            unwrapped.assumed_value(),
            Some(&PrimitiveValue::Text("PT10S".to_owned()))
        );
        // One value rather than a range: `duration_value`.
        let single = primitive("PWD/PT0S");
        assert_eq!(
            single.constraint(),
            &CPrimitive::Duration {
                range: vec![Interval::point("PT0S".parse::<Duration>().unwrap()).unwrap()],
                pattern: Some("PWD".to_owned()),
            }
        );
        // The `/` is not one of the alternatives, so nothing after it means
        // a refusal, not a pattern with nothing narrowing it.
        assert!(parse_definition("WHOLE[id1] matches { attr matches { PWD/ } }").is_err());
        // `c_date` has no such alternative.
        let error = parse_definition(
            "WHOLE[id1] matches { attr matches { Date[id2] matches {yyyy-mm-??/2024-01-01} } }",
        )
        .unwrap_err();
        assert!(error.to_string().contains("found `/`"), "{error}");
    }

    /// `A-148`: a temporal interval takes the same spellings a numeric one
    /// does (`odin_values.g4`), one bound with a relop included.
    #[test]
    fn a_temporal_relop_interval_is_read_as_one_open_ended_bound() {
        let range = |body: &str| {
            let root = parse_definition(&format!(
                "WHOLE[id1] matches {{ attr matches {{ {body} }} }}"
            ))
            .unwrap_or_else(|e| panic!("{body}: {e}"));
            let CObject::Primitive(p) = &root.attributes()[0].children()[0] else {
                panic!("expected a C_PRIMITIVE_OBJECT");
            };
            p.constraint().clone()
        };
        let pt0s: Duration = "PT0S".parse().unwrap();
        assert_eq!(
            range("Duration[id2] matches {|>=PT0S|}"),
            CPrimitive::Duration {
                range: vec![Interval::new(Some(pt0s.clone()), None, Some(true), None).unwrap()],
                pattern: None,
            }
        );
        assert_eq!(
            range("PD/|>=PT0S|"),
            CPrimitive::Duration {
                range: vec![Interval::new(Some(pt0s), None, Some(true), None).unwrap()],
                pattern: Some("PD".to_owned()),
            }
        );
        let day: Date = "2024-01-01".parse().unwrap();
        assert_eq!(
            range("Date[id2] matches {|<2024-01-01|}"),
            CPrimitive::Date {
                range: vec![Interval::new(None, Some(day), None, Some(false)).unwrap()],
                pattern: None,
            }
        );
        // The range spelling is unchanged, an excluded end included.
        let CPrimitive::Time { range: times, .. } =
            range("Time[id2] matches {|>10:00:00..<12:00:00|}")
        else {
            panic!("expected a C_TIME");
        };
        assert_eq!(times.len(), 1);
        assert_eq!(times[0].lower_included(), Some(false));
        assert_eq!(times[0].upper_included(), Some(false));
    }

    /// `A-76`: `primitive_kind` used to match case-insensitively, so a
    /// genuine RM class spelled `DATE` (ISO 13606's own type, not
    /// openEHR's `Date` primitive) was wrongly treated as one — the exact
    /// shape of `Reference/ISO_13606/Spanish_MOH/ADL_14/
    /// CEN-EN13606-CLUSTER.Muestra.v1.adls`, which this reproduces without
    /// the corpus. `DATE[id3] matches { date existence matches {1} \
    /// matches {yyyy-mm-dd} }` must parse as a `C_COMPLEX_OBJECT` named
    /// `DATE` with one attribute, `date`, not as a `C_PRIMITIVE_OBJECT`
    /// whose value parse then fails on the attribute keyword itself. The
    /// correctly cased `Date[id]` is unaffected.
    #[test]
    fn an_all_caps_rm_class_named_like_a_primitive_kind_is_not_taken_for_one() {
        let source = "CLUSTER[id1] matches { items matches { \
                       DATE[id3] matches { date existence matches {1} matches {yyyy-mm-dd} } } }";
        let root = parse_definition(source).unwrap();
        let CObject::Complex(inner) = &root.attributes()[0].children()[0] else {
            panic!(
                "expected a C_COMPLEX_OBJECT, not a primitive: {:?}",
                root.attributes()[0].children()[0]
            );
        };
        assert_eq!(inner.rm_type_name(), "DATE");
        assert_eq!(inner.attributes()[0].rm_attribute_name(), "date");

        // The correctly cased wrapped form is unaffected.
        let source = "CLUSTER[id1] matches { items matches { \
                       Date[id3] occurrences matches {1} matches {yyyy-mm-dd} } }";
        let root = parse_definition(source).unwrap();
        let CObject::Primitive(p) = &root.attributes()[0].children()[0] else {
            panic!(
                "expected a C_PRIMITIVE_OBJECT: {:?}",
                root.attributes()[0].children()[0]
            );
        };
        assert_eq!(
            p.constraint(),
            &CPrimitive::Date {
                range: Vec::new(),
                pattern: Some("yyyy-mm-dd".to_owned())
            }
        );
    }

    /// `A-75`'s unwrapped half: `c_inline_primitive_object` gives the
    /// shorthand no narrower a set than the wrapped form has, so a bare
    /// pattern or value under an attribute — no `Date[id]`/`Time[id]`
    /// wrapper — dispatches by [`classify_temporal`], the corpus files'
    /// own shape (`openehr-TEST_PKG-WHOLE.c_duration.adls`:
    /// `duration_attr1 matches {PT0S}`, refused as "expected `[`, found
    /// `}`" before this).
    #[test]
    fn an_unwrapped_temporal_literal_or_pattern_is_dispatched_by_classify_temporal() {
        let attr = |body: &str| {
            let root =
                parse_definition(&format!("WHOLE[id1] matches {{ attr matches {{{body}}} }}"))
                    .unwrap();
            let CObject::Primitive(p) = &root.attributes()[0].children()[0] else {
                panic!("expected a C_PRIMITIVE_OBJECT");
            };
            p.clone()
        };
        let CPrimitive::Duration {
            range,
            pattern: None,
        } = attr("PT0S").constraint().clone()
        else {
            panic!("expected a duration value: {:?}", attr("PT0S").constraint());
        };
        assert_eq!(range.len(), 1);
        // A plain date has no `:`, so structural classification keeps it a
        // `C_DATE` even though `DateTime::from_str` would also accept it
        // (a date known to the day, with no time part) — the bug this
        // test found in `classify_temporal`'s first shape.
        assert!(
            matches!(attr("2024-06-15").constraint(), CPrimitive::Date { range, pattern: None } if range.len() == 1),
            "{:?}",
            attr("2024-06-15").constraint()
        );
        assert!(matches!(
            attr("10:30:00").constraint(),
            CPrimitive::Time { .. }
        ));
        assert!(matches!(
            attr("2024-06-15T10:30:00Z").constraint(),
            CPrimitive::DateTime { .. }
        ));
        assert_eq!(
            attr("yyyy-mm-??").constraint(),
            &CPrimitive::Date {
                range: Vec::new(),
                pattern: Some("yyyy-mm-??".to_owned())
            }
        );

        // An ordinary RM type name is unaffected: `PARTICIPATION`'s own
        // `is_iso8601_char` run is `"P"` alone, which `classify_temporal`
        // refuses to call a duration (`is_duration_pattern`'s own
        // documentation on why a bare `"P"` is excluded).
        let root = parse_definition(
            "CLUSTER[id1] matches { items matches { PARTICIPATION[id2] occurrences matches {0..1} } }",
        )
        .unwrap();
        assert_eq!(root.attributes()[0].children()[0].node_id(), Some("id2"));
    }

    #[test]
    fn peek_iso8601_leaves_the_text_in_place() {
        use super::super::cadl_lexer::Lexer;
        let mut lexer = Lexer::new("  2024-01-01 matches");
        assert_eq!(lexer.peek_iso8601(), Some("2024-01-01"));
        assert_eq!(lexer.peek_iso8601(), Some("2024-01-01"));
        assert_eq!(lexer.read_iso8601(), Some("2024-01-01"));
        assert_eq!(lexer.next(), Some(Token::Word("matches".to_owned())));
    }

    /// The unwrapped boolean shorthand, reached through a tuple row —
    /// the one path that hands `parse_inline_primitive` a token its
    /// `c_objects` gate has not already screened. `{true}` is a
    /// `C_BOOLEAN`; a bare word that is not a boolean is refused as "not a
    /// primitive value", not mis-read as one. cargo-mutants could turn the
    /// boolean guard to `true`, to `false`, or its `||` to `&&` unnoticed.
    #[test]
    fn an_unwrapped_boolean_in_a_tuple_row_is_a_c_boolean_and_a_bare_word_is_not() {
        let source = "
            SOME_TYPE[id1] matches {
                [flag, magnitude] matches {
                    [{true}, {5}],
                    [{false}, {6}]
                }
            }
        ";
        let root = parse_definition(source).unwrap();
        let rows = root.attribute_tuples()[0].tuples();
        assert_eq!(
            rows[0].members()[0].constraint(),
            &CPrimitive::Boolean {
                allow_true: true,
                allow_false: false
            }
        );
        assert_eq!(
            rows[1].members()[0].constraint(),
            &CPrimitive::Boolean {
                allow_true: false,
                allow_false: true
            }
        );
        let err = parse_definition(
            "SOME_TYPE[id1] matches { [flag, magnitude] matches { [{xyz}, {5}] } }",
        )
        .unwrap_err();
        assert!(err.reason.contains("expected a primitive value"), "{err}");
    }

    /// The tuple mechanism itself, proven end-to-end: two rows, each
    /// pairing a unit string with a discrete magnitude value (not a
    /// range, so no unwrapped-interval ambiguity — see the test above)
    /// — the same `{deg F, deg C}` shape
    /// `am::constraint::tests::a_units_magnitude_tuple_pairs_each_unit_with_its_own_range`
    /// builds directly, here read from real cADL text instead.
    #[test]
    fn a_c_attribute_tuple_with_discrete_values_is_parsed() {
        let source = r#"
            DV_QUANTITY[id1] matches {
                [units, magnitude] matches {
                    [{"deg F"}, {212.0}],
                    [{"deg C"}, {100.0}]
                }
            }
        "#;
        let root = parse_definition(source).unwrap();
        assert_eq!(root.attribute_tuples().len(), 1);
        let tuple = &root.attribute_tuples()[0];
        assert_eq!(
            tuple
                .members()
                .iter()
                .map(CAttribute::rm_attribute_name)
                .collect::<Vec<_>>(),
            ["units", "magnitude"]
        );
        assert_eq!(tuple.tuples().len(), 2);
        assert_eq!(
            tuple.tuples()[0].members()[0].constraint(),
            &CPrimitive::String {
                list: vec!["deg F".to_owned()]
            }
        );
        assert_eq!(
            tuple.tuples()[0].members()[1].constraint(),
            &CPrimitive::Real {
                list: vec!["212.0".parse().unwrap()],
                range: None
            }
        );
    }

    /// `A-77`: `DV_ORDINAL`'s own canonical `[value, symbol]` tuple, the
    /// corpus's own shape (`openEHR-EHR-CLUSTER.symptom.v1`, `[{-3},
    /// {[at49]}]`) — a negative unwrapped integer item, which the parser
    /// refused as "expected a primitive value, found `-`" before this: a
    /// negative number's own `-` tokenizes on its own, and nothing
    /// dispatched on it.
    #[test]
    fn a_c_attribute_tuple_with_a_negative_integer_item_is_parsed() {
        let source = "
            DV_ORDINAL[id1] matches {
                [value, symbol] matches {
                    [{-3}, {[at49]}],
                    [{-2}, {[at50]}],
                    [{0}, {[at51]}]
                }
            }
        ";
        let root = parse_definition(source).unwrap();
        let tuple = &root.attribute_tuples()[0];
        assert_eq!(
            tuple.tuples()[0].members()[0].constraint(),
            &CPrimitive::Integer {
                list: vec![-3],
                range: None
            }
        );
        assert_eq!(
            tuple.tuples()[1].members()[0].constraint(),
            &CPrimitive::Integer {
                list: vec![-2],
                range: None
            }
        );
        assert_eq!(
            tuple.tuples()[2].members()[0].constraint(),
            &CPrimitive::Integer {
                list: vec![0],
                range: None
            }
        );
    }

    /// `A-77`'s other half: a negative unwrapped number under `c_objects`
    /// itself, not only inside a tuple row — `starts_inline_primitive`'s
    /// own new disjunct, distinct from a negative *duration*
    /// (`-PT1H`), which the temporal check just above it already covers.
    #[test]
    fn a_negative_unwrapped_number_via_c_objects_is_read_as_integer_or_real() {
        let attr = |body: &str| {
            let root =
                parse_definition(&format!("WHOLE[id1] matches {{ attr matches {{{body}}} }}"))
                    .unwrap();
            let CObject::Primitive(p) = &root.attributes()[0].children()[0] else {
                panic!("expected a C_PRIMITIVE_OBJECT");
            };
            p.constraint().clone()
        };
        assert_eq!(
            attr("-3"),
            CPrimitive::Integer {
                list: vec![-3],
                range: None
            }
        );
        assert_eq!(
            attr("-3.5"),
            CPrimitive::Real {
                list: vec!["-3.5".parse().unwrap()],
                range: None
            }
        );

        // `-"x"` (a `-` followed by something that is not a number) does
        // not *start* an inline primitive at all — `starts_inline_primitive`
        // correctly declines it, the same way it declines a bare `-` with
        // nothing recognisable after it, so `c_objects` reports the more
        // general "expected an RM type name" rather than reaching
        // `parse_inline_primitive`'s own refusal. That refusal is reached
        // through a `C_ATTRIBUTE_TUPLE` row instead, which calls
        // `parse_inline_primitive` unconditionally — no
        // `starts_inline_primitive` gate to decline through first.
        let err = parse_definition("WHOLE[id1] matches { attr matches {-\"x\"} }").unwrap_err();
        assert!(err.reason.contains("expected an RM type name"), "{err}");
        let err = parse_definition(
            "SOME_TYPE[id1] matches { [flag, magnitude] matches { [{-true}, {5}] } }",
        )
        .unwrap_err();
        assert!(err.reason.contains("expected a number after `-`"), "{err}");
    }

    /// A regex tuple item — `c_primitive_tuple_item`'s own `CONTAINED_REGEXP`
    /// alternative, the same shorthand `c_attribute`'s own regex form uses.
    #[test]
    fn a_c_attribute_tuple_with_a_regex_item_is_parsed() {
        let source = r"
            DV_QUANTITY[id1] matches {
                [units, magnitude] matches {
                    [{/mm\[Hg\]|kPa/}, {300.0}]
                }
            }
        ";
        let root = parse_definition(source).unwrap();
        let tuple = &root.attribute_tuples()[0];
        assert_eq!(
            tuple.tuples()[0].members()[0].constraint(),
            &CPrimitive::String {
                list: vec![r"/mm\[Hg\]|kPa/".to_owned()]
            }
        );
    }

    /// `assumed_value` on the outer `C_COMPLEX_OBJECT` — `default_value`
    /// (`_default = <...>`) — is a different, still-unimplemented ODIN
    /// construct; a `C_ATTRIBUTE_TUPLE` is refused by name only when its
    /// own syntax is malformed, never silently skipped.
    #[test]
    fn a_malformed_c_attribute_tuple_is_refused_naming_it() {
        let source = r#"
            DV_QUANTITY[id1] matches {
                [units, magnitude] matches {
                    [{"deg F"}]
                }
            }
        "#;
        let err = parse_definition(source).unwrap_err();
        assert!(err.reason.contains("C_ATTRIBUTE_TUPLE"), "{err}");
    }

    #[test]
    fn trailing_content_after_the_root_is_refused() {
        let err = parse_definition("DV_TEXT[id1] DV_TEXT[id2]").unwrap_err();
        assert!(err.reason.contains("unexpected content"), "{err}");
    }

    /// A real, published archetype's own `definition` bytes
    /// (`openEHR/adl-archetypes`, `openEHR-EHR-CLUSTER.device.v1.0.0.adls`),
    /// not an invented fixture. When this test was written the parser could
    /// not consume it — `allow_archetype`'s `matches { include ... }` form
    /// (`A-66`) and omitted `occurrences` (`A-71`) were each refused by
    /// name — and the test asserted that named refusal, as `K15.6`/`K15.7`
    /// require. Both are implemented now, so it asserts the parse instead:
    /// three alternatives under `items`, the two that state no
    /// `occurrences` carried unstated, and the slot's own assertion carried
    /// as written.
    #[test]
    fn a_real_published_archetypes_definition_is_parsed_whole() {
        let source = r"
            CLUSTER[id1] matches {	-- Medical Device
                items matches {
                    ELEMENT[id2] matches {	-- Device name
                        value matches {
                            DV_TEXT[id29]
                        }
                    }
                    ELEMENT[id4] occurrences matches {0..1} matches {	-- Type
                        value matches {
                            DV_TEXT[id30]
                        }
                    }
                    allow_archetype CLUSTER[id10] matches {	-- Properties
                        include
                            archetype_id/value matches {/openEHR-EHR-CLUSTER\.(dimensions|catheter)[a-zA-Z0-9_]+\.v1/}
                    }
                }
            }
        ";
        let root = parse_definition(source).unwrap();
        let items = &root.attributes()[0];
        assert_eq!(items.children().len(), 3);
        assert_eq!(items.children()[0].node_id(), Some("id2"));
        assert_eq!(items.children()[0].occurrences(), None);
        assert_eq!(
            items.children()[1].occurrences(),
            Some(&MultiplicityInterval::OPTIONAL)
        );
        let CObject::Slot(slot) = &items.children()[2] else {
            panic!("expected an ARCHETYPE_SLOT");
        };
        assert_eq!(slot.occurrences(), None);
        assert_eq!(slot.includes().len(), 1);
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn cadl_error_paths_and_nested_tuples_report_expected_diagnostics() {
        // Nested C_COMPLEX_OBJECT carrying an attribute tuple.
        let with_nested_tuple = parse_definition(
            r#"
            ELEMENT[id1] matches {
                value matches {
                    DV_QUANTITY[id2] matches {
                        [units, magnitude] matches {
                            [{"mg"}, {|0.0..10.0|}]
                        }
                    }
                }
            }
            "#,
        )
        .expect("nested tuple parses");
        let CObject::Complex(qty) = &with_nested_tuple.attributes()[0].children()[0] else {
            panic!("expected DV_QUANTITY");
        };
        assert_eq!(qty.attribute_tuples().len(), 1);

        // Inverted existence, overflowing real, inverted intervals, invalid/missing temporals,
        // unterminated regexp, nested `_default`, and truncated slot/string list all return errors.
        let bad_cases = [
            (
                "ELEMENT[id1] matches { value existence matches {2..1} matches { DV_TEXT[id2] } }",
                "upper bound below lower bound",
            ),
            (
                "ELEMENT[id1] matches { value matches { |10.0..5.0| } }",
                "Limits_consistent",
            ),
            (
                "ELEMENT[id1] matches { value matches { Date[id2] matches { |2026-01-01..2025-01-01| } } }",
                "Limits_consistent",
            ),
            (
                "ELEMENT[id1] matches { value matches { Date[id2] matches { 2026-99-99 } } }",
                "not a valid",
            ),
            (
                "ELEMENT[id1] matches { value matches { Date[id2] matches { yyyy-mm-dd; 2026-99-99 } } }",
                "not a valid",
            ),
            (
                "ELEMENT[id1] matches { value matches { Date[id2] matches { yyyy-mm-dd; } } }",
                "expected",
            ),
            (
                "ELEMENT[id1] matches { value matches { Date[id2] matches { yyyy-mm-dd;",
                "end of input",
            ),
            (
                "ELEMENT[id1] matches { value matches { Date[id2] matches { } } }",
                "expected",
            ),
            (
                "ELEMENT[id1] matches { value matches { Date[id2] matches {",
                "end of input",
            ),
            (
                "ELEMENT[id1] matches { value matches { /unterminated\n} }",
                "CONTAINED_REGEXP",
            ),
            (
                "ELEMENT[id1] matches { value matches { DV_TEXT[id2] matches { _default = <\"x\"> } } }",
                "_default",
            ),
            (
                "CLUSTER[id1] matches { items matches { allow_archetype CLUSTER[id2] matches {",
                "end of input",
            ),
            (
                "ELEMENT[id1] matches { value matches { \"a\",",
                "end of input",
            ),
            (
                "ELEMENT[id1] matches { value matches { DV_TEXT[id2] } value matches { DV_TEXT[id3] } }",
                "invalid C_COMPLEX_OBJECT",
            ),
            (
                "ELEMENT[id1] matches { value matches { DV_TEXT[id2] matches { value matches { \"a\" } value matches { \"b\" } } } }",
                "invalid C_COMPLEX_OBJECT",
            ),
            (
                "ELEMENT[id1] matches { value matches { DV_TEXT[id2] occurrences matches {0..2} } }",
                "invalid C_ATTRIBUTE",
            ),
            (
                "ELEMENT[id1] matches { [units] matches { [{/unterminated",
                "CONTAINED_REGEXP",
            ),
            (
                "ELEMENT[id1] matches { [units] matches { [{-",
                "end of input",
            ),
            (
                "ELEMENT[id1] matches { [units] matches { [{",
                "end of input",
            ),
            (
                "ELEMENT[id1] matches { value matches { true;",
                "end of input",
            ),
        ];
        for (source, expected) in bad_cases {
            let err = parse_definition(source).expect_err(source);
            assert!(
                err.reason.contains(expected) || err.to_string().contains(expected),
                "source={source:?} -> err={err}"
            );
        }

        let unconstrained =
            parse_definition("ELEMENT[id1] matches { value matches { Boolean[id2] } }")
                .expect("unconstrained wrapped primitive");
        assert_eq!(unconstrained.attributes()[0].children().len(), 1);
    }
}
