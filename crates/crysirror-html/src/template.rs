// SPDX-License-Identifier: MPL-2.0
//! JsRender templates (jsviews.com) over JSON data: `{{:path}}` (raw),
//! `{{>path}}` (HTML-escaped), `{{for path}}…{{/for}}` (each item is the
//! data, `#index`/`#getIndex()` its position), `{{if expr}}…{{else expr}}…
//! {{/if}}` and `{{!-- --}}` comments. Expressions are paths, string and
//! number literals, `#data`, comparisons (`== != === !== < > <= >=`),
//! `!`, `&&` and `||`. Anything else is an error naming the tag.
use anyhow::{Result, bail};
use serde_json::Value as J;

#[derive(Debug)]
enum Node {
    Text(String),
    Out { expr: String, escape: bool },
    For { expr: String, body: Vec<Node>, empty: Vec<Node> },
    If { branches: Vec<(Option<String>, Vec<Node>)> },
}

fn parse(src: &str) -> Result<Vec<Node>> {
    let mut pos = 0;
    let (nodes, end) = parse_until(src, &mut pos, &[])?;
    if end.is_some() {
        bail!("template: unexpected {{{{/…}}}}");
    }
    Ok(nodes)
}

/// Parse until one of `stops` (`/for`, `else`, …); returns the stop tag.
fn parse_until(src: &str, pos: &mut usize, stops: &[&str]) -> Result<(Vec<Node>, Option<String>)> {
    let mut out = Vec::new();
    while *pos < src.len() {
        let Some(open) = src[*pos..].find("{{") else {
            out.push(Node::Text(src[*pos..].to_string()));
            *pos = src.len();
            break;
        };
        if open > 0 {
            out.push(Node::Text(src[*pos..*pos + open].to_string()));
        }
        let start = *pos + open + 2;
        let Some(close) = src[start..].find("}}") else { bail!("template: unterminated {{{{") };
        let tag = src[start..start + close].trim().to_string();
        *pos = start + close + 2;
        if tag.starts_with("!--") {
            continue;
        }
        let head = tag.split_whitespace().next().unwrap_or("");
        if stops.contains(&head) || stops.iter().any(|s| tag == *s) {
            return Ok((out, Some(tag)));
        }
        if let Some(e) = tag.strip_prefix(':') {
            out.push(Node::Out { expr: e.trim().to_string(), escape: false });
        } else if let Some(e) = tag.strip_prefix('>') {
            out.push(Node::Out { expr: e.trim().to_string(), escape: true });
        } else if let Some(e) = tag.strip_prefix("for ") {
            let (body, stop) = parse_until(src, pos, &["/for", "else"])?;
            let mut empty = Vec::new();
            if stop.as_deref() == Some("else") {
                let (e2, stop2) = parse_until(src, pos, &["/for"])?;
                empty = e2;
                if stop2.is_none() {
                    bail!("template: {{{{for}}}} without {{{{/for}}}}");
                }
            } else if stop.is_none() {
                bail!("template: {{{{for}}}} without {{{{/for}}}}");
            }
            out.push(Node::For { expr: e.trim().to_string(), body, empty });
        } else if let Some(e) = tag.strip_prefix("if ") {
            let mut branches = Vec::new();
            let mut cond = Some(e.trim().to_string());
            loop {
                let (body, stop) = parse_until(src, pos, &["/if", "else"])?;
                branches.push((cond.take(), body));
                match stop {
                    Some(s) if s == "/if" => break,
                    Some(s) => {
                        let rest = s.trim_start_matches("else").trim();
                        cond = if rest.is_empty() { None } else { Some(rest.to_string()) };
                    }
                    None => bail!("template: {{{{if}}}} without {{{{/if}}}}"),
                }
            }
            out.push(Node::If { branches });
        } else {
            bail!("template: unsupported tag {{{{{tag}}}}}");
        }
    }
    Ok((out, None))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn to_text(v: &J) -> String {
    match v {
        J::Null => String::new(),
        J::String(s) => s.clone(),
        J::Bool(b) => b.to_string(),
        J::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

fn truthy(v: &J) -> bool {
    match v {
        J::Null => false,
        J::Bool(b) => *b,
        J::Number(n) => n.as_f64().is_some_and(|f| f != 0. && !f.is_nan()),
        J::String(s) => !s.is_empty(),
        _ => true,
    }
}

struct Scope<'a> {
    data: &'a J,
    index: usize,
}

fn eval(expr: &str, sc: &Scope) -> J {
    let e = expr.trim();
    for op in ["||", "&&"] {
        if let Some(p) = find_op(e, op) {
            let (a, b) = (eval(&e[..p], sc), eval(&e[p + 2..], sc));
            return J::Bool(if op == "||" { truthy(&a) || truthy(&b) } else { truthy(&a) && truthy(&b) });
        }
    }
    for op in ["!==", "===", "!=", "==", "<=", ">=", "<", ">"] {
        if let Some(p) = find_op(e, op) {
            let (a, b) = (eval(&e[..p], sc), eval(&e[p + op.len()..], sc));
            let num = |v: &J| v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()));
            let loose_eq = || match (num(&a), num(&b)) {
                (Some(x), Some(y)) if !(a.is_string() && b.is_string()) => x == y,
                _ => to_text(&a) == to_text(&b),
            };
            return J::Bool(match op {
                "===" => a == b,
                "!==" => a != b,
                "==" => loose_eq(),
                "!=" => !loose_eq(),
                _ => {
                    let (x, y) = (num(&a).unwrap_or(f64::NAN), num(&b).unwrap_or(f64::NAN));
                    match op {
                        "<" => x < y,
                        ">" => x > y,
                        "<=" => x <= y,
                        _ => x >= y,
                    }
                }
            });
        }
    }
    if let Some(r) = e.strip_prefix('!') {
        return J::Bool(!truthy(&eval(r, sc)));
    }
    if (e.starts_with('"') && e.ends_with('"') || e.starts_with('\'') && e.ends_with('\'')) && e.len() >= 2 {
        return J::String(e[1..e.len() - 1].to_string());
    }
    if let Ok(n) = e.parse::<f64>() {
        return serde_json::Number::from_f64(n).map_or(J::Null, J::Number);
    }
    match e {
        "true" => return J::Bool(true),
        "false" => return J::Bool(false),
        "#index" | "#getIndex()" => return J::from(sc.index),
        "#data" => return sc.data.clone(),
        _ => {}
    }
    let mut cur = sc.data.clone();
    for part in e.trim_start_matches("#data.").split('.') {
        cur = match (&cur, part.parse::<usize>()) {
            (J::Array(a), Ok(i)) => a.get(i).cloned().unwrap_or(J::Null),
            (J::Object(o), _) => o.get(part).cloned().unwrap_or(J::Null),
            _ => J::Null,
        };
    }
    cur
}

/// The first top-level occurrence of `op` outside quotes and parentheses.
fn find_op(e: &str, op: &str) -> Option<usize> {
    let b = e.as_bytes();
    let (mut depth, mut quote) = (0i32, None::<u8>);
    let mut i = 0;
    while i + op.len() <= b.len() {
        let c = b[i];
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == b'"' || c == b'\'' => quote = Some(c),
            None if c == b'(' => depth += 1,
            None if c == b')' => depth -= 1,
            None if depth == 0 && e[i..].starts_with(op) => {
                // `!=` inside `!==` and `=` of `==` are matched by the longer ops first.
                return Some(i);
            }
            None => {}
        }
        i += 1;
    }
    None
}

fn render_nodes(nodes: &[Node], sc: &Scope, out: &mut String) {
    for n in nodes {
        match n {
            Node::Text(t) => out.push_str(t),
            Node::Out { expr, escape: esc } => {
                let v = to_text(&eval(expr, sc));
                out.push_str(&if *esc { escape(&v) } else { v });
            }
            Node::For { expr, body, empty } => match eval(expr, sc) {
                J::Array(items) if !items.is_empty() => {
                    for (i, item) in items.iter().enumerate() {
                        render_nodes(body, &Scope { data: item, index: i }, out);
                    }
                }
                _ => render_nodes(empty, sc, out),
            },
            Node::If { branches } => {
                for (cond, body) in branches {
                    if cond.as_ref().is_none_or(|c| truthy(&eval(c, sc))) {
                        render_nodes(body, sc, out);
                        break;
                    }
                }
            }
        }
    }
}

/// Render `template` with `data` (`$.templates(t).render(data)`).
pub fn render(template: &str, data: &J) -> Result<String> {
    let nodes = parse(template)?;
    let mut out = String::new();
    render_nodes(&nodes, &Scope { data, index: 0 }, &mut out);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn for_if_and_outputs() {
        let t = "{{for list}}<li data-num=\"{{>num}}\">{{if img != \"\"}}<img src=\"{{>img}}\">{{else}}-{{/if}}{{:title}}</li>{{/for}}";
        let d = serde_json::json!({"list": [{"num": 0, "img": "", "title": "<b>a</b>"}, {"num": 1, "img": "x.png", "title": "b"}]});
        assert_eq!(render(t, &d).unwrap(), "<li data-num=\"0\">-<b>a</b></li><li data-num=\"1\"><img src=\"x.png\">b</li>");
    }
}
