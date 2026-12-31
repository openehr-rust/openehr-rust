//! The `definition` of an ADL 1.4 archetype, read into AOM2 (`K15.52`).
//!
//! cADL 1.4 looks like cADL 2, and a reader for the one accepts much of the other
//! and changes what it means:
//!
//! - An object under a container that states no `occurrences` is there exactly
//!   once: "the default occurrences, if none is mentioned, is `{1..1}`". AOM2
//!   infers a lower bound of 0.
//! - Under a single-valued attribute `occurrences` says nothing that `existence`
//!   does not, but for `{0}`.
//! - `{*}` allows anything.
//! - Codes, quantities and ordinals have a syntax of their own
//!   ([`crate::am::profile14`]).
//!
//! An `existence` that is not stated is left to the Reference Model, though the
//! text says it is `{1..1}`. `K15.52` declares that departure and says why.

use crate::am::cadl::{
    CadlError, MAX_NESTING, built, consume_symbol_if, expect_attribute_name,
    expect_contained_regexp, expect_node_id, expect_progress, expect_rm_type_id,
    expect_signed_integer, expect_symbol, expect_word, finish_contained_regexp, parse_cardinality,
    parse_existence, parse_inline_primitive, parse_integer_interval, parse_multiplicity,
    parse_real_interval, peek_keyword, starts_inline_primitive, unwrapped_primitive_object,
};
use crate::am::cadl_lexer::{Lexer, Token};
use crate::am::constraint::{
    ArchetypeSlot, CAttribute, CComplexObject, CComplexObjectProxy, CObject, CPrimitive,
    PrimitiveValue,
};
use crate::am::multiplicity::MultiplicityInterval;
use crate::am::profile14;
use crate::am::rm_containers::is_container;
use crate::error::ParseError;

/// Reads a `definition` section. What the conversion changed is added to `notes`.
pub(super) fn parse_definition(
    source: &str,
    notes: &mut Vec<String>,
) -> Result<CComplexObject, CadlError> {
    let mut reader = Reader {
        lexer: Lexer::new(source),
        notes,
    };
    let at = reader.lexer.offset();
    let node = reader.node(true)?;
    let root = reader.complex(at, node)?;
    if !reader.lexer.at_end() {
        return Err(reader.refuse("unexpected content after the definition's root object"));
    }
    Ok(root)
}

struct Reader<'a, 'n> {
    lexer: Lexer<'a>,
    notes: &'n mut Vec<String>,
}

/// What every object states before its body.
struct NodeHead {
    rm_type_name: String,
    node_id: Option<String>,
    occurrences: Option<MultiplicityInterval>,
}

fn at_err(offset: usize) -> impl FnOnce(ParseError) -> CadlError {
    move |error| CadlError::at(offset, error.to_string())
}

impl Reader<'_, '_> {
    fn refuse(&self, reason: impl Into<String>) -> CadlError {
        CadlError::at(self.lexer.offset(), reason)
    }

    fn note(&mut self, change: &str) {
        if !self.notes.iter().any(|said| said == change) {
            self.notes.push(change.to_owned());
        }
    }

    /// `matches`, `is_in` or `∈`.
    fn matches(&mut self) -> bool {
        let found = ["matches", "is_in", "∈"]
            .iter()
            .any(|word| peek_keyword(&mut self.lexer, word));
        if found {
            self.lexer.next();
        }
        found
    }

    /// `<keyword> matches { … }`, where the keyword comes next.
    fn stated<T>(
        &mut self,
        keyword: &str,
        read: impl FnOnce(&mut Lexer<'_>) -> Result<T, CadlError>,
    ) -> Result<Option<T>, CadlError> {
        if !peek_keyword(&mut self.lexer, keyword) {
            return Ok(None);
        }
        self.lexer.next();
        if !self.matches() {
            return Err(self.refuse(format!("expected `matches` after `{keyword}`")));
        }
        expect_symbol(&mut self.lexer, '{')?;
        let value = read(&mut self.lexer)?;
        expect_symbol(&mut self.lexer, '}')?;
        Ok(Some(value))
    }

    /// `{*}`, whose `{` has been read.
    fn any(&mut self) -> Result<bool, CadlError> {
        let any = consume_symbol_if(&mut self.lexer, '*');
        if any {
            expect_symbol(&mut self.lexer, '}')?;
        }
        Ok(any)
    }

    fn node(&mut self, is_root: bool) -> Result<NodeHead, CadlError> {
        let rm_type_name = expect_rm_type_id(&mut self.lexer)?;
        let node_id = if consume_symbol_if(&mut self.lexer, '[') {
            let code = expect_node_id(&mut self.lexer)?;
            expect_symbol(&mut self.lexer, ']')?;
            Some(code)
        } else {
            None
        };
        let stated = self.stated("occurrences", parse_multiplicity)?;
        Ok(NodeHead {
            rm_type_name,
            node_id,
            occurrences: stated.or(is_root.then_some(MultiplicityInterval::MANDATORY)),
        })
    }

    fn complex(&mut self, at: usize, node: NodeHead) -> Result<CComplexObject, CadlError> {
        let mut attributes = Vec::new();
        if self.matches() {
            expect_symbol(&mut self.lexer, '{')?;
            if !self.any()? {
                while !consume_symbol_if(&mut self.lexer, '}') {
                    attributes.push(self.attribute(&node.rm_type_name)?);
                }
            }
        }
        let object = CComplexObject::new(
            node.rm_type_name,
            node.node_id,
            node.occurrences,
            attributes,
        );
        built(at, "C_COMPLEX_OBJECT", object)
    }

    fn attribute(&mut self, owner: &str) -> Result<CAttribute, CadlError> {
        self.lexer.skip_trivia();
        let at = self.lexer.offset();
        let name = expect_word(&mut self.lexer, "an attribute name")?;
        expect_attribute_name(at, &name)?;
        let existence = self.stated("existence", parse_existence)?;
        let cardinality = self.stated("cardinality", parse_cardinality)?;
        let container = cardinality.is_some() || is_container(owner, &name);
        let children = if self.matches() {
            self.values(container)?
        } else {
            Vec::new()
        };
        let attribute = match cardinality {
            Some(cardinality) => CAttribute::container(&name, existence, cardinality, children),
            None if container => CAttribute::multiple(&name, existence, children),
            None => CAttribute::single(&name, existence, children),
        };
        built(at, &format!("C_ATTRIBUTE `{name}`"), attribute)
    }

    /// What stands in the braces after an attribute.
    fn values(&mut self, container: bool) -> Result<Vec<CObject>, CadlError> {
        self.lexer.skip_trivia();
        let at = self.lexer.offset();
        let malformed = |()| CadlError::at(at, "an expression has no closing delimiter");
        if let Some(pattern) = self.lexer.try_read_contained_regexp().map_err(malformed)? {
            let list = vec![pattern.to_owned()];
            let assumed = finish_contained_regexp(&mut self.lexer)?.map(PrimitiveValue::Text);
            let constraint = CPrimitive::String { list };
            return Ok(vec![unwrapped_primitive_object(constraint, assumed)]);
        }
        expect_symbol(&mut self.lexer, '{')?;
        if self.any()? {
            return Ok(Vec::new());
        }
        if self.lexer.depth >= MAX_NESTING {
            return Err(self.refuse(format!("objects nested more than {MAX_NESTING} deep")));
        }
        self.lexer.depth += 1;
        let mut children = Vec::new();
        while !consume_symbol_if(&mut self.lexer, '}') {
            self.lexer.skip_trivia();
            let at = self.lexer.offset();
            let alternatives = self.object()?;
            expect_progress(at, self.lexer.offset(), "an object")?;
            // Alternatives share one count, which only a single-valued attribute
            // keeps for them.
            if container && alternatives.len() > 1 {
                return Err(CadlError::at(
                    at,
                    "a list of values under a container attribute is not converted (K15.9)",
                ));
            }
            for child in alternatives {
                children.push(counted(at, child, container)?);
            }
        }
        self.lexer.depth -= 1;
        Ok(children)
    }

    /// One object, as the alternatives that together say the same.
    fn object(&mut self) -> Result<Vec<CObject>, CadlError> {
        let at = self.lexer.offset();
        if matches!(self.lexer.peek(), Some(Token::Symbol('['))) {
            return self.codes(at).map(|one| vec![one]);
        }
        if self.starts_ordinal() {
            return self.ordinals(at);
        }
        if starts_inline_primitive(&mut self.lexer) {
            if let Some(open) = self.open_list() {
                return Ok(vec![open]);
            }
            let (constraint, assumed) = parse_inline_primitive(&mut self.lexer, None)?;
            return Ok(vec![unwrapped_primitive_object(constraint, assumed)]);
        }
        if peek_keyword(&mut self.lexer, "allow_archetype") {
            self.lexer.next();
            return self.slot(at).map(|one| vec![one]);
        }
        if peek_keyword(&mut self.lexer, "use_node") {
            self.lexer.next();
            let node = self.node(false)?;
            let path = self.lexer.read_raw_path();
            let Some(target) = path.filter(|path| path.starts_with('/')) else {
                return Err(self.refuse("expected the path of the node to use"));
            };
            let proxy =
                CComplexObjectProxy::new(node.rm_type_name, node.node_id, node.occurrences, target);
            return built(at, "C_COMPLEX_OBJECT_PROXY", proxy).map(|one| vec![CObject::Proxy(one)]);
        }
        if let Some(name) = self.domain_type() {
            return self.domain(at, &name);
        }
        let node = self.node(false)?;
        self.complex(at, node)
            .map(|one| vec![CObject::Complex(one)])
    }

    /// The name in `C_DV_QUANTITY <`, where that comes next. `DV_INTERVAL<` opens a
    /// type parameter.
    fn domain_type(&mut self) -> Option<String> {
        let mut ahead = self.lexer.clone();
        match ahead.next() {
            Some(Token::Word(name))
                if name.starts_with("C_") && matches!(ahead.peek(), Some(Token::Symbol('<'))) =>
            {
                self.lexer = ahead;
                Some(name)
            }
            _ => None,
        }
    }

    /// `{"a", ...}`: any string will do, and these are suggestions.
    fn open_list(&mut self) -> Option<CObject> {
        let mut ahead = self.lexer.clone();
        while let Some(Token::Str(_)) = ahead.next() {
            if !consume_symbol_if(&mut ahead, ',') {
                return None;
            }
            if matches!(ahead.peek(), Some(Token::DotDot)) {
                ahead.next();
                // The third dot is a word of its own.
                ahead.next();
                self.lexer = ahead;
                self.note("an open list of strings allows any, and its suggestions are left out");
                let list = Vec::new();
                return Some(unwrapped_primitive_object(
                    CPrimitive::String { list },
                    None,
                ));
            }
        }
        None
    }

    /// `[local::at0001, at0002; at0001]`, or `[ac0001]`.
    fn codes(&mut self, at: usize) -> Result<CObject, CadlError> {
        let text = self.bracketed()?;
        let (allowed, assumed) = match text.split_once(';') {
            Some((allowed, _)) => (allowed, true),
            None => (text.as_str(), false),
        };
        if assumed {
            self.leaves_out_assumed();
        }
        let Some((terminology, codes)) = allowed.split_once("::") else {
            if !allowed.starts_with("ac") {
                return Err(CadlError::at(
                    at,
                    format!("`[{allowed}]` names neither a terminology nor a constraint"),
                ));
            }
            let constraint = CPrimitive::TerminologyCode {
                constraint: Some(allowed.to_owned()),
                constraint_status: None,
            };
            return Ok(unwrapped_primitive_object(constraint, None));
        };
        let codes = codes.split(',').filter(|code| !code.is_empty());
        let codes = codes.map(str::to_owned).collect();
        profile14::code_phrase(Some(terminology.to_owned()), codes)
            .and_then(|phrase| profile14::object("CODE_PHRASE", phrase))
            .map_err(at_err(at))
    }

    fn bracketed(&mut self) -> Result<String, CadlError> {
        self.lexer
            .read_bracketed()
            .ok_or_else(|| self.refuse("expected a code in `[…]`"))
    }

    /// One code, as `(terminology, code)`.
    fn code(&mut self) -> Result<(String, String), CadlError> {
        let at = self.lexer.offset();
        let text = self.bracketed()?;
        match text.split_once("::") {
            Some((terminology, code)) if !code.contains(',') => {
                Ok((terminology.to_owned(), code.to_owned()))
            }
            _ => Err(CadlError::at(at, format!("`[{text}]` is not one code"))),
        }
    }

    fn leaves_out_assumed(&mut self) {
        self.note("left out the assumed value of a domain type, which constrains no record");
    }

    /// Whether `1|[local::at0001]` comes next.
    fn starts_ordinal(&mut self) -> bool {
        let mut ahead = self.lexer.clone();
        consume_symbol_if(&mut ahead, '-');
        matches!(ahead.next(), Some(Token::Integer(_)))
            && consume_symbol_if(&mut ahead, '|')
            && matches!(ahead.peek(), Some(Token::Symbol('[')))
    }

    /// `1|[local::at0001], 2|[local::at0002]; 1`.
    fn ordinals(&mut self, at: usize) -> Result<Vec<CObject>, CadlError> {
        let mut all = Vec::new();
        loop {
            let list = vec![expect_signed_integer(&mut self.lexer)?];
            expect_symbol(&mut self.lexer, '|')?;
            let (terminology, code) = self.code()?;
            let value = CPrimitive::Integer { list, range: None };
            let one = profile14::ordinal(value, terminology, code)
                .and_then(|one| profile14::object("DV_ORDINAL", one));
            all.push(one.map_err(at_err(at))?);
            if !consume_symbol_if(&mut self.lexer, ',') {
                break;
            }
        }
        if consume_symbol_if(&mut self.lexer, ';') {
            expect_signed_integer(&mut self.lexer)?;
            self.leaves_out_assumed();
        }
        Ok(all)
    }

    /// A constraint type of the openEHR profile, written in ODIN: `C_… < … >`.
    fn domain(&mut self, at: usize, name: &str) -> Result<Vec<CObject>, CadlError> {
        if name != "C_DV_QUANTITY" {
            return Err(CadlError::at(
                at,
                format!("the domain type `{name}` is not converted (K15.9)"),
            ));
        }
        let (mut property, mut listed) = (None, Vec::new());
        self.fields(|reader, field| {
            match field {
                "property" => property = Some(reader.code()?),
                "list" => listed = reader.quantities()?,
                "assumed_value" => {
                    reader.skip_value()?;
                    reader.leaves_out_assumed();
                }
                _ => return Ok(false),
            }
            Ok(true)
        })?;
        if !listed.is_empty() {
            if property.is_some() {
                self.note("left out the `property` of units that are listed");
            }
            return Ok(listed);
        }
        let units = property.map_or_else(
            || Ok(Vec::new()),
            |(terminology, code)| profile14::any_unit_of(&terminology, &code),
        );
        units
            .and_then(|units| profile14::object("DV_QUANTITY", units))
            .map(|one| vec![one])
            .map_err(at_err(at))
    }

    /// `< name = <…> … >`. `read` takes what stands in the inner brackets, and
    /// answers whether it knows the name.
    fn fields(
        &mut self,
        mut read: impl FnMut(&mut Self, &str) -> Result<bool, CadlError>,
    ) -> Result<(), CadlError> {
        expect_symbol(&mut self.lexer, '<')?;
        while !consume_symbol_if(&mut self.lexer, '>') {
            self.lexer.skip_trivia();
            let at = self.lexer.offset();
            let name = expect_word(&mut self.lexer, "an attribute name")?;
            expect_symbol(&mut self.lexer, '=')?;
            expect_symbol(&mut self.lexer, '<')?;
            if consume_symbol_if(&mut self.lexer, '>') {
                continue;
            }
            if !read(self, &name)? {
                return Err(CadlError::at(
                    at,
                    format!("`{name}` is not known here, and could be a constraint (K15.9)"),
                ));
            }
            expect_symbol(&mut self.lexer, '>')?;
        }
        Ok(())
    }

    /// `["1"] = < units = <"mm[Hg]"> magnitude = <|0.0..<1000.0|> > …`
    fn quantities(&mut self) -> Result<Vec<CObject>, CadlError> {
        let mut all = Vec::new();
        while matches!(self.lexer.peek(), Some(Token::Symbol('['))) {
            let at = self.lexer.offset();
            self.bracketed()?;
            expect_symbol(&mut self.lexer, '=')?;
            let (mut units, mut magnitude, mut precision) = (None, None, None);
            self.fields(|reader, field| {
                match field {
                    "units" => {
                        let at = reader.lexer.offset();
                        let Some(Token::Str(text)) = reader.lexer.next() else {
                            return Err(CadlError::at(at, "expected the units, a string"));
                        };
                        units = Some(text);
                    }
                    "magnitude" => magnitude = Some(parse_real_interval(&mut reader.lexer)?),
                    "precision" => precision = Some(parse_integer_interval(&mut reader.lexer)?),
                    _ => return Ok(false),
                }
                Ok(true)
            })?;
            let units = units.ok_or_else(|| CadlError::at(at, "a quantity states no units"))?;
            let one = profile14::quantity(units, magnitude, precision)
                .and_then(|one| profile14::object("DV_QUANTITY", one));
            all.push(one.map_err(at_err(at))?);
        }
        Ok(all)
    }

    /// Passes over a value, up to the `>` that closes it.
    fn skip_value(&mut self) -> Result<(), CadlError> {
        let mut open = 0_usize;
        loop {
            match self.lexer.peek() {
                Some(Token::Symbol('<')) => open += 1,
                Some(Token::Symbol('>')) if open == 0 => return Ok(()),
                Some(Token::Symbol('>')) => open -= 1,
                Some(_) => {}
                None => return Err(self.refuse("a value is not closed")),
            }
            self.lexer.next();
        }
    }

    /// `allow_archetype CLUSTER[at0001] matches { include … exclude … }`.
    fn slot(&mut self, at: usize) -> Result<CObject, CadlError> {
        let node = self.node(false)?;
        let Some(code) = node.node_id else {
            return Err(CadlError::at(
                at,
                "a slot has no code, which AOM2 requires (K15.9)",
            ));
        };
        let slot = ArchetypeSlot::new(node.rm_type_name, code, node.occurrences);
        let slot = built(at, "ARCHETYPE_SLOT", slot)?;
        let (mut includes, mut excludes) = (Vec::new(), Vec::new());
        if self.matches() {
            expect_symbol(&mut self.lexer, '{')?;
            if !self.any()? {
                let mut including = None;
                while !consume_symbol_if(&mut self.lexer, '}') {
                    if peek_keyword(&mut self.lexer, "include") {
                        including = Some(true);
                        self.lexer.next();
                    } else if peek_keyword(&mut self.lexer, "exclude") {
                        including = Some(false);
                        self.lexer.next();
                    } else {
                        self.lexer.skip_trivia();
                        let at = self.lexer.offset();
                        let assertion = self.assertion()?;
                        expect_progress(at, self.lexer.offset(), "an assertion")?;
                        match including {
                            Some(true) => includes.push(assertion),
                            Some(false) => excludes.push(assertion),
                            None => {
                                return Err(self.refuse("expected `include` or `exclude`"));
                            }
                        }
                    }
                }
            }
        }
        let slot = profile14::slot(slot, includes, excludes, |change| self.note(change));
        Ok(CObject::Slot(slot))
    }

    /// `archetype_id/value matches {/…/}`. One about something else is kept, and is
    /// reported unchecked when the slot is filled (`K15.46`).
    fn assertion(&mut self) -> Result<String, CadlError> {
        let Some(subject) = self.lexer.read_raw_path() else {
            return Err(self.refuse("expected an assertion"));
        };
        if !self.matches() {
            return Err(self.refuse(format!(
                "expected `matches` after `{subject}`: no other assertion is read (K15.10)"
            )));
        }
        let pattern = expect_contained_regexp(&mut self.lexer, "in the assertion of a slot")?;
        finish_contained_regexp(&mut self.lexer)?;
        Ok(format!("{subject} matches {{{pattern}}}"))
    }
}

/// Gives an object the count ADL 1.4 says it has.
fn counted(at: usize, mut object: CObject, container: bool) -> Result<CObject, CadlError> {
    // A `use_node` that states none has its target's.
    let slot = match &mut object {
        CObject::Complex(o) => &mut o.occurrences,
        CObject::Primitive(o) => &mut o.occurrences,
        CObject::Slot(o) => &mut o.occurrences,
        // Only a template has the other.
        CObject::Proxy(_) | CObject::ArchetypeRoot(_) => return Ok(object),
    };
    if container {
        slot.get_or_insert(MultiplicityInterval::MANDATORY);
    } else if let Some(count) = slot {
        match count.upper() {
            Some(0) => {}
            Some(1) => *slot = None,
            _ => {
                return Err(CadlError::at(
                    at,
                    "a single-valued attribute holds at most one object (VACSO)",
                ));
            }
        }
    }
    Ok(object)
}
