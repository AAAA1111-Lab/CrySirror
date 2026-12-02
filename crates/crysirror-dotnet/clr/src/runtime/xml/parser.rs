//! XML 1.0 tokenization. The parser has no I/O and never resolves an external entity.
//! A malformed suffix is kept as a terminal event so preceding Read calls remain observable.
use std::collections::{BTreeMap, BTreeSet};

pub(super) const XML: &str = "http://www.w3.org/XML/1998/namespace";
pub(super) const XMLNS: &str = "http://www.w3.org/2000/xmlns/";
#[derive(Clone, Debug, Default)]
pub(super) struct Attribute {
    pub name: String,
    pub local: String,
    pub prefix: String,
    pub ns: String,
    pub value: String,
    pub line: usize,
    pub column: usize,
    pub value_line: usize,
    pub value_column: usize,
    pub quote: u16,
}
#[derive(Clone, Debug, Default)]
pub(super) struct Node {
    pub kind: i32,
    pub name: String,
    pub local: String,
    pub prefix: String,
    pub ns: String,
    pub value: String,
    pub depth: usize,
    pub empty: bool,
    pub attributes: Vec<Attribute>,
    pub namespaces: BTreeMap<String, String>,
    pub line: usize,
    pub column: usize,
    pub space: i32,
    pub language: String,
}
#[derive(Clone, Copy)]
pub(super) struct Options {
    pub fragment: bool,
    pub ignore_whitespace: bool,
    pub ignore_comments: bool,
    pub ignore_pi: bool,
    pub dtd: i32,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            fragment: false,
            ignore_whitespace: false,
            ignore_comments: false,
            ignore_pi: false,
            dtd: 0,
        }
    }
}
#[derive(Clone, Debug)]
pub(super) struct Frame {
    pub name: String,
    pub ns: String,
    pub namespaces: BTreeMap<String, String>,
    pub space: i32,
    pub language: String,
}
/// Persistent parsing context; the runtime stores its contents in traced
/// managed fields between calls. It never contains an input or event history.
#[derive(Clone, Debug)]
pub(super) struct State {
    pub stack: Vec<Frame>,
    pub root: bool,
    pub offset: u64,
    pub line: usize,
    pub column: usize,
    pub cr: bool,
}
impl Default for State {
    fn default() -> Self {
        Self {
            stack: Vec::new(),
            root: false,
            offset: 0,
            line: 1,
            column: 1,
            cr: false,
        }
    }
}

pub(super) fn valid_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r')
        || matches!(c as u32, 0x20..=0xd7ff | 0xe000..=0xfffd | 0x10000..=0x10ffff)
}
pub(super) fn name_start(c: char) -> bool {
    matches!(c, ':' | '_')
        || c.is_ascii_alphabetic()
        || matches!(c as u32,
        0xc0..=0xd6 | 0xd8..=0xf6 | 0xf8..=0x2ff | 0x370..=0x37d | 0x37f..=0x1fff |
        0x200c..=0x200d | 0x2070..=0x218f | 0x2c00..=0x2fef | 0x3001..=0xd7ff | 0xf900..=0xfdcf | 0xfdf0..=0xfffd | 0x10000..=0xeffff)
}
pub(super) fn name_char(c: char) -> bool {
    name_start(c)
        || c.is_ascii_digit()
        || matches!(c, '-' | '.')
        || matches!(c as u32, 0xb7 | 0x300..=0x36f | 0x203f..=0x2040)
}
pub(super) fn valid_name(name: &str, nc: bool) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| name_start(c) && (!nc || c != ':'))
        && chars.all(|c| name_char(c) && (!nc || c != ':'))
}
pub(super) fn qname(name: &str) -> Result<(String, String), String> {
    if let Some((prefix, local)) = name.split_once(':') {
        if !valid_name(prefix, true) || !valid_name(local, true) {
            return Err("Invalid qualified XML name.".into());
        }
        Ok((prefix.into(), local.into()))
    } else if valid_name(name, true) {
        Ok((String::new(), name.into()))
    } else {
        Err("Invalid XML name.".into())
    }
}
pub(super) fn whitespace(text: &str) -> bool {
    text.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r'))
}
fn normalize(text: &str, attribute: bool) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    if attribute {
        text.replace(['\n', '\t'], " ")
    } else {
        text
    }
}
pub(super) fn decode(text: &str, attribute: bool) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        let raw = &rest[..i];
        if raw
            .chars()
            .any(|c| !valid_char(c) || (attribute && c == '<'))
        {
            return Err("Invalid character in XML text.".into());
        }
        out.push_str(&normalize(raw, attribute));
        rest = &rest[i + 1..];
        let end = rest.find(';').ok_or("Unterminated entity reference.")?;
        let entity = &rest[..end];
        let c = match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let number = if let Some(hex) = entity.strip_prefix("#x") {
                    u32::from_str_radix(hex, 16).ok()
                } else if let Some(decimal) = entity.strip_prefix('#') {
                    if decimal.chars().all(|c| c.is_ascii_digit()) {
                        decimal.parse::<u32>().ok()
                    } else {
                        None
                    }
                } else {
                    return Err("Reference to an undeclared entity.".into());
                };
                number
                    .and_then(char::from_u32)
                    .filter(|&c| valid_char(c))
                    .ok_or("Invalid XML character reference.")?
            }
        };
        out.push(c);
        rest = &rest[end + 1..];
    }
    if rest
        .chars()
        .any(|c| !valid_char(c) || (attribute && c == '<'))
    {
        return Err("Invalid character in XML text.".into());
    }
    out.push_str(&normalize(rest, attribute));
    Ok(out)
}
struct Parser<'a> {
    input: &'a str,
    pos: usize,
    stack: Vec<Frame>,
    root: bool,
    opts: Options,
    scan: usize,
    line: usize,
    column: usize,
    cr: bool,
    origin: u64,
}
impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.input[self.pos..]
    }
    fn skip_space(&mut self) {
        while self.rest().starts_with([' ', '\t', '\r', '\n']) {
            self.pos += 1;
        }
    }
    fn take_name(&mut self) -> Result<String, String> {
        let start = self.pos;
        let mut chars = self.rest().char_indices();
        let first = chars.next().ok_or("Expected an XML name.")?.1;
        if !name_start(first) {
            return Err("Expected an XML name.".into());
        }
        self.pos += first.len_utf8();
        for (_, c) in chars {
            if !name_char(c) {
                break;
            }
            self.pos += c.len_utf8();
        }
        let name = self.input[start..self.pos].to_owned();
        qname(&name)?;
        Ok(name)
    }
    fn namespaces(&self) -> BTreeMap<String, String> {
        self.stack
            .last()
            .map(|f| f.namespaces.clone())
            .unwrap_or_else(|| {
                BTreeMap::from([
                    ("xml".into(), XML.into()),
                    ("xmlns".into(), XMLNS.into()),
                    ("".into(), "".into()),
                ])
            })
    }
    fn update_location(&mut self) {
        for c in self.input[self.scan..self.pos].chars() {
            match c {
                '\r' => {
                    self.line += 1;
                    self.column = 1;
                    self.cr = true;
                }
                '\n' => {
                    if !self.cr {
                        self.line += 1;
                    }
                    self.column = 1;
                    self.cr = false;
                }
                _ => {
                    self.column += c.len_utf16();
                    self.cr = false;
                }
            }
        }
        self.scan = self.pos;
    }
    fn base(&mut self) -> Node {
        self.update_location();
        let line = self.line;
        let column = self.column;
        Node {
            depth: self.stack.len(),
            namespaces: self.namespaces(),
            line,
            column,
            space: self.stack.last().map_or(0, |f| f.space),
            language: self
                .stack
                .last()
                .map_or(String::new(), |f| f.language.clone()),
            ..Node::default()
        }
    }
    fn text_until(&mut self, delimiter: &str) -> Result<String, String> {
        let end = self
            .rest()
            .find(delimiter)
            .ok_or("Unexpected end of XML input.")?;
        let value = self.rest()[..end].to_owned();
        if value.chars().any(|c| !valid_char(c)) {
            return Err("Invalid XML character.".into());
        }
        self.pos += end + delimiter.len();
        Ok(normalize(&value, false))
    }
    fn next(&mut self) -> Result<Option<Node>, String> {
        if self.pos == self.input.len() {
            if !self.stack.is_empty() {
                return Err("Unexpected end of XML input: an element is not closed.".into());
            }
            if !self.root && !self.opts.fragment {
                return Err("Root element is missing.".into());
            }
            return Ok(None);
        }
        let mut node = self.base();
        if self.rest().starts_with("<!--") {
            self.pos += 4;
            node.kind = 8;
            node.value = self.text_until("-->")?;
            if node.value.contains("--") || node.value.ends_with('-') {
                return Err("An XML comment cannot contain '--'.".into());
            }
        } else if self.rest().starts_with("<![CDATA[") {
            if self.stack.is_empty() && !self.opts.fragment {
                return Err("CDATA is not allowed outside the root element.".into());
            }
            self.pos += 9;
            node.kind = 4;
            node.value = self.text_until("]]>")?;
        } else if self.rest().starts_with("<?") {
            let start = self.pos;
            self.pos += 2;
            node.name = self.take_name()?;
            node.local = node.name.clone();
            if !self.rest().starts_with("?>") && !self.rest().starts_with([' ', '\t', '\r', '\n']) {
                return Err("Expected processing instruction whitespace.".into());
            }
            self.skip_space();
            self.update_location();
            let value_line = self.line;
            let value_column = self.column;
            node.value = self.text_until("?>")?;
            node.kind = 7;
            if node.name.eq_ignore_ascii_case("xml") {
                if node.name != "xml" || self.origin + start as u64 != 0 || self.opts.fragment {
                    return Err("XML declaration must be first.".into());
                }
                node.kind = 17;
                let mut decl = Parser {
                    input: &node.value,
                    pos: 0,
                    stack: Vec::new(),
                    root: false,
                    opts: self.opts,
                    scan: 0,
                    line: value_line,
                    column: value_column,
                    cr: false,
                    origin: 0,
                };
                let attrs = decl.attributes(false)?;
                if attrs.is_empty() || attrs[0].name != "version" || attrs[0].value != "1.0" {
                    return Err("XML version 1.0 is required.".into());
                }
                let mut phase = 0;
                for attr in &attrs {
                    match attr.name.as_str() {
                        "version" if phase == 0 => phase = 1,
                        "encoding"
                            if phase == 1
                                && attr
                                    .value
                                    .chars()
                                    .next()
                                    .is_some_and(|c| c.is_ascii_alphabetic())
                                && attr
                                    .value
                                    .chars()
                                    .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) =>
                        {
                            phase = 2
                        }
                        "standalone"
                            if phase <= 2 && matches!(attr.value.as_str(), "yes" | "no") =>
                        {
                            phase = 3
                        }
                        _ => return Err("Invalid XML declaration.".into()),
                    }
                }
                node.attributes = attrs;
            }
        } else if self.rest().starts_with("<!DOCTYPE") {
            if self.opts.dtd == 0 {
                return Err("DTD processing is prohibited.".into());
            }
            if self.opts.dtd != 1 {
                return Err("DTD parsing is not implemented.".into());
            }
            if self.root || !self.stack.is_empty() {
                return Err("DOCTYPE must precede the root.".into());
            }
            self.pos += 9;
            let mut quotes = None;
            let mut bracket = 0usize;
            let mut ended = false;
            while let Some(c) = self.rest().chars().next() {
                self.pos += c.len_utf8();
                if let Some(q) = quotes {
                    if c == q {
                        quotes = None;
                    }
                    continue;
                }
                match c {
                    '\'' | '"' => quotes = Some(c),
                    '[' => bracket += 1,
                    ']' => bracket = bracket.saturating_sub(1),
                    '>' if bracket == 0 => {
                        ended = true;
                        break;
                    }
                    _ => {}
                }
            }
            if !ended {
                return Err("Unterminated DOCTYPE.".into());
            }
            node.kind = 0;
        } else if self.rest().starts_with("</") {
            self.pos += 2;
            node.name = self.take_name()?;
            self.skip_space();
            if !self.rest().starts_with('>') {
                return Err("Expected closing tag delimiter.".into());
            }
            self.pos += 1;
            let frame = self.stack.pop().ok_or("Unexpected closing element.")?;
            if frame.name != node.name {
                return Err("The start and end element names do not match.".into());
            }
            (node.prefix, node.local) = qname(&node.name)?;
            node.kind = 15;
            node.depth = self.stack.len();
            node.ns = frame.ns;
        } else if self.rest().starts_with('<') {
            self.pos += 1;
            node.kind = 1;
            node.name = self.take_name()?;
            (node.prefix, node.local) = qname(&node.name)?;
            node.attributes = self.attributes(true)?;
            node.empty = self.rest().starts_with("/>");
            if node.empty {
                self.pos += 2;
            } else if self.rest().starts_with('>') {
                self.pos += 1;
            } else {
                return Err("Unterminated start element.".into());
            }
            if self.stack.is_empty() {
                if self.root && !self.opts.fragment {
                    return Err("There are multiple root elements.".into());
                }
                self.root = true;
            }
            for attr in &mut node.attributes {
                (attr.prefix, attr.local) = qname(&attr.name)?;
                if attr.name == "xmlns" || attr.prefix == "xmlns" {
                    let prefix = if attr.name == "xmlns" {
                        ""
                    } else {
                        &attr.local
                    };
                    if prefix == "xmlns"
                        || attr.value == XMLNS
                        || (prefix == "xml") != (attr.value == XML)
                        || (!prefix.is_empty() && attr.value.is_empty())
                    {
                        return Err("Invalid reserved namespace declaration.".into());
                    }
                    node.namespaces.insert(prefix.into(), attr.value.clone());
                    attr.ns = XMLNS.into();
                }
            }
            node.ns = node
                .namespaces
                .get(&node.prefix)
                .cloned()
                .ok_or("Undeclared element prefix.")?;
            if node.prefix == "xmlns" {
                return Err("The xmlns prefix is reserved.".into());
            }
            let mut expanded = BTreeSet::new();
            for attr in &mut node.attributes {
                if attr.ns != XMLNS {
                    attr.ns = if attr.prefix.is_empty() {
                        String::new()
                    } else {
                        node.namespaces
                            .get(&attr.prefix)
                            .cloned()
                            .ok_or("Undeclared attribute prefix.")?
                    };
                }
                if !expanded.insert((attr.local.clone(), attr.ns.clone())) {
                    return Err("Duplicate attribute.".into());
                }
                if attr.ns == XML && attr.local == "space" {
                    node.space = match attr.value.as_str() {
                        "default" => 1,
                        "preserve" => 2,
                        _ => return Err("Invalid xml:space value.".into()),
                    };
                }
                if attr.ns == XML && attr.local == "lang" {
                    node.language = attr.value.clone();
                }
            }
            if !node.empty {
                self.stack.push(Frame {
                    name: node.name.clone(),
                    ns: node.ns.clone(),
                    namespaces: node.namespaces.clone(),
                    space: node.space,
                    language: node.language.clone(),
                });
            }
        } else {
            let end = self.rest().find('<').unwrap_or(self.rest().len());
            let raw = &self.rest()[..end];
            if raw.contains("]]>") {
                return Err("']]>' is not allowed in character data.".into());
            }
            node.value = decode(raw, false)?;
            self.pos += end;
            node.kind = if whitespace(&node.value) {
                if node.space == 2 {
                    14
                } else {
                    13
                }
            } else {
                3
            };
            if self.stack.is_empty() && node.kind == 3 && !self.opts.fragment {
                return Err("Text is not allowed outside the root element.".into());
            }
        }
        node.column += match node.kind {
            1 => 1,
            15 | 17 | 7 => 2,
            4 => 9,
            8 => 4,
            _ => 0,
        };
        Ok(Some(node))
    }
    fn attributes(&mut self, require_space: bool) -> Result<Vec<Attribute>, String> {
        let mut attrs = Vec::new();
        let mut names = BTreeSet::new();
        loop {
            let before = self.pos;
            self.skip_space();
            if self.rest().is_empty() || self.rest().starts_with(['/', '>']) {
                break;
            }
            if require_space && before == self.pos {
                return Err("Whitespace required before an attribute.".into());
            }
            self.update_location();
            let line = self.line;
            let column = self.column;
            let name = self.take_name()?;
            if !names.insert(name.clone()) {
                return Err("Duplicate attribute.".into());
            }
            self.skip_space();
            if !self.rest().starts_with('=') {
                return Err("Expected '=' after attribute name.".into());
            }
            self.pos += 1;
            self.skip_space();
            let quote = self
                .rest()
                .chars()
                .next()
                .ok_or("Expected quoted attribute value.")?;
            if !matches!(quote, '\'' | '"') {
                return Err("Expected quoted attribute value.".into());
            }
            self.pos += 1;
            self.update_location();
            let value_line = self.line;
            let value_column = self.column;
            let end = self
                .rest()
                .find(quote)
                .ok_or("Unterminated attribute value.")?;
            let value = decode(&self.rest()[..end], true)?;
            self.pos += end + 1;
            attrs.push(Attribute {
                name,
                value,
                line,
                column,
                value_line,
                value_column,
                quote: quote as u16,
                ..Attribute::default()
            });
        }
        Ok(attrs)
    }
}
#[cfg(test)]
pub(super) struct Events<'a> {
    parser: Parser<'a>,
    done: bool,
}
#[cfg(test)]
impl Iterator for Events<'_> {
    type Item = Node;
    fn next(&mut self) -> Option<Node> {
        if self.done {
            return None;
        }
        loop {
            match self.parser.next() {
                Ok(Some(node)) => {
                    let opts = self.parser.opts;
                    if node.kind == 0
                        || node.kind == 13 && opts.ignore_whitespace
                        || node.kind == 8 && opts.ignore_comments
                        || node.kind == 7 && opts.ignore_pi
                    {
                        continue;
                    }
                    return Some(node);
                }
                Ok(None) => {
                    self.done = true;
                    return None;
                }
                Err(message) => {
                    self.done = true;
                    let mut node = self.parser.base();
                    node.kind = -1;
                    node.value = message;
                    return Some(node);
                }
            }
        }
    }
}
#[cfg(test)]
pub(super) fn events(input: &str, opts: Options) -> Events<'_> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    Events {
        parser: Parser {
            input,
            pos: 0,
            stack: Vec::new(),
            root: false,
            opts,
            scan: 0,
            line: 1,
            column: 1,
            cr: false,
            origin: 0,
        },
        done: false,
    }
}

/// Parse one complete lexical token, or the final empty input. The caller owns
/// incremental I/O and only passes a token after its delimiter has arrived.
pub(super) fn token(
    input: &str,
    state: State,
    opts: Options,
) -> Result<(Option<Node>, State), String> {
    let mut parser = Parser {
        input,
        pos: 0,
        stack: state.stack,
        root: state.root,
        opts,
        scan: 0,
        line: state.line,
        column: state.column,
        cr: state.cr,
        origin: state.offset,
    };
    let node = parser.next()?;
    if parser.pos != input.len() {
        return Err("Unexpected characters after an XML token.".into());
    }
    // Account for line endings in the consumed token without retaining it.
    parser.update_location();
    let state = State {
        stack: parser.stack,
        root: parser.root,
        offset: state
            .offset
            .checked_add(input.len() as u64)
            .ok_or("XML input offset overflow.")?,
        line: parser.line,
        column: parser.column,
        cr: parser.cr,
    };
    Ok((node, state))
}

/// Resumable delimiter scan. Long tokens are scanned once, independent of the
/// number of short reads made by the underlying managed endpoint.
#[derive(Default)]
pub(super) struct Boundary {
    mode: u8,
    pos: usize,
    quote: u8,
    brackets: usize,
}
impl Boundary {
    pub(super) fn end(&mut self, input: &str, eof: bool, prohibit_dtd: bool) -> Option<usize> {
        let b = input.as_bytes();
        if b.is_empty() {
            return eof.then_some(0);
        }
        if self.mode == 0 {
            if b[0] != b'<' {
                self.mode = 1;
            } else {
                let prefixes: [(&[u8], u8); 4] = [
                    (b"<!--", 3),
                    (b"<![CDATA[", 4),
                    (b"<?", 5),
                    (b"<!DOCTYPE", 6),
                ];
                for (prefix, mode) in prefixes {
                    if prefix.starts_with(b) && b.len() < prefix.len() && !eof {
                        return None;
                    }
                    if b.starts_with(prefix) {
                        self.mode = mode;
                        self.pos = prefix.len();
                        break;
                    }
                }
                if self.mode == 0 {
                    if b.len() == 1 && !eof {
                        return None;
                    }
                    self.mode = 2;
                    self.pos = 1;
                }
            }
        }
        if self.mode == 6 && prohibit_dtd {
            return Some(9);
        }
        if self.mode == 1 {
            if let Some(n) = b[self.pos..].iter().position(|&c| c == b'<') {
                return Some(self.pos + n);
            }
            self.pos = b.len();
        } else if matches!(self.mode, 3..=5) {
            let delimiter: &[u8] = match self.mode {
                3 => b"-->",
                4 => b"]]>",
                _ => b"?>",
            };
            while self.pos + delimiter.len() <= b.len() {
                if b[self.pos..].starts_with(delimiter) {
                    return Some(self.pos + delimiter.len());
                }
                self.pos += 1;
            }
        } else {
            while self.pos < b.len() {
                let c = b[self.pos];
                if self.quote != 0 {
                    if c == self.quote {
                        self.quote = 0;
                    }
                } else if matches!(c, b'\'' | b'"') {
                    self.quote = c;
                } else if self.mode == 6 && c == b'[' {
                    self.brackets += 1;
                } else if self.mode == 6 && c == b']' {
                    self.brackets = self.brackets.saturating_sub(1);
                } else if c == b'>' && self.brackets == 0 {
                    return Some(self.pos + 1);
                }
                self.pos += 1;
            }
        }
        eof.then_some(b.len())
    }
}

/// Text prefixes may be committed before '<' arrives. Keep lexical constructs
/// whose meaning depends on the next block: an entity, CRLF, or forbidden ]] >.
pub(super) fn text_prefix(input: &str, eof: bool) -> usize {
    if let Some(end) = input.find('<') {
        return end;
    }
    if eof {
        return input.len();
    }
    let mut end = input.len();
    if let Some(entity) = input.rfind('&') {
        if !input[entity..].contains(';') {
            end = entity;
        }
    }
    if input[..end].ends_with('\r') {
        end -= 1;
    }
    let mut held = 0;
    while end > 0 && held < 2 && input.as_bytes()[end - 1] == b']' {
        end -= 1;
        held += 1;
    }
    end
}
#[cfg(test)]
pub(super) fn parse(input: &str, opts: Options) -> Vec<Node> {
    events(input, opts).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn namespaces_entities_and_normalization() {
        let nodes = parse("<p:r xmlns:p='urn:p' xmlns='urn:d' a='a&#10;b\r\nc' p:a='&lt;'>x&amp;&#x1F642;<c/></p:r>", Options::default());
        assert_eq!(
            nodes.iter().map(|n| n.kind).collect::<Vec<_>>(),
            [1, 3, 1, 15]
        );
        assert_eq!(nodes[0].ns, "urn:p");
        assert_eq!(nodes[0].attributes[2].value, "a\nb c");
        assert_eq!(nodes[0].attributes[3].ns, "urn:p");
        assert_eq!(nodes[1].value, "x&🙂");
        assert_eq!(nodes[2].ns, "urn:d");
    }
    #[test]
    fn malformed_suffix_is_deferred() {
        let nodes = parse("<a><b/></c>", Options::default());
        assert_eq!(nodes.iter().map(|n| n.kind).collect::<Vec<_>>(), [1, 1, -1]);
        for text in [
            "",
            "<a/><b/>",
            "<a>&bogus;</a>",
            "<a x='1' x='2'/>",
            "<a p:x='1'/>",
            "<a>&#0;</a>",
            "<!DOCTYPE a><a/>",
            "<a>]]></a>",
            "<?xml version='1.1'?><a/>",
        ] {
            assert_eq!(
                parse(text, Options::default()).last().unwrap().kind,
                -1,
                "{text}"
            );
        }
    }
    #[test]
    fn lexical_nodes_and_preserve_space() {
        let nodes=parse("<?xml version='1.0'?><!--x--><a xml:space='preserve'> \r\n<![CDATA[x<y]]><?p data?></a>",Options::default());
        assert_eq!(
            nodes.iter().map(|n| n.kind).collect::<Vec<_>>(),
            [17, 8, 1, 14, 4, 7, 15]
        );
        assert_eq!(nodes[3].value, " \n");
        assert_eq!(nodes[3].space, 2);
    }
}
