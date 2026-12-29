//! A reader for the part of ODIN that ADL 2's metadata and terminology
//! sections are written in (`K15.35`, `K15.37`, `K15.47`).
//!
//! ODIN (Object Data Instance Notation) is the notation ADL uses for
//! everything outside `definition` and `rules`. This module reads its text into
//! a small tree and leaves meaning to the section parsers
//! ([`crate::am::parse_terminology`, `crate::am::parse_language`]), so a rule
//! about the notation is stated once.
//!
//! The grammar is `openEHR/adl-antlr`'s `odin.g4`, `odin_values.g4` and
//! `base_lexer.g4`. What is read: attributes, objects keyed by a string,
//! strings, lists of strings, one qualified term code, and one URI. That is
//! every form the sections' own classes can hold. The rest of ODIN
//! (numbers, dates, booleans, characters, intervals, typed objects, path
//! references, lists of term codes) is refused by name at its offset
//! (`K15.6`): each is legal ODIN that no attribute read here can hold.
//!
//! A repeated attribute or key is refused where it repeats (`VOKU`, `J9.16`).
//! Keeping either copy would answer a question the author left open.

use std::collections::BTreeSet;

/// A failure to read an ODIN section: a construct this parser does not
/// implement, a value the section's class cannot hold, or malformed text.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("ODIN error at offset {offset}: {reason}")]
pub struct OdinError {
    /// Byte offset into the section's text where reading stopped.
    pub offset: usize,
    /// What was expected, or what was found and is not supported.
    pub reason: String,
}

impl OdinError {
    pub(super) fn at(offset: usize, reason: impl Into<String>) -> Self {
        Self {
            offset,
            reason: reason.into(),
        }
    }
}

/// One `<…>` block and where it starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Block {
    pub(super) offset: usize,
    pub(super) value: Value,
}

/// What a block holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Value {
    /// `<>`
    Empty,
    /// `<name = <…> …>`
    Attributes(Vec<Entry>),
    /// `<["key"] = <…> …>`
    Keyed(Vec<Entry>),
    /// `<"text">`
    Text(String),
    /// `<"a", "b">`, or `<"a", ...>` for a list of one.
    TextList(Vec<String>),
    /// `<[ISO_639-1::en]>`
    TermCode {
        terminology: String,
        version: Option<String>,
        code: String,
    },
    /// `<http://…>`, unquoted.
    Uri(String),
}

impl Value {
    /// What the value is, for a refusal to name.
    const fn kind(&self) -> &'static str {
        match self {
            Self::Empty => "an empty block",
            Self::Attributes(_) => "an object with attributes",
            Self::Keyed(_) => "a keyed list",
            Self::Text(_) => "a string",
            Self::TextList(_) => "a list of strings",
            Self::TermCode { .. } => "a term code",
            Self::Uri(_) => "a URI",
        }
    }
}

/// A named or keyed block, with the offset of its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Entry {
    pub(super) name: String,
    pub(super) offset: usize,
    pub(super) block: Block,
}

impl Block {
    /// Refuses this block as not being `wanted`.
    pub(super) fn refuse(&self, wanted: &str) -> OdinError {
        OdinError::at(
            self.offset,
            format!("expected {wanted}, found {}", self.value.kind()),
        )
    }

    /// The block's string.
    pub(super) fn into_text(self, wanted: &str) -> Result<String, OdinError> {
        match self.value {
            Value::Text(text) => Ok(text),
            _ => Err(self.refuse(wanted)),
        }
    }

    /// The block's keyed entries. An empty block is an empty list: ODIN
    /// writes both the same way.
    pub(super) fn into_keyed(self, wanted: &str) -> Result<Vec<Entry>, OdinError> {
        match self.value {
            Value::Keyed(entries) => Ok(entries),
            Value::Empty => Ok(Vec::new()),
            _ => Err(self.refuse(wanted)),
        }
    }

    /// The block's attributes.
    pub(super) fn into_attributes(self, wanted: &str) -> Result<Vec<Entry>, OdinError> {
        match self.value {
            Value::Attributes(entries) => Ok(entries),
            _ => Err(self.refuse(wanted)),
        }
    }
}

/// How deeply blocks may nest (`K15.34`). The deepest path the sections'
/// classes allow is four, so this is room to report a wrong shape rather than
/// a limit an author can meet.
const MAX_NESTING: usize = 64;

/// Reads a whole section: a sequence of `name = <…>` to the end of `source`.
pub(super) fn parse_attributes(source: &str) -> Result<Vec<Entry>, OdinError> {
    let mut reader = Reader {
        source,
        rest: source,
    };
    let entries = reader.attributes(0)?;
    match reader.peek() {
        None => Ok(entries),
        Some(found) => Err(OdinError::at(
            reader.offset(),
            format!("expected an attribute name, found `{found}`"),
        )),
    }
}

struct Reader<'a> {
    source: &'a str,
    rest: &'a str,
}

impl<'a> Reader<'a> {
    fn offset(&self) -> usize {
        self.source.len() - self.rest.len()
    }

    /// The next character after whitespace and `-- …` comments.
    fn peek(&mut self) -> Option<char> {
        loop {
            self.rest = self.rest.trim_start();
            let Some(comment) = self.rest.strip_prefix("--") else {
                return self.rest.chars().next();
            };
            self.rest = comment.find('\n').map_or("", |end| &comment[end..]);
        }
    }

    /// Consumes `symbol` if it is next.
    fn take(&mut self, symbol: char) -> bool {
        let next = self.peek() == Some(symbol);
        if next {
            self.rest = &self.rest[symbol.len_utf8()..];
        }
        next
    }

    fn expect(&mut self, symbol: char, context: &str) -> Result<(), OdinError> {
        if self.take(symbol) {
            return Ok(());
        }
        let found = self.found();
        Err(OdinError::at(
            self.offset(),
            format!("expected `{symbol}` {context}, found {found}"),
        ))
    }

    /// What is next, for an error message.
    fn found(&mut self) -> String {
        self.peek()
            .map_or_else(|| "the end of input".to_owned(), |c| format!("`{c}`"))
    }

    /// Consumes the longest run of characters `accept` takes.
    fn run(&mut self, accept: impl Fn(char) -> bool) -> &'a str {
        let end = self
            .rest
            .find(|c: char| !accept(c))
            .unwrap_or(self.rest.len());
        let (run, rest) = self.rest.split_at(end);
        self.rest = rest;
        run
    }

    /// `attr_vals`: attributes until something that cannot start one.
    fn attributes(&mut self, depth: usize) -> Result<Vec<Entry>, OdinError> {
        let mut seen = BTreeSet::new();
        let mut entries = Vec::new();
        while self.peek().is_some_and(is_name_start) {
            let offset = self.offset();
            let name = self.run(is_name_char).to_owned();
            if self.peek() != Some('=')
                && matches!(name.to_ascii_lowercase().as_str(), "true" | "false")
            {
                return Err(unsupported(offset, "a Boolean value"));
            }
            self.expect('=', &format!("after the attribute name `{name}`"))?;
            let block = self.block(depth)?;
            // `attr_vals : ( attr_val ';'? )+`
            self.take(';');
            push_unique(&mut entries, &mut seen, name, offset, block, "attribute")?;
        }
        Ok(entries)
    }

    /// `keyed_object*`: `["key"] = <…>` until something that is not `[`.
    /// The caller has seen the first `["`.
    fn keyed(&mut self, depth: usize) -> Result<Vec<Entry>, OdinError> {
        let mut seen = BTreeSet::new();
        let mut entries = Vec::new();
        while self.take('[') {
            let found = self.peek();
            let offset = self.offset();
            if found != Some('"') {
                return Err(unsupported(offset, "a key that is not a string"));
            }
            let key = self.string()?;
            self.expect(']', "after a key")?;
            self.expect('=', &format!("after the key `{key}`"))?;
            let block = self.block(depth)?;
            push_unique(&mut entries, &mut seen, key, offset, block, "key")?;
        }
        Ok(entries)
    }

    /// `object_block`.
    fn block(&mut self, depth: usize) -> Result<Block, OdinError> {
        if self.peek() == Some('(') {
            return Err(unsupported(self.offset(), "a typed object, `(TYPE) <…>`"));
        }
        let offset = {
            self.peek();
            self.offset()
        };
        self.expect('<', "to open a value")?;
        if depth >= MAX_NESTING {
            return Err(OdinError::at(
                offset,
                format!(
                    "blocks nest more than {MAX_NESTING} deep, which this parser refuses (K15.34)"
                ),
            ));
        }
        let value = self.value(depth + 1)?;
        self.expect('>', "to close a value")?;
        Ok(Block { offset, value })
    }

    fn value(&mut self, depth: usize) -> Result<Value, OdinError> {
        let next = self.peek();
        let offset = self.offset();
        match next {
            None => Err(OdinError::at(offset, "a value is not closed: end of input")),
            Some('>') => Ok(Value::Empty),
            Some('"') => self.strings(),
            Some('[') => {
                if self.rest[1..].trim_start().starts_with('"') {
                    self.keyed(depth).map(Value::Keyed)
                } else {
                    self.term_code()
                }
            }
            Some(c) if is_name_start(c) => {
                if starts_uri(self.rest) {
                    let uri = self.run(is_uri_char).to_owned();
                    Ok(Value::Uri(uri))
                } else {
                    self.attributes(depth).map(Value::Attributes)
                }
            }
            Some('|') => Err(unsupported(offset, "an interval")),
            Some('/') => Err(unsupported(offset, "a path reference")),
            Some('\'') => Err(unsupported(offset, "a character")),
            Some(c) if c.is_ascii_digit() || matches!(c, '+' | '-' | 'P') => {
                Err(unsupported(offset, "a number, date, time or duration"))
            }
            Some(c) => Err(OdinError::at(
                offset,
                format!("expected a value, found `{c}`"),
            )),
        }
    }

    /// `string_value` or `string_list_value`.
    fn strings(&mut self) -> Result<Value, OdinError> {
        let first = self.string()?;
        if self.peek() != Some(',') {
            return Ok(Value::Text(first));
        }
        let mut list = vec![first];
        while self.take(',') {
            if self.peek() == Some('.') {
                // `SYM_LIST_CONTINUE` marks a list of one, and nothing follows it.
                let offset = self.offset();
                if list.len() == 1 && self.run(|c| c == '.') == "..." {
                    return Ok(Value::TextList(list));
                }
                return Err(OdinError::at(
                    offset,
                    "`...` is written only after the single member of a list of one",
                ));
            }
            if self.peek() != Some('"') {
                let found = self.found();
                return Err(OdinError::at(
                    self.offset(),
                    format!("expected a string after `,`, found {found}"),
                ));
            }
            list.push(self.string()?);
        }
        Ok(Value::TextList(list))
    }

    /// `STRING`, its escapes decoded. The caller has seen the opening quote.
    /// A string may run over several lines.
    fn string(&mut self) -> Result<String, OdinError> {
        let start = self.offset();
        let mut chars = self.rest.char_indices();
        chars.next();
        let mut text = String::new();
        while let Some((at, c)) = chars.next() {
            match c {
                '"' => {
                    self.rest = &self.rest[at + 1..];
                    return Ok(text);
                }
                '\\' => {
                    let decoded = match chars.next() {
                        Some((_, 'u')) => {
                            // Four characters, not bytes: `get` refuses a
                            // slice that ends inside one (`A-99`).
                            let hex = self.rest.get(at + 2..at + 6);
                            for _ in 0..4 {
                                chars.next();
                            }
                            hex.filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))
                                .and_then(|h| u32::from_str_radix(h, 16).ok())
                                .and_then(char::from_u32)
                        }
                        Some((_, escaped)) => escape(escaped),
                        None => None,
                    };
                    text.push(decoded.ok_or_else(|| {
                        OdinError::at(
                            start + at,
                            "not an escape ODIN defines: \\' \\\" \\? \\\\ \\a \\b \\f \\n \\r \\t \\v or \\uXXXX",
                        )
                    })?);
                }
                c => text.push(c),
            }
        }
        Err(OdinError::at(start, "a string is not closed"))
    }

    /// `TERM_CODE_REF`: `[terminology::code]` or `[terminology(version)::code]`.
    fn term_code(&mut self) -> Result<Value, OdinError> {
        let offset = self.offset();
        let malformed = || {
            OdinError::at(
                offset,
                "expected a string key `[\"…\"]` or a term code `[terminology::code]`",
            )
        };
        self.take('[');
        let terminology = self.run(is_term_code_char).to_owned();
        let version = if self.rest.starts_with('(') {
            self.take('(');
            let version = self.run(is_term_code_char).to_owned();
            if version.is_empty() || !self.rest.starts_with(')') {
                return Err(malformed());
            }
            self.take(')');
            Some(version)
        } else {
            None
        };
        let Some(rest) = self.rest.strip_prefix("::") else {
            return Err(malformed());
        };
        self.rest = rest;
        let code = self.run(is_term_code_char).to_owned();
        if terminology.is_empty() || code.is_empty() || !self.rest.starts_with(']') {
            return Err(malformed());
        }
        self.take(']');
        if self.peek() == Some(',') {
            return Err(unsupported(offset, "a list of term codes"));
        }
        Ok(Value::TermCode {
            terminology,
            version,
            code,
        })
    }
}

fn push_unique(
    entries: &mut Vec<Entry>,
    seen: &mut BTreeSet<String>,
    name: String,
    offset: usize,
    block: Block,
    what: &str,
) -> Result<(), OdinError> {
    if !seen.insert(name.clone()) {
        return Err(OdinError::at(
            offset,
            format!("the {what} `{name}` is given twice (VOKU)"),
        ));
    }
    entries.push(Entry {
        name,
        offset,
        block,
    });
    Ok(())
}

fn unsupported(offset: usize, construct: &str) -> OdinError {
    OdinError::at(
        offset,
        format!(
            "{construct} is ODIN that nothing in this section can hold, and is not read (K15.6)"
        ),
    )
}

const fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

const fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `TERM_CODE_CHAR : NAME_CHAR | '.'`
const fn is_term_code_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')
}

/// RFC 3986's unreserved, reserved and percent characters.
const fn is_uri_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(
            c,
            '-' | '.'
                | '_'
                | '~'
                | ':'
                | '/'
                | '?'
                | '#'
                | '['
                | ']'
                | '@'
                | '!'
                | '$'
                | '&'
                | '\''
                | '('
                | ')'
                | '*'
                | '+'
                | ','
                | ';'
                | '='
                | '%'
        )
}

/// Whether `text` starts with a URI scheme and its colon. An attribute name
/// is followed by `=`, never `:`.
fn starts_uri(text: &str) -> bool {
    text.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        .starts_with(':')
}

/// `ESCAPE_SEQ`, without `\uXXXX`.
const fn escape(c: char) -> Option<char> {
    Some(match c {
        '\'' | '"' | '?' | '\\' => c,
        'a' => '\u{7}',
        'b' => '\u{8}',
        'f' => '\u{c}',
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        'v' => '\u{b}',
        _ => return None,
    })
}
