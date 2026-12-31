//! ADL 2 `rules` section model and parser (`K15.10`, `K15.50`).
//!
//! Parses the core statement and expression grammar of `base_expressions.g4`
//! (`openEHR/adl-antlr`): tagged and untagged assertions, variable assignments
//! (`$x := ...`), variable declarations (`$x: Type [:= ...]`), logical
//! operators (`implies`, `or`, `xor`, `and`, `not`), comparisons (`=`, `/=`,
//! `!=`, `<`, `<=`, `>`, `>=`), arithmetic (`+`, `-`, `*`, `/`, `%`, `^`),
//! `exists`, quantifiers (`for_all`, `there_exists`), paths, variables,
//! constants, literals, and function calls.
//!
//! **Evaluation is not implemented yet** (`K15.10`). [`crate::am::validate`]
//! reports any archetype carrying non-empty rules as *unchecked* rather than
//! silently passing records (`K15.20`). Unimplemented constructs such as
//! `matches` constraint expressions are refused by name at their byte offset
//! (`K15.6`, `K15.7`).

use serde::{Deserialize, Serialize};

/// Maximum nesting depth for rule expressions (`K15.34`).
const MAX_DEPTH: usize = 64;

/// A failure to parse an ADL 2 `rules` section.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("ADL 2 rules error at offset {offset}: {reason}")]
pub struct RuleError {
    /// Byte offset into the section text where parsing stopped.
    pub offset: usize,
    /// What was expected, or what construct is not supported.
    pub reason: String,
}

impl RuleError {
    fn at(offset: usize, reason: impl Into<String>) -> Self {
        Self {
            offset,
            reason: reason.into(),
        }
    }
}

/// One top-level statement in an ADL 2 `rules` section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_type")]
pub enum RuleStatement {
    /// A boolean assertion, optionally prefixed with `Tag:`.
    Assertion {
        /// Optional assertion tag name.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tag: Option<String>,
        /// The asserted boolean expression.
        expr: RuleExpr,
    },
    /// A local variable binding or assignment (`$var := expr`).
    Assignment {
        /// Variable name including the leading `$`.
        variable: String,
        /// Assigned expression or bound path.
        expr: RuleExpr,
    },
    /// A typed variable declaration (`$var: Type [:= expr]`).
    Declaration {
        /// Variable name including the leading `$`.
        variable: String,
        /// Declared type name (including any generic parameters).
        type_id: String,
        /// Optional initialiser expression.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<RuleExpr>,
    },
}

/// A unary operator in a rule expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuleUnaryOp {
    /// Logical negation (`not`).
    Not,
    /// Numeric negation (`-`).
    Neg,
}

/// A binary operator in a rule expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuleBinaryOp {
    /// Logical implication (`implies`).
    Implies,
    /// Logical disjunction (`or`).
    Or,
    /// Logical exclusive disjunction (`xor`).
    Xor,
    /// Logical conjunction (`and`).
    And,
    /// Equality (`=`).
    Eq,
    /// Inequality (`/=`, `!=`).
    Ne,
    /// Less than (`<`).
    Lt,
    /// Less than or equal (`<=`).
    Le,
    /// Greater than (`>`).
    Gt,
    /// Greater than or equal (`>=`).
    Ge,
    /// Addition (`+`).
    Add,
    /// Subtraction (`-`).
    Sub,
    /// Multiplication (`*`).
    Mul,
    /// Division (`/`).
    Div,
    /// Remainder (`%`).
    Mod,
    /// Exponentiation (`^`, right-associative).
    Pow,
}

/// An expression in an ADL 2 `rules` statement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_type")]
pub enum RuleExpr {
    /// Boolean literal (`true` or `false`).
    Bool {
        /// The boolean value.
        value: bool,
    },
    /// Integer literal.
    Integer {
        /// The parsed 64-bit integer value.
        value: i64,
    },
    /// Real literal kept as its exact decimal spelling.
    Real {
        /// The decimal text as written.
        value: String,
    },
    /// Quoted string literal.
    String {
        /// Decoded string value.
        value: String,
    },
    /// An archetype path reference (`/data[id2]/...`).
    Path {
        /// The raw path text.
        value: String,
    },
    /// A variable reference (`$systolic` or `$x/value/magnitude`).
    Variable {
        /// Variable name (with optional subpath).
        name: String,
    },
    /// An uppercase constant name (`PI`, `MAX_BP`).
    Constant {
        /// Constant identifier.
        name: String,
    },
    /// A function call (`abs(x)`).
    Call {
        /// Lowercase function name.
        name: String,
        /// Positional argument expressions.
        args: Vec<RuleExpr>,
    },
    /// Presence check (`exists /path` or `exists $var/path`).
    Exists {
        /// Target path or variable subpath.
        target: String,
    },
    /// Universal quantifier (`for_all $x in domain | body`).
    ForAll {
        /// Bound variable name (including `$`).
        variable: String,
        /// Domain expression.
        domain: Box<RuleExpr>,
        /// Quantified predicate.
        body: Box<RuleExpr>,
    },
    /// Existential quantifier (`there_exists $x in domain | body`).
    ThereExists {
        /// Bound variable name (including `$`).
        variable: String,
        /// Domain expression.
        domain: Box<RuleExpr>,
        /// Quantified predicate.
        body: Box<RuleExpr>,
    },
    /// Unary operation.
    Unary {
        /// Operator.
        op: RuleUnaryOp,
        /// Operand.
        expr: Box<RuleExpr>,
    },
    /// Binary operation.
    Binary {
        /// Operator.
        op: RuleBinaryOp,
        /// Left operand.
        left: Box<RuleExpr>,
        /// Right operand.
        right: Box<RuleExpr>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Ident(String),
    Var(String),
    Path(String),
    Int(i64),
    Real(String),
    Str(String),
    Assign,
    Colon,
    Comma,
    LParen,
    RParen,
    Pipe,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
}

#[derive(Debug, Clone)]
struct Span {
    offset: usize,
    tok: Tok,
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_path_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-' | b'.' | b'[' | b']')
}

/// Whether a `/` with `after` behind it begins an archetype path rather than a
/// division operator.
fn starts_path(after: &str, prev: Option<&Tok>) -> bool {
    let named = after.bytes().next().is_some_and(is_ident_start);
    named
        && match prev {
            Some(Tok::Ident(word)) => matches!(
                word.as_str(),
                "and"
                    | "or"
                    | "xor"
                    | "implies"
                    | "not"
                    | "exists"
                    | "in"
                    | "for_all"
                    | "there_exists"
                    | "matches"
            ),
            Some(Tok::Int(_) | Tok::Real(_) | Tok::Var(_) | Tok::Path(_) | Tok::RParen) => false,
            _ => true,
        }
}

/// How much of `text` comes before the first byte that `keep` refuses. A length,
/// and not what follows: the lexer's loop ends because that is always a part of
/// what it held.
fn run(text: &str, keep: impl Fn(u8) -> bool) -> usize {
    text.bytes().position(|b| !keep(b)).unwrap_or(text.len())
}

/// The string that `body`, which follows a quote at `at`, begins with.
fn lex_string(body: &str, at: usize) -> Result<(Tok, &str), RuleError> {
    let mut text = String::new();
    let mut chars = body.char_indices();
    while let Some((_, c)) = chars.next() {
        text.push(match c {
            '"' => return Ok((Tok::Str(text), chars.as_str())),
            '\\' => match chars.next() {
                Some((_, c @ ('"' | '\\'))) => c,
                Some((_, 'n')) => '\n',
                Some((_, 't')) => '\t',
                Some((index, c)) => {
                    return Err(RuleError::at(
                        at + 1 + index,
                        format!("unsupported escape `\\{c}`"),
                    ));
                }
                None => break,
            },
            c => c,
        });
    }
    Err(RuleError::at(at, "unterminated string literal"))
}

fn lex_number(text: &str, at: usize) -> Result<(Tok, &str), RuleError> {
    let (whole, after) = text.split_at(run(text, |b| b.is_ascii_digit()));
    if let Some(fraction) = after.strip_prefix('.') {
        let (digits, rest) = fraction.split_at(run(fraction, |b| b.is_ascii_digit()));
        if !digits.is_empty() {
            return Ok((Tok::Real(format!("{whole}.{digits}")), rest));
        }
    }
    let value = whole
        .parse()
        .map_err(|_| RuleError::at(at, "integer literal out of range"))?;
    Ok((Tok::Int(value), after))
}

/// Longer spellings come before what they begin with.
const SYMBOLS: [(&str, Tok); 19] = [
    (":=", Tok::Assign),
    ("!=", Tok::Ne),
    ("/=", Tok::Ne),
    ("<=", Tok::Le),
    (">=", Tok::Ge),
    (":", Tok::Colon),
    (",", Tok::Comma),
    ("(", Tok::LParen),
    (")", Tok::RParen),
    ("|", Tok::Pipe),
    ("=", Tok::Eq),
    ("/", Tok::Slash),
    ("<", Tok::Lt),
    (">", Tok::Gt),
    ("+", Tok::Plus),
    ("-", Tok::Minus),
    ("*", Tok::Star),
    ("%", Tok::Percent),
    ("^", Tok::Caret),
];

/// The token `text` begins with, and what follows it, which is always shorter.
/// `first` is its first character, and `at` where it is.
fn lex_one<'a>(
    text: &'a str,
    first: char,
    at: usize,
    prev: Option<&Tok>,
) -> Result<(Tok, &'a str), RuleError> {
    let after = &text[first.len_utf8()..];
    if first == '/' && starts_path(after, prev) {
        let (path, rest) = after.split_at(run(after, is_path_char));
        return Ok((Tok::Path(format!("/{path}")), rest));
    }
    let symbol = SYMBOLS
        .into_iter()
        .find_map(|(spelling, tok)| Some((tok, text.strip_prefix(spelling)?)));
    if let Some(symbol) = symbol {
        return Ok(symbol);
    }
    match first {
        '"' => lex_string(after, at),
        '$' => {
            if !after.bytes().next().is_some_and(is_ident_start) {
                return Err(RuleError::at(at, "expected variable name after `$`"));
            }
            let (name, rest) = after.split_at(run(after, is_path_char));
            Ok((Tok::Var(format!("${name}")), rest))
        }
        '0'..='9' => lex_number(text, at),
        'a'..='z' | 'A'..='Z' | '_' => {
            let (others, rest) = after.split_at(run(after, is_ident_cont));
            let word = format!("{first}{others}");
            if word == "matches" {
                return Err(RuleError::at(
                    at,
                    "matches constraint expressions are not implemented in rules (K15.10)",
                ));
            }
            Ok((Tok::Ident(word), rest))
        }
        _ => Err(RuleError::at(at, format!("unexpected character `{first}`"))),
    }
}

fn lex(source: &str) -> Result<Vec<Span>, RuleError> {
    let mut rest = source;
    let mut out: Vec<Span> = Vec::new();
    while let Some(first) = rest.chars().next() {
        if first.is_ascii_whitespace() {
            rest = rest.trim_ascii_start();
        } else if rest.starts_with("--") {
            rest = rest.split_once('\n').map_or("", |(_, after)| after);
        } else {
            let offset = source.len() - rest.len();
            let prev = out.last().map(|span| &span.tok);
            let (tok, after) = lex_one(rest, first, offset, prev)?;
            out.push(Span { offset, tok });
            rest = after;
        }
    }
    Ok(out)
}

/// How many levels `expr` nests, itself included. A call is two, as it is in JSON,
/// where the arguments are a list: what is read must read back (`K15.50`).
fn height(expr: &RuleExpr) -> usize {
    let below = match expr {
        RuleExpr::Call { args, .. } => 1 + args.iter().map(height).max().unwrap_or(0),
        RuleExpr::Unary { expr, .. } => height(expr),
        RuleExpr::Binary {
            left: a, right: b, ..
        }
        | RuleExpr::ForAll {
            domain: a, body: b, ..
        }
        | RuleExpr::ThereExists {
            domain: a, body: b, ..
        } => height(a).max(height(b)),
        _ => 0,
    };
    below + 1
}

/// Holds the tokens still to be read, so that each step can only shorten them.
struct Parser<'a> {
    rest: &'a [Span],
    end_offset: usize,
    depth: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.rest.first().map(|span| &span.tok)
    }

    /// Whether `tok` comes next, which is then read.
    fn take(&mut self, tok: &Tok) -> bool {
        let found = self.peek() == Some(tok);
        if found {
            self.next();
        }
        found
    }

    fn next(&mut self) -> Option<Span> {
        let (first, rest) = self.rest.split_first()?;
        self.rest = rest;
        Some(first.clone())
    }

    fn offset(&self) -> usize {
        self.rest.first().map_or(self.end_offset, |s| s.offset)
    }

    fn enter(&mut self) -> Result<(), RuleError> {
        if self.depth >= MAX_DEPTH {
            return Err(too_deep(self.offset()));
        }
        self.depth += 1;
        Ok(())
    }

    const fn leave(&mut self) {
        self.depth -= 1;
    }

    /// `expr`, unless it nests too deep. A chain of operators nests without any
    /// recursion here, and every later use of the tree would recurse into it.
    fn built(&self, expr: RuleExpr) -> Result<RuleExpr, RuleError> {
        if height(&expr) > MAX_DEPTH {
            return Err(too_deep(self.offset()));
        }
        Ok(expr)
    }

    fn binary(
        &self,
        op: RuleBinaryOp,
        left: RuleExpr,
        right: RuleExpr,
    ) -> Result<RuleExpr, RuleError> {
        self.built(RuleExpr::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        })
    }

    /// Operands joined by left-associative operators of one precedence.
    fn chain(
        &mut self,
        operand: fn(&mut Self) -> Result<RuleExpr, RuleError>,
        operator: fn(&Tok) -> Option<RuleBinaryOp>,
    ) -> Result<RuleExpr, RuleError> {
        let mut left = operand(self)?;
        while let Some(op) = self.peek().and_then(operator) {
            self.next();
            let right = operand(self)?;
            left = self.binary(op, left, right)?;
        }
        Ok(left)
    }

    fn parse_statement(&mut self) -> Result<RuleStatement, RuleError> {
        // Two tokens tell the kinds apart: `$x :=`, `$x: Type [:= …]`, `Tag: …`.
        let (first, second, rest) = match self.rest {
            [first, second, rest @ ..] => (&first.tok, &second.tok, rest),
            _ => (&Tok::Pipe, &Tok::Pipe, self.rest),
        };
        match (first, second) {
            (Tok::Var(variable), Tok::Assign) => {
                self.rest = rest;
                Ok(RuleStatement::Assignment {
                    variable: variable.clone(),
                    expr: self.parse_implies()?,
                })
            }
            (Tok::Var(variable), Tok::Colon) => {
                self.rest = rest;
                let type_id = self.parse_type_id()?;
                let value = if self.take(&Tok::Assign) {
                    Some(self.parse_implies()?)
                } else {
                    None
                };
                Ok(RuleStatement::Declaration {
                    variable: variable.clone(),
                    type_id,
                    value,
                })
            }
            (Tok::Ident(name), Tok::Colon) => {
                self.rest = rest;
                Ok(RuleStatement::Assertion {
                    tag: Some(name.clone()),
                    expr: self.parse_implies()?,
                })
            }
            _ => Ok(RuleStatement::Assertion {
                tag: None,
                expr: self.parse_implies()?,
            }),
        }
    }

    fn parse_type_id(&mut self) -> Result<String, RuleError> {
        let at = self.offset();
        let Some(Tok::Ident(mut name)) = self.next().map(|s| s.tok) else {
            return Err(RuleError::at(at, "expected a type identifier"));
        };
        if !name.starts_with(|c: char| c.is_ascii_uppercase()) {
            return Err(RuleError::at(
                at,
                format!("type identifier `{name}` must start with an uppercase letter"),
            ));
        }
        if self.take(&Tok::Lt) {
            self.enter()?;
            name.push('<');
            name.push_str(&self.parse_type_id()?);
            while self.take(&Tok::Comma) {
                name.push_str(", ");
                name.push_str(&self.parse_type_id()?);
            }
            self.leave();
            if !self.take(&Tok::Gt) {
                return Err(RuleError::at(
                    self.offset(),
                    "expected `>` to close generic type",
                ));
            }
            name.push('>');
        }
        Ok(name)
    }

    fn parse_implies(&mut self) -> Result<RuleExpr, RuleError> {
        self.chain(Self::parse_or, |tok| {
            word(tok, "implies", RuleBinaryOp::Implies)
        })
    }

    fn parse_or(&mut self) -> Result<RuleExpr, RuleError> {
        self.chain(Self::parse_xor, |tok| word(tok, "or", RuleBinaryOp::Or))
    }

    fn parse_xor(&mut self) -> Result<RuleExpr, RuleError> {
        self.chain(Self::parse_and, |tok| word(tok, "xor", RuleBinaryOp::Xor))
    }

    fn parse_and(&mut self) -> Result<RuleExpr, RuleError> {
        self.chain(Self::parse_not, |tok| word(tok, "and", RuleBinaryOp::And))
    }

    fn unary(
        &mut self,
        op: RuleUnaryOp,
        operand: fn(&mut Self) -> Result<RuleExpr, RuleError>,
    ) -> Result<RuleExpr, RuleError> {
        self.enter()?;
        let expr = Box::new(operand(self)?);
        self.leave();
        self.built(RuleExpr::Unary { op, expr })
    }

    fn parse_not(&mut self) -> Result<RuleExpr, RuleError> {
        if matches!(self.peek(), Some(Tok::Ident(word)) if word == "not") {
            self.next();
            return self.unary(RuleUnaryOp::Not, Self::parse_not);
        }
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> Result<RuleExpr, RuleError> {
        let left = self.parse_additive()?;
        let op = match self.peek() {
            Some(Tok::Eq) => RuleBinaryOp::Eq,
            Some(Tok::Ne) => RuleBinaryOp::Ne,
            Some(Tok::Lt) => RuleBinaryOp::Lt,
            Some(Tok::Le) => RuleBinaryOp::Le,
            Some(Tok::Gt) => RuleBinaryOp::Gt,
            Some(Tok::Ge) => RuleBinaryOp::Ge,
            _ => return Ok(left),
        };
        self.next();
        let right = self.parse_additive()?;
        self.binary(op, left, right)
    }

    fn parse_additive(&mut self) -> Result<RuleExpr, RuleError> {
        self.chain(Self::parse_multiplicative, |tok| match tok {
            Tok::Plus => Some(RuleBinaryOp::Add),
            Tok::Minus => Some(RuleBinaryOp::Sub),
            _ => None,
        })
    }

    fn parse_multiplicative(&mut self) -> Result<RuleExpr, RuleError> {
        self.chain(Self::parse_power, |tok| match tok {
            Tok::Star => Some(RuleBinaryOp::Mul),
            Tok::Slash => Some(RuleBinaryOp::Div),
            Tok::Percent => Some(RuleBinaryOp::Mod),
            _ => None,
        })
    }

    fn parse_power(&mut self) -> Result<RuleExpr, RuleError> {
        let base = self.parse_unary()?;
        if self.take(&Tok::Caret) {
            self.enter()?;
            let exponent = self.parse_power()?;
            self.leave();
            return self.binary(RuleBinaryOp::Pow, base, exponent);
        }
        Ok(base)
    }

    fn parse_unary(&mut self) -> Result<RuleExpr, RuleError> {
        if self.take(&Tok::Minus) {
            return self.unary(RuleUnaryOp::Neg, Self::parse_unary);
        }
        self.parse_primary()
    }

    fn parse_quantifier(&mut self, universal: bool) -> Result<RuleExpr, RuleError> {
        let at = self.offset();
        let Some(Tok::Var(variable)) = self.next().map(|s| s.tok) else {
            return Err(RuleError::at(at, "expected variable after quantifier"));
        };
        let sep_at = self.offset();
        match self.next().map(|s| s.tok) {
            Some(Tok::Colon) => {}
            Some(Tok::Ident(w)) if w == "in" => {}
            _ => {
                return Err(RuleError::at(sep_at, "expected `in` or `:` in quantifier"));
            }
        }
        self.enter()?;
        let domain = Box::new(self.parse_primary()?);
        self.take(&Tok::Pipe);
        let body = Box::new(self.parse_implies()?);
        self.leave();
        self.built(if universal {
            RuleExpr::ForAll {
                variable,
                domain,
                body,
            }
        } else {
            RuleExpr::ThereExists {
                variable,
                domain,
                body,
            }
        })
    }

    fn parse_call(&mut self, name: String) -> Result<RuleExpr, RuleError> {
        self.enter()?;
        let mut args = Vec::new();
        if self.peek() != Some(&Tok::RParen) {
            args.push(self.parse_implies()?);
            while self.take(&Tok::Comma) {
                args.push(self.parse_implies()?);
            }
        }
        self.leave();
        if !self.take(&Tok::RParen) {
            return Err(RuleError::at(
                self.offset(),
                "expected `)` after function arguments",
            ));
        }
        self.built(RuleExpr::Call { name, args })
    }

    fn parse_primary(&mut self) -> Result<RuleExpr, RuleError> {
        let Some(span) = self.next() else {
            return Err(RuleError::at(self.end_offset, "expected an expression"));
        };
        match span.tok {
            Tok::Int(value) => Ok(RuleExpr::Integer { value }),
            Tok::Real(value) => Ok(RuleExpr::Real { value }),
            Tok::Str(value) => Ok(RuleExpr::String { value }),
            Tok::Path(value) => Ok(RuleExpr::Path { value }),
            Tok::Var(name) => Ok(RuleExpr::Variable { name }),
            Tok::LParen => {
                self.enter()?;
                let inner = self.parse_implies()?;
                self.leave();
                if !self.take(&Tok::RParen) {
                    return Err(RuleError::at(self.offset(), "expected `)`"));
                }
                Ok(inner)
            }
            Tok::Ident(word) => match word.as_str() {
                "true" => Ok(RuleExpr::Bool { value: true }),
                "false" => Ok(RuleExpr::Bool { value: false }),
                "exists" => {
                    let at = self.offset();
                    match self.next().map(|s| s.tok) {
                        Some(Tok::Path(target) | Tok::Var(target)) => {
                            Ok(RuleExpr::Exists { target })
                        }
                        _ => Err(RuleError::at(
                            at,
                            "expected a path or variable after `exists`",
                        )),
                    }
                }
                "for_all" => self.parse_quantifier(true),
                "there_exists" => self.parse_quantifier(false),
                _ if self.take(&Tok::LParen) => self.parse_call(word),
                _ if word.starts_with(|c: char| c.is_ascii_uppercase()) => {
                    Ok(RuleExpr::Constant { name: word })
                }
                _ => Err(RuleError::at(
                    span.offset,
                    format!("unexpected identifier `{word}`"),
                )),
            },
            _ => Err(RuleError::at(span.offset, "expected an expression")),
        }
    }
}

fn word(tok: &Tok, name: &str, op: RuleBinaryOp) -> Option<RuleBinaryOp> {
    matches!(tok, Tok::Ident(word) if word == name).then_some(op)
}

fn too_deep(offset: usize) -> RuleError {
    RuleError::at(offset, "rule expression nesting exceeds limit of 64")
}

/// Parses the text of an ADL 2 `rules` section, the keyword line excluded
/// (`K15.10`, `K15.50`).
///
/// # Errors
///
/// Returns [`RuleError`] at the offending byte offset for malformed syntax,
/// nesting deeper than 64, or an unimplemented construct such as `matches`
/// (`K15.6`, `K15.7`).
///
/// # Examples
///
/// ```
/// use openehr::am::{RuleStatement, parse_rules};
///
/// let rules = parse_rules(
///     r#"
///     $systolic := /data[id2]/events[id3]/data[id4]/items[id5]/value/magnitude
///     Check_bp: $systolic > /data[id2]/events[id3]/data[id4]/items[id6]/value/magnitude
///     "#,
/// )?;
/// assert_eq!(rules.len(), 2);
/// assert!(matches!(rules[0], RuleStatement::Assignment { .. }));
/// assert!(matches!(rules[1], RuleStatement::Assertion { tag: Some(_), .. }));
/// # Ok::<(), openehr::am::RuleError>(())
/// ```
pub fn parse_rules(source: &str) -> Result<Vec<RuleStatement>, RuleError> {
    let tokens = lex(source)?;
    let mut parser = Parser {
        rest: &tokens,
        end_offset: source.len(),
        depth: 0,
    };
    let mut statements = Vec::new();
    while parser.peek().is_some() {
        statements.push(parser.parse_statement()?);
    }
    Ok(statements)
}
