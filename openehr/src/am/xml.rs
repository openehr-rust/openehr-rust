//! A minimal, bounded XML reader for OPT 1.4 (`K15.53`): elements, attributes,
//! text, `CDATA`, comments, processing instructions, and the entities XML itself
//! defines. A document type declaration is refused, so no entity is ever expanded
//! into something longer than it was written.

use crate::am::opt14::Opt14Error;
use std::collections::BTreeMap;

const MAX_XML_DEPTH: usize = 64;

/// One element. Names are local: the namespace prefix is dropped.
pub(super) struct XmlNode {
    pub(super) name: String,
    pub(super) offset: usize,
    /// By name, without its prefix. A namespace declaration is not one.
    pub(super) attrs: BTreeMap<String, String>,
    pub(super) children: Vec<Self>,
    pub(super) text: String,
}

impl XmlNode {
    pub(super) fn child(&self, name: &str) -> Option<&Self> {
        self.children.iter().find(|c| c.name == name)
    }

    pub(super) fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Self> {
        self.children.iter().filter(move |c| c.name == name)
    }

    /// `xsi:type`, without the prefix of the type itself.
    pub(super) fn xsi_type(&self) -> Option<&str> {
        self.attrs.get("type").map(|name| strip_prefix(name.trim()))
    }
}

/// Reads a whole document into its root element.
pub(super) fn parse(source: &str) -> Result<XmlNode, Opt14Error> {
    XmlParser::new(source).parse_document()
}

/// Holds the text still to be read, and not a position in it: each step can only
/// shorten it, so every loop here ends.
struct XmlParser<'a> {
    size: usize,
    rest: &'a str,
}

impl<'a> XmlParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            size: src.len(),
            rest: src.strip_prefix('\u{feff}').unwrap_or(src),
        }
    }

    fn pos(&self) -> usize {
        self.size - self.rest.len()
    }

    fn error(&self, reason: impl Into<String>) -> Opt14Error {
        Opt14Error::at(self.pos(), reason)
    }

    fn skip_space(&mut self) {
        self.rest = self.rest.trim_start();
    }

    /// Reads `token`, where it comes next.
    fn take(&mut self, token: &str) -> bool {
        let after = self.rest.strip_prefix(token);
        self.rest = after.unwrap_or(self.rest);
        after.is_some()
    }

    /// The text before the next `mark` and after it.
    fn split(&self, mark: &str, what: &str) -> Result<(&'a str, &'a str), Opt14Error> {
        self.rest
            .split_once(mark)
            .ok_or_else(|| self.error(format!("unterminated {what}")))
    }

    fn parse_document(mut self) -> Result<XmlNode, Opt14Error> {
        self.skip_misc()?;
        let root = self.parse_element(0)?;
        self.skip_misc()?;
        if !self.rest.is_empty() {
            return Err(self.error("unexpected trailing content after root element"));
        }
        Ok(root)
    }

    /// White space, comments and processing instructions.
    fn skip_misc(&mut self) -> Result<(), Opt14Error> {
        loop {
            self.skip_space();
            if self.rest.starts_with("<?") {
                self.rest = self.split("?>", "XML processing instruction")?.1;
            } else if self.rest.starts_with("<!--") {
                self.rest = self.split("-->", "XML comment")?.1;
            } else if self.rest.starts_with("<!DOCTYPE") {
                return Err(self.error("a document type declaration is not read"));
            } else {
                return Ok(());
            }
        }
    }

    fn parse_element(&mut self, depth: usize) -> Result<XmlNode, Opt14Error> {
        if depth > MAX_XML_DEPTH {
            return Err(self.error(format!(
                "XML nesting exceeds maximum depth of {MAX_XML_DEPTH}"
            )));
        }
        let offset = self.pos();
        if self.rest.starts_with("</") || !self.take("<") {
            return Err(self.error("expected opening XML tag"));
        }
        let name = strip_prefix(self.read_name()?).to_owned();
        let mut node = XmlNode {
            attrs: self.read_attrs()?,
            name,
            offset,
            children: Vec::new(),
            text: String::new(),
        };
        if self.take("/>") {
            return Ok(node);
        }
        if !self.take(">") {
            return Err(self.error("expected `>` or `/>` to close tag"));
        }

        while !self.rest.is_empty() {
            if self.rest.starts_with("<!--") {
                self.rest = self.split("-->", "XML comment")?.1;
            } else if self.rest.starts_with("<?") {
                self.rest = self.split("?>", "XML processing instruction")?.1;
            } else if self.rest.starts_with("<![CDATA[") {
                let (section, after) = self.split("]]>", "CDATA section")?;
                let section = section.strip_prefix("<![CDATA[").unwrap_or(section);
                node.text.push_str(&line_ends(section));
                self.rest = after;
            } else if self.take("</") {
                let close = strip_prefix(self.read_name()?);
                self.skip_space();
                if !self.take(">") {
                    return Err(self.error("expected `>` in closing tag"));
                }
                if close != node.name {
                    return Err(Opt14Error::at(
                        offset,
                        format!("mismatched closing tag `</{close}>` for `<{}>`", node.name),
                    ));
                }
                return Ok(node);
            } else if self.rest.starts_with('<') {
                node.children.push(self.parse_element(depth + 1)?);
            } else {
                let end = self.rest.find('<').unwrap_or(self.rest.len());
                let (raw, after) = self.rest.split_at(end);
                node.text.push_str(&decode_entities(raw, self.pos())?);
                self.rest = after;
            }
        }
        Err(Opt14Error::at(
            offset,
            format!("unclosed XML element `<{}>`", node.name),
        ))
    }

    fn read_name(&mut self) -> Result<&'a str, Opt14Error> {
        let named = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '.');
        let after = self.rest.trim_start_matches(named);
        let name = &self.rest[..self.rest.len() - after.len()];
        if name.is_empty() {
            return Err(self.error("expected XML name"));
        }
        self.rest = after;
        Ok(name)
    }

    fn read_attrs(&mut self) -> Result<BTreeMap<String, String>, Opt14Error> {
        let mut attrs = BTreeMap::new();
        loop {
            self.skip_space();
            if self.rest.is_empty() || self.rest.starts_with('>') || self.rest.starts_with("/>") {
                return Ok(attrs);
            }
            let key = self.read_name()?;
            self.skip_space();
            if !self.take("=") {
                return Err(self.error("expected `=` after attribute name"));
            }
            self.skip_space();
            let quote = if self.take("'") {
                "'"
            } else if self.take("\"") {
                "\""
            } else {
                return Err(self.error("expected quoted attribute value"));
            };
            let start = self.pos();
            let (raw, after) = self.split(quote, "attribute value")?;
            let value = decode_entities(raw, start)?;
            self.rest = after;
            // A namespace declaration says nothing this reader uses.
            if key == "xmlns" || key.starts_with("xmlns:") {
                continue;
            }
            if attrs.insert(strip_prefix(key).to_owned(), value).is_some() {
                return Err(Opt14Error::at(
                    start,
                    format!("attribute `{key}` is given twice"),
                ));
            }
        }
    }
}

fn strip_prefix(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, local)| local)
}

/// `raw` with its references read. `start` is where it begins in the document.
fn decode_entities(raw: &str, start: usize) -> Result<String, Opt14Error> {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some((before, reference)) = rest.split_once('&') {
        out.push_str(&line_ends(before));
        let at = start + raw.len() - reference.len() - 1;
        let Some((entity, after)) = reference.split_once(';') else {
            return Err(Opt14Error::at(at, "unterminated XML entity reference"));
        };
        out.push(match entity {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            other => numbered(other)
                .ok_or_else(|| Opt14Error::at(at, format!("unsupported XML entity `&{other};`")))?,
        });
        rest = after;
    }
    out.push_str(&line_ends(rest));
    Ok(out)
}

/// The character `#13` or `#xD` names, if XML allows it in a document.
fn numbered(entity: &str) -> Option<char> {
    let number = entity.strip_prefix('#')?;
    let (digits, radix) = match number.strip_prefix('x') {
        Some(hexadecimal) => (hexadecimal, 16),
        None => (number, 10),
    };
    // `from_str_radix` would take a sign.
    if !digits.starts_with(|c: char| c.is_digit(radix)) {
        return None;
    }
    let c = char::from_u32(u32::from_str_radix(digits, radix).ok()?)?;
    let allowed =
        matches!(c, '\t' | '\n' | '\r') || (c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}'));
    allowed.then_some(c)
}

/// XML reads every line end as a line feed. A carriage return that is meant is
/// written `&#13;`.
fn line_ends(raw: &str) -> String {
    raw.replace("\r\n", "\n").replace('\r', "\n")
}
