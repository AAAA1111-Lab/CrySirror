// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. A copy is available at https://mozilla.org/MPL/2.0/.
//! TyranoScript scenario parsing (`tyrano/plugins/kag/kag.parser.js`,
//! github.com/ShikemokuMK/tyranoscript, MIT).
//!
//! TyranoScript reads a scenario line by line, unlike KAG3: every line is
//! trimmed, `;` lines and `/*` … `*/` blocks (each marker alone on its
//! line) are comments, `*name|title` is a label, `#name:face` names the
//! speaker (`chara_ptext`), `@` starts a command line, and any other line
//! is text with `[tag]`s; a leading `_` keeps the line's leading spaces
//! out of the trim. Parameter values stay strings: `&expr` and `%name|def`
//! entities and the `*` spread are resolved when the tag runs. Attributes
//! come out as [`AttributeValue::Literal`] in source order, `*` as
//! [`Attribute::Spread`].
//!
//! The parser changed three times, and each generation is kept:
//!
//! * [`Generation::Original`] (2013–2017-01): a quoted value loses its
//!   spaces, `=` inside quotes survives a split on `=` by being carried as
//!   `#` (so a literal `#` in a quoted value reads back as `=`), and the
//!   tag splits on spaces. Before 2014-01 (`chara_face`) `#name:face` is a
//!   name only. A value-less parameter is set to "".
//! * [`Generation::Legacy`] (2017-02 – 2022-06): the same tokenizer; `""`
//!   reads as "", an empty unquoted value is skipped, and from 2017-09
//!   `if`/`elsif`/`else`/`endif` carry their nesting depth (`deep_if`).
//! * [`Generation::Modern`] (5.15, 2022-06 on): a character state machine
//!   with `\` escapes in text and values, three quote kinds, `[`…`]`
//!   nesting inside tags, and `KeepSpaceInParameterValue` ("1" removes
//!   spaces from non-backtick values, "3" keeps values untrimmed).
use crate::source::{SourceLocation, SourceSpan};
use crate::tag::{Attribute, AttributeValue, Tag, TagOrigin};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Generation {
    Original,
    Legacy,
    Modern,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Options {
    pub generation: Generation,
    /// `#name:face` splits off the face (2014-01 on).
    pub chara_face: bool,
    /// `if`…`endif` carry `deep_if` (2017-09 on).
    pub deep_if: bool,
    /// `Config.tjs` `KeepSpaceInParameterValue` (modern parser only).
    pub keep_space: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Options { generation: Generation::Modern, chara_face: true, deep_if: true, keep_space: Some("2".into()) }
    }
}

/// A parsed scenario: tags in order and the labels' indices.
#[derive(Clone, Debug, Default)]
pub struct Scenario {
    pub tags: Vec<Tag>,
    /// Label name → index of its `label` tag (the first of duplicates).
    pub labels: BTreeMap<String, usize>,
    pub duplicate_labels: Vec<String>,
    /// `deep_if` did not return to zero at the end.
    pub unbalanced_if: bool,
}

/// `$.trim`: ECMAScript white space and line terminators, BOM included.
fn js_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

fn lit(s: impl Into<String>) -> AttributeValue {
    AttributeValue::Literal(s.into())
}

fn set(attrs: &mut Vec<Attribute>, name: &str, value: String) {
    if name == "*" {
        if !attrs.iter().any(|a| matches!(a, Attribute::Spread)) {
            attrs.push(Attribute::Spread);
        }
        return;
    }
    // A repeated key keeps its first position and the last value (JS object).
    for a in attrs.iter_mut() {
        if let Attribute::Named { name: n, value: v } = a {
            if n == name {
                *v = lit(value);
                return;
            }
        }
    }
    attrs.push(Attribute::named(name, lit(value)));
}

pub struct Parser {
    pub options: Options,
    /// `flag_script`: inside `[iscript]`, which spans lines (and files:
    /// the upstream parser object keeps it).
    pub in_script: bool,
    pub deep_if: i64,
}

impl Parser {
    pub fn new(options: Options) -> Self {
        Parser { options, in_script: false, deep_if: 0 }
    }

    fn tag(&self, name: &str, attrs: Vec<Attribute>, origin: TagOrigin, line: usize) -> Tag {
        Tag::new(name, attrs, origin, SourceSpan::empty(0), SourceLocation::new(0, line, 0))
    }

    fn text(&self, text: String, line: usize) -> Tag {
        // Body text is not entity-resolved (`is_entity_disabled`, 5.15 on).
        self.tag("text", vec![Attribute::named("val", lit(text))], TagOrigin::Character, line)
    }

    /// `parseScenario`.
    pub fn parse(&mut self, source: &str) -> Scenario {
        let mut out = Scenario::default();
        let mut comment = false;
        for (i, raw) in source.split('\n').enumerate() {
            let mut line = js_trim(raw);
            let first = line.chars().next();
            if line.contains("endscript") {
                self.in_script = false;
            }
            if comment && line == "*/" {
                comment = false;
            } else if line == "/*" {
                comment = true;
            } else if comment || first == Some(';') {
            } else if first == Some('#') {
                // `line_str.replace("#", "")` drops the first `#` only.
                let rest = js_trim(&line.replacen('#', "", 1)).to_string();
                let (name, face) = match rest.split(':').collect::<Vec<_>>() {
                    v if v.len() > 1 && self.options.chara_face => (v[0].to_string(), v[1].to_string()),
                    _ => (rest.clone(), String::new()),
                };
                let mut attrs = vec![Attribute::named("name", lit(name))];
                if self.options.chara_face {
                    attrs.push(Attribute::named("face", lit(face)));
                }
                out.tags.push(self.tag("chara_ptext", attrs, TagOrigin::Character, i));
            } else if first == Some('*') {
                let body = &line[1..];
                let mut parts = body.split('|');
                let key = js_trim(parts.next().unwrap_or("")).to_string();
                let val = parts.next().map(|v| js_trim(v).to_string()).unwrap_or_default();
                let index = out.tags.len();
                let attrs = vec![
                    Attribute::named("line", lit(i.to_string())),
                    Attribute::named("index", lit(index.to_string())),
                    Attribute::named("label_name", lit(key.clone())),
                    Attribute::named("val", lit(val)),
                ];
                out.tags.push(self.tag("label", attrs, TagOrigin::Bracket, i));
                if out.labels.contains_key(&key) {
                    out.duplicate_labels.push(key);
                } else {
                    out.labels.insert(key, index);
                }
            } else if first == Some('@') {
                let t = self.make_tag(&line[1..], i, TagOrigin::CommandLine);
                out.tags.push(t);
            } else {
                if first == Some('_') {
                    line = &line[1..];
                }
                match self.options.generation {
                    Generation::Modern => self.modern_line(line, i, &mut out.tags),
                    _ => self.legacy_line(line, i, &mut out.tags),
                }
            }
        }
        if self.deep_if != 0 {
            out.unbalanced_if = true;
            self.deep_if = 0;
        }
        out
    }

    fn legacy_line(&mut self, line: &str, i: usize, out: &mut Vec<Tag>) {
        let (mut text, mut tag) = (String::new(), String::new());
        let (mut in_tag, mut depth) = (false, 0i32);
        for c in line.chars() {
            if in_tag {
                if c == ']' && !self.in_script {
                    depth -= 1;
                    if depth == 0 {
                        in_tag = false;
                        let t = self.make_tag(&std::mem::take(&mut tag), i, TagOrigin::Bracket);
                        out.push(t);
                    } else {
                        tag.push(c);
                    }
                } else if c == '[' && !self.in_script {
                    depth += 1;
                    tag.push(c);
                } else {
                    tag.push(c);
                }
            } else if c == '[' && !self.in_script {
                depth += 1;
                if !text.is_empty() {
                    out.push(self.text(std::mem::take(&mut text), i));
                }
                in_tag = true;
            } else {
                text.push(c);
            }
        }
        // An unterminated tag is dropped.
        if !text.is_empty() {
            out.push(self.text(text, i));
        }
    }

    fn modern_line(&mut self, line: &str, i: usize, out: &mut Vec<Tag>) {
        let (mut text, mut tag) = (String::new(), String::new());
        let (mut scanning, mut depth, mut quote, mut escape) = (false, 0i32, None::<char>, false);
        for c in line.chars() {
            if self.in_script {
                text.push(c);
            } else if scanning {
                match c {
                    ']' if quote.is_some() => tag.push(c),
                    ']' => {
                        depth -= 1;
                        if depth == 0 {
                            scanning = false;
                            let t = self.make_tag(&std::mem::take(&mut tag), i, TagOrigin::Bracket);
                            out.push(t);
                            quote = None;
                        } else {
                            tag.push(c);
                        }
                    }
                    '[' => {
                        if quote.is_none() {
                            depth += 1;
                        }
                        tag.push(c);
                    }
                    '"' | '\'' | '`' => {
                        if quote == Some(c) {
                            quote = None;
                        } else if quote.is_none() {
                            quote = Some(c);
                        }
                        tag.push(c);
                    }
                    _ => tag.push(c),
                }
            } else if escape {
                text.push(c);
                escape = false;
            } else if c == '[' {
                scanning = true;
                depth += 1;
                if !text.is_empty() {
                    out.push(self.text(std::mem::take(&mut text), i));
                }
            } else if c == '\\' {
                escape = true;
            } else {
                text.push(c);
            }
        }
        if !tag.is_empty() {
            // A tag left open by a quote that swallowed its `]`.
            if tag.ends_with(']') {
                tag.pop();
            }
            let t = self.make_tag(&tag, i, TagOrigin::Bracket);
            out.push(t);
        }
        if !text.is_empty() {
            out.push(self.text(text, i));
        }
    }

    /// `makeTag`.
    pub fn make_tag(&mut self, s: &str, line: usize, origin: TagOrigin) -> Tag {
        let (name, mut attrs) = match self.options.generation {
            Generation::Modern => self.modern_tag(s),
            g => legacy_tag(s, g),
        };
        if name == "iscript" {
            self.in_script = true;
        }
        if name == "endscript" {
            self.in_script = false;
        }
        if self.options.deep_if {
            let depth = match name.as_str() {
                "if" => {
                    self.deep_if += 1;
                    Some(self.deep_if)
                }
                "elsif" | "else" => Some(self.deep_if),
                "endif" => {
                    let d = self.deep_if;
                    self.deep_if -= 1;
                    Some(d)
                }
                _ => None,
            };
            if let Some(d) = depth {
                set(&mut attrs, "deep_if", d.to_string());
            }
        }
        self.tag(&name, attrs, origin, line)
    }

    fn modern_tag(&self, s: &str) -> (String, Vec<Attribute>) {
        #[derive(PartialEq)]
        enum St {
            Name,
            Param,
            Equal,
            Quote,
            Value,
        }
        let keep = self.options.keep_space.as_deref();
        let mut attrs = Vec::new();
        let (mut name, mut key, mut value) = (String::new(), String::new(), String::new());
        let (mut st, mut end, mut escape) = (St::Name, ' ', false);
        let finish = |attrs: &mut Vec<Attribute>, key: &str, value: &str| {
            let trimmed = js_trim(value);
            let v = if trimmed == "undefined" {
                String::new()
            } else if keep != Some("3") {
                trimmed.to_string()
            } else {
                value.to_string()
            };
            set(attrs, key, v);
        };
        for mut c in s.chars() {
            match st {
                St::Name => {
                    if c == ' ' {
                        if !name.is_empty() {
                            st = St::Param;
                        }
                    } else {
                        name.push(c);
                    }
                }
                St::Param => {
                    if c == ' ' {
                        if !key.is_empty() {
                            st = St::Equal;
                        }
                    } else if c == '=' {
                        st = St::Quote;
                    } else {
                        key.push(c);
                    }
                }
                St::Equal => {
                    if c == '=' {
                        st = St::Quote;
                    } else if c != ' ' {
                        set(&mut attrs, &key, String::new());
                        key = c.to_string();
                        st = St::Param;
                    }
                }
                St::Quote => {
                    if matches!(c, '"' | '\'' | '`') {
                        end = c;
                        st = St::Value;
                    } else if c != ' ' {
                        end = ' ';
                        value = c.to_string();
                        st = St::Value;
                    }
                }
                St::Value => {
                    if c == end {
                        if escape {
                            escape = false;
                            value.push(c);
                        } else {
                            finish(&mut attrs, &key, &value);
                            key.clear();
                            value.clear();
                            end = ' ';
                            st = St::Param;
                        }
                    } else {
                        let mut drop = false;
                        if end != '`' && c == ' ' && keep == Some("1") {
                            drop = true;
                        }
                        if drop {
                            // `c = ""`: appended as nothing, and an escape stays armed.
                            continue;
                        }
                        if escape {
                            value.push(c);
                            escape = false;
                        } else if c == '\\' {
                            escape = true;
                        } else {
                            value.push(c);
                        }
                    }
                    let _ = &mut c;
                }
            }
        }
        if !key.is_empty() {
            finish(&mut attrs, &key, &value);
        }
        (name, attrs)
    }
}

/// The 2013–2022 `makeTag`: quoted runs lose spaces and carry `=` as `#`,
/// then the string splits on spaces and stray `=` tokens are glued back.
fn legacy_tag(s: &str, generation: Generation) -> (String, Vec<Attribute>) {
    let mut tmp = String::new();
    let (mut quote, mut count) = (None::<char>, 0usize);
    for c in s.chars() {
        if quote.is_none() && (c == '"' || c == '\'') {
            quote = Some(c);
            count = 0;
        } else if let Some(q) = quote {
            if c == q {
                quote = None;
                if count == 0 && generation >= Generation::Legacy {
                    tmp.push_str("undefined");
                }
                count = 0;
            } else {
                match c {
                    '=' => tmp.push('#'),
                    ' ' => {}
                    _ => tmp.push(c),
                }
                count += 1;
            }
        } else {
            tmp.push(c);
        }
    }
    let mut a: Vec<String> = tmp.split(' ').map(str::to_string).collect();
    let name = js_trim(&a[0]).to_string();
    let mut k = 1usize;
    // The upstream loop indexes with `k` after splices (`k--` only on some
    // branches); a negative `k` (never reached: k >= 1 then k-- >= 0) is safe.
    while k < a.len() {
        if a[k].is_empty() {
            a.remove(k);
            continue;
        } else if a[k] == "=" {
            if k >= 1 && !a[k - 1].is_empty() && k + 1 < a.len() && !a[k + 1].is_empty() {
                a[k - 1] = format!("{}={}", a[k - 1], a[k + 1]);
                a.drain(k..k + 2);
                k -= 1;
            }
        } else if a[k].starts_with('=') {
            if k >= 1 && !a[k - 1].is_empty() {
                a[k - 1] = format!("{}{}", a[k - 1], a[k]);
                a.remove(k);
            }
        } else if a[k].ends_with('=') && k + 1 < a.len() && !a[k + 1].is_empty() {
            a[k] = format!("{}{}", a[k], a[k + 1]);
            a.remove(k + 1);
        }
        k += 1;
    }
    let mut attrs = Vec::new();
    for item in &a[1..] {
        let mut parts = js_trim(item).split('=');
        let key = js_trim(parts.next().unwrap_or("")).to_string();
        let val = js_trim(parts.next().unwrap_or("")).to_string();
        if generation == Generation::Original {
            set(&mut attrs, &key, val.replace('#', "="));
            continue;
        }
        if key == "*" {
            set(&mut attrs, "*", String::new());
        }
        if !val.is_empty() {
            set(&mut attrs, &key, val.replace('#', "="));
        }
        if val == "undefined" {
            set(&mut attrs, &key, String::new());
        }
    }
    (name, attrs)
}

/// `compileConfig` of `data/system/Config.tjs`: `;key = value` lines; a
/// `//` comment is cut, every `;` and `"` removed, and the first `=`
/// separates key and value (the value ends at a second `=`).
pub fn config(source: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for raw in source.split('\n') {
        let mut line = js_trim(raw).to_string();
        if line.is_empty() || !line.starts_with(';') {
            continue;
        }
        if let Some(p) = line.find("//") {
            line = js_trim(&line[..p]).to_string();
        }
        let line = line.replace([';', '"'], "");
        let mut parts = line.split('=');
        let key = js_trim(parts.next().unwrap_or("")).to_string();
        let val = js_trim(parts.next().unwrap_or("undefined")).to_string();
        out.insert(key, val);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pm(t: &Tag) -> Vec<(String, String)> {
        t.attributes
            .iter()
            .map(|a| match a {
                Attribute::Named { name, value } => (name.clone(), value.raw().to_string()),
                Attribute::Spread => ("*".into(), String::new()),
            })
            .collect()
    }

    fn parse(g: Generation, s: &str) -> Scenario {
        let deep = g != Generation::Original;
        Parser::new(Options { generation: g, chara_face: true, deep_if: deep, keep_space: None }).parse(s)
    }

    #[test]
    fn lines_labels_names_and_comments() {
        let s = parse(Generation::Modern, "*start|Title\n; c\n/*\n[x]\n*/\n#akane:happy\nHello[p]\n@jump storage=\"a.ks\" target=*x\n");
        let names: Vec<_> = s.tags.iter().map(|t| t.tagname.as_str()).collect();
        assert_eq!(names, ["label", "chara_ptext", "text", "p", "jump"]);
        assert_eq!(s.labels["start"], 0);
        assert_eq!(pm(&s.tags[1]), [("name".into(), "akane".into()), ("face".into(), "happy".into())]);
        assert_eq!(pm(&s.tags[4]), [("storage".into(), "a.ks".into()), ("target".into(), "*x".into())]);
    }

    #[test]
    fn modern_values_quotes_escapes_and_nesting() {
        let s = parse(Generation::Modern, r#"[eval exp="f.a=[1,2][0]" t='x y' u=`a b` v  =  w * z]a\[b"#);
        let t = &s.tags[0];
        assert_eq!(t.tagname, "eval");
        assert_eq!(
            pm(t),
            [
                ("exp".into(), "f.a=[1,2][0]".into()),
                ("t".into(), "x y".into()),
                ("u".into(), "a b".into()),
                ("v".into(), "w".into()),
                ("*".into(), String::new()),
                ("z".into(), String::new()),
            ]
        );
        assert_eq!(s.tags[1].literal_attr("val"), Some("a[b"));
    }

    #[test]
    fn legacy_values_lose_spaces_and_hash() {
        let s = parse(Generation::Legacy, r#"[ptext text="a b=c#d" x = 3 y="" z=]"#);
        assert_eq!(pm(&s.tags[0]), [("text".into(), "ab=c=d".into()), ("x".into(), "3".into()), ("y".into(), String::new())]);
    }

    #[test]
    fn script_blocks_and_if_depth() {
        let s = parse(Generation::Modern, "[if exp=1][if exp=2][endif][else][endif]\n[iscript]\nvar a=[1];\n[endscript]\n");
        let d: Vec<_> = s.tags[..5].iter().map(|t| t.literal_attr("deep_if").unwrap().to_string()).collect();
        assert_eq!(d, ["1", "2", "2", "1", "1"]);
        assert_eq!(s.tags[5].tagname, "iscript");
        assert_eq!(s.tags[6].literal_attr("val"), Some("var a=[1];"));
        assert_eq!(s.tags[7].tagname, "endscript");
    }

    #[test]
    fn config_lines() {
        let c = config(";scWidth = 1280; // w\n;userFace = a, \"b c\";\nx=1\n");
        assert_eq!(c["scWidth"], "1280");
        assert_eq!(c["userFace"], "a, b c");
        assert!(!c.contains_key("x"));
    }
}
