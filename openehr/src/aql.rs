//! Archetype Query Language: lexing, parsing, and static checking.
//!
//! AQL is openEHR's portable query language. It looks like SQL and is not:
//! `FROM` describes a **containment tree** over archetyped structures rather
//! than a set of tables, and paths address nodes inside those structures by
//! archetype node id.
//!
//! ```text
//! SELECT
//!     o/data[at0001]/events[at0006]/data[at0003]/items[at0004]/value/magnitude AS systolic,
//!     c/context/start_time AS taken
//! FROM EHR e[ehr_id/value=$ehrUid]
//!     CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
//!         CONTAINS OBSERVATION o[openEHR-EHR-OBSERVATION.blood_pressure.v2]
//! WHERE o/data[at0001]/events[at0006]/data[at0003]/items[at0004]/value/magnitude >= 140
//! ORDER BY c/context/start_time DESC
//! LIMIT 5
//! ```
//!
//! # This is a front end, not a query engine
//!
//! This module turns AQL text into an [`AqlQuery`] and checks what can be
//! checked without data. It does **not** execute queries: executing AQL means
//! resolving archetype paths against a repository, and this crate has no
//! repository. Every function here is honest about that — nothing returns rows,
//! and nothing pretends a parse is a plan.
//!
//! What it is useful for:
//!
//! - rejecting a malformed query at the API edge, with an offset, rather than
//!   at the storage layer,
//! - finding the undefined-alias bug ([`AqlQuery::check`]) that AQL's syntax
//!   makes very easy and that no runtime reports usefully,
//! - enumerating the archetypes and parameters a query touches, before running
//!   it, which is what an authorisation check needs,
//! - re-rendering a query in a normal form ([`AqlQuery`]'s
//!   [`Display`](core::fmt::Display)).
//!
//! # Coverage
//!
//! Supported: `SELECT` with `DISTINCT` and `TOP`, aliases, aggregate and scalar
//! function calls, `FROM` with `CONTAINS` / `NOT CONTAINS` / `AND` / `OR` and
//! parentheses, archetype and standard predicates, `WHERE` with the comparison
//! operators, `AND` / `OR` / `NOT` / `EXISTS` / `MATCHES` / `LIKE`, parameters,
//! `ORDER BY` with `ASC` / `DESC`, and `LIMIT` / `OFFSET`. The `VERSION`
//! class with `[LATEST_VERSION]`, `[ALL_VERSIONS]` or a condition
//! (`Q12.9g`), and a predicate on a path's root alias,
//! `c[openEHR-EHR-COMPOSITION.x.v1]/uid` (`Q12.9h`), are parsed too; an
//! archetype named there is in [`AqlQuery::archetype_ids`].
//!
//! Comments (`-- …` to the end of the line) are read and dropped
//! (`lib:A-154`); a rendering does not carry them.
//!
//! Not supported, and reported as a parse error naming `Q12.9a` rather than
//! silently ignored: `SELECT *`, `TOP … FORWARD/BACKWARD`, the `TERMINOLOGY`
//! function, `COUNT(*)` and `COUNT(DISTINCT …)`, a URI or terminology code
//! outside a string, an archetype predicate with a name, a parameter as a
//! whole predicate, and the `NULL` literal.
//! `spec/12-paths-and-query.md` `Q12.9a` records the list. Until
//! `lib:A-155` this paragraph also named terminology-function subqueries,
//! which in fact parsed as an ordinary function call.

use core::fmt;
use core::fmt::Write as _;

// ---------------------------------------------------------------------------
// Lexer
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Word(String),
    /// A path written after an alias: `o/data[at0001]/value`.
    Path(String),
    /// The rest of a path after a predicate on its root alias, without the
    /// `/`: the `content[at0002]` of `c[openEHR-…]/content[at0002]`
    /// (`Q12.9h`).
    PathTail(String),
    String(String),
    Number(f64),
    /// Unsigned digits. The parser applies the sign before checking the operand range.
    Integer(u64),
    Parameter(String),
    Symbol(&'static str),
}

#[derive(Debug, Clone)]
struct Lexed {
    token: Token,
    offset: usize,
}

/// A failure to parse AQL.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("AQL parse error at offset {offset}: {reason}")]
pub struct AqlError {
    /// Byte offset into the query where parsing stopped.
    pub offset: usize,
    /// What was expected, or what was found and not supported.
    pub reason: String,
}

impl AqlError {
    fn integer_overflow(offset: usize) -> Self {
        Self::new(offset, "number does not fit in i64")
    }

    fn new(offset: usize, reason: impl Into<String>) -> Self {
        Self {
            offset,
            reason: reason.into(),
        }
    }
}

/// Returns the byte offset after a path predicate, leaving its text intact.
fn path_predicate_end(bytes: &[u8], open: usize) -> Result<usize, AqlError> {
    let mut depth = 1usize;
    let mut quote = None;
    // An iterator rather than a hand-stepped index: the scan ends whatever the
    // body does.
    for (pos, &byte) in bytes.iter().enumerate().skip(open + 1) {
        match (quote, byte) {
            (Some(q), b) if q == b => quote = None,
            (None, b'\'' | b'"') => quote = Some(byte),
            (None, b'[') => depth += 1,
            (None, b']') => {
                depth -= 1;
                if depth == 0 {
                    return Ok(pos + 1);
                }
            }
            _ => {}
        }
    }
    Err(AqlError::new(open, "unclosed `[` in path predicate"))
}

#[allow(clippy::too_many_lines)]
/// How long the comment starting at `i` is, if one starts there.
///
/// AQL's lexer (`AqlLexer.g4`, `COMMENT`) sends to a hidden channel
/// `'--' ' ' ~[\r\n]* ('\r'? '\n' | EOF)` and `'--' ('\r'? '\n' | EOF)`:
/// two dashes followed by a space, a line break, or the end of the query.
/// Nothing else is a comment — `--5` is two signs and a number, and is
/// refused by `Parser::operand` as it always was (`Q12.9b`). The spec's own
/// examples write comments (`master02-overview.adoc`), and before this every
/// one of them was refused, as "expected SELECT" or "expected FROM"
/// (`lib:A-154`).
fn comment_len(bytes: &[u8], i: usize) -> Option<usize> {
    if !bytes[i..].starts_with(b"--") {
        return None;
    }
    // The comment ends *at* its line break, which the caller then skips as
    // whitespace, so no branch below has to step over it.
    let rest = &bytes[i + 2..];
    match rest.first() {
        None | Some(b'\n') => Some(2),
        Some(b'\r') if rest.get(1) == Some(&b'\n') => Some(2),
        Some(b' ') => Some(2 + rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len())),
        Some(_) => None,
    }
}

/// The quoted string literal whose opening quote is at `start`: its value,
/// and how many bytes it spans, both quotes included.
///
/// Copied as **slices of the input**, not byte by byte. This read
/// `value.push(bytes[i] as char)`, which takes one UTF-8 byte and widens it to
/// a `char` — so every non-ASCII character in a string literal came out as
/// Latin-1 mojibake. `'Müller'` lexed to `'MÃ¼ller'`, and a `WHERE name = …`
/// against it matched nobody. See `A-37`. `segment` is the start of the
/// current run, so each run is appended whole.
///
/// Driven by the iterator rather than an index the body advances, so that no
/// change to the arithmetic here can stop the scan from reaching the end of
/// the input (`agents/auditing.md`).
fn string_at(input: &str, start: usize) -> Result<(String, usize), AqlError> {
    let quote = char::from(input.as_bytes()[start]);
    let body = &input[start + 1..];
    let mut value = String::new();
    let mut segment = 0;
    let mut chars = body.char_indices();
    while let Some((k, ch)) = chars.next() {
        if ch == '\\' {
            // A backslash with nothing after it escapes nothing, and the
            // literal is unterminated.
            let Some((_, escaped)) = chars.next() else {
                break;
            };
            value.push_str(&body[segment..k]);
            value.push(
                unescape(escaped, &mut chars)
                    .map_err(|reason| AqlError::new(start + 1 + k, reason))?,
            );
            segment = chars.offset();
        } else if ch == quote {
            value.push_str(&body[segment..k]);
            return Ok((value, k + 2));
        }
    }
    Err(AqlError::new(start, "unterminated string literal"))
}

/// The character an escape in a string literal stands for, given the
/// character after the backslash; `rest` is the input after that character,
/// from which a hex or octal escape takes its further digits.
///
/// AQL's lexer (`AqlLexer.g4`, `STRING`) admits three kinds and no others:
/// `ESCAPE_SEQ`, a backslash and one of `' " ? a b f n r t v` or a
/// backslash, with C's meanings; `UTF8CHAR`, a backslash, `u` and four hex
/// digits, a code point; and `OCTAL_ESC`, one to three octal digits, three
/// only when the first is `0`–`3`, so at most `0o377`. Every escape used
/// to be read as the character after the backslash, so a newline escape
/// `n` read as the letter `n` and a euro sign written as hex read as `u20AC`:
/// a condition comparing against either matched nothing, with no error
/// (`lib:A-157`). Anything else after a backslash is not a string the
/// grammar can lex, and is refused rather than guessed at.
fn unescape(escaped: char, rest: &mut core::str::CharIndices<'_>) -> Result<char, String> {
    Ok(match escaped {
        '\'' | '"' | '?' | '\\' => escaped,
        'a' => '\x07',
        'b' => '\x08',
        'f' => '\x0c',
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        'v' => '\x0b',
        'u' => {
            let mut code = 0;
            for _ in 0..4 {
                let digit = rest
                    .next()
                    .and_then(|(_, c)| c.to_digit(16))
                    .ok_or("a hex escape must have four hex digits after its `u`")?;
                code = code * 16 + digit;
            }
            char::from_u32(code)
                .ok_or("a hex escape names a surrogate, which is not a character")?
        }
        '0'..='7' => {
            let longest = if escaped <= '3' { 3 } else { 2 };
            let mut code = escaped.to_digit(8).unwrap_or_default();
            for _ in 1..longest {
                match rest.clone().next().and_then(|(_, c)| c.to_digit(8)) {
                    Some(digit) => {
                        rest.next();
                        code = code * 8 + digit;
                    }
                    None => break,
                }
            }
            // At most 0o377: a Latin-1 code point, always a character.
            char::from_u32(code).unwrap_or_default()
        }
        other => return Err(format!("`\\{other}` is not an AQL escape")),
    })
}

/// Whether the `-` at `i` begins two dashes that no word character follows,
/// which a word must stop before (`lib:A-154`; see the word branch of [`lex`]).
fn dashes_end_a_word(bytes: &[u8], i: usize) -> bool {
    bytes[i..].starts_with(b"--")
        && !bytes
            .get(i + 2)
            .is_some_and(|&b| b.is_ascii_alphanumeric() || b == b'_')
}

/// How many bytes, from `from`, the word or path that continues there
/// takes, and whether it contains a `/` (so is a path).
///
/// A word may continue into a path (`o/data[at0001]/value`), and scanning the
/// two together keeps `/` out of the operator table.
///
/// The subtlety is `[`. In a path it is a node predicate and belongs to the
/// token; after a bare alias (`COMPOSITION c[openEHR-…]`, `c[openEHR-…]/uid`)
/// it opens a predicate the parser must see. The rule is therefore: absorb
/// `[` only once a `/` has been seen, because such a predicate never follows
/// a slash and a node predicate always does. `seen_slash` starts `true` for
/// the tail of a path after a root predicate, which is all steps.
///
/// Advances with `saturating_add`, and reports a length rather than an
/// offset, so no change to this arithmetic can stop the scan, or [`lex`]'s,
/// from moving (`agents/auditing.md`).
fn word_end(bytes: &[u8], from: usize, mut seen_slash: bool) -> Result<(usize, bool), AqlError> {
    let mut i = from;
    while i < bytes.len() {
        match bytes[i] {
            b'[' if seen_slash => {
                i = path_predicate_end(bytes, i)?;
                continue;
            }
            b'/' => seen_slash = true,
            // A word absorbs hyphens for archetype ids, but never ends in
            // `--`: it stops before two dashes that no word character
            // follows. So `c/uid/value-- note` is a path and a comment, as in
            // the grammar, where no identifier contains `--` (`lib:A-154`).
            // Stopping only before a *comment* was not enough: in
            // `EHR e--\r x` the dashes are not one (a lone `\r`), the word
            // became `e--`, and its rendering `e-- x` read back as a comment
            // (found by `fuzz / openehr`).
            b'-' if dashes_end_a_word(bytes, i) => break,
            b if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.') => {}
            _ => break,
        }
        i = i.saturating_add(1);
    }
    Ok((i - from, seen_slash))
}

/// The steps after the `/` at `slash`, which follows a predicate on a path's
/// root alias (`Q12.9h`), and how many bytes the `/` and they take.
fn path_tail_at(input: &str, slash: usize) -> Result<(String, usize), AqlError> {
    let bytes = input.as_bytes();
    let from = slash.saturating_add(1);
    if !bytes
        .get(from)
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
    {
        return Err(AqlError::new(slash, "expected a path step after `/`"));
    }
    let (len, _) = word_end(bytes, from, true)?;
    Ok((input[from..from + len].to_owned(), len + 1))
}

/// The symbol starting at byte `i`, or a refusal naming why there is none.
///
/// `-` is here and **not** in the number scanner, which is the whole of the
/// `Q12.9b` decision. An archetype id such as
/// `openEHR-EHR-COMPOSITION.encounter.v1` begins with a letter, so it is
/// scanned as a *word* that absorbs its own hyphens and never reaches this
/// function. A `-` only ever arrives here when no word claimed it, and the
/// parser decides at that point whether it is a sign (`Parser::operand`).
fn symbol_at(input: &str, i: usize) -> Result<&'static str, AqlError> {
    const SYMBOLS: [&str; 15] = [
        ">=", "<=", "!=", "(", ")", "{", "}", ",", "=", ">", "<", "[", "]", "*", "-",
    ];
    if let Some(sym) = SYMBOLS.iter().find(|s| input[i..].starts_with(**s)) {
        return Ok(sym);
    }
    // Outside a string and a path predicate, the grammar has a `:` only in
    // a `URI` (`MATCHES {terminology://…}`) and a `TERM_CODE`
    // (`SNOMED-CT::…`) — neither of which this parser models, so it says so
    // (`Q12.9a`, `lib:A-155`) rather than "unexpected character".
    if input.as_bytes()[i] == b':' {
        return Err(AqlError::new(
            i,
            "a URI or a terminology code (`:`) outside a string is not supported (Q12.9a)",
        ));
    }
    Err(AqlError::new(i, "unexpected character"))
}

fn lex(input: &str) -> Result<Vec<Lexed>, AqlError> {
    let bytes = input.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_whitespace() {
            // `saturating_add`, as every advance in this loop: `i -= 1` here
            // or in either scan below looped forever, which `cargo mutants`
            // reports as a timeout, not a miss (`agents/auditing.md`).
            i = i.saturating_add(1);
            continue;
        }
        // Every helper below reports how many bytes it consumed, and the
        // loop moves by at least one whatever it says, so that no change to a
        // helper's arithmetic can turn this loop into one that never ends
        // (`agents/auditing.md`: a parser loop must end on any mutation of
        // its body).
        if let Some(len) = comment_len(bytes, i) {
            i = i.saturating_add(len.max(1));
            continue;
        }
        let start = i;
        match c {
            b'\'' | b'"' => {
                let (value, len) = string_at(input, start)?;
                i = start.saturating_add(len.max(1));
                out.push(Lexed {
                    token: Token::String(value),
                    offset: start,
                });
            }
            b'$' => {
                i += 1;
                let from = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i = i.saturating_add(1);
                }
                if i == from {
                    return Err(AqlError::new(start, "`$` with no parameter name"));
                }
                out.push(Lexed {
                    token: Token::Parameter(input[from..i].to_owned()),
                    offset: start,
                });
            }
            b'0'..=b'9' => {
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i = i.saturating_add(1);
                }
                let text = &input[start..i];
                let token = if text.contains('.') {
                    let value: f64 = text
                        .parse()
                        .map_err(|_| AqlError::new(start, "malformed number"))?;
                    if !value.is_finite() {
                        return Err(AqlError::new(start, "number exceeds the finite f64 range"));
                    }
                    Token::Number(value)
                } else {
                    Token::Integer(
                        text.parse()
                            .map_err(|_| AqlError::integer_overflow(start))?,
                    )
                };
                out.push(Lexed {
                    token,
                    offset: start,
                });
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                // The first byte is already known to start a word.
                let (len, seen_slash) = word_end(bytes, start.saturating_add(1), false)?;
                i = start.saturating_add(1).saturating_add(len);
                let text = &input[start..i];
                let token = if seen_slash {
                    Token::Path(text.to_owned())
                } else {
                    Token::Word(text.to_owned())
                };
                out.push(Lexed {
                    token,
                    offset: start,
                });
            }
            // `/` after the `]` of a predicate on a path's root alias:
            // `c[openEHR-…]/content[at0002]` (`Q12.9h`). Nothing else puts a
            // `]` before a `/`, since a word absorbs a path's own predicates.
            b'/' if input[..start].trim_end().ends_with(']') => {
                let (tail, len) = path_tail_at(input, start)?;
                i = start.saturating_add(len.max(1));
                out.push(Lexed {
                    token: Token::PathTail(tail),
                    offset: start,
                });
            }
            _ => {
                let sym = symbol_at(input, i)?;
                i = start.saturating_add(sym.len().max(1));
                out.push(Lexed {
                    token: Token::Symbol(sym),
                    offset: start,
                });
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// AST
// ---------------------------------------------------------------------------

/// A literal value in a query.
#[derive(Debug, Clone, PartialEq)]
pub enum Literal {
    /// A quoted string.
    String(String),
    /// A whole number.
    Integer(i64),
    /// A number with a fractional part.
    Number(f64),
    /// `true` or `false`.
    Boolean(bool),
}

impl fmt::Display for Literal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // Escaped, so that a value containing a quote or a backslash
            // renders as something the lexer reads back unchanged. Without
            // this, `it's` rendered as `'it's'` — which reparses as the string
            // `it` followed by garbage, or fails outright (`A-37`).
            //
            // Only these two characters: the lexer's escape rule is "a
            // backslash introduces the next character literally", not a C-style
            // table, so `\n` in a rendered query would mean the letter `n`.
            Self::String(v) => {
                f.write_str("'")?;
                for ch in v.chars() {
                    if ch == '\'' || ch == '\\' {
                        f.write_char('\\')?;
                    }
                    f.write_char(ch)?;
                }
                f.write_str("'")
            }
            Self::Integer(v) => write!(f, "{v}"),
            // A `Number` must render so that it lexes back as a `Number`.
            //
            // `format!("{v}")` gives `0` for `0.0` and `-0` for `-0.0`, and the
            // number scanner reads a run of digits with no `.` as an
            // **integer** — so the literal changed type on a round trip, which
            // `Q12.15` forbids. It went unseen until `Q12.9b` allowed a sign,
            // because `-0.0` was the first case where the *text* also differed:
            // `-0` reparsed as `Integer(0)` and rendered `0`.
            //
            // Display rather than `{v:?}`: Rust's `Debug` for `f64` may use
            // exponent form for extreme values, and `e` is not in this lexer's
            // number scanner, so `1e300` would lex as `1` followed by a word.
            // Display never does that — it writes the full decimal expansion.
            Self::Number(v) => {
                let rendered = format!("{v}");
                if rendered.contains('.') {
                    f.write_str(&rendered)
                } else {
                    write!(f, "{rendered}.0")
                }
            }
            Self::Boolean(v) => write!(f, "{v}"),
        }
    }
}

/// A path rooted at a `FROM` alias: `o/data[at0001]/value/magnitude`.
///
/// AQL's `identifiedPath: IDENTIFIER pathPredicate? (SYM_SLASH objectPath)?`
/// lets the alias itself carry a predicate, `c[openEHR-EHR-COMPOSITION.x.v1]/uid`
/// (`Q12.9h`). That predicate is [`Self::predicate`]; one written after a
/// later step stays inside [`Self::path`]'s text, as it always has.
///
/// Not `Eq`: a predicate can hold a condition, and a condition a number.
/// (`Eq` was dropped when the field was added, 2026-12-18.)
#[derive(Debug, Clone, PartialEq)]
pub struct IdentifiedPath {
    /// The alias the path is rooted at.
    pub root: String,
    /// The predicate on the alias itself, if any.
    pub predicate: Option<Predicate>,
    /// The path within it, without a leading `/`.
    pub path: Option<String>,
}

impl fmt::Display for IdentifiedPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.root)?;
        if let Some(predicate) = &self.predicate {
            write!(f, "{predicate}")?;
        }
        match &self.path {
            Some(p) => write!(f, "/{p}"),
            None => Ok(()),
        }
    }
}

/// Anything that can appear where a value is expected.
#[derive(Debug, Clone, PartialEq)]
pub enum Operand {
    /// A path into a matched object.
    Path(IdentifiedPath),
    /// A literal.
    Literal(Literal),
    /// A `$name` parameter.
    Parameter(String),
    /// A function call, such as `COUNT(...)` or `CURRENT_DATE_TIME()`.
    Function {
        /// The function's name, upper-cased.
        name: String,
        /// Its arguments.
        args: Vec<Operand>,
    },
}

impl fmt::Display for Operand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Path(p) => write!(f, "{p}"),
            Self::Literal(l) => write!(f, "{l}"),
            Self::Parameter(name) => write!(f, "${name}"),
            Self::Function { name, args } => {
                write!(f, "{name}(")?;
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{a}")?;
                }
                write!(f, ")")
            }
        }
    }
}

/// A comparison operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CompareOp {
    /// `=`
    Equal,
    /// `!=`
    NotEqual,
    /// `>`
    Greater,
    /// `>=`
    GreaterOrEqual,
    /// `<`
    Less,
    /// `<=`
    LessOrEqual,
    /// `LIKE`
    Like,
    /// `MATCHES`
    Matches,
}

impl fmt::Display for CompareOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Equal => "=",
            Self::NotEqual => "!=",
            Self::Greater => ">",
            Self::GreaterOrEqual => ">=",
            Self::Less => "<",
            Self::LessOrEqual => "<=",
            Self::Like => "LIKE",
            Self::Matches => "MATCHES",
        })
    }
}

/// A `WHERE` condition.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// `lhs op rhs`
    Compare {
        /// Left operand.
        lhs: Operand,
        /// Operator.
        op: CompareOp,
        /// Right operand.
        rhs: Operand,
    },
    /// `lhs MATCHES {a, b, c}` — written with a value set.
    MatchesSet {
        /// The path being tested.
        lhs: Operand,
        /// The permitted values.
        values: Vec<Operand>,
    },
    /// `EXISTS path`
    Exists(IdentifiedPath),
    /// `a AND b`
    And(Box<Expr>, Box<Expr>),
    /// `a OR b`
    Or(Box<Expr>, Box<Expr>),
    /// `NOT a`
    Not(Box<Expr>),
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Compare { lhs, op, rhs } => write!(f, "{lhs} {op} {rhs}"),
            Self::MatchesSet { lhs, values } => {
                write!(f, "{lhs} MATCHES {{")?;
                for (i, v) in values.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{v}")?;
                }
                write!(f, "}}")
            }
            Self::Exists(p) => write!(f, "EXISTS {p}"),
            // Parentheses only where the parser needs them (`A-05`): `OR`
            // binds loosest, then `AND`, then `NOT` and the comparisons, and
            // the binary operators associate to the left. So a left operand is
            // wrapped only when it binds looser than its operator, and a right
            // operand when it binds no tighter: `a OR (b OR c)` keeps its
            // parentheses, because without them it reparses as `(a OR b) OR c`,
            // a different tree (`Q12.15` asks for an equal one).
            Self::And(a, b) => {
                a.operand(f, Self::AND)?;
                write!(f, " AND ")?;
                b.operand(f, Self::UNARY)
            }
            Self::Or(a, b) => {
                a.operand(f, Self::OR)?;
                write!(f, " OR ")?;
                b.operand(f, Self::AND)
            }
            Self::Not(a) => {
                write!(f, "NOT ")?;
                a.operand(f, Self::UNARY)
            }
        }
    }
}

impl Expr {
    const OR: u8 = 0;
    const AND: u8 = 1;
    const UNARY: u8 = 2;

    /// How tightly this expression binds, in the parser's terms.
    fn precedence(&self) -> u8 {
        match self {
            Self::Or(..) => Self::OR,
            Self::And(..) => Self::AND,
            Self::Compare { .. } | Self::MatchesSet { .. } | Self::Exists(_) | Self::Not(_) => {
                Self::UNARY
            }
        }
    }

    /// Renders an operand, parenthesised when it binds looser than `at_least`.
    fn operand(&self, f: &mut fmt::Formatter<'_>, at_least: u8) -> fmt::Result {
        if self.precedence() < at_least {
            write!(f, "({self})")
        } else {
            write!(f, "{self}")
        }
    }
}

/// A predicate attached to a class in `FROM`, or to the alias a path starts
/// from (`Q12.9h`).
#[derive(Debug, Clone, PartialEq)]
pub enum Predicate {
    /// The `[openEHR-EHR-OBSERVATION.x.v2]` shorthand.
    Archetype(String),
    /// A full condition, such as `[ehr_id/value=$ehrUid]`.
    Standard(Box<Expr>),
    /// `VERSION v[LATEST_VERSION]`: only the latest version of each
    /// versioned object (`versionPredicate`, `Q12.9g`). The parser accepts
    /// it only on `VERSION`.
    LatestVersion,
    /// `VERSION v[ALL_VERSIONS]`: every version (`Q12.9g`). The parser
    /// accepts it only on `VERSION`.
    AllVersions,
}

impl fmt::Display for Predicate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Archetype(id) => write!(f, "[{id}]"),
            Self::Standard(e) => write!(f, "[{e}]"),
            Self::LatestVersion => f.write_str("[LATEST_VERSION]"),
            Self::AllVersions => f.write_str("[ALL_VERSIONS]"),
        }
    }
}

/// One RM class in the containment tree.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassExpr {
    /// The RM class name, such as `COMPOSITION`.
    pub rm_type: String,
    /// The alias bound to it, if any.
    pub alias: Option<String>,
    /// The predicate narrowing it, if any.
    pub predicate: Option<Predicate>,
}

impl fmt::Display for ClassExpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.rm_type)?;
        if let Some(alias) = &self.alias {
            write!(f, " {alias}")?;
        }
        if let Some(predicate) = &self.predicate {
            write!(f, "{predicate}")?;
        }
        Ok(())
    }
}

/// The `FROM` containment tree.
#[derive(Debug, Clone, PartialEq)]
pub enum From {
    /// A class on its own.
    Class(ClassExpr),
    /// `left CONTAINS right`, or `left NOT CONTAINS right`.
    Contains {
        /// The containing side.
        left: Box<From>,
        /// Whether the containment is negated.
        negated: bool,
        /// The contained side.
        right: Box<From>,
    },
    /// `a AND b`
    And(Box<From>, Box<From>),
    /// `a OR b`
    Or(Box<From>, Box<From>),
}

impl From {
    /// Every class in the tree, in the order they appear.
    #[must_use]
    pub fn classes(&self) -> Vec<&ClassExpr> {
        let mut out = Vec::new();
        self.collect_classes(&mut out);
        out
    }

    fn collect_classes<'a>(&'a self, out: &mut Vec<&'a ClassExpr>) {
        match self {
            Self::Class(c) => out.push(c),
            Self::Contains { left, right, .. } | Self::And(left, right) | Self::Or(left, right) => {
                left.collect_classes(out);
                right.collect_classes(out);
            }
        }
    }
}

impl From {
    /// Renders an operand, parenthesised unless it is a bare class.
    ///
    /// Every operator in a `FROM` clause sits at **one** precedence level, and
    /// `CONTAINS` takes the whole remainder as its right operand
    /// (`containment` calls itself there). So the parenthesis is not
    /// decoration: without it, rendering re-associates the tree.
    ///
    /// `Or(Contains(a, b), c)` used to render `(a CONTAINS b OR c)`, and
    /// reparsing that produced `Contains(a, Or(b, c))` — *a containing either b
    /// or c*, where the caller wrote *either (a containing b) or c*. Those
    /// select different records. `A-37`.
    ///
    /// A bare class is left unwrapped so the common query renders unchanged:
    /// `EHR e CONTAINS COMPOSITION c`, not `(EHR e) CONTAINS (COMPOSITION c)`.
    ///
    /// Only a **left** operand needs this. The right operand of every
    /// operator is parsed by `containment` itself, which runs to the end of
    /// the clause (or the enclosing parenthesis), so whatever the right side
    /// renders as is read back whole. Wrapping it as well rendered
    /// `EHR e CONTAINS (COMPOSITION c CONTAINS OBSERVATION o)` for the
    /// everyday query (`A-05`).
    fn operand(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Class(c) => write!(f, "{c}"),
            other => write!(f, "({other})"),
        }
    }
}

impl fmt::Display for From {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Class(c) => write!(f, "{c}"),
            Self::Contains {
                left,
                negated,
                right,
            } => {
                left.operand(f)?;
                write!(f, " {}CONTAINS {right}", if *negated { "NOT " } else { "" })
            }
            Self::And(a, b) => {
                a.operand(f)?;
                write!(f, " AND {b}")
            }
            Self::Or(a, b) => {
                a.operand(f)?;
                write!(f, " OR {b}")
            }
        }
    }
}

/// One projected column.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectColumn {
    /// What is projected.
    pub expr: Operand,
    /// The name it is projected as.
    pub alias: Option<String>,
}

impl fmt::Display for SelectColumn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.expr)?;
        if let Some(alias) = &self.alias {
            write!(f, " AS {alias}")?;
        }
        Ok(())
    }
}

/// Sort direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Ascending, the default.
    Ascending,
    /// Descending.
    Descending,
}

/// One `ORDER BY` term.
#[derive(Debug, Clone, PartialEq)]
pub struct OrderBy {
    /// The path to sort on.
    pub path: IdentifiedPath,
    /// The direction.
    pub direction: Direction,
}

impl fmt::Display for OrderBy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.path)?;
        if self.direction == Direction::Descending {
            write!(f, " DESC")?;
        }
        Ok(())
    }
}

/// A parsed AQL query.
///
/// ```
/// use openehr::aql::AqlQuery;
///
/// let q: AqlQuery = "
///     SELECT c/uid/value AS id
///     FROM EHR e[ehr_id/value=$ehrUid]
///         CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
///     WHERE c/context/start_time > '2026-01-01'
///     ORDER BY c/context/start_time DESC
///     LIMIT 10
/// ".parse().unwrap();
///
/// assert_eq!(q.parameters(), vec!["ehrUid"]);
/// assert_eq!(q.archetype_ids(), vec!["openEHR-EHR-COMPOSITION.encounter.v1"]);
/// assert_eq!(q.limit, Some(10));
/// q.check().unwrap();
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct AqlQuery {
    /// Whether duplicate rows are removed.
    pub distinct: bool,
    /// The `TOP n` limit, if present.
    pub top: Option<u64>,
    /// The projected columns.
    pub columns: Vec<SelectColumn>,
    /// The containment tree.
    pub from: From,
    /// The filter.
    pub where_clause: Option<Expr>,
    /// The sort terms.
    pub order_by: Vec<OrderBy>,
    /// The row limit.
    pub limit: Option<u64>,
    /// The row offset.
    pub offset: Option<u64>,
}

impl AqlQuery {
    /// Every alias bound in `FROM`.
    #[must_use]
    pub fn aliases(&self) -> Vec<&str> {
        self.from
            .classes()
            .into_iter()
            .filter_map(|c| c.alias.as_deref())
            .collect()
    }

    /// Every archetype id named by an archetype predicate: those on `FROM`
    /// classes first, then those on a path's root alias (`Q12.9h`), each in
    /// the order written. Not deduplicated.
    ///
    /// This is what an authorisation check wants before the query runs: which
    /// archetypes the caller is asking to read.
    ///
    /// ```
    /// use openehr::aql::AqlQuery;
    ///
    /// let q: AqlQuery = "SELECT c[openEHR-EHR-COMPOSITION.report.v1]/uid \
    ///                    FROM COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]"
    ///     .parse()
    ///     .unwrap();
    /// assert_eq!(
    ///     q.archetype_ids(),
    ///     ["openEHR-EHR-COMPOSITION.encounter.v1", "openEHR-EHR-COMPOSITION.report.v1"]
    /// );
    /// ```
    #[must_use]
    pub fn archetype_ids(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self
            .from
            .classes()
            .into_iter()
            .filter_map(|c| match &c.predicate {
                Some(Predicate::Archetype(id)) => Some(id.as_str()),
                _ => None,
            })
            .collect();
        // A path's root predicate names an archetype as surely as a class
        // predicate does (`c[openEHR-…]/uid`, `Q12.9h`), and this list is
        // what an authorisation check reads before the query runs
        // (`Q12.13`), so it is never left out. Appended after the classes,
        // in the order written.
        self.for_each_root_predicate(&mut |predicate| {
            if let Predicate::Archetype(id) = predicate {
                out.push(id);
            }
        });
        out
    }

    /// Calls `f` with every predicate on a path's root alias, anywhere in
    /// the query: columns, `WHERE`, `ORDER BY`, and inside the conditions of
    /// class predicates and of other root predicates.
    fn for_each_root_predicate<'a>(&'a self, f: &mut impl FnMut(&'a Predicate)) {
        for column in &self.columns {
            operand_root_predicates(&column.expr, f);
        }
        for class in self.from.classes() {
            if let Some(Predicate::Standard(condition)) = &class.predicate {
                expr_root_predicates(condition, f);
            }
        }
        if let Some(condition) = &self.where_clause {
            expr_root_predicates(condition, f);
        }
        for term in &self.order_by {
            path_root_predicates(&term.path, f);
        }
    }

    /// Every `$parameter` the query uses, deduplicated, in first-use order.
    #[must_use]
    pub fn parameters(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for c in &self.columns {
            walk_operand_parameters(&c.expr, &mut out);
        }
        for class in self.from.classes() {
            if let Some(Predicate::Standard(e)) = &class.predicate {
                walk_expr_parameters(e, &mut out);
            }
        }
        if let Some(w) = &self.where_clause {
            walk_expr_parameters(w, &mut out);
        }
        for term in &self.order_by {
            walk_path_parameters(&term.path, &mut out);
        }
        out
    }

    /// Checks what can be checked without a repository.
    ///
    /// Reports paths rooted at an alias that `FROM` does not bind. This is the
    /// error AQL's syntax makes easiest to write — rename a class alias and
    /// miss one `SELECT` column — and hardest to see, because a query with an
    /// undefined alias is syntactically perfect and returns nothing.
    ///
    /// # Errors
    ///
    /// Returns [`AqlError`] naming the first unbound alias. The offset is 0:
    /// the check runs on the AST, after positions are gone.
    ///
    /// ```
    /// use openehr::aql::AqlQuery;
    ///
    /// let q: AqlQuery = "SELECT o/value FROM COMPOSITION c".parse().unwrap();
    /// // Parses cleanly, returns nothing, and would be debugged at 3am.
    /// assert!(q.check().is_err());
    /// ```
    pub fn check(&self) -> Result<(), AqlError> {
        let from = self.aliases();
        let select: Vec<&str> = self
            .columns
            .iter()
            .filter_map(|column| column.alias.as_deref())
            .collect();
        let aliases = Scope {
            from: &from,
            select: &select,
        };
        let aliases = &aliases;
        for column in &self.columns {
            check_operand_aliases(&column.expr, aliases)?;
        }
        for term in &self.order_by {
            check_path_alias(&term.path, aliases)?;
        }
        if let Some(condition) = &self.where_clause {
            check_expr_aliases(condition, aliases)?;
        }
        Ok(())
    }
}

/// Collects `$parameter` names from an operand, deduplicating as it goes.
///
/// Free functions rather than closures: a closure capturing `&mut out` cannot
/// recurse, and the AST is recursive in three places.
fn walk_operand_parameters<'a>(op: &'a Operand, out: &mut Vec<&'a str>) {
    match op {
        Operand::Parameter(name) => {
            if !out.contains(&name.as_str()) {
                out.push(name);
            }
        }
        Operand::Function { args, .. } => {
            for a in args {
                walk_operand_parameters(a, out);
            }
        }
        Operand::Path(path) => walk_path_parameters(path, out),
        Operand::Literal(_) => {}
    }
}

/// Collects `$parameter` names from a path's root predicate (`Q12.9h`).
fn walk_path_parameters<'a>(path: &'a IdentifiedPath, out: &mut Vec<&'a str>) {
    if let Some(Predicate::Standard(condition)) = &path.predicate {
        walk_expr_parameters(condition, out);
    }
}

/// Calls `f` with the root predicate of every path in `operand`, and of
/// every path inside those predicates' own conditions.
fn operand_root_predicates<'a>(operand: &'a Operand, f: &mut impl FnMut(&'a Predicate)) {
    match operand {
        Operand::Path(path) => path_root_predicates(path, f),
        Operand::Function { args, .. } => {
            for arg in args {
                operand_root_predicates(arg, f);
            }
        }
        Operand::Literal(_) | Operand::Parameter(_) => {}
    }
}

fn path_root_predicates<'a>(path: &'a IdentifiedPath, f: &mut impl FnMut(&'a Predicate)) {
    if let Some(predicate) = &path.predicate {
        f(predicate);
        if let Predicate::Standard(condition) = predicate {
            expr_root_predicates(condition, f);
        }
    }
}

fn expr_root_predicates<'a>(expr: &'a Expr, f: &mut impl FnMut(&'a Predicate)) {
    match expr {
        Expr::Compare { lhs, rhs, .. } => {
            operand_root_predicates(lhs, f);
            operand_root_predicates(rhs, f);
        }
        Expr::MatchesSet { lhs, values } => {
            operand_root_predicates(lhs, f);
            for value in values {
                operand_root_predicates(value, f);
            }
        }
        Expr::And(a, b) | Expr::Or(a, b) => {
            expr_root_predicates(a, f);
            expr_root_predicates(b, f);
        }
        Expr::Not(a) => expr_root_predicates(a, f),
        Expr::Exists(path) => path_root_predicates(path, f),
    }
}

/// Collects `$parameter` names from a condition.
fn walk_expr_parameters<'a>(expr: &'a Expr, out: &mut Vec<&'a str>) {
    match expr {
        Expr::Compare { lhs, rhs, .. } => {
            walk_operand_parameters(lhs, out);
            walk_operand_parameters(rhs, out);
        }
        Expr::MatchesSet { lhs, values } => {
            walk_operand_parameters(lhs, out);
            for v in values {
                walk_operand_parameters(v, out);
            }
        }
        Expr::And(a, b) | Expr::Or(a, b) => {
            walk_expr_parameters(a, out);
            walk_expr_parameters(b, out);
        }
        Expr::Not(a) => walk_expr_parameters(a, out),
        Expr::Exists(path) => walk_path_parameters(path, out),
    }
}

/// The names a path may be rooted at, and the ones it may not but a reader
/// might expect it could.
struct Scope<'a> {
    /// The class aliases `FROM` binds: the only valid roots.
    from: &'a [&'a str],
    /// The `AS` names of `SELECT` columns. AQL's identified path is rooted at
    /// a class alias only, so one of these as a root is still unbound; it is
    /// kept to say so (`Q12.14`, `lib:A-163`).
    select: &'a [&'a str],
}

fn check_path_alias(path: &IdentifiedPath, aliases: &Scope<'_>) -> Result<(), AqlError> {
    if aliases.from.contains(&path.root.as_str()) {
        return Ok(());
    }
    // Named so it can be fixed, truncated so that a document pasted where an
    // alias belongs is not logged (`X11.7a`).
    let root = crate::ParseError::new("AQL", "unbound alias", &path.root).input;
    // `SELECT e/ehr_id/value AS uid … WHERE uid = '…'` is the SQL habit this
    // catches: an `AS` name labels a result column and is not a path root.
    // Without this the message says only that FROM does not bind it, which
    // reads as wrong to someone looking at the `AS uid` they wrote.
    let message = if aliases.select.contains(&path.root.as_str()) {
        format!(
            "path is rooted at `{root}`, which FROM does not bind: it is a SELECT \
             column's `AS` name, which labels a result column and cannot root a path (Q12.14)"
        )
    } else {
        format!("path is rooted at `{root}`, which FROM does not bind")
    };
    Err(AqlError::new(0, message))
}

fn check_operand_aliases(operand: &Operand, aliases: &Scope<'_>) -> Result<(), AqlError> {
    match operand {
        Operand::Path(path) => check_path_alias(path, aliases),
        Operand::Function { args, .. } => args
            .iter()
            .try_for_each(|arg| check_operand_aliases(arg, aliases)),
        Operand::Literal(_) | Operand::Parameter(_) => Ok(()),
    }
}

fn check_expr_aliases(expr: &Expr, aliases: &Scope<'_>) -> Result<(), AqlError> {
    match expr {
        Expr::Compare { lhs, rhs, .. } => {
            check_operand_aliases(lhs, aliases)?;
            check_operand_aliases(rhs, aliases)
        }
        Expr::MatchesSet { lhs, values } => {
            check_operand_aliases(lhs, aliases)?;
            values
                .iter()
                .try_for_each(|value| check_operand_aliases(value, aliases))
        }
        Expr::Exists(path) => check_path_alias(path, aliases),
        Expr::And(a, b) | Expr::Or(a, b) => {
            check_expr_aliases(a, aliases)?;
            check_expr_aliases(b, aliases)
        }
        Expr::Not(a) => check_expr_aliases(a, aliases),
    }
}

impl fmt::Display for AqlQuery {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SELECT ")?;
        if self.distinct {
            f.write_str("DISTINCT ")?;
        }
        if let Some(top) = self.top {
            write!(f, "TOP {top} ")?;
        }
        for (i, c) in self.columns.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{c}")?;
        }
        write!(f, " FROM {}", self.from)?;
        if let Some(w) = &self.where_clause {
            write!(f, " WHERE {w}")?;
        }
        if !self.order_by.is_empty() {
            f.write_str(" ORDER BY ")?;
            for (i, o) in self.order_by.iter().enumerate() {
                if i > 0 {
                    f.write_str(", ")?;
                }
                write!(f, "{o}")?;
            }
        }
        if let Some(limit) = self.limit {
            write!(f, " LIMIT {limit}")?;
        }
        if let Some(offset) = self.offset {
            write!(f, " OFFSET {offset}")?;
        }
        Ok(())
    }
}

impl core::str::FromStr for AqlQuery {
    type Err = AqlError;

    /// # Errors
    ///
    /// Returns [`AqlError`] with the byte offset at which parsing stopped.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Parser::new(lex(s)?, s.len()).query()
    }
}

// ---------------------------------------------------------------------------
// Parser
// ---------------------------------------------------------------------------

/// Maximum tree height, and separately maximum parenthesis nesting, permitted
/// by the AQL parser (`Q12.15c`).
///
/// The height of the `FROM` and condition trees bounds static checking,
/// evaluation, display, and drop; the recursion and parenthesis counters bound
/// the descent itself. They are separate because a rendering has parentheses
/// its author did not write: one shared budget refused the rendering of a query
/// it had accepted (`A-88`).
const MAX_DEPTH: usize = 128;

/// Work left to do at one parenthesis level of a condition. Each pending
/// left operand carries its tree height, even across a group boundary.
#[derive(Default)]
struct ConditionLevel {
    disjunction: Option<(Box<Expr>, usize)>,
    conjunction: Option<(Box<Expr>, usize)>,
    negations: usize,
}

enum FromOperator {
    Contains { negated: bool },
    And,
    Or,
}

enum FromFrame {
    Group,
    Left(FromOperator, Box<From>, usize),
}

struct Parser {
    tokens: Vec<Lexed>,
    pos: usize,
    end: usize,
    depth: usize,
    /// Whether the condition being read is a predicate's, where a bare node
    /// id abbreviates a condition (`nodePredicate`, `Q12.9c`). In `WHERE`
    /// it does not: there `at0001` is a path.
    in_predicate: bool,
}

impl Parser {
    fn new(tokens: Vec<Lexed>, end: usize) -> Self {
        Self {
            tokens,
            pos: 0,
            end,
            depth: 0,
            in_predicate: false,
        }
    }

    fn too_deep(&self) -> AqlError {
        AqlError::new(self.offset(), "AQL query exceeds maximum nesting depth")
    }

    /// The height of a node over children of height `a` and `b`, refused past
    /// the limit as it is built, so no over-high tree ever exists to be walked.
    fn above(&self, a: usize, b: usize) -> Result<usize, AqlError> {
        let height = a.max(b) + 1;
        if height > MAX_DEPTH {
            return Err(self.too_deep());
        }
        Ok(height)
    }

    /// Pending FROM operators, NOTs, arguments and path predicates share
    /// the same depth budget. Grouping parentheses have separate limits.
    fn enter(&mut self) -> Result<(), AqlError> {
        if self.depth >= MAX_DEPTH {
            return Err(self.too_deep());
        }
        self.depth += 1;
        Ok(())
    }

    fn nested<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<T, AqlError>,
    ) -> Result<T, AqlError> {
        self.enter()?;
        let result = f(self);
        self.depth -= 1;
        result
    }

    fn offset(&self) -> usize {
        self.tokens.get(self.pos).map_or(self.end, |t| t.offset)
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos).map(|t| &t.token)
    }

    fn next_token(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.pos).map(|t| t.token.clone());
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn peek_keyword(&self, word: &str) -> bool {
        matches!(self.peek(), Some(Token::Word(w)) if w.eq_ignore_ascii_case(word))
    }

    fn eat_keyword(&mut self, word: &str) -> bool {
        if self.peek_keyword(word) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect_keyword(&mut self, word: &str) -> Result<(), AqlError> {
        if self.eat_keyword(word) {
            Ok(())
        } else {
            Err(AqlError::new(self.offset(), format!("expected `{word}`")))
        }
    }

    fn eat_symbol(&mut self, sym: &str) -> bool {
        if matches!(self.peek(), Some(Token::Symbol(s)) if *s == sym) {
            // `saturating_add`, not `+= 1`: under `-= 1` a comma-separated
            // list went back over its last item and its comma forever (a
            // `cargo mutants` timeout, `agents/auditing.md`).
            self.pos = self.pos.saturating_add(1);
            true
        } else {
            false
        }
    }

    fn expect_symbol(&mut self, sym: &str) -> Result<(), AqlError> {
        if self.eat_symbol(sym) {
            Ok(())
        } else {
            Err(AqlError::new(self.offset(), format!("expected `{sym}`")))
        }
    }

    fn query(&mut self) -> Result<AqlQuery, AqlError> {
        self.expect_keyword("SELECT")?;
        let distinct = self.eat_keyword("DISTINCT");
        let top = if self.eat_keyword("TOP") {
            let count = self.integer()?;
            self.refuse_top_direction()?;
            Some(count)
        } else {
            None
        };
        if self.eat_symbol("*") {
            return Err(AqlError::new(
                self.offset(),
                "`SELECT *` is not supported: AQL projections must name paths (Q12.9a)",
            ));
        }
        let mut columns = vec![self.select_column()?];
        while self.eat_symbol(",") {
            columns.push(self.select_column()?);
        }

        self.expect_keyword("FROM")?;
        let from = self.containment()?;

        let where_clause = if self.eat_keyword("WHERE") {
            Some(self.expr()?)
        } else {
            None
        };

        let mut order_by = Vec::new();
        if self.eat_keyword("ORDER") {
            self.expect_keyword("BY")?;
            loop {
                let path = self.identified_path()?;
                // `orderByExpr: identifiedPath order=(DESCENDING|DESC|ASCENDING|ASC)?`.
                // Only the short forms were read, so `ORDER BY x DESCENDING`
                // was refused as "unexpected trailing input" (`lib:A-160`).
                // Rendering writes the short form.
                let direction = if self.eat_keyword("DESC") || self.eat_keyword("DESCENDING") {
                    Direction::Descending
                } else {
                    let _ = self.eat_keyword("ASC") || self.eat_keyword("ASCENDING");
                    Direction::Ascending
                };
                order_by.push(OrderBy { path, direction });
                if !self.eat_symbol(",") {
                    break;
                }
            }
        }

        let limit = if self.eat_keyword("LIMIT") {
            Some(self.integer()?)
        } else {
            None
        };
        let offset = if self.eat_keyword("OFFSET") {
            Some(self.integer()?)
        } else {
            None
        };

        if self.pos < self.tokens.len() {
            // Two misplacements are named rather than left as "unexpected
            // trailing input", which points at the right offset and says
            // nothing about why (`Q12.9j`, `lib:A-163`). Both occur in
            // EHRbase's integration-test queries: `LIMIT 5 ORDER BY …`,
            // which AQL's fixed clause order refuses, and `TIMEWINDOW`, which
            // SPECQUERY-20 removed from the language.
            let message = if self.peek_keyword("ORDER") && (limit.is_some() || offset.is_some()) {
                "`ORDER BY` must come before `LIMIT` and `OFFSET`: AQL's clauses \
                 occur in the order SELECT, FROM, WHERE, ORDER BY, LIMIT (Q12.9j)"
            } else if self.peek_keyword("TIMEWINDOW") {
                "`TIMEWINDOW` was removed from AQL (SPECQUERY-20) and is not supported (Q12.9j)"
            } else {
                "unexpected trailing input"
            };
            return Err(AqlError::new(self.offset(), message));
        }

        Ok(AqlQuery {
            distinct,
            top,
            columns,
            from,
            where_clause,
            order_by,
            limit,
            offset,
        })
    }

    /// Refuses `TOP n FORWARD` and `TOP n BACKWARD` by name (`Q12.9a`).
    ///
    /// The grammar's deprecated `top: TOP INTEGER direction=(FORWARD|BACKWARD)?`
    /// has a direction this crate does not model. It was refused, but as
    /// "expected `FROM`" several tokens later, after `FORWARD` had been read
    /// as a column (`lib:A-155`). A column that is an alias *named*
    /// `forward` is still a column: the word is refused only when another
    /// column follows it, not `FROM`, `AS` or a comma.
    fn refuse_top_direction(&self) -> Result<(), AqlError> {
        let direction = ["FORWARD", "BACKWARD"]
            .into_iter()
            .any(|word| self.peek_keyword(word));
        let ends_a_column = match self.tokens.get(self.pos + 1).map(|t| &t.token) {
            Some(Token::Word(w)) => w.eq_ignore_ascii_case("FROM") || w.eq_ignore_ascii_case("AS"),
            Some(Token::Symbol(",")) => true,
            _ => false,
        };
        if direction && !ends_a_column {
            return Err(AqlError::new(
                self.offset(),
                "`TOP … FORWARD` and `TOP … BACKWARD` are not supported (Q12.9a)",
            ));
        }
        Ok(())
    }

    /// A count for `TOP`, `LIMIT` or `OFFSET`.
    ///
    /// The sign is refused **deliberately** (`Q12.9d`). Before `Q12.9b` gave
    /// the lexer a `-` symbol, `LIMIT -5` failed as `unexpected character` —
    /// the right answer for the wrong reason, and one that stopped being given
    /// the moment a sign became lexically well formed. A `LIMIT` that clamped
    /// `-5` to `0` would return an empty result set that looks like an answer
    /// (`db:P6.15`).
    fn integer(&mut self) -> Result<u64, AqlError> {
        let offset = self.offset();
        if matches!(self.peek(), Some(Token::Symbol("-"))) {
            return Err(AqlError::new(
                offset,
                "LIMIT and OFFSET are counts and must not be negative",
            ));
        }
        match self.next_token() {
            Some(Token::Integer(v)) if i64::try_from(v).is_ok() => Ok(v),
            Some(Token::Integer(_)) => Err(AqlError::integer_overflow(offset)),
            _ => Err(AqlError::new(offset, "expected a non-negative integer")),
        }
    }

    fn select_column(&mut self) -> Result<SelectColumn, AqlError> {
        let expr = self.operand()?;
        let alias = if self.eat_keyword("AS") {
            let offset = self.offset();
            match self.next_token() {
                Some(Token::Word(w)) => Some(w),
                _ => return Err(AqlError::new(offset, "expected an alias after `AS`")),
            }
        } else {
            None
        };
        Ok(SelectColumn { expr, alias })
    }

    fn operand(&mut self) -> Result<Operand, AqlError> {
        let negative = self.eat_symbol("-");
        let offset = self.offset();
        match self.next_token() {
            Some(Token::Integer(magnitude)) => {
                let value = i128::from(magnitude);
                let signed = i64::try_from(if negative { -value } else { value })
                    .map_err(|_| AqlError::integer_overflow(offset))?;
                Ok(Operand::Literal(Literal::Integer(signed)))
            }
            Some(Token::Number(v)) => Ok(Operand::Literal(Literal::Number(if negative {
                -v
            } else {
                v
            }))),
            _ if negative => Err(AqlError::new(offset, "expected a number after `-`")),
            Some(Token::String(v)) => Ok(Operand::Literal(Literal::String(v))),
            Some(Token::Parameter(name)) => Ok(Operand::Parameter(name)),
            Some(Token::Path(text)) => Ok(Operand::Path(split_path(&text))),
            Some(Token::Word(w)) => {
                if w.eq_ignore_ascii_case("true") {
                    return Ok(Operand::Literal(Literal::Boolean(true)));
                }
                if w.eq_ignore_ascii_case("false") {
                    return Ok(Operand::Literal(Literal::Boolean(false)));
                }
                // `primitive: … | NULL`: the grammar's `NULL` is a keyword,
                // never an alias, and `Literal` has no variant for it. It
                // was read as a path rooted at `NULL` and refused as an
                // unbound alias, a reason that misnames the query
                // (`Q12.9a`, `lib:A-160`).
                if w.eq_ignore_ascii_case("NULL") {
                    return Err(AqlError::new(
                        offset,
                        "the NULL literal is not supported (Q12.9a)",
                    ));
                }
                if self.eat_symbol("(") {
                    // `TERMINOLOGY('expand', …)` is a terminology-function
                    // subquery (`terminologyFunction`), and `COUNT(*)` /
                    // `COUNT(DISTINCT …)` are aggregate forms
                    // (`aggregateFunctionCall`) whose arguments are not
                    // operands. `TERMINOLOGY` parsed as an ordinary function
                    // and `openehr-aql check` called the query clean — the
                    // "parsed-and-ignored" `Q12.9a` forbids; the other two
                    // were refused as "expected a value or a path" and
                    // "expected `)`" (`lib:A-155`).
                    if w.eq_ignore_ascii_case("TERMINOLOGY") {
                        return Err(AqlError::new(
                            offset,
                            "the TERMINOLOGY function is not supported (Q12.9a)",
                        ));
                    }
                    if matches!(self.peek(), Some(Token::Symbol("*"))) {
                        return Err(AqlError::new(
                            self.offset(),
                            "`*` as a function argument (`COUNT(*)`) is not supported (Q12.9a)",
                        ));
                    }
                    if self.peek_keyword("DISTINCT") {
                        return Err(AqlError::new(
                            self.offset(),
                            "`DISTINCT` inside a function call (`COUNT(DISTINCT …)`) is not supported (Q12.9a)",
                        ));
                    }
                    let mut args = Vec::new();
                    if !self.eat_symbol(")") {
                        loop {
                            args.push(self.nested(Self::operand)?);
                            if !self.eat_symbol(",") {
                                break;
                            }
                        }
                        self.expect_symbol(")")?;
                    }
                    return Ok(Operand::Function {
                        name: w.to_uppercase(),
                        args,
                    });
                }
                Ok(Operand::Path(self.rooted_path(w)?))
            }
            _ => Err(AqlError::new(offset, "expected a value or a path")),
        }
    }

    fn identified_path(&mut self) -> Result<IdentifiedPath, AqlError> {
        let offset = self.offset();
        match self.next_token() {
            Some(Token::Path(text)) => Ok(split_path(&text)),
            Some(Token::Word(root)) => self.rooted_path(root),
            _ => Err(AqlError::new(offset, "expected a path")),
        }
    }

    /// The rest of a path whose alias, `root`, has been read as a bare word:
    /// an optional predicate on the alias, then the steps after it
    /// (`Q12.9h`). Without a predicate the alias is the whole path, as
    /// before; a word followed by `/` was already lexed as one path token.
    fn rooted_path(&mut self, root: String) -> Result<IdentifiedPath, AqlError> {
        if !self.eat_symbol("[") {
            return Ok(IdentifiedPath {
                root,
                predicate: None,
                path: None,
            });
        }
        let predicate = self.nested(Self::predicate)?;
        self.expect_symbol("]")?;
        let path = match self.peek() {
            Some(Token::PathTail(tail)) => {
                let tail = tail.clone();
                self.pos += 1;
                Some(tail)
            }
            _ => None,
        };
        Ok(IdentifiedPath {
            root,
            predicate: Some(predicate),
            path,
        })
    }

    /// All FROM operators associate to the right. Save each left operand
    /// until the rest of its group has been read, then combine in reverse
    /// order. This keeps the thread stack available for a class predicate
    /// even at the combined nesting limits (`Q12.15c`).
    fn containment(&mut self) -> Result<From, AqlError> {
        let mut pending = Vec::new();
        let mut groups = 0;
        loop {
            while self.eat_symbol("(") {
                if groups >= MAX_DEPTH {
                    return Err(self.too_deep());
                }
                groups += 1;
                pending.push(FromFrame::Group);
            }
            let mut tree = self.class()?;
            let mut height = 1;
            loop {
                if let Some(op) = self.containment_operator()? {
                    self.enter()?;
                    pending.push(FromFrame::Left(op, Box::new(tree), height));
                    break;
                }
                match pending.pop() {
                    None => return Ok(tree),
                    Some(FromFrame::Group) => {
                        self.expect_symbol(")")?;
                        groups -= 1;
                    }
                    Some(FromFrame::Left(op, left, h)) => {
                        self.depth -= 1;
                        height = self.above(h, height)?;
                        let right = Box::new(tree);
                        tree = match op {
                            FromOperator::Contains { negated } => From::Contains {
                                left,
                                negated,
                                right,
                            },
                            FromOperator::And => From::And(left, right),
                            FromOperator::Or => From::Or(left, right),
                        };
                    }
                }
            }
        }
    }

    fn containment_operator(&mut self) -> Result<Option<FromOperator>, AqlError> {
        let negated = self.eat_keyword("NOT");
        if self.eat_keyword("CONTAINS") {
            Ok(Some(FromOperator::Contains { negated }))
        } else if negated {
            Err(AqlError::new(
                self.offset(),
                "expected `CONTAINS` after `NOT`",
            ))
        } else if self.eat_keyword("AND") {
            Ok(Some(FromOperator::And))
        } else if self.eat_keyword("OR") {
            Ok(Some(FromOperator::Or))
        } else {
            Ok(None)
        }
    }

    fn class(&mut self) -> Result<From, AqlError> {
        let offset = self.offset();
        let Some(Token::Word(rm_type)) = self.next_token() else {
            return Err(AqlError::new(offset, "expected an RM class name"));
        };
        // An alias is a bare word that is not one of the words that continue
        // the FROM clause. Checking the keyword list here is what lets
        // `CONTAINS COMPOSITION c CONTAINS OBSERVATION o` parse without
        // treating `CONTAINS` as an alias.
        let alias = match self.peek().cloned() {
            Some(Token::Word(w))
                if ![
                    "CONTAINS", "NOT", "AND", "OR", "WHERE", "ORDER", "LIMIT", "OFFSET",
                ]
                .iter()
                .any(|k| w.eq_ignore_ascii_case(k)) =>
            {
                self.next_token();
                Some(w)
            }
            _ => None,
        };
        let predicate = if self.eat_symbol("[") {
            let p = if rm_type.eq_ignore_ascii_case("VERSION") {
                self.version_predicate()?
            } else {
                self.predicate()?
            };
            self.expect_symbol("]")?;
            Some(p)
        } else {
            None
        };
        Ok(From::Class(ClassExpr {
            rm_type,
            alias,
            predicate,
        }))
    }

    /// `versionPredicate: LATEST_VERSION | ALL_VERSIONS | standardPredicate`
    /// (`Q12.9g`). An archetype id is not one of the three: a `VERSION` is
    /// not archetyped, its content is, and the grammar says so.
    fn version_predicate(&mut self) -> Result<Predicate, AqlError> {
        let closes = matches!(
            self.tokens.get(self.pos + 1).map(|t| &t.token),
            Some(Token::Symbol("]"))
        );
        if closes && self.eat_keyword("LATEST_VERSION") {
            return Ok(Predicate::LatestVersion);
        }
        if closes && self.eat_keyword("ALL_VERSIONS") {
            return Ok(Predicate::AllVersions);
        }
        let offset = self.offset();
        match self.predicate()? {
            Predicate::Archetype(_) => Err(AqlError::new(
                offset,
                "a VERSION predicate is LATEST_VERSION, ALL_VERSIONS, or a condition, not an archetype id",
            )),
            other => Ok(other),
        }
    }

    fn predicate(&mut self) -> Result<Predicate, AqlError> {
        // An archetype shorthand is a single bare word containing `-` and `.`
        // followed immediately by `]`. A node-id shorthand is a bare `at` or
        // `id` code, alone or followed by `, <name>`. Anything else is a
        // condition.
        if let Some(Token::Word(w) | Token::Path(w)) = self.peek() {
            let looks_archetype = w.contains('-') && w.contains('.');
            let next = self.tokens.get(self.pos + 1).map(|t| &t.token);
            let next_is_close = matches!(next, Some(Token::Symbol("]")));
            if looks_archetype && next_is_close {
                let id = w.clone();
                self.pos += 1;
                return Ok(Predicate::Archetype(id));
            }
            // `nodePredicate: ARCHETYPE_HRID (SYM_COMMA …)?` — an archetype
            // id and a name. Read as a condition it would hide the archetype
            // from `archetype_ids()`, which authorisation reads (`Q12.13`),
            // so it is refused by name (`Q12.9a`, `lib:A-156`), not as
            // "expected a comparison operator".
            if looks_archetype && matches!(next, Some(Token::Symbol(","))) {
                return Err(AqlError::new(
                    self.offset(),
                    "an archetype predicate with a name (`[archetype-id, 'name']`) is not supported (Q12.9a)",
                ));
            }
        }
        // `archetypePredicate: PARAMETER` — an archetype named only when the
        // query is bound, which `archetype_ids()` cannot report (`lib:A-156`).
        if matches!(self.peek(), Some(Token::Parameter(_)))
            && matches!(
                self.tokens.get(self.pos + 1).map(|t| &t.token),
                Some(Token::Symbol("]"))
            )
        {
            return Err(AqlError::new(
                self.offset(),
                "a parameter as the whole predicate (`[$archetype]`) is not supported (Q12.9a)",
            ));
        }
        let was_in_predicate = std::mem::replace(&mut self.in_predicate, true);
        let condition = self.expr();
        self.in_predicate = was_in_predicate;
        Ok(Predicate::Standard(Box::new(condition?)))
    }

    /// The node-id shorthand of AQL's `nodePredicate` (`Q12.9c`):
    /// `[at0001]` is `[archetype_node_id = 'at0001']`, and
    /// `[at0001, 'Systolic']` adds `AND name/value = 'Systolic'`.
    ///
    /// It is read as the condition it abbreviates, a `Predicate::Standard`,
    /// and never as a `Predicate::Archetype`: `archetype_ids()` is what an
    /// authorisation check reads before a query runs (`Q12.13`), and a node
    /// id is not an archetype. Rendering writes the long form, which parses
    /// back to the same tree.
    ///
    /// The grammar also combines them, `nodePredicate AND nodePredicate` and
    /// `OR` (`[at0001 or at0002, 'x']`, `[at0001 and name/value = $n]`), so
    /// a node id is read here wherever a predicate's condition has an operand
    /// that is one, alone before `]`, `,`, `)`, `AND` or `OR`. Only the
    /// shorthand standing first was read until `lib:A-158`; the rest were
    /// refused as "expected a comparison operator". Returns the condition
    /// and its height.
    fn node_condition(&mut self, code: String) -> Result<(Expr, usize), AqlError> {
        let attribute = |root: &str, path: Option<&str>| {
            Operand::Path(IdentifiedPath {
                root: root.to_owned(),
                predicate: None,
                path: path.map(str::to_owned),
            })
        };
        let mut condition = Expr::Compare {
            lhs: attribute("archetype_node_id", None),
            op: CompareOp::Equal,
            rhs: Operand::Literal(Literal::String(code)),
        };
        if self.eat_symbol(",") {
            let offset = self.offset();
            let name = match self.next_token() {
                Some(Token::String(v)) => Operand::Literal(Literal::String(v)),
                Some(Token::Parameter(p)) => Operand::Parameter(p),
                _ => {
                    return Err(AqlError::new(
                        offset,
                        "expected a quoted name or a parameter after the node id",
                    ));
                }
            };
            condition = Expr::And(
                Box::new(condition),
                Box::new(Expr::Compare {
                    lhs: attribute("name", Some("value")),
                    op: CompareOp::Equal,
                    rhs: name,
                }),
            );
            return Ok((condition, 2));
        }
        Ok((condition, 1))
    }

    /// The node id the next token is, if it stands alone as a predicate's
    /// operand: see [`Self::node_condition`].
    fn node_shorthand(&self) -> Option<String> {
        let Some(Token::Word(w)) = self.peek() else {
            return None;
        };
        let next = self.tokens.get(self.pos + 1).map(|t| &t.token);
        let ends_operand = matches!(next, Some(Token::Symbol("]" | "," | ")")))
            || matches!(next, Some(Token::Word(k)) if k.eq_ignore_ascii_case("AND") || k.eq_ignore_ascii_case("OR"));
        (self.in_predicate && is_node_id(w) && ends_operand).then(|| w.clone())
    }

    /// Each predicate and WHERE clause has its own parenthesis budget.
    /// Keep suspended groups in a vector: recursive descent used to keep
    /// three parser frames per opening parenthesis on the thread stack
    /// while the enclosing FROM clause was still being read (`A-88`).
    fn expr(&mut self) -> Result<Expr, AqlError> {
        let mut outer = Vec::new();
        let mut level = ConditionLevel::default();
        loop {
            while self.eat_keyword("NOT") {
                self.enter()?;
                level.negations += 1;
            }
            if self.eat_symbol("(") {
                if outer.len() >= MAX_DEPTH {
                    return Err(self.too_deep());
                }
                outer.push(std::mem::take(&mut level));
                continue;
            }
            let mut term = self.comparison()?;
            while let Some(done) = self.finish_term(&mut level, term)? {
                let Some(parent) = outer.pop() else {
                    return Ok(done.0);
                };
                self.expect_symbol(")")?;
                level = parent;
                term = done;
            }
        }
    }

    /// Apply NOT, then AND, then OR. A following operator saves the left
    /// operand and asks for another term. Otherwise this level is complete.
    fn finish_term(
        &mut self,
        level: &mut ConditionLevel,
        (mut term, mut height): (Expr, usize),
    ) -> Result<Option<(Expr, usize)>, AqlError> {
        for _ in 0..std::mem::take(&mut level.negations) {
            self.depth -= 1;
            height = self.above(height, 0)?;
            term = Expr::Not(Box::new(term));
        }
        if let Some((left, h)) = level.conjunction.take() {
            height = self.above(h, height)?;
            term = Expr::And(left, Box::new(term));
        }
        if self.eat_keyword("AND") {
            level.conjunction = Some((Box::new(term), height));
            return Ok(None);
        }
        if let Some((left, h)) = level.disjunction.take() {
            height = self.above(h, height)?;
            term = Expr::Or(left, Box::new(term));
        }
        if self.eat_keyword("OR") {
            level.disjunction = Some((Box::new(term), height));
            return Ok(None);
        }
        Ok(Some((term, height)))
    }

    fn comparison(&mut self) -> Result<(Expr, usize), AqlError> {
        if self.eat_keyword("EXISTS") {
            return Ok((Expr::Exists(self.identified_path()?), 1));
        }
        if let Some(code) = self.node_shorthand() {
            self.pos += 1;
            return self.node_condition(code);
        }
        let lhs = self.operand()?;
        if self.eat_keyword("MATCHES") {
            // openEHR writes value sets in braces; real queries in the wild
            // also use parentheses. Both are accepted, and the closing bracket
            // must match the opening one so that `{a, b)` is an error rather
            // than a silently accepted set.
            let close = if self.eat_symbol("{") {
                "}"
            } else if self.eat_symbol("(") {
                ")"
            } else if self.peek_keyword("TERMINOLOGY") {
                // `matchesOperand: … | terminologyFunction` (`lib:A-155`).
                return Err(AqlError::new(
                    self.offset(),
                    "the TERMINOLOGY function is not supported (Q12.9a)",
                ));
            } else {
                return Err(AqlError::new(
                    self.offset(),
                    "expected `{` or `(` after MATCHES",
                ));
            };
            let mut values = Vec::new();
            if !self.eat_symbol(close) {
                loop {
                    values.push(self.operand()?);
                    if !self.eat_symbol(",") {
                        break;
                    }
                }
                self.expect_symbol(close)?;
            }
            return Ok((Expr::MatchesSet { lhs, values }, 1));
        }
        let offset = self.offset();
        let op = if self.eat_keyword("LIKE") {
            CompareOp::Like
        } else {
            match self.next_token() {
                Some(Token::Symbol("=")) => CompareOp::Equal,
                Some(Token::Symbol("!=")) => CompareOp::NotEqual,
                Some(Token::Symbol(">")) => CompareOp::Greater,
                Some(Token::Symbol(">=")) => CompareOp::GreaterOrEqual,
                Some(Token::Symbol("<")) => CompareOp::Less,
                Some(Token::Symbol("<=")) => CompareOp::LessOrEqual,
                _ => return Err(AqlError::new(offset, "expected a comparison operator")),
            }
        };
        let rhs = self.operand()?;
        Ok((Expr::Compare { lhs, op, rhs }, 1))
    }
}

/// An `at` or `id` code, such as `at0001`, `at0001.1` or `id5`: AQL's
/// `AT_CODE` and `ID_CODE`, lower case as the grammar writes them.
fn is_node_id(word: &str) -> bool {
    word.strip_prefix("at")
        .or_else(|| word.strip_prefix("id"))
        .is_some_and(|digits| {
            digits
                .split('.')
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        })
}

/// A `Token::Path`, which always holds a `/` (the lexer makes one only on
/// seeing it), split at its first. A bare alias is a `Token::Word` and goes
/// through `Parser::rooted_path` instead, since it may carry a predicate.
fn split_path(text: &str) -> IdentifiedPath {
    let (root, path) = text
        .split_once('/')
        .map_or((text, None), |(root, path)| (root, Some(path)));
    IdentifiedPath {
        root: root.to_owned(),
        predicate: None,
        path: path.map(str::to_owned),
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    /// Each query uses a construct the main fixture does not, and must
    /// survive parse → render → parse unchanged (`A-05`).
    #[test]
    fn less_common_constructs_round_trip_through_their_rendering() {
        let queries = [
            "SELECT DISTINCT TOP 3 c/uid/value FROM EHR e CONTAINS COMPOSITION c LIMIT 2 OFFSET 1",
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c AND OBSERVATION o",
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c OR OBSERVATION o",
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c NOT CONTAINS OBSERVATION o",
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE EXISTS c/context",
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE NOT EXISTS c/context",
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE c/name/value MATCHES {'a', 'b'}",
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE c/name/value MATCHES ('a', $p)",
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE (c/a = 1 AND c/b = 2.0) OR c/d = true",
            "SELECT 1.0, 'x', true, $q FROM EHR e",
            "SELECT e/ehr_id/value FROM EHR e ORDER BY e/ehr_id/value DESC",
        ];
        for text in queries {
            let q: AqlQuery = text.parse().unwrap_or_else(|e| panic!("{text}: {e}"));
            let _ = (q.parameters(), q.check());
            let again: AqlQuery = q.to_string().parse().unwrap();
            assert_eq!(again, q, "{text}");
        }
    }

    /// More constructs, each of which has to render and re-parse to the same
    /// query (`A-05`): `LIKE`, `MATCHES` over a path with parameters, an
    /// archetype predicate, an aliased class with a standard predicate, a
    /// bare alias as an operand, and a function call.
    #[test]
    fn further_constructs_round_trip_and_report_their_parameters_and_paths() {
        let queries = [
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE c/name/value LIKE 'a%' LIMIT 1",
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE c/name/value MATCHES {$a, $b, $a} LIMIT 1",
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] LIMIT 1",
            "SELECT c/uid/value FROM EHR e[ehr_id/value = $x] CONTAINS COMPOSITION c LIMIT 1",
            "SELECT c FROM EHR e CONTAINS COMPOSITION c WHERE c/x = $p AND c/y = $p LIMIT 1",
            "SELECT COUNT(c/uid/value) FROM EHR e CONTAINS COMPOSITION c LIMIT 1",
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE c/a != c/b LIMIT 1",
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE NOT (c/a < 1 OR c/b >= 2) LIMIT 1",
        ];
        for text in queries {
            let q: AqlQuery = text.parse().unwrap_or_else(|e| panic!("{text}: {e}"));
            let again: AqlQuery = q.to_string().parse().unwrap();
            assert_eq!(again, q, "{text}");
            let _ = q.parameters();
            let _ = q.archetype_ids();
        }
        let q: AqlQuery = queries[4].parse().unwrap();
        assert_eq!(
            q.parameters(),
            vec!["p"],
            "a parameter used twice is listed once"
        );
        assert!(
            "SELECT c/a FROM EHR e CONTAINS COMPOSITION c WHERE c/x = 99999999999999999999 LIMIT 1"
                .parse::<AqlQuery>()
                .is_err()
        );
    }

    #[test]
    fn malformed_queries_are_refused() {
        for text in [
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c NOT OBSERVATION o",
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE c/a MATCHES 'x'",
            "SELECT c/uid/value AS 5 FROM EHR e",
            "SELECT c/uid/value FROM EHR e LIMIT -1",
            "SELECT c/uid/value FROM EHR e LIMIT x",
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE c/a = @",
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE = 1",
            "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE (c/a = 1",
            "SELECT",
            "SELECT c/a FROM",
        ] {
            assert!(text.parse::<AqlQuery>().is_err(), "{text}");
        }
    }

    const BLOOD_PRESSURE: &str = "
        SELECT
            o/data[at0001]/events[at0006]/data[at0003]/items[at0004]/value/magnitude AS systolic,
            o/data[at0001]/events[at0006]/data[at0003]/items[at0005]/value/magnitude AS diastolic,
            c/context/start_time AS taken
        FROM EHR e[ehr_id/value=$ehrUid]
            CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]
                CONTAINS OBSERVATION o[openEHR-EHR-OBSERVATION.blood_pressure.v2]
        WHERE o/data[at0001]/events[at0006]/data[at0003]/items[at0004]/value/magnitude >= 140
            OR o/data[at0001]/events[at0006]/data[at0003]/items[at0005]/value/magnitude >= 90
        ORDER BY c/context/start_time DESC
        LIMIT 5
    ";

    #[test]
    fn the_canonical_blood_pressure_query_parses() {
        let q: AqlQuery = BLOOD_PRESSURE.parse().unwrap();
        assert_eq!(q.columns.len(), 3);
        assert_eq!(q.aliases(), vec!["e", "c", "o"]);
        assert_eq!(
            q.archetype_ids(),
            vec![
                "openEHR-EHR-COMPOSITION.encounter.v1",
                "openEHR-EHR-OBSERVATION.blood_pressure.v2"
            ]
        );
        assert_eq!(q.parameters(), vec!["ehrUid"]);
        assert_eq!(q.limit, Some(5));
        assert_eq!(q.order_by[0].direction, Direction::Descending);
        q.check().unwrap();
    }

    /// A rendering carries the parentheses the parser needs and no others
    /// (`A-05`), and reparses to the same tree. Each case is written the way
    /// its tree renders; the second column is what it was written as, where
    /// that differs, so the redundant parentheses are seen to drop.
    #[test]
    fn a_rendering_parenthesises_only_where_the_grammar_needs_it() {
        let cases = [
            // WHERE: OR loosest, then AND, then NOT; both associate left.
            (
                "c/a = 1 OR c/b = 2 OR c/c = 3",
                "(c/a = 1 OR c/b = 2) OR c/c = 3",
            ),
            ("c/a = 1 OR (c/b = 2 OR c/c = 3)", ""),
            (
                "c/a = 1 AND c/b = 2 OR c/c = 3",
                "(c/a = 1 AND c/b = 2) OR c/c = 3",
            ),
            (
                "c/a = 1 OR c/b = 2 AND c/c = 3",
                "c/a = 1 OR (c/b = 2 AND c/c = 3)",
            ),
            ("c/a = 1 AND (c/b = 2 OR c/c = 3)", ""),
            ("(c/a = 1 OR c/b = 2) AND c/c = 3", ""),
            (
                "c/a = 1 AND c/b = 2 AND c/c = 3",
                "(c/a = 1 AND c/b = 2) AND c/c = 3",
            ),
            ("c/a = 1 AND (c/b = 2 AND c/c = 3)", ""),
            ("NOT c/a = 1", "NOT (c/a = 1)"),
            ("NOT (c/a = 1 AND c/b = 2)", ""),
            ("NOT NOT EXISTS c/x", ""),
            ("NOT c/a = 1 AND c/b = 2", "(NOT c/a = 1) AND c/b = 2"),
        ];
        for (rendered, written) in cases {
            let text = if written.is_empty() {
                rendered
            } else {
                written
            };
            let q: AqlQuery =
                format!("SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE {text}")
                    .parse()
                    .unwrap_or_else(|e| panic!("{text}: {e}"));
            let out = q.to_string();
            assert!(
                out.ends_with(&format!("WHERE {rendered}")),
                "{text} rendered {out}"
            );
            assert_eq!(out.parse::<AqlQuery>().unwrap(), q, "{text}");
        }

        let from = [
            ("EHR e CONTAINS COMPOSITION c CONTAINS OBSERVATION o", ""),
            (
                "EHR e CONTAINS COMPOSITION c OR SECTION s",
                "EHR e CONTAINS (COMPOSITION c OR SECTION s)",
            ),
            ("(EHR e CONTAINS COMPOSITION c) OR OBSERVATION o", ""),
            ("(EHR e CONTAINS COMPOSITION c) AND OBSERVATION o", ""),
            (
                "EHR e NOT CONTAINS COMPOSITION c AND SECTION s",
                "EHR e NOT CONTAINS (COMPOSITION c AND SECTION s)",
            ),
        ];
        for (rendered, written) in from {
            let text = if written.is_empty() {
                rendered
            } else {
                written
            };
            let q: AqlQuery = format!("SELECT e/ehr_id/value FROM {text}")
                .parse()
                .unwrap_or_else(|e| panic!("{text}: {e}"));
            let out = q.to_string();
            assert_eq!(
                out,
                format!("SELECT e/ehr_id/value FROM {rendered}"),
                "{text}"
            );
            assert_eq!(out.parse::<AqlQuery>().unwrap(), q, "{text}");
        }
    }

    #[test]
    fn a_parsed_query_reparses_from_its_own_rendering() {
        let q: AqlQuery = BLOOD_PRESSURE.parse().unwrap();
        let rendered = q.to_string();
        let again: AqlQuery = rendered.parse().unwrap_or_else(|e| {
            panic!("re-parse failed: {e}\nrendered: {rendered}");
        });
        // Full structural equality, not a spot check: the rendering normalises
        // whitespace (see spec/audit.md A-05), and the point of the
        // requirement is that none of that changes the query.
        assert_eq!(again, q);
    }

    #[test]
    fn an_undefined_alias_is_reported_although_the_query_is_well_formed() {
        // The bug this catches: rename `o` to `obs` in FROM and miss one
        // SELECT column. The query parses, runs, and returns nothing.
        let q: AqlQuery = "SELECT o/value FROM COMPOSITION c CONTAINS OBSERVATION obs"
            .parse()
            .unwrap();
        let err = q.check().unwrap_err();
        assert!(err.reason.contains("`o`"), "{err}");

        let good: AqlQuery = "SELECT obs/value FROM COMPOSITION c CONTAINS OBSERVATION obs"
            .parse()
            .unwrap();
        assert!(good.check().is_ok());
    }

    #[test]
    fn aggregates_and_distinct_parse() {
        let q: AqlQuery = "
            SELECT DISTINCT MAX(o/data/events/data/items/value/magnitude) AS peak, COUNT(c) AS n
            FROM EHR CONTAINS COMPOSITION c CONTAINS OBSERVATION o
        "
        .parse()
        .unwrap();
        assert!(q.distinct);
        assert!(matches!(q.columns[0].expr, Operand::Function { .. }));
        if let Operand::Function { name, .. } = &q.columns[0].expr {
            assert_eq!(name, "MAX");
        }
    }

    #[test]
    fn not_contains_parses_and_keeps_its_negation() {
        let q: AqlQuery = "
            SELECT e/ehr_id/value
            FROM EHR e CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.referral.v1]
                NOT CONTAINS OBSERVATION o[openEHR-EHR-OBSERVATION.lab_test.v1]
        "
        .parse()
        .unwrap();
        let rendered = q.to_string();
        assert!(rendered.contains("NOT CONTAINS"), "{rendered}");
    }

    #[test]
    fn like_and_offset_parse() {
        let q: AqlQuery = "
            SELECT DISTINCT c/name/value AS n
            FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c
            WHERE c/context/start_time LIKE '2019-0?-*'
            ORDER BY c/context/start_time
            LIMIT 10 OFFSET 10
        "
        .parse()
        .unwrap();
        assert_eq!(q.offset, Some(10));
        assert_eq!(q.order_by[0].direction, Direction::Ascending);
        assert!(matches!(
            q.where_clause,
            Some(Expr::Compare {
                op: CompareOp::Like,
                ..
            })
        ));
    }

    #[test]
    fn unsupported_constructs_are_refused_and_say_so() {
        for (text, needle) in [
            ("SELECT * FROM COMPOSITION c", "SELECT *"),
            ("SELECT c/uid FROM COMPOSITION c[$archetype]", "parameter"),
        ] {
            let err = text.parse::<AqlQuery>().unwrap_err();
            assert!(err.reason.contains(needle), "{err}");
            // And the refusal points at the spec section that records it.
            assert!(err.reason.contains("Q12.9"), "{err}");
        }
    }

    /// `lib:A-155`: every construct `Q12.9a` lists is refused by name, at
    /// the token that starts it.
    #[test]
    fn every_unmodelled_construct_is_refused_naming_q12_9a() {
        for (text, needle, at) in [
            ("SELECT COUNT(*) FROM COMPOSITION c", "COUNT(*)", "*"),
            (
                "SELECT COUNT(DISTINCT c/uid/value) FROM COMPOSITION c",
                "DISTINCT",
                "DISTINCT",
            ),
            (
                "SELECT TERMINOLOGY('expand', 'hl7.org/fhir/4.0', 'url=x') FROM EHR e",
                "TERMINOLOGY",
                "TERMINOLOGY",
            ),
            (
                "SELECT c FROM COMPOSITION c WHERE c/x MATCHES TERMINOLOGY('a', 'b', 'c')",
                "TERMINOLOGY",
                "TERMINOLOGY",
            ),
            (
                "SELECT c FROM COMPOSITION c WHERE c/x MATCHES {terminology('a', 'b', 'c')}",
                "TERMINOLOGY",
                "terminology",
            ),
            (
                "SELECT c FROM COMPOSITION c WHERE c/x MATCHES {terminology://snomed-ct/x}",
                "URI",
                "://",
            ),
            (
                "SELECT c FROM COMPOSITION c[at0001, SNOMED::123]",
                "terminology code",
                "::",
            ),
            (
                "SELECT TOP 5 FORWARD c FROM COMPOSITION c",
                "FORWARD",
                "FORWARD",
            ),
            (
                "SELECT f FROM FOLDER f[openEHR-EHR-FOLDER.generic.v1, 'root']",
                "with a name",
                "openEHR-EHR-FOLDER",
            ),
            (
                "SELECT d FROM COMPOSITION d[$archetype]",
                "parameter",
                "$archetype",
            ),
            (
                "SELECT c[openEHR-EHR-COMPOSITION.x.v1, 'n']/uid FROM COMPOSITION c",
                "with a name",
                "openEHR-EHR-COMPOSITION",
            ),
            (
                "SELECT TOP 5 FORWARD c/uid/value FROM COMPOSITION c",
                "FORWARD",
                "FORWARD",
            ),
            (
                "SELECT TOP 5 backward c FROM COMPOSITION c",
                "BACKWARD",
                "backward",
            ),
            ("SELECT NULL FROM EHR e", "NULL", "NULL"),
            (
                "SELECT e/ehr_id/value FROM EHR e WHERE e/x = null",
                "NULL",
                "null",
            ),
            (
                "SELECT e/ehr_id/value FROM EHR e[ehr_id/value = Null]",
                "NULL",
                "Null",
            ),
        ] {
            let err = text.parse::<AqlQuery>().unwrap_err();
            assert!(err.reason.contains(needle), "{text}: {err}");
            assert!(err.reason.contains("(Q12.9a)"), "{text}: {err}");
            assert_eq!(err.offset, text.find(at).unwrap(), "{text}: {err}");
        }
    }

    /// `lib:A-160`: `ORDER BY` takes the long direction words as well as
    /// the short ones, and renders the short form.
    #[test]
    fn a_misplaced_clause_and_timewindow_are_refused_by_name() {
        // `lib:A-163`: both were "unexpected trailing input". The offset
        // still points at the word that is out of place.
        for (text, at, needle) in [
            (
                "SELECT c FROM COMPOSITION c LIMIT 5 ORDER BY c/name/value",
                36,
                "`ORDER BY` must come before",
            ),
            (
                "SELECT c FROM COMPOSITION c LIMIT 5 OFFSET 2 ORDER BY c/name/value DESC",
                45,
                "`ORDER BY` must come before",
            ),
            (
                "SELECT c FROM COMPOSITION c TIMEWINDOW PT12H/2019-10-24",
                28,
                "`TIMEWINDOW` was removed from AQL (SPECQUERY-20)",
            ),
            (
                "SELECT c FROM COMPOSITION c WHERE c/name/value = 'x' timewindow PT1H",
                53,
                "`TIMEWINDOW` was removed",
            ),
        ] {
            let err = text.parse::<AqlQuery>().expect_err(text);
            assert_eq!(err.offset, at, "{text}: {err}");
            assert!(err.reason.contains(needle), "{text}: {err}");
            assert!(err.reason.contains("(Q12.9j)"), "{text}: {err}");
        }
        // Anything else after a complete query is still trailing input,
        // including an `ORDER BY` repeated with no `LIMIT` before it.
        for text in [
            "SELECT c FROM COMPOSITION c ORDER BY c/name/value ORDER BY c/uid/value",
            "SELECT c FROM COMPOSITION c LIMIT 5 WHERE c/name/value = 'x'",
            "SELECT c FROM COMPOSITION c LIMIT 5 TIMEWINDOWS",
        ] {
            let err = text.parse::<AqlQuery>().expect_err(text);
            assert_eq!(err.reason, "unexpected trailing input", "{text}");
        }
    }

    #[test]
    fn a_select_alias_used_as_a_path_root_is_named_as_one() {
        // `lib:A-163`: `AS uid` labels a result column. Rooting a path at
        // it is still unbound (`Q12.14`), and the message now says why.
        for text in [
            "SELECT e/ehr_id/value AS uid FROM EHR e WHERE uid = 'x'",
            "SELECT e/ehr_id/value AS uid FROM EHR e WHERE uid MATCHES {'x'}",
            "SELECT e/ehr_id/value AS uid FROM EHR e ORDER BY uid",
            "SELECT e/ehr_id/value AS uid, uid/value FROM EHR e",
        ] {
            let q: AqlQuery = text.parse().unwrap_or_else(|e| panic!("{text}: {e}"));
            let err = q.check().expect_err(text);
            assert!(
                err.reason.contains("it is a SELECT column's `AS` name"),
                "{text}: {err}"
            );
            assert!(err.reason.contains("(Q12.14)"), "{text}: {err}");
        }
        // An alias no column declares keeps the plain message.
        let q: AqlQuery = "SELECT e/ehr_id/value AS uid FROM EHR e WHERE x = 'y'"
            .parse()
            .unwrap();
        assert_eq!(
            q.check().unwrap_err().reason,
            "path is rooted at `x`, which FROM does not bind"
        );
        // And a FROM alias that a column also uses as its name is bound.
        let q: AqlQuery = "SELECT e/ehr_id/value AS e FROM EHR e WHERE e/ehr_id/value = 'y'"
            .parse()
            .unwrap();
        assert!(q.check().is_ok());
    }

    #[test]
    fn order_by_reads_ascending_and_descending_in_full() {
        for (word, direction) in [
            ("DESCENDING", Direction::Descending),
            ("descending", Direction::Descending),
            ("DESC", Direction::Descending),
            ("ASCENDING", Direction::Ascending),
            ("Ascending", Direction::Ascending),
            ("ASC", Direction::Ascending),
        ] {
            let text = format!(
                "SELECT c/name/value FROM COMPOSITION c ORDER BY c/name/value {word}, c/uid/value"
            );
            let q: AqlQuery = text.parse().unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(q.order_by.len(), 2, "{text}");
            assert_eq!(q.order_by[0].direction, direction, "{text}");
            assert_eq!(q.order_by[1].direction, Direction::Ascending, "{text}");
            let short = if direction == Direction::Descending {
                " DESC"
            } else {
                ""
            };
            assert!(
                q.to_string()
                    .ends_with(&format!("ORDER BY c/name/value{short}, c/uid/value")),
                "{q}"
            );
        }
    }

    /// `Q12.9h`: a predicate on a path's root alias is read, rendered, and
    /// reported — its archetype by `archetype_ids()`, which authorisation
    /// reads (`Q12.13`), and its parameters by `parameters()`.
    #[test]
    fn a_predicate_on_a_paths_root_alias_is_part_of_the_path() {
        let text = "SELECT c[openEHR-EHR-COMPOSITION.report.v1]/content[at0002]/name/value, \
                    o[name/value = $name] \
                    FROM EHR e CONTAINS COMPOSITION c CONTAINS OBSERVATION o \
                    WHERE EXISTS c[openEHR-EHR-COMPOSITION.other.v1]/uid \
                    AND o[at0001]/data/x > $low \
                    ORDER BY c [ name/value = $order ] /uid/value LIMIT 1";
        let query: AqlQuery = text.parse().unwrap_or_else(|e| panic!("{e}"));
        let Operand::Path(first) = &query.columns[0].expr else {
            panic!("a path")
        };
        assert_eq!(first.root, "c");
        assert_eq!(
            first.predicate,
            Some(Predicate::Archetype(
                "openEHR-EHR-COMPOSITION.report.v1".into()
            ))
        );
        assert_eq!(first.path.as_deref(), Some("content[at0002]/name/value"));
        let Operand::Path(second) = &query.columns[1].expr else {
            panic!("a path")
        };
        assert!(matches!(second.predicate, Some(Predicate::Standard(_))));
        assert_eq!(second.path, None);
        assert_eq!(
            query.archetype_ids(),
            [
                "openEHR-EHR-COMPOSITION.report.v1",
                "openEHR-EHR-COMPOSITION.other.v1"
            ]
        );
        assert_eq!(query.parameters(), ["name", "low", "order"]);
        assert_eq!(query.order_by[0].path.path.as_deref(), Some("uid/value"));
        query.check().unwrap();
        let rendered = query.to_string();
        assert!(
            rendered.contains("SELECT c[openEHR-EHR-COMPOSITION.report.v1]/content[at0002]/name/value, o[name/value = $name]"),
            "{rendered}"
        );
        let again: AqlQuery = rendered.parse().unwrap();
        assert_eq!(again, query);
        assert_eq!(again.to_string(), rendered);
        // The node-id shorthand on the root is the condition it abbreviates.
        let Some(Expr::And(_, rhs)) = &query.where_clause else {
            panic!("an AND")
        };
        let Expr::Compare {
            lhs: Operand::Path(node),
            ..
        } = rhs.as_ref()
        else {
            panic!("a comparison")
        };
        assert!(
            matches!(node.predicate, Some(Predicate::Standard(_))),
            "{node}"
        );
        // An archetype nested in a predicate's own condition is reported too.
        let nested: AqlQuery = "SELECT c FROM EHR e[x[openEHR-EHR-CLUSTER.a.v1]/y = 1] \
                                CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.b.v1] \
                                WHERE c[p[openEHR-EHR-CLUSTER.c.v1]/q = $v]/uid = 'u'"
            .parse()
            .unwrap();
        assert_eq!(
            nested.archetype_ids(),
            [
                "openEHR-EHR-COMPOSITION.b.v1",
                "openEHR-EHR-CLUSTER.a.v1",
                "openEHR-EHR-CLUSTER.c.v1"
            ]
        );
        assert_eq!(nested.parameters(), ["v"]);
    }

    /// The tail after a root predicate is a path, and `/` with no step after
    /// it is refused where it stands.
    #[test]
    fn a_root_predicate_must_be_followed_by_a_step_or_nothing() {
        for (text, at) in [
            ("SELECT c[at0001]/ FROM COMPOSITION c", "/ "),
            ("SELECT c[at0001]/[at0002] FROM COMPOSITION c", "/["),
            ("SELECT c[at0001]/9 FROM COMPOSITION c", "/9"),
        ] {
            let err = text.parse::<AqlQuery>().unwrap_err();
            assert_eq!(err.reason, "expected a path step after `/`", "{text}");
            assert_eq!(err.offset, text.find(at).unwrap(), "{text}");
        }
        // A tail anywhere but after a root predicate is not a value.
        for text in [
            "SELECT c FROM COMPOSITION c[openEHR-EHR-COMPOSITION.x.v1]/uid",
            "SELECT c FROM COMPOSITION c WHERE (c/x = 1)/y = 2",
        ] {
            assert!(text.parse::<AqlQuery>().is_err(), "{text}");
        }
        // And the tail is scanned as steps: its own predicates and hyphens
        // stay in it, and it stops before a comment.
        let query: AqlQuery = "SELECT c[at0001]/a-b[at0002, 'x y']/c -- note\nFROM COMPOSITION c"
            .parse()
            .unwrap();
        let Operand::Path(path) = &query.columns[0].expr else {
            panic!("a path")
        };
        assert_eq!(path.path.as_deref(), Some("a-b[at0002, 'x y']/c"));
    }

    /// `Q12.9g`: `VERSION` is a class in `FROM`, with its own three
    /// predicates, and an archetype id is not one of them.
    #[test]
    fn the_version_class_and_its_predicates_round_trip() {
        for (text, predicate) in [
            (
                "SELECT v/commit_audit/time_committed/value FROM EHR e CONTAINS VERSION v[LATEST_VERSION] CONTAINS COMPOSITION c",
                Some(Predicate::LatestVersion),
            ),
            (
                "SELECT v/uid/value FROM VERSION v[all_versions] CONTAINS COMPOSITION c",
                Some(Predicate::AllVersions),
            ),
            (
                "SELECT c FROM EHR e CONTAINS (VERSION CONTAINS COMPOSITION c)",
                None,
            ),
        ] {
            let query: AqlQuery = text.parse().unwrap_or_else(|e| panic!("{text}: {e}"));
            let version = query
                .from
                .classes()
                .into_iter()
                .find(|c| c.rm_type.eq_ignore_ascii_case("VERSION"))
                .expect("a VERSION class");
            assert_eq!(version.predicate, predicate, "{text}");
            query.check().unwrap();
            let again: AqlQuery = query.to_string().parse().unwrap();
            assert_eq!(again, query, "{text}");
        }
        let condition: AqlQuery =
            "SELECT v FROM VERSION v[commit_audit/time_committed/value > $since]"
                .parse()
                .unwrap();
        assert!(matches!(
            condition.from.classes()[0].predicate,
            Some(Predicate::Standard(_))
        ));
        assert_eq!(condition.parameters(), ["since"]);
        assert_eq!(
            "SELECT v FROM VERSION v[LATEST_VERSION]"
                .parse::<AqlQuery>()
                .unwrap()
                .to_string(),
            "SELECT v FROM VERSION v[LATEST_VERSION]"
        );
        for (text, reason) in [
            (
                "SELECT v FROM VERSION v[openEHR-EHR-COMPOSITION.x.v1]",
                "a VERSION predicate is LATEST_VERSION, ALL_VERSIONS, or a condition, not an archetype id",
            ),
            (
                "SELECT c FROM COMPOSITION c[LATEST_VERSION]",
                "expected a comparison operator",
            ),
        ] {
            let err = text.parse::<AqlQuery>().unwrap_err();
            assert_eq!(err.reason, reason, "{text}");
        }
        assert_eq!(Predicate::AllVersions.to_string(), "[ALL_VERSIONS]");
    }

    /// `lib:A-156`'s refusals are as narrow as the constructs they name: a
    /// parameter that begins a condition is a condition, and a stray `/`
    /// after no predicate is still just an unexpected character.
    #[test]
    fn the_a156_refusals_reach_no_further_than_their_construct() {
        let query: AqlQuery = "SELECT c FROM EHR e[$id = ehr_id/value] CONTAINS COMPOSITION c"
            .parse()
            .unwrap();
        assert_eq!(query.parameters(), ["id"]);
        let err = "SELECT c FROM COMPOSITION c WHERE c/x > /5"
            .parse::<AqlQuery>()
            .unwrap_err();
        assert_eq!(err.reason, "unexpected character", "{err}");
    }

    /// An alias that happens to be called `forward` is still a column after
    /// `TOP n`: only a direction followed by another column is refused.
    #[test]
    fn a_column_named_forward_is_not_a_top_direction() {
        for text in [
            "SELECT TOP 5 forward FROM COMPOSITION forward",
            "SELECT TOP 5 forward AS f FROM COMPOSITION forward",
            "SELECT TOP 5 forward, c FROM COMPOSITION forward CONTAINS COMPOSITION c",
        ] {
            let query: AqlQuery = text.parse().unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(query.top, Some(5), "{text}");
        }
        // And `TOP` with no direction is untouched.
        let query: AqlQuery = "SELECT TOP 5 c FROM COMPOSITION c".parse().unwrap();
        assert_eq!(query.columns.len(), 1);
    }

    /// `lib:A-154`: AQL's `COMMENT` rule — two dashes, then a space, a line
    /// break, or the end — and nothing wider.
    #[test]
    fn comments_are_skipped_wherever_whitespace_may_stand() {
        let plain: AqlQuery = "SELECT c/uid/value FROM COMPOSITION c WHERE c/x > 5"
            .parse()
            .unwrap();
        for text in [
            "-- a heading\nSELECT c/uid/value FROM COMPOSITION c WHERE c/x > 5",
            "--\nSELECT c/uid/value FROM COMPOSITION c WHERE c/x > 5",
            "--\r\nSELECT c/uid/value FROM COMPOSITION c WHERE c/x > 5",
            "SELECT c/uid/value -- the uid\r\nFROM COMPOSITION c WHERE c/x > 5",
            "SELECT c/uid/value --\r\nFROM COMPOSITION c WHERE c/x > 5",
            "SELECT c/uid/value --\nFROM COMPOSITION c WHERE c/x > 5",
            "SELECT c/uid/value-- no space before\nFROM COMPOSITION c WHERE c/x > 5",
            "SELECT c/uid/value FROM COMPOSITION c WHERE c/x > 5 -- to the end",
            "SELECT c/uid/value FROM COMPOSITION c WHERE c/x > 5--",
            "SELECT c/uid/value FROM COMPOSITION c WHERE c/x > 5 --\n-- two\n",
        ] {
            let query: AqlQuery = text.parse().unwrap_or_else(|e| panic!("{text:?}: {e}"));
            assert_eq!(query, plain, "{text:?}");
        }
        // Inside a string, a predicate, or an archetype id, `--` is text.
        let query: AqlQuery = "SELECT c FROM COMPOSITION c WHERE c/name/value = 'a -- b'"
            .parse()
            .unwrap();
        assert!(query.to_string().contains("'a -- b'"), "{query}");
        let query: AqlQuery =
            "SELECT c/content[openEHR-EHR-OBSERVATION.a--b.v1] FROM COMPOSITION c"
                .parse()
                .unwrap();
        assert!(query.to_string().contains("a--b"), "{query}");
        // A word never ends in `--`, so no rendering can write one that a
        // reparse reads as a comment (the `fuzz / openehr` input, below).
        for text in [
            "SELECT c FROM EHRSSELE--\r Cc-ELE--c",
            "SELECT c FROM EHR e--\tCONTAINS COMPOSITION c",
            "SELECT c FROM EHR e---x CONTAINS COMPOSITION c",
        ] {
            assert!(text.parse::<AqlQuery>().is_err(), "{text:?}");
        }
        let query: AqlQuery = "SELECT c FROM COMPOSITION c[openEHR-EHR-COMPOSITION.a--b_c.v1]"
            .parse()
            .unwrap();
        assert_eq!(query.to_string().parse::<AqlQuery>().unwrap(), query);
        // Not a comment: two dashes then anything else, and one lone `\r`.
        for text in [
            "SELECT c FROM COMPOSITION c WHERE c/x > --5",
            "SELECT c FROM COMPOSITION c WHERE c/x > 5 --\rx",
            "SELECT c FROM COMPOSITION c WHERE c/x > 5 --\r",
            "SELECT c FROM COMPOSITION c WHERE c/x > 5 --\tx",
        ] {
            assert!(text.parse::<AqlQuery>().is_err(), "{text:?}");
        }
    }

    #[test]
    fn malformed_queries_report_an_offset() {
        for text in [
            "SELECT",
            "SELECT c/uid",
            "SELECT c/uid FROM",
            "SELECT c/uid FROM COMPOSITION c WHERE",
            "SELECT c/uid FROM COMPOSITION c LIMIT",
            "SELECT c/uid FROM COMPOSITION c EXTRA",
            "SELECT 'unterminated FROM COMPOSITION c",
        ] {
            assert!(text.parse::<AqlQuery>().is_err(), "accepted {text:?}");
        }
    }

    #[test]
    fn parameters_are_collected_from_every_clause_and_deduplicated() {
        let q: AqlQuery = "
            SELECT c/uid/value
            FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c
            WHERE c/context/start_time > $since AND c/name/value = $name
        "
        .parse()
        .unwrap();
        assert_eq!(q.parameters(), vec!["ehrUid", "since", "name"]);
    }

    #[test]
    fn keywords_are_case_insensitive() {
        let lower: AqlQuery = "select c/uid from COMPOSITION c limit 1".parse().unwrap();
        let upper: AqlQuery = "SELECT c/uid FROM COMPOSITION c LIMIT 1".parse().unwrap();
        assert_eq!(lower, upper);
    }

    /// A string literal's escape handling.
    ///
    /// The lexer's backslash branch — three lines of index arithmetic — could
    /// have every one of its `+`s and `<`s changed with the suite green
    /// (`lib:A-09`). It decides where a quoted literal *ends*, which in a query
    /// language is the boundary that separates a value from syntax. `db:P6.8`
    /// forbids interpolating a value into SQL precisely so that boundary is
    /// never load-bearing downstream, but the parser still has to get it right
    /// to report what the caller actually wrote.
    #[test]
    fn a_string_literal_carries_its_escapes() {
        let value = |text: &str| -> String {
            let q: AqlQuery =
                format!("SELECT c/uid FROM COMPOSITION c WHERE c/name/value = {text}")
                    .parse()
                    .unwrap_or_else(|e| panic!("{text}: {e}"));
            match q.where_clause {
                Some(Expr::Compare {
                    rhs: Operand::Literal(Literal::String(v)),
                    ..
                }) => v,
                other => panic!("{text} did not parse to a string literal: {other:?}"),
            }
        };

        // An escaped quote does not end the literal, and the backslash is not
        // kept. `i += 2` — a `-=` here loops forever, a `*=` skips the quote.
        assert_eq!(value(r"'O\'Brien'"), "O'Brien");
        // An escaped backslash is one backslash, and does not then escape the
        // closing quote.
        assert_eq!(value(r"'a\\b'"), r"a\b");
        // A quote of the other kind needs no escape.
        assert_eq!(value(r#""it's here""#), "it's here");
        assert_eq!(value(r#"'say \"hi\"'"#), r#"say "hi""#);
        // Empty, and a lone backslash at the very end of the input: the
        // `i + 1 < bytes.len()` guard is what keeps this from indexing past
        // the end, and nothing exercised it.
        assert_eq!(value("''"), "");
        assert!(
            "SELECT c/uid FROM COMPOSITION c WHERE c/name/value = 'x\\"
                .parse::<AqlQuery>()
                .is_err(),
            "a literal ending in a dangling backslash is unterminated"
        );
    }

    /// `lib:A-158`: node ids combined by `AND` and `OR` inside a predicate,
    /// as `nodePredicate` allows, each read as the condition it abbreviates.
    #[test]
    fn node_ids_combine_inside_a_predicate() {
        for (text, long) in [
            (
                "SELECT c[at001 or at002] FROM COMPOSITION c",
                "SELECT c[archetype_node_id = 'at001' OR archetype_node_id = 'at002'] FROM COMPOSITION c",
            ),
            (
                "SELECT c[at001, 'Name' OR at002, $same] FROM COMPOSITION c",
                "SELECT c[archetype_node_id = 'at001' AND name/value = 'Name' OR archetype_node_id = 'at002' AND name/value = $same] FROM COMPOSITION c",
            ),
            (
                "SELECT c[at001 and archetype_node_id = name/value] FROM COMPOSITION c",
                "SELECT c[archetype_node_id = 'at001' AND archetype_node_id = name/value] FROM COMPOSITION c",
            ),
            (
                "SELECT c FROM COMPOSITION c[(at001 or id2) and data = 1]",
                "SELECT c FROM COMPOSITION c[(archetype_node_id = 'at001' OR archetype_node_id = 'id2') AND data = 1]",
            ),
            (
                "SELECT c[at001 or at002 or data=1] FROM COMPOSITION c",
                "SELECT c[archetype_node_id = 'at001' OR archetype_node_id = 'at002' OR data = 1] FROM COMPOSITION c",
            ),
        ] {
            let query: AqlQuery = text.parse().unwrap_or_else(|e| panic!("{text}: {e}"));
            let expected: AqlQuery = long.parse().unwrap();
            assert_eq!(query, expected, "{text}");
            assert_eq!(query.to_string(), long);
        }
        // In `WHERE` a node id is a path, as it always was; so is one that a
        // comparison follows inside a predicate.
        let query: AqlQuery = "SELECT c FROM COMPOSITION c WHERE at0001 = 1 AND c/x = 2"
            .parse()
            .unwrap();
        assert!(query.to_string().contains("WHERE at0001 = 1"), "{query}");
        assert!(
            "SELECT c FROM COMPOSITION c WHERE at0001 AND c/x = 2"
                .parse::<AqlQuery>()
                .is_err()
        );
        let query: AqlQuery = "SELECT c FROM COMPOSITION c[at0001 = 'x']".parse().unwrap();
        assert_eq!(
            query.to_string(),
            "SELECT c FROM COMPOSITION c[at0001 = 'x']"
        );
        // A WHERE inside a predicate's own operand path is still a predicate.
        let query: AqlQuery = "SELECT c FROM COMPOSITION c WHERE c[at1 or at2]/x = 1"
            .parse()
            .unwrap();
        assert!(
            query.to_string().contains("archetype_node_id = 'at2'"),
            "{query}"
        );
    }

    /// `lib:A-157`: every escape the grammar defines means what it says, and
    /// a backslash before anything else is refused where it stands.
    #[test]
    fn a_string_escape_means_what_the_grammar_says() {
        let value = |text: &str| -> Result<String, AqlError> {
            let q: AqlQuery =
                format!("SELECT c/uid FROM COMPOSITION c WHERE c/name/value = {text}").parse()?;
            match q.where_clause {
                Some(Expr::Compare {
                    rhs: Operand::Literal(Literal::String(v)),
                    ..
                }) => Ok(v),
                other => panic!("{text} did not parse to a string literal: {other:?}"),
            }
        };
        for (text, expected) in [
            (r"'a\nb'", "a\nb"),
            (r"'\t\r\a\b\f\v'", "\t\r\x07\x08\x0c\x0b"),
            (r#"'\?\"\'\\'"#, "?\"'\\"),
            (r"'\u20AC 1'", "\u{20ac} 1"),
            (r"'\u00e9x'", "\u{e9}x"),
            (r"'\101'", "A"),
            (r"'\0'", "\0"),
            (r"'\7'", "\x07"),
            (r"'\12x'", "\nx"),
            (r"'\477'", "'7"),
            (r"'\3777'", "\u{ff}7"),
            (r"'\08'", "\08"),
        ] {
            assert_eq!(
                value(text).unwrap_or_else(|e| panic!("{text}: {e}")),
                expected,
                "{text}"
            );
        }
        for (text, reason) in [
            (r"'a\x41'", "`\\x` is not an AQL escape"),
            (r"'a\8'", "`\\8` is not an AQL escape"),
            (
                r"'a\u12'",
                "a hex escape must have four hex digits after its `u`",
            ),
            (
                r"'a\u12G4'",
                "a hex escape must have four hex digits after its `u`",
            ),
            (
                r"'a\uD800'",
                "a hex escape names a surrogate, which is not a character",
            ),
        ] {
            let err = value(text).unwrap_err();
            assert_eq!(err.reason, reason, "{text}");
            // At the backslash: the query's prefix, the quote, and `a`.
            assert_eq!(err.offset, 55, "{text}");
        }
        // What an escape produced renders as itself and reads back the same.
        let q: AqlQuery = r"SELECT c FROM COMPOSITION c WHERE c/x = 'a\n\t\'\\\u20AC'"
            .parse()
            .unwrap();
        let again: AqlQuery = q.to_string().parse().unwrap();
        assert_eq!(again, q);
    }

    /// A parameter name that runs to the end of the input.
    ///
    /// `while i < bytes.len() && …` scans the name; widening that bound to
    /// `<=` indexes one past the end. Every existing query had something after
    /// its last parameter, so the boundary was never reached.
    #[test]
    fn a_parameter_may_be_the_last_thing_in_a_query() {
        let q: AqlQuery = "SELECT c/uid FROM COMPOSITION c WHERE c/uid/value = $uid"
            .parse()
            .unwrap();
        assert_eq!(q.parameters(), vec!["uid"]);
        // `$` with nothing after it names nothing, and must be refused rather
        // than yielding an empty parameter name.
        assert!(
            "SELECT c/uid FROM COMPOSITION c WHERE c/uid/value = $"
                .parse::<AqlQuery>()
                .is_err()
        );
    }

    /// `LIMIT` and `OFFSET` accept non-negative counts (`Q12.9d`).
    #[test]
    fn a_negative_limit_or_offset_is_refused_rather_than_clamped() {
        for text in [
            "SELECT c/uid FROM COMPOSITION c LIMIT -5",
            "SELECT c/uid FROM COMPOSITION c LIMIT 5 OFFSET -1",
        ] {
            // Refused, not clamped to 0. A `LIMIT 0` that the caller wrote as
            // `-5` returns an empty result set that looks like an answer,
            // which is the failure `db:P6.15` names.
            assert!(text.parse::<AqlQuery>().is_err(), "accepted {text}");
        }
        let q: AqlQuery = "SELECT c/uid FROM COMPOSITION c LIMIT 5 OFFSET 10"
            .parse()
            .unwrap();
        assert_eq!((q.limit, q.offset), (Some(5), Some(10)));
    }

    /// A numeric literal in a condition may be negative, and a sign is a sign
    /// only where a value is expected.
    ///
    /// This test used to assert the opposite: that `WHERE c/v > -1` was
    /// **refused**, pinning `lib:A-27` so the limitation was a decision rather
    /// than a surprise. `Q12.9b` lifted it on 2026-08-21, and the shape of the
    /// test is the shape of the risk — a sign that the *lexer* understood
    /// would have to decide what to do with the `-` in
    /// `openEHR-EHR-COMPOSITION.encounter.v1`. The parser decides instead, at
    /// operand position, so an archetype id is never even a candidate: it
    /// begins with a letter and is scanned as a word that absorbs its own
    /// hyphens.
    ///
    /// Each case below is one way that could have gone wrong.
    #[test]
    fn a_sign_is_a_number_where_a_value_belongs_and_nowhere_else() {
        // The condition `A-27` existed for.
        let q: AqlQuery = "SELECT c/uid FROM COMPOSITION c WHERE c/v > -2.5"
            .parse()
            .expect("a negative literal is a value");
        assert_eq!(
            q.to_string(),
            "SELECT c/uid FROM COMPOSITION c WHERE c/v > -2.5"
        );

        // Integers too, and inside a value set, which parses its members as
        // operands like everything else.
        let q: AqlQuery = "SELECT c/uid FROM COMPOSITION c WHERE c/v MATCHES {-1, 0, 1}"
            .parse()
            .expect("a value set may hold negative values");
        assert_eq!(
            q.to_string(),
            "SELECT c/uid FROM COMPOSITION c WHERE c/v MATCHES {-1, 0, 1}"
        );

        // The hyphens that made this a decision rather than a patch. Both the
        // bracketed predicate and the quoted string must be untouched.
        for text in [
            "SELECT c/uid FROM COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]",
            "SELECT c/uid FROM COMPOSITION c WHERE c/archetype_node_id = 'openEHR-EHR-COMPOSITION.encounter.v1'",
        ] {
            let q: AqlQuery = text.parse().expect(text);
            assert_eq!(q.to_string(), text, "an archetype id was re-lexed");
        }

        // A sign with no number is an error, not a guess.
        let text =
            "SELECT c/uid FROM COMPOSITION c WHERE c/v > -openEHR-EHR-COMPOSITION.encounter.v1";
        let err = text.parse::<AqlQuery>().expect_err(text);
        assert!(err.reason.contains("number"), "{}", err.reason);
    }

    #[test]
    fn integer_operands_round_trip_across_the_signed_range() {
        for value in [i64::MIN, i64::MIN + 1, 0, i64::MAX] {
            let text = format!("SELECT {value} FROM EHR e");
            let query: AqlQuery = text.parse().expect(&text);
            assert_eq!(
                query.columns[0].expr,
                Operand::Literal(Literal::Integer(value))
            );
            assert_eq!(query.to_string(), text);
            assert_eq!(query.to_string().parse::<AqlQuery>().unwrap(), query);
        }

        for value in [
            "-9223372036854775809",
            "9223372036854775808",
            "18446744073709551616",
        ] {
            let text = format!("SELECT {value} FROM EHR e");
            let error = text.parse::<AqlQuery>().expect_err(&text);
            assert_eq!(
                error.offset,
                text.find(|c: char| c.is_ascii_digit()).unwrap()
            );
            assert!(error.reason.contains("i64"), "{error}");
        }
    }

    #[test]
    fn a_path_predicate_preserves_brackets_inside_quoted_names() {
        for path in [
            "e/items[name/value='résultat] A']/value",
            r#"e/items["phase [A"]/value"#,
            r#"e/items[name/value="patient's ] reading"]/value"#,
            r"e/items['folder\']/value",
            "e/items[nested[at0001]]/value",
        ] {
            let text = format!("SELECT {path} FROM EHR e WHERE {path} = 1");
            let query: AqlQuery = text.parse().expect(&text);
            assert_eq!(query.columns[0].expr.to_string(), path);
            assert_eq!(query.to_string(), text);
            assert_eq!(query.to_string().parse::<AqlQuery>().unwrap(), query);
        }
    }

    #[test]
    fn an_unclosed_path_predicate_reports_its_opening_bracket() {
        let prefix = "SELECT 'résultat' FROM EHR e ORDER BY e/items[at0001]/items";
        for suffix in ["[", "[at0002", "['unclosed]", "['closed string']["] {
            let text = format!("{prefix}{suffix}");
            let error = text.parse::<AqlQuery>().expect_err(&text);
            assert_eq!(error.offset, text.rfind('[').unwrap());
            assert!(error.reason.contains("unclosed"), "{error}");
        }
    }

    #[test]
    fn overflowing_decimal_literals_report_the_first_digit() {
        let magnitude = format!("{}.0", "9".repeat(309));
        for sign in ["", "-"] {
            let prefix = format!("SELECT e FROM EHR e WHERE e/value > {sign}");
            let query = format!("{prefix}{magnitude}");
            let error = query
                .parse::<AqlQuery>()
                .expect_err("the literal overflows f64");
            assert_eq!(error.offset, prefix.len());
            assert!(error.reason.contains("finite"), "{error}");
        }
    }

    #[test]
    fn finite_decimal_extremes_round_trip_as_numbers() {
        for value in [f64::MAX, f64::MIN, f64::from_bits(1), -0.0] {
            let literal = Literal::Number(value);
            let text = format!("SELECT {literal} FROM EHR e");
            let query: AqlQuery = text.parse().expect(&text);
            assert_eq!(query.columns[0].expr, Operand::Literal(literal));
            assert_eq!(query.to_string(), text);
        }
    }

    #[test]
    fn count_clauses_keep_their_integer_upper_bound() {
        for template in [
            "SELECT TOP # e FROM EHR e",
            "SELECT e FROM EHR e LIMIT #",
            "SELECT e FROM EHR e LIMIT 1 OFFSET #",
        ] {
            let text = template.replace('#', &i64::MAX.to_string());
            assert_eq!(text.parse::<AqlQuery>().unwrap().to_string(), text);
            let text = template.replace('#', "9223372036854775808");
            let error = text.parse::<AqlQuery>().expect_err(&text);
            assert_eq!(error.offset, template.find('#').unwrap());
            assert!(error.reason.contains("i64"), "{error}");
        }
    }

    /// An error reports where the query went wrong, not where it started.
    ///
    /// `Parser::offset` could return a constant `0` or `1` for every error in
    /// the file and nothing failed. The offset is the whole value of the error
    /// type — a caller shows it to whoever wrote the query.
    #[test]
    fn a_parse_error_points_at_the_token_that_failed() {
        let text = "SELECT c/uid FROM COMPOSITION c WHERE";
        let err = text.parse::<AqlQuery>().expect_err(text);
        assert_eq!(
            err.offset,
            text.len(),
            "running off the end reports the end, not 0"
        );

        // A bad token in the middle reports the middle. `LIMIT` wants an
        // integer and gets a string.
        let text = "SELECT c/uid FROM COMPOSITION c LIMIT 'five'";
        let err = text.parse::<AqlQuery>().expect_err(text);
        assert_eq!(err.offset, text.find('\'').unwrap());
    }

    /// A float literal is a distinct token from an integer.
    ///
    /// Deleting the `Token::Number` arm of `operand` left every test green:
    /// nothing compared a path against a non-integer, although a magnitude is
    /// the commonest thing an AQL condition compares.
    #[test]
    fn a_comparison_may_use_a_float_a_boolean_or_a_negative_number() {
        let q: AqlQuery = "
            SELECT o/value/magnitude
            FROM COMPOSITION c CONTAINS OBSERVATION o
            WHERE o/value/magnitude > 37.5
                AND o/value/units = 'Cel'
                AND o/deleted = false
        "
        .parse()
        .unwrap();
        let rendered = q.to_string();
        for wanted in ["37.5", "'Cel'", "false"] {
            assert!(rendered.contains(wanted), "{wanted} lost from {rendered}");
        }
        assert_eq!(rendered.parse::<AqlQuery>().unwrap(), q);
    }

    /// `NOT`, `MATCHES` and the comparison operators the parser recognises.
    ///
    /// Four comparison arms — `!=`, `<`, `<=`, and the `MATCHES` set loop —
    /// could each be deleted without a test noticing. A dropped `!=` is not a
    /// parse failure a caller sees; it is a *different query*.
    #[test]
    fn every_comparison_operator_and_matches_set_survives_a_round_trip() {
        let q: AqlQuery = "
            SELECT c/uid/value
            FROM COMPOSITION c
            WHERE c/a != 1 AND c/b < 2 AND c/c <= 3 AND c/d > 4 AND c/e >= 5
                AND c/f LIKE 'x%'
                AND NOT c/g = 6
                AND c/category MATCHES {'433', '431', '451'}
        "
        .parse()
        .unwrap();
        let rendered = q.to_string();
        for wanted in [
            "c/a != 1",
            "c/b < 2",
            "c/c <= 3",
            "c/d > 4",
            "c/e >= 5",
            "c/f LIKE 'x%'",
            "NOT ",
            "'433', '431', '451'",
        ] {
            assert!(rendered.contains(wanted), "{wanted} lost from {rendered}");
        }
        // The set kept all three members and their order — the separator's
        // `i > 0` and the comma loop's `!` are both on this line.
        assert_eq!(rendered.parse::<AqlQuery>().unwrap(), q);
    }

    #[test]
    fn check_validates_aliases_in_function_arguments_and_set_members() {
        for text in [
            "SELECT MAX(ABS(stale/value)) FROM COMPOSITION c",
            "SELECT c FROM COMPOSITION c WHERE ABS(stale/value) > 0",
            "SELECT c FROM COMPOSITION c WHERE 0 < ABS(stale/value)",
            "SELECT c FROM COMPOSITION c WHERE ABS(stale/value) MATCHES {0}",
            "SELECT c FROM COMPOSITION c WHERE c/value MATCHES {$target, 0, stale/value}",
            "SELECT c FROM COMPOSITION c WHERE c/value MATCHES {F(c/value, G(stale/value))}",
        ] {
            let query: AqlQuery = text.parse().expect(text);
            let error = query.check().expect_err(text);
            assert!(error.reason.contains("`stale`"), "{error}");
            let bound: AqlQuery = text.replace("stale", "c").parse().unwrap();
            bound.check().expect(text);
        }
    }

    /// Check alias bindings in each kind of `WHERE` condition.
    #[test]
    fn an_unbound_alias_is_named_truncated() {
        let alias = "q".repeat(500);
        let query: AqlQuery = format!("SELECT {alias}/uid FROM COMPOSITION c")
            .parse()
            .expect("parses");
        let reason = query.check().expect_err("unbound").reason;
        let kept = "q".repeat(crate::ParseError::MAX_ECHO);
        assert!(reason.contains(&format!("`{kept}…`")), "{reason}");
    }

    #[test]
    fn check_sees_an_unbound_alias_inside_every_shape_of_condition() {
        for condition in [
            "o/value = 1",
            // The unbound alias on the right of a comparison is as unbound.
            "1 = o/value",
            "c/uid = o/value",
            "NOT o/value = 1",
            "c/uid = 1 AND o/value = 1",
            "c/uid = 1 OR o/value = 1",
            "o/value MATCHES {1, 2}",
            "EXISTS o/value",
        ] {
            let text = format!("SELECT c/uid FROM COMPOSITION c WHERE {condition}");
            let q: AqlQuery = text.parse().unwrap_or_else(|e| panic!("{condition}: {e}"));
            let err = q
                .check()
                .expect_err(&format!("`{condition}` is rooted at unbound `o`"));
            assert!(err.reason.contains('o'), "{}", err.reason);
        }
    }

    /// A function call's arguments, and an `ORDER BY` with more than one term.
    ///
    /// Both are rendered by a loop whose `i > 0` separator was untested — one
    /// argument and one sort key never exercise it, and every query in this
    /// module had exactly one of each.
    #[test]
    fn a_rendering_separates_more_than_one_of_everything() {
        let q: AqlQuery = "
            SELECT max(o/value/magnitude, o/value/precision) AS peak
            FROM COMPOSITION c CONTAINS OBSERVATION o
            ORDER BY c/context/start_time DESC, c/uid/value ASC
        "
        .parse()
        .unwrap();
        let rendered = q.to_string();
        assert!(
            rendered.contains("MAX(o/value/magnitude, o/value/precision)"),
            "arguments run together: {rendered}"
        );
        assert!(
            rendered.contains("c/context/start_time DESC, c/uid/value"),
            "sort keys run together: {rendered}"
        );
        assert_eq!(rendered.parse::<AqlQuery>().unwrap(), q);
    }

    /// An archetype shorthand is told apart from a condition by two facts.
    ///
    /// `w.contains('-') && w.contains('.')` and `looks_archetype &&
    /// next_is_close`: widening either to `||` makes the parser read an
    /// ordinary predicate as an archetype id, or the reverse. Both mattered and
    /// neither was tested.
    #[test]
    fn a_predicate_is_an_archetype_only_when_it_looks_like_one_and_stands_alone() {
        // The shorthand.
        let q: AqlQuery = "SELECT c/uid FROM COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]"
            .parse()
            .unwrap();
        assert_eq!(
            q.archetype_ids(),
            vec!["openEHR-EHR-COMPOSITION.encounter.v1"]
        );

        // A path with a dot but no dash, followed by `=`: a condition, not an
        // archetype. It must not be swallowed as an id.
        let q: AqlQuery = "SELECT c/uid FROM COMPOSITION c[name.value = 'x']"
            .parse()
            .unwrap();
        assert!(
            q.archetype_ids().is_empty(),
            "a condition was read as an archetype id"
        );

        // Something that looks like an archetype id but is compared rather
        // than standing alone is also a condition.
        let q: AqlQuery =
            "SELECT c/uid FROM COMPOSITION c[archetype_node_id = 'openEHR-EHR-COMPOSITION.encounter.v1']"
                .parse()
                .unwrap();
        assert!(q.archetype_ids().is_empty());
    }

    /// A bare alias, with no `/` after it, is a path.
    ///
    /// `ORDER BY c` and `EXISTS c` name the whole object rather than an
    /// attribute of it. The lexer emits a `Word` rather than a `Path` for
    /// those, and deleting that arm of `identified_path` — turning them into
    /// "expected a path" — broke no test.
    #[test]
    fn a_bare_alias_is_a_path_to_the_whole_object() {
        let q: AqlQuery = "SELECT c/uid FROM COMPOSITION c ORDER BY c"
            .parse()
            .unwrap();
        assert_eq!(q.order_by[0].path.root, "c");
        assert!(q.order_by[0].path.path.is_none());
        q.check().expect("`c` is bound by FROM");

        // And it is still checked: a bare alias `FROM` does not bind is the
        // same defect `Q12.14` names, reached by a different route.
        let q: AqlQuery = "SELECT c/uid FROM COMPOSITION c WHERE EXISTS o"
            .parse()
            .unwrap();
        assert!(q.check().is_err(), "`o` is not bound by FROM");
    }

    /// Which bracketed predicates are archetype ids and which are conditions.
    ///
    /// `w.contains('-') && w.contains('.')` and `looks_archetype &&
    /// next_is_close` were each free to become `||`. Widening the first makes
    /// `c[at0001.1]` an archetype id; widening the second makes *any* lone word
    /// one. Both mistakes are silent — `archetype_ids()` is what an
    /// authorisation check reads before a query runs (`Q12.13`), so a word
    /// promoted to an archetype id there is a permission decision made about
    /// something that does not exist.
    #[test]
    fn only_a_dashed_and_dotted_word_standing_alone_is_an_archetype_id() {
        let ids = |text: &str| -> Vec<String> {
            text.parse::<AqlQuery>()
                .unwrap_or_else(|e| panic!("{text}: {e}"))
                .archetype_ids()
                .into_iter()
                .map(str::to_owned)
                .collect()
        };

        assert_eq!(
            ids("SELECT c/uid FROM COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1]"),
            vec!["openEHR-EHR-COMPOSITION.encounter.v1"]
        );
        // Everything else in brackets must be a *condition*. A bare word that
        // is not a node id is refused, whether it has a dot, a dash, or
        // neither; a node id is read as the condition it abbreviates
        // (`Q12.9c`, `lib:A-30`) — never as an archetype id.
        //
        // These cases are evidence because widening either `&&` to `||`
        // accepts them *as archetype ids*, and `archetype_ids()` is what an
        // authorisation check reads before a query runs (`Q12.13`). A word
        // promoted to an archetype id there is a permission decision made
        // about something that does not exist.
        for text in [
            "SELECT c/uid FROM COMPOSITION c[some.word]", // a dot, no dash
            "SELECT c/uid FROM COMPOSITION c[some-word]", // a dash, no dot
            "SELECT c/uid FROM COMPOSITION c[someword]",  // neither
        ] {
            assert!(
                text.parse::<AqlQuery>().is_err(),
                "{text} was accepted, and its predicate read as an archetype id"
            );
        }
        for text in [
            "SELECT c/uid FROM COMPOSITION c[at0001.1]", // a dot, no dash
            "SELECT c/uid FROM COMPOSITION c[at0001]",   // neither
        ] {
            assert!(
                ids(text).is_empty(),
                "{text}: a node id became an archetype id"
            );
        }

        // Looks like an archetype id but does not stand alone.
        assert!(ids(
            "SELECT c/uid FROM COMPOSITION c[archetype_node_id = 'openEHR-EHR-COMPOSITION.encounter.v1']"
        )
        .is_empty());
    }

    /// The node-id shorthand of `Q12.9c` (`lib:A-30`): `[at0001]` and
    /// `[at0001, 'name']` parse to exactly the tree their long forms do, and
    /// render as the long form.
    #[test]
    fn a_node_id_predicate_is_the_condition_it_abbreviates() {
        let tree = |text: &str| {
            text.parse::<AqlQuery>()
                .unwrap_or_else(|e| panic!("{text}: {e}"))
        };
        for (short, long) in [
            (
                "SELECT o FROM EHR e CONTAINS OBSERVATION o[at0001]",
                "SELECT o FROM EHR e CONTAINS OBSERVATION o[archetype_node_id = 'at0001']",
            ),
            (
                "SELECT o FROM EHR e CONTAINS ELEMENT o[id5.1.2]",
                "SELECT o FROM EHR e CONTAINS ELEMENT o[archetype_node_id = 'id5.1.2']",
            ),
            (
                "SELECT o FROM EHR e CONTAINS ELEMENT o[at0004, 'Systolic']",
                "SELECT o FROM EHR e CONTAINS ELEMENT o[archetype_node_id = 'at0004' AND name/value = 'Systolic']",
            ),
            (
                "SELECT o FROM EHR e CONTAINS ELEMENT o[at0004, $name]",
                "SELECT o FROM EHR e CONTAINS ELEMENT o[archetype_node_id = 'at0004' AND name/value = $name]",
            ),
        ] {
            let parsed = tree(short);
            assert_eq!(parsed, tree(long), "{short}");
            assert_eq!(parsed.to_string(), tree(long).to_string(), "{short}");
            assert_eq!(
                tree(&parsed.to_string()),
                parsed,
                "{short} did not round-trip"
            );
            assert!(parsed.archetype_ids().is_empty(), "{short}");
        }
        assert_eq!(
            tree("SELECT o FROM EHR e CONTAINS ELEMENT o[at0004, $name]").parameters(),
            vec!["name"]
        );

        // Not node ids, or not a node id alone: each is refused.
        for text in [
            "SELECT o FROM EHR e CONTAINS ELEMENT o[AT0001]",
            "SELECT o FROM EHR e CONTAINS ELEMENT o[at]",
            "SELECT o FROM EHR e CONTAINS ELEMENT o[at0001.]",
            "SELECT o FROM EHR e CONTAINS ELEMENT o[at.1]",
            "SELECT o FROM EHR e CONTAINS ELEMENT o[ac0001]",
            "SELECT o FROM EHR e CONTAINS ELEMENT o[at0001,]",
            "SELECT o FROM EHR e CONTAINS ELEMENT o[at0001, 5]",
            "SELECT o FROM EHR e CONTAINS ELEMENT o[at0001, 'a', 'b']",
            "SELECT o FROM EHR e CONTAINS ELEMENT o[at0001 'a']",
            "SELECT o FROM EHR e CONTAINS ELEMENT o[atx1]",
        ] {
            assert!(text.parse::<AqlQuery>().is_err(), "{text} was accepted");
        }

        // A code followed by anything but `]` or `,` starts a condition, as
        // it did before the shorthand existed.
        assert_eq!(
            tree("SELECT o FROM EHR e CONTAINS ELEMENT o[at0001 = 'x']").to_string(),
            "SELECT o FROM EHR e CONTAINS ELEMENT o[at0001 = 'x']"
        );
    }

    /// A count that is negative, and a number that is not one, are refused by
    /// name. Negative numbers are legal in a value set (`Q12.9b`), so the lexer
    /// does reach `LIMIT -1`; the parser, not the lexer, has to say no.
    #[test]
    fn a_negative_count_and_a_malformed_number_are_refused_by_name() {
        for (text, expected) in [
            (
                "SELECT c/uid FROM COMPOSITION c LIMIT -1",
                "must not be negative",
            ),
            (
                "SELECT c/uid FROM COMPOSITION c LIMIT 1 OFFSET -1",
                "must not be negative",
            ),
            (
                "SELECT c/uid FROM COMPOSITION c WHERE c/a > 1.2.3",
                "malformed number",
            ),
        ] {
            let err = text.parse::<AqlQuery>().expect_err(text).to_string();
            assert!(err.contains(expected), "{text}: {err}");
        }
    }

    /// `A-88`: rendering adds parentheses, so a budget shared between them and
    /// the tree refused the rendering of an accepted query (fuzz target
    /// `aql`, 2026-12-03). Each shape is grown to the largest size accepted.
    #[test]
    fn a_query_at_the_depth_limit_still_reparses_from_its_rendering() {
        let shapes: [fn(usize) -> String; 6] = [
            |n| format!("SELECT c FROM E e{}", " OR E e".repeat(n)),
            |n| format!("SELECT c FROM E e{}", " CONTAINS C c".repeat(n)),
            |n| format!("SELECT c FROM {}E e{}", "(".repeat(n), " OR E e)".repeat(n)),
            |n| format!("SELECT c FROM E e WHERE c/a = 1{}", " OR c/a = 1".repeat(n)),
            |n| format!("SELECT c FROM E e WHERE {}c/a = 1", "NOT ".repeat(n)),
            // Chains stacked through parentheses: the shape a counter that
            // resets per chain does not see the height of.
            |n| {
                format!(
                    "SELECT c FROM E e WHERE {}c/a = 1{}",
                    "(".repeat(n),
                    " AND c/a = 1 OR c/a = 1)".repeat(n)
                )
            },
        ];
        for shape in shapes {
            let largest = (1..=MAX_DEPTH + 2)
                .take_while(|n| shape(*n).parse::<AqlQuery>().is_ok())
                .last()
                .expect("a small query parses");
            assert!(largest <= MAX_DEPTH, "unbounded: {}", shape(2));
            let query: AqlQuery = shape(largest).parse().expect("accepted");
            let rendered = query.to_string();
            let again: AqlQuery = rendered
                .parse()
                .unwrap_or_else(|e| panic!("{e}: {}", shape(2)));
            assert_eq!(again, query);
        }
    }

    /// Exercise the combined budgets on the stack sizes in `Q12.15c` (`A-88`).
    #[test]
    fn the_deepest_accepted_query_fits_on_a_small_stack() {
        let open = "(".repeat(MAX_DEPTH);
        let close = ")".repeat(MAX_DEPTH);
        let chain = " CONTAINS C c".repeat(MAX_DEPTH - 2);
        let queries = [
            format!("SELECT c FROM {open}E e{chain} CONTAINS C c[{open}c/a = 1{close}]{close}"),
            // Each predicate has an independent parenthesis budget. The
            // predicates themselves share the depth limit with function calls.
            format!(
                "SELECT c FROM {open}C c[{}c/a = 1{}]{close}",
                format!("{open}c[").repeat(MAX_DEPTH),
                format!("]/a = 1{close}").repeat(MAX_DEPTH),
            ),
            format!(
                "SELECT c FROM C c WHERE {open}{}c/a = 1{close}",
                "NOT ".repeat(MAX_DEPTH - 1)
            ),
            format!("SELECT {}c/a{close} FROM C c", "F(".repeat(MAX_DEPTH)),
        ];
        std::thread::Builder::new()
            .stack_size(if cfg!(debug_assertions) { 2 } else { 1 } * 1024 * 1024)
            .spawn(move || {
                for text in queries {
                    let q: AqlQuery = text.parse().expect("at the limit, not past it");
                    assert_eq!(q.to_string().parse::<AqlQuery>().expect("renders"), q);
                }
            })
            .expect("spawns")
            .join()
            .expect("no overflow");
    }

    /// The limits are on nesting, not on how many groups or calls a query has:
    /// each counter has to come back down.
    #[test]
    fn siblings_do_not_accumulate_toward_the_nesting_limits() {
        // Balanced trees with 256 leaves use more than 128 groups in total.
        let mut condition = String::from("(NOT c/a = 1)");
        let mut classes = String::from("(C c)");
        for _ in 0..8 {
            condition = format!("({condition} AND {condition})");
            classes = format!("({classes} OR {classes})");
        }
        let calls = vec!["F(c/uid)"; MAX_DEPTH * 2].join(", ");
        for text in [
            format!("SELECT c/uid FROM COMPOSITION c WHERE {condition}"),
            format!("SELECT {calls} FROM COMPOSITION c"),
            format!("SELECT c FROM {classes}"),
        ] {
            let _: AqlQuery = text.parse().expect("wide, not deep");
        }
    }

    #[test]
    fn pending_operators_share_the_depth_limit_with_their_operands() {
        for (prefix, suffix) in [("C c WHERE NOT ", ""), ("E e CONTAINS C c[", "]")] {
            let query = |n| {
                format!(
                    "SELECT c FROM {prefix}{}c/a{} = 1{suffix}",
                    "F(".repeat(n),
                    ")".repeat(n),
                )
            };
            query(MAX_DEPTH - 1).parse::<AqlQuery>().expect("at limit");
            let error = query(MAX_DEPTH).parse::<AqlQuery>().expect_err("one over");
            assert!(error.to_string().contains("maximum nesting depth"));
        }
    }

    #[test]
    fn deeply_nested_or_chained_queries_fail_cleanly_instead_of_overflowing_the_stack() {
        let deep = MAX_DEPTH + 1;
        let cases = [
            format!(
                "SELECT c/uid FROM COMPOSITION c WHERE {}c/a = 1{}",
                "(".repeat(deep),
                ")".repeat(deep)
            ),
            format!(
                "SELECT c/uid FROM COMPOSITION c WHERE {}c/a = 1",
                "NOT ".repeat(deep)
            ),
            format!(
                "SELECT {}c/uid{} FROM COMPOSITION c",
                "F(".repeat(deep),
                ")".repeat(deep)
            ),
            format!(
                "SELECT c/uid FROM {}COMPOSITION c{}",
                "(".repeat(deep),
                ")".repeat(deep)
            ),
            format!(
                "SELECT c/uid FROM EHR e{}",
                " CONTAINS COMPOSITION c".repeat(deep)
            ),
            format!(
                "SELECT c/uid FROM COMPOSITION c WHERE c/a = 1{}",
                " AND c/a = 1".repeat(deep)
            ),
            format!(
                "SELECT c/uid FROM COMPOSITION c WHERE c/a = 1{}",
                " OR c/a = 1".repeat(deep)
            ),
        ];
        for query in cases {
            let err = query
                .parse::<AqlQuery>()
                .expect_err("over-deep query must be refused")
                .to_string();
            assert!(err.contains("maximum nesting depth"), "{err}");
        }
    }

    #[test]
    fn root_only_paths_matches_display_and_bad_order_by_path_are_handled() {
        let q: AqlQuery = "SELECT e FROM EHR e WHERE e/ehr_id/value MATCHES {'a', 'b'}"
            .parse()
            .expect("parses");
        let rendered = q.to_string();
        assert!(rendered.contains("SELECT e FROM"), "{rendered}");
        assert!(rendered.contains("MATCHES"), "{rendered}");

        let err = "SELECT c/uid FROM COMPOSITION c ORDER BY 123"
            .parse::<AqlQuery>()
            .expect_err("numeric order by")
            .to_string();
        assert!(err.contains("expected a path"), "{err}");

        assert_eq!(CompareOp::Matches.to_string(), "MATCHES");
        let unaliased: AqlQuery =
            "SELECT NOW() FROM EHR CONTAINS COMPOSITION c[(c/name/value = 'x')] WHERE c/a MATCHES {} ORDER BY c"
                .parse()
                .expect("parses");
        let text = unaliased.to_string();
        assert!(text.contains("FROM EHR CONTAINS"), "{text}");
        assert!(text.contains("NOW()"), "{text}");
    }
}
