// SPDX-License-Identifier: MPL-2.0
//! HTML fragments into the element tree.
//!
//! Elements keep their tag name (`attrs["tag"]`), classes, `id`, `src`
//! and inline `style`; block tags (`div`, `p`, `li`, …) start a new line
//! in a text flow, `br` breaks, `img` is inline, `ruby` pairs with its
//! `rt`. Character references are decoded. `<script>` and `<style>`
//! bodies are returned to the caller (which may run or apply them).
use crate::dom::{Dom, Id, Kind};

/// What a fragment carried besides elements.
#[derive(Debug, Default)]
pub struct Extras {
    pub scripts: Vec<String>,
    pub styles: Vec<String>,
}

const VOID: &[&str] = &["br", "img", "input", "hr", "meta", "link", "source", "wbr", "area", "base", "col", "embed", "param", "track"];
const BLOCK: &[&str] = &["div", "p", "li", "ul", "ol", "table", "tr", "h1", "h2", "h3", "h4", "h5", "h6", "section", "article", "header", "footer", "form", "dl", "dt", "dd", "center"];

pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        rest = &rest[p..];
        let end = rest.find(';').filter(|e| *e <= 10);
        let Some(e) = end else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..e];
        let ch = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            "copy" => Some('©'),
            "hellip" => Some('…'),
            n if n.starts_with("#x") || n.starts_with("#X") => u32::from_str_radix(&n[2..], 16).ok().and_then(char::from_u32),
            n if n.starts_with('#') => n[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn parse_attrs(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && (b[i].is_whitespace() || b[i] == '/') {
            i += 1;
        }
        let start = i;
        while i < b.len() && !b[i].is_whitespace() && b[i] != '=' && b[i] != '/' {
            i += 1;
        }
        if start == i {
            i += 1;
            continue;
        }
        let name: String = b[start..i].iter().collect::<String>().to_ascii_lowercase();
        while i < b.len() && b[i].is_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < b.len() && b[i] == '=' {
            i += 1;
            while i < b.len() && b[i].is_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == '"' || b[i] == '\'') {
                let q = b[i];
                i += 1;
                let vs = i;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
                value = b[vs..i.min(b.len())].iter().collect();
                i += 1;
            } else {
                let vs = i;
                while i < b.len() && !b[i].is_whitespace() {
                    i += 1;
                }
                value = b[vs..i].iter().collect();
            }
        }
        out.push((name, decode_entities(&value)));
    }
    out
}

/// Append the fragment's nodes to `parent`.
pub fn append(dom: &mut Dom, parent: Id, html: &str) -> Extras {
    let mut extras = Extras::default();
    let mut stack: Vec<(String, Id)> = vec![(String::new(), parent)];
    let mut rest = html;
    let mut skip_until: Option<String> = None;
    while !rest.is_empty() {
        let top = stack.last().map_or(parent, |s| s.1);
        if let Some(end) = &skip_until {
            match rest.to_ascii_lowercase().find(&format!("</{end}")) {
                Some(p) => {
                    rest = &rest[p..];
                    skip_until = None;
                }
                None => break,
            }
            continue;
        }
        match rest.find('<') {
            Some(0) => {
                if rest.starts_with("<!--") {
                    rest = rest.find("-->").map_or("", |e| &rest[e + 3..]);
                    continue;
                }
                let Some(close) = rest.find('>') else {
                    text(dom, top, rest);
                    break;
                };
                let inner = &rest[1..close];
                rest = &rest[close + 1..];
                if let Some(name) = inner.strip_prefix('/') {
                    let name = name.trim().to_ascii_lowercase();
                    if let Some(pos) = stack.iter().rposition(|(n, _)| *n == name) {
                        stack.truncate(pos.max(1));
                    }
                    continue;
                }
                if inner.starts_with('!') || inner.starts_with('?') {
                    continue;
                }
                let self_closing = inner.ends_with('/');
                let inner = inner.trim_end_matches('/');
                let (name, attrs) = match inner.find(|c: char| c.is_whitespace()) {
                    Some(p) => (inner[..p].to_ascii_lowercase(), parse_attrs(&inner[p..])),
                    None => (inner.to_ascii_lowercase(), Vec::new()),
                };
                if name == "script" || name == "style" {
                    let lower = rest.to_ascii_lowercase();
                    let end = lower.find(&format!("</{name}")).unwrap_or(rest.len());
                    let body = rest[..end].to_string();
                    if name == "script" { extras.scripts.push(body) } else { extras.styles.push(body) }
                    skip_until = Some(name);
                    continue;
                }
                let kind = match name.as_str() {
                    "br" => Kind::Br,
                    "img" => Kind::Img(attrs.iter().find(|(k, _)| k == "src").map(|(_, v)| v.trim_start_matches("./").to_string()).unwrap_or_default()),
                    "span" | "b" | "i" | "strong" | "em" | "font" | "a" | "u" | "small" | "big" | "mark" | "label" | "rb" => Kind::Span,
                    _ => Kind::Div,
                };
                let id = dom.create(kind);
                dom.node_mut(id).attrs.insert("tag".into(), name.clone());
                if BLOCK.contains(&name.as_str()) {
                    dom.node_mut(id).attrs.insert("block".into(), "true".into());
                }
                if matches!(name.as_str(), "img" | "input" | "button" | "select" | "textarea" | "canvas" | "video") {
                    dom.node_mut(id).attrs.insert("inline".into(), "true".into());
                }
                match name.as_str() {
                    "b" | "strong" => dom.style(id).font.bold = Some(true),
                    "i" | "em" => dom.style(id).font.italic = Some(true),
                    _ => {}
                }
                for (k, v) in attrs {
                    match k.as_str() {
                        "class" => dom.add_class(id, &v),
                        "style" => {
                            for (p, val) in crate::css::declarations(&v) {
                                dom.set_css(id, &p, &val);
                            }
                        }
                        "color" if name == "font" => dom.style(id).font.color = crate::dom::parse_color(&v),
                        "width" | "height" if name == "img" => dom.set_css(id, &k, &v),
                        _ => {
                            dom.node_mut(id).attrs.insert(k, v);
                        }
                    }
                }
                dom.append(top, id);
                if name == "input" && dom.node(id).attrs.get("type").is_none_or(|t| matches!(t.as_str(), "text" | "password" | "search" | "email" | "number" | "tel" | "url")) {
                    let v = dom.node(id).attrs.get("value").cloned().unwrap_or_default();
                    dom.set_value(id, &v);
                }
                if !VOID.contains(&name.as_str()) && !self_closing {
                    stack.push((name, id));
                }
            }
            Some(p) => {
                text(dom, top, &rest[..p]);
                rest = &rest[p..];
            }
            None => {
                text(dom, top, rest);
                break;
            }
        }
    }
    // `<ruby>base<rt>reading</rt></ruby>` → one ruby node.
    for r in dom.descendants(parent) {
        if !dom.alive(r) || dom.node(r).attrs.get("tag").is_none_or(|t| t != "ruby") {
            continue;
        }
        let mut base = String::new();
        let mut rt = String::new();
        for c in dom.node(r).children.clone() {
            if dom.node(c).attrs.get("tag").is_some_and(|t| t == "rt") {
                rt.push_str(&dom.text(c));
            } else if dom.node(c).attrs.get("tag").is_none_or(|t| t != "rp") {
                base.push_str(&dom.text(c));
            }
        }
        dom.clear_children(r);
        let n = dom.create(Kind::Ruby { base, rt });
        dom.append(r, n);
        dom.node_mut(r).kind = Kind::Span;
    }
    extras
}

fn text(dom: &mut Dom, parent: Id, s: &str) {
    if s.is_empty() {
        return;
    }
    let t = decode_entities(s);
    let n = t.chars().count();
    let id = dom.create(Kind::Text { text: t, shown: n });
    dom.append(parent, id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities() {
        assert_eq!(decode_entities("a&amp;b&#x41;&lt;"), "a&bA<");
        assert_eq!(decode_entities("x & y"), "x & y");
    }
}
