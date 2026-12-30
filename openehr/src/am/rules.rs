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

/// Whether `/` at `pos` begins an archetype path rather than a division operator.
fn starts_path(bytes: &[u8], pos: usize, prev: Option<&Tok>) -> bool {
    if bytes.get(pos + 1).is_none_or(|&b| !is_ident_start(b)) {
        return false;
    }
    !matches!(
        prev,
        Some(Tok::Int(_) | Tok::Real(_) | Tok::Var(_) | Tok::Path(_) | Tok::RParen | Tok::Ident(_))
    ) || matches!(
        prev,
        Some(Tok::Ident(word))
            if matches!(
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
            )
    )
}

fn lex_string(source: &str, bytes: &[u8], i: &mut usize) -> Result<Tok, RuleError> {
    let start = *i;
    *i += 1;
    let mut text = String::new();
    while *i < bytes.len() && bytes[*i] != b'"' {
        if bytes[*i] == b'\\' {
            *i += 1;
            let Some(&esc) = bytes.get(*i) else {
                return Err(RuleError::at(start, "unterminated string literal"));
            };
            match esc {
                b'"' => text.push('"'),
                b'\\' => text.push('\\'),
                b'n' => text.push('\n'),
                b't' => text.push('\t'),
                _ => {
                    return Err(RuleError::at(
                        *i,
                        format!("unsupported escape `\\{}`", char::from(esc)),
                    ));
                }
            }
            *i += 1;
        } else {
            let ch = source[*i..].chars().next().unwrap_or('\0');
            text.push(ch);
            *i += ch.len_utf8();
        }
    }
    if *i >= bytes.len() {
        return Err(RuleError::at(start, "unterminated string literal"));
    }
    *i += 1;
    Ok(Tok::Str(text))
}

fn lex_number(source: &str, bytes: &[u8], i: &mut usize) -> Result<Tok, RuleError> {
    let start = *i;
    while *i < bytes.len() && bytes[*i].is_ascii_digit() {
        *i += 1;
    }
    if bytes.get(*i) == Some(&b'.') && bytes.get(*i + 1).is_some_and(u8::is_ascii_digit) {
        *i += 1;
        while *i < bytes.len() && bytes[*i].is_ascii_digit() {
            *i += 1;
        }
        Ok(Tok::Real(source[start..*i].to_owned()))
    } else {
        let value = source[start..*i]
            .parse::<i64>()
            .map_err(|_| RuleError::at(start, "integer literal out of range"))?;
        Ok(Tok::Int(value))
    }
}

fn lex_one(
    source: &str,
    bytes: &[u8],
    i: &mut usize,
    prev: Option<&Tok>,
) -> Result<Tok, RuleError> {
    let start = *i;
    let tok = match bytes[start] {
        b':' if bytes.get(start + 1) == Some(&b'=') => {
            *i += 2;
            Tok::Assign
        }
        b'!' | b'/' if bytes.get(start + 1) == Some(&b'=') => {
            *i += 2;
            Tok::Ne
        }
        b'<' if bytes.get(start + 1) == Some(&b'=') => {
            *i += 2;
            Tok::Le
        }
        b'>' if bytes.get(start + 1) == Some(&b'=') => {
            *i += 2;
            Tok::Ge
        }
        b'/' if starts_path(bytes, start, prev) => {
            *i += 1;
            while *i < bytes.len() && is_path_char(bytes[*i]) {
                *i += 1;
            }
            Tok::Path(source[start..*i].to_owned())
        }
        b':' | b',' | b'(' | b')' | b'|' | b'=' | b'/' | b'<' | b'>' | b'+' | b'-' | b'*'
        | b'%' | b'^' => {
            *i += 1;
            match bytes[start] {
                b':' => Tok::Colon,
                b',' => Tok::Comma,
                b'(' => Tok::LParen,
                b')' => Tok::RParen,
                b'|' => Tok::Pipe,
                b'=' => Tok::Eq,
                b'/' => Tok::Slash,
                b'<' => Tok::Lt,
                b'>' => Tok::Gt,
                b'+' => Tok::Plus,
                b'-' => Tok::Minus,
                b'*' => Tok::Star,
                b'%' => Tok::Percent,
                _ => Tok::Caret,
            }
        }
        b'"' => return lex_string(source, bytes, i),
        b'$' => {
            *i += 1;
            if bytes.get(*i).is_none_or(|&c| !is_ident_start(c)) {
                return Err(RuleError::at(start, "expected variable name after `$`"));
            }
            while *i < bytes.len() && is_path_char(bytes[*i]) {
                *i += 1;
            }
            Tok::Var(source[start..*i].to_owned())
        }
        b'0'..=b'9' => return lex_number(source, bytes, i),
        c if is_ident_start(c) => {
            while *i < bytes.len() && is_ident_cont(bytes[*i]) {
                *i += 1;
            }
            let word = &source[start..*i];
            if word == "matches" {
                return Err(RuleError::at(
                    start,
                    "matches constraint expressions are not implemented in rules (K15.10)",
                ));
            }
            Tok::Ident(word.to_owned())
        }
        _ => {
            let ch = source[start..].chars().next().unwrap_or('\0');
            return Err(RuleError::at(start, format!("unexpected character `{ch}`")));
        }
    };
    Ok(tok)
}

fn lex(source: &str) -> Result<Vec<Span>, RuleError> {
    let bytes = source.as_bytes();
    let mut i = 0usize;
    let mut out: Vec<Span> = Vec::new();
    while i < bytes.len() {
        if bytes[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if bytes[i] == b'-' && bytes.get(i + 1) == Some(&b'-') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let offset = i;
        let prev = out.last().map(|s| &s.tok);
        let tok = lex_one(source, bytes, &mut i, prev)?;
        out.push(Span { offset, tok });
    }
    Ok(out)
}

struct Parser {
    tokens: Vec<Span>,
    pos: usize,
    end_offset: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Span> {
        self.tokens.get(self.pos)
    }

    fn peek_at(&self, delta: usize) -> Option<&Span> {
        self.tokens.get(self.pos.checked_add(delta)?)
    }

    fn next(&mut self) -> Option<Span> {
        let span = self.tokens.get(self.pos)?.clone();
        self.pos += 1;
        Some(span)
    }

    fn offset(&self) -> usize {
        self.peek().map_or(self.end_offset, |s| s.offset)
    }

    fn enter(&mut self) -> Result<(), RuleError> {
        if self.depth >= MAX_DEPTH {
            return Err(RuleError::at(
                self.offset(),
                "rule expression nesting exceeds limit of 64",
            ));
        }
        self.depth += 1;
        Ok(())
    }

    fn leave(&mut self) {
        self.depth -= 1;
    }

    fn parse_statement(&mut self) -> Result<RuleStatement, RuleError> {
        // Variable declaration (`$x: Type [:= expr]`) or assignment (`$x := expr`).
        if let Some(Span {
            tok: Tok::Var(var), ..
        }) = self.peek().cloned()
        {
            match self.peek_at(1).map(|s| &s.tok) {
                Some(Tok::Assign) => {
                    self.pos += 2;
                    let expr = self.parse_implies()?;
                    return Ok(RuleStatement::Assignment {
                        variable: var,
                        expr,
                    });
                }
                Some(Tok::Colon) => {
                    self.pos += 2;
                    let type_id = self.parse_type_id()?;
                    let value = if matches!(self.peek().map(|s| &s.tok), Some(Tok::Assign)) {
                        self.pos += 1;
                        Some(self.parse_implies()?)
                    } else {
                        None
                    };
                    return Ok(RuleStatement::Declaration {
                        variable: var,
                        type_id,
                        value,
                    });
                }
                _ => {}
            }
        }

        // Optional assertion tag (`Tag: expr`).
        let tag = if let Some(Span {
            tok: Tok::Ident(name),
            ..
        }) = self.peek().cloned()
            && matches!(self.peek_at(1).map(|s| &s.tok), Some(Tok::Colon))
        {
            self.pos += 2;
            Some(name)
        } else {
            None
        };
        let expr = self.parse_implies()?;
        Ok(RuleStatement::Assertion { tag, expr })
    }

    fn parse_type_id(&mut self) -> Result<String, RuleError> {
        let at = self.offset();
        let Some(Span {
            offset,
            tok: Tok::Ident(mut name),
        }) = self.next()
        else {
            return Err(RuleError::at(at, "expected a type identifier"));
        };
        if !name.starts_with(|c: char| c.is_ascii_uppercase()) {
            return Err(RuleError::at(
                offset,
                format!("type identifier `{name}` must start with an uppercase letter"),
            ));
        }
        if matches!(self.peek().map(|s| &s.tok), Some(Tok::Lt)) {
            self.pos += 1;
            name.push('<');
            name.push_str(&self.parse_type_id()?);
            while matches!(self.peek().map(|s| &s.tok), Some(Tok::Comma)) {
                self.pos += 1;
                name.push_str(", ");
                name.push_str(&self.parse_type_id()?);
            }
            if !matches!(self.next().map(|s| s.tok), Some(Tok::Gt)) {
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
        let mut left = self.parse_or()?;
        while matches!(self.peek().map(|s| &s.tok), Some(Tok::Ident(w)) if w == "implies") {
            self.pos += 1;
            let right = self.parse_or()?;
            left = RuleExpr::Binary {
                op: RuleBinaryOp::Implies,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_or(&mut self) -> Result<RuleExpr, RuleError> {
        let mut left = self.parse_xor()?;
        while matches!(self.peek().map(|s| &s.tok), Some(Tok::Ident(w)) if w == "or") {
            self.pos += 1;
            let right = self.parse_xor()?;
            left = RuleExpr::Binary {
                op: RuleBinaryOp::Or,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_xor(&mut self) -> Result<RuleExpr, RuleError> {
        let mut left = self.parse_and()?;
        while matches!(self.peek().map(|s| &s.tok), Some(Tok::Ident(w)) if w == "xor") {
            self.pos += 1;
            let right = self.parse_and()?;
            left = RuleExpr::Binary {
                op: RuleBinaryOp::Xor,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<RuleExpr, RuleError> {
        let mut left = self.parse_not()?;
        while matches!(self.peek().map(|s| &s.tok), Some(Tok::Ident(w)) if w == "and") {
            self.pos += 1;
            let right = self.parse_not()?;
            left = RuleExpr::Binary {
                op: RuleBinaryOp::And,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_not(&mut self) -> Result<RuleExpr, RuleError> {
        if matches!(self.peek().map(|s| &s.tok), Some(Tok::Ident(w)) if w == "not") {
            self.pos += 1;
            self.enter()?;
            let expr = self.parse_not();
            self.leave();
            return Ok(RuleExpr::Unary {
                op: RuleUnaryOp::Not,
                expr: Box::new(expr?),
            });
        }
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> Result<RuleExpr, RuleError> {
        let left = self.parse_additive()?;
        let op = match self.peek().map(|s| &s.tok) {
            Some(Tok::Eq) => RuleBinaryOp::Eq,
            Some(Tok::Ne) => RuleBinaryOp::Ne,
            Some(Tok::Lt) => RuleBinaryOp::Lt,
            Some(Tok::Le) => RuleBinaryOp::Le,
            Some(Tok::Gt) => RuleBinaryOp::Gt,
            Some(Tok::Ge) => RuleBinaryOp::Ge,
            _ => return Ok(left),
        };
        self.pos += 1;
        let right = self.parse_additive()?;
        Ok(RuleExpr::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        })
    }

    fn parse_additive(&mut self) -> Result<RuleExpr, RuleError> {
        let mut left = self.parse_multiplicative()?;
        loop {
            let op = match self.peek().map(|s| &s.tok) {
                Some(Tok::Plus) => RuleBinaryOp::Add,
                Some(Tok::Minus) => RuleBinaryOp::Sub,
                _ => break,
            };
            self.pos += 1;
            let right = self.parse_multiplicative()?;
            left = RuleExpr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_multiplicative(&mut self) -> Result<RuleExpr, RuleError> {
        let mut left = self.parse_power()?;
        loop {
            let op = match self.peek().map(|s| &s.tok) {
                Some(Tok::Star) => RuleBinaryOp::Mul,
                Some(Tok::Slash) => RuleBinaryOp::Div,
                Some(Tok::Percent) => RuleBinaryOp::Mod,
                _ => break,
            };
            self.pos += 1;
            let right = self.parse_power()?;
            left = RuleExpr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_power(&mut self) -> Result<RuleExpr, RuleError> {
        let base = self.parse_unary()?;
        if matches!(self.peek().map(|s| &s.tok), Some(Tok::Caret)) {
            self.pos += 1;
            self.enter()?;
            let exp = self.parse_power();
            self.leave();
            return Ok(RuleExpr::Binary {
                op: RuleBinaryOp::Pow,
                left: Box::new(base),
                right: Box::new(exp?),
            });
        }
        Ok(base)
    }

    fn parse_unary(&mut self) -> Result<RuleExpr, RuleError> {
        if matches!(self.peek().map(|s| &s.tok), Some(Tok::Minus)) {
            self.pos += 1;
            self.enter()?;
            let expr = self.parse_unary();
            self.leave();
            return Ok(RuleExpr::Unary {
                op: RuleUnaryOp::Neg,
                expr: Box::new(expr?),
            });
        }
        self.parse_primary()
    }

    fn parse_quantifier(&mut self, universal: bool) -> Result<RuleExpr, RuleError> {
        let at = self.offset();
        let Some(Span {
            tok: Tok::Var(variable),
            ..
        }) = self.next()
        else {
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
        let domain = self.parse_primary()?;
        if matches!(self.peek().map(|s| &s.tok), Some(Tok::Pipe)) {
            self.pos += 1;
        }
        let body = self.parse_implies();
        self.leave();
        let body = Box::new(body?);
        let domain = Box::new(domain);
        Ok(if universal {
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
                let inner = self.parse_implies();
                self.leave();
                let inner = inner?;
                if !matches!(self.next().map(|s| s.tok), Some(Tok::RParen)) {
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
                _ if matches!(self.peek().map(|s| &s.tok), Some(Tok::LParen)) => {
                    self.pos += 1;
                    self.enter()?;
                    let mut args = Vec::new();
                    if !matches!(self.peek().map(|s| &s.tok), Some(Tok::RParen)) {
                        args.push(self.parse_implies()?);
                        while matches!(self.peek().map(|s| &s.tok), Some(Tok::Comma)) {
                            self.pos += 1;
                            args.push(self.parse_implies()?);
                        }
                    }
                    self.leave();
                    if !matches!(self.next().map(|s| s.tok), Some(Tok::RParen)) {
                        return Err(RuleError::at(
                            self.offset(),
                            "expected `)` after function arguments",
                        ));
                    }
                    Ok(RuleExpr::Call { name: word, args })
                }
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
        tokens,
        pos: 0,
        end_offset: source.len(),
        depth: 0,
    };
    let mut statements = Vec::new();
    while parser.peek().is_some() {
        statements.push(parser.parse_statement()?);
    }
    Ok(statements)
}
