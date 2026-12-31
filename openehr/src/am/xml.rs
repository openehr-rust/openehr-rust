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

struct XmlParser<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> XmlParser<'a> {
    fn new(src: &'a str) -> Self {
        let pos = usize::from(src.starts_with('\u{feff}')) * 3;
        Self { src, pos }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn parse_document(mut self) -> Result<XmlNode, Opt14Error> {
        self.skip_misc()?;
        let root = self.parse_element(0)?;
        self.skip_misc()?;
        if !self.rest().is_empty() {
            return Err(Opt14Error::at(
                self.pos,
                "unexpected trailing content after root element",
            ));
        }
        Ok(root)
    }

    fn skip_misc(&mut self) -> Result<(), Opt14Error> {
        loop {
            let trimmed_len = self.rest().len() - self.rest().trim_start().len();
            self.pos += trimmed_len;
            if self.rest().starts_with("<?") {
                let Some(end) = self.rest().find("?>") else {
                    return Err(Opt14Error::at(
                        self.pos,
                        "unterminated XML processing instruction",
                    ));
                };
                self.pos += end + 2;
            } else if self.rest().starts_with("<!--") {
                let Some(end) = self.rest().find("-->") else {
                    return Err(Opt14Error::at(self.pos, "unterminated XML comment"));
                };
                self.pos += end + 3;
            } else if self.rest().starts_with("<!DOCTYPE") {
                return Err(Opt14Error::at(
                    self.pos,
                    "a document type declaration is not read",
                ));
            } else {
                return Ok(());
            }
        }
    }

    fn parse_element(&mut self, depth: usize) -> Result<XmlNode, Opt14Error> {
        if depth > MAX_XML_DEPTH {
            return Err(Opt14Error::at(
                self.pos,
                format!("XML nesting exceeds maximum depth of {MAX_XML_DEPTH}"),
            ));
        }
        let offset = self.pos;
        if !self.rest().starts_with('<') || self.rest().starts_with("</") {
            return Err(Opt14Error::at(self.pos, "expected opening XML tag"));
        }
        self.pos += 1;
        let raw_name = self.read_name()?;
        let name = strip_prefix(&raw_name).to_owned();
        let attrs = self.read_attrs()?;

        if self.rest().starts_with("/>") {
            self.pos += 2;
            return Ok(XmlNode {
                name,
                offset,
                attrs,
                children: Vec::new(),
                text: String::new(),
            });
        }
        if !self.rest().starts_with('>') {
            return Err(Opt14Error::at(
                self.pos,
                "expected `>` or `/>` to close tag",
            ));
        }
        self.pos += 1;

        let mut children = Vec::new();
        let mut text = String::new();
        loop {
            if self.rest().is_empty() {
                return Err(Opt14Error::at(
                    offset,
                    format!("unclosed XML element `<{name}>`"),
                ));
            }
            if self.rest().starts_with("<!--") || self.rest().starts_with("<?") {
                self.skip_misc()?;
            } else if let Some(section) = self.rest().strip_prefix("<![CDATA[") {
                let Some(end) = section.find("]]>") else {
                    return Err(Opt14Error::at(self.pos, "unterminated CDATA section"));
                };
                text.push_str(&line_ends(&section[..end]));
                self.pos += "<![CDATA[".len() + end + "]]>".len();
            } else if self.rest().starts_with("</") {
                self.pos += 2;
                let close_raw = self.read_name()?;
                let close_name = strip_prefix(&close_raw);
                let ws = self.rest().len() - self.rest().trim_start().len();
                self.pos += ws;
                if !self.rest().starts_with('>') {
                    return Err(Opt14Error::at(self.pos, "expected `>` in closing tag"));
                }
                self.pos += 1;
                if close_name != name {
                    return Err(Opt14Error::at(
                        offset,
                        format!("mismatched closing tag `</{close_name}>` for `<{name}>`"),
                    ));
                }
                return Ok(XmlNode {
                    name,
                    offset,
                    attrs,
                    children,
                    text,
                });
            } else if self.rest().starts_with('<') {
                children.push(self.parse_element(depth + 1)?);
            } else {
                let end = self.rest().find('<').unwrap_or(self.rest().len());
                let raw = &self.rest()[..end];
                let decoded = decode_entities(raw, self.pos)?;
                text.push_str(&decoded);
                self.pos += end;
            }
        }
    }

    fn read_name(&mut self) -> Result<String, Opt14Error> {
        let start = self.pos;
        let len = self
            .rest()
            .bytes()
            .take_while(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b':' | b'.'))
            .count();
        if len == 0 {
            return Err(Opt14Error::at(start, "expected XML name"));
        }
        let name = self.src[start..start + len].to_owned();
        self.pos += len;
        Ok(name)
    }

    fn read_attrs(&mut self) -> Result<BTreeMap<String, String>, Opt14Error> {
        let mut attrs = BTreeMap::new();
        loop {
            let ws = self.rest().len() - self.rest().trim_start().len();
            self.pos += ws;
            if self.rest().is_empty()
                || self.rest().starts_with('>')
                || self.rest().starts_with("/>")
            {
                return Ok(attrs);
            }
            let key = self.read_name()?;
            let ws = self.rest().len() - self.rest().trim_start().len();
            self.pos += ws;
            if !self.rest().starts_with('=') {
                return Err(Opt14Error::at(
                    self.pos,
                    "expected `=` after attribute name",
                ));
            }
            self.pos += 1;
            let ws = self.rest().len() - self.rest().trim_start().len();
            self.pos += ws;
            let quote = self
                .rest()
                .bytes()
                .next()
                .filter(|&b| b == b'"' || b == b'\'')
                .ok_or_else(|| Opt14Error::at(self.pos, "expected quoted attribute value"))?;
            self.pos += 1;
            let val_start = self.pos;
            let Some(rel_end) = self.rest().find(quote as char) else {
                return Err(Opt14Error::at(val_start, "unterminated attribute value"));
            };
            let decoded = decode_entities(&self.rest()[..rel_end], val_start)?;
            self.pos += rel_end + 1;
            // A namespace declaration says nothing this reader uses.
            if key == "xmlns" || key.starts_with("xmlns:") {
                continue;
            }
            let name = strip_prefix(&key).to_owned();
            if attrs.insert(name, decoded).is_some() {
                return Err(Opt14Error::at(
                    val_start,
                    format!("attribute `{key}` is given twice"),
                ));
            }
        }
    }
}

fn strip_prefix(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, local)| local)
}

fn decode_entities(raw: &str, base_offset: usize) -> Result<String, Opt14Error> {
    let mut out = String::with_capacity(raw.len());
    let mut i = 0usize;
    while let Some(rel) = raw[i..].find('&') {
        out.push_str(&line_ends(&raw[i..i + rel]));
        let amp = i + rel;
        let Some(semi_rel) = raw[amp..].find(';') else {
            return Err(Opt14Error::at(
                base_offset + amp,
                "unterminated XML entity reference",
            ));
        };
        let entity = &raw[amp + 1..amp + semi_rel];
        let ch = match entity {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            other => numbered(other).ok_or_else(|| {
                Opt14Error::at(
                    base_offset + amp,
                    format!("unsupported XML entity `&{other};`"),
                )
            })?,
        };
        out.push(ch);
        i = amp + semi_rel + 1;
    }
    out.push_str(&line_ends(&raw[i..]));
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
