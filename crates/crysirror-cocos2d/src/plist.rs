// SPDX-License-Identifier: MPL-2.0
//! XML property lists (`FileUtils::getValueMapFromFile`) and the
//! `{x,y}` / `{{x,y},{w,h}}` strings of `PointFromString`/`RectFromString`.
use crate::math::{Rect, Size, Vec2};
use crate::xml::{self, Element};
use anyhow::{Context, Result, bail};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Plist {
    Dict(BTreeMap<String, Plist>),
    Array(Vec<Plist>),
    String(String),
    Integer(i64),
    Real(f64),
    Bool(bool),
    Data(Vec<u8>),
}

impl Plist {
    pub fn get(&self, key: &str) -> Option<&Plist> {
        match self {
            Plist::Dict(d) => d.get(key),
            _ => None,
        }
    }
    pub fn dict(&self) -> Option<&BTreeMap<String, Plist>> {
        match self {
            Plist::Dict(d) => Some(d),
            _ => None,
        }
    }
    pub fn str(&self) -> Option<&str> {
        match self {
            Plist::String(s) => Some(s),
            _ => None,
        }
    }
    /// `Value::asFloat`: numbers and numeric strings.
    pub fn f64(&self) -> Option<f64> {
        match self {
            Plist::Integer(i) => Some(*i as f64),
            Plist::Real(r) => Some(*r),
            Plist::Bool(b) => Some(f64::from(u8::from(*b))),
            Plist::String(s) => s.trim().parse().ok().or(Some(atof(s))),
            _ => None,
        }
    }
    pub fn bool(&self) -> Option<bool> {
        match self {
            Plist::Bool(b) => Some(*b),
            Plist::Integer(i) => Some(*i != 0),
            Plist::String(s) => Some(!(s == "0" || s == "false" || s.is_empty())),
            _ => None,
        }
    }
    pub fn num(&self, key: &str) -> f64 {
        self.get(key).and_then(Plist::f64).unwrap_or(0.)
    }
    pub fn text(&self, key: &str) -> &str {
        self.get(key).and_then(Plist::str).unwrap_or("")
    }
}

/// C `atof` prefix parsing.
fn atof(s: &str) -> f64 {
    let s = s.trim_start();
    let end = s.char_indices().take_while(|(i, c)| c.is_ascii_digit() || *c == '.' || ((*c == '-' || *c == '+') && *i == 0) || *c == 'e' || *c == 'E').count();
    (0..=end).rev().find_map(|n| s.get(..n)?.parse().ok()).unwrap_or(0.)
}

fn value(e: &Element) -> Result<Plist> {
    Ok(match e.name.as_str() {
        "dict" => {
            let mut out = BTreeMap::new();
            let mut key = None;
            for c in &e.children {
                if c.name == "key" {
                    key = Some(c.text.clone());
                } else if let Some(k) = key.take() {
                    out.insert(k, value(c)?);
                }
            }
            Plist::Dict(out)
        }
        "array" => Plist::Array(e.children.iter().map(value).collect::<Result<_>>()?),
        "string" | "date" => Plist::String(e.text.clone()),
        "integer" => Plist::Integer(e.text.trim().parse().unwrap_or_else(|_| atof(&e.text) as i64)),
        "real" => Plist::Real(atof(&e.text)),
        "true" => Plist::Bool(true),
        "false" => Plist::Bool(false),
        "data" => {
            use base64::Engine;
            let clean: String = e.text.chars().filter(|c| !c.is_whitespace()).collect();
            Plist::Data(base64::engine::general_purpose::STANDARD.decode(clean).context("plist data")?)
        }
        other => bail!("unknown plist element <{other}>"),
    })
}

pub fn parse(bytes: &[u8]) -> Result<Plist> {
    let root = xml::parse(bytes)?;
    let top = if root.name == "plist" { root.children.first().context("empty plist")? } else { &root };
    value(top)
}

fn numbers(s: &str) -> Vec<f32> {
    s.split(|c: char| c == '{' || c == '}' || c == ',').filter_map(|p| p.trim().parse::<f32>().ok().or_else(|| (!p.trim().is_empty()).then(|| atof(p) as f32))).collect()
}

/// `PointFromString`.
pub fn point(s: &str) -> Vec2 {
    let n = numbers(s);
    if n.len() < 2 { Vec2::ZERO } else { Vec2::new(n[0], n[1]) }
}
/// `SizeFromString`.
pub fn size(s: &str) -> Size {
    let n = numbers(s);
    if n.len() < 2 { Size::ZERO } else { Size::new(n[0], n[1]) }
}
/// `RectFromString`.
pub fn rect(s: &str) -> Rect {
    let n = numbers(s);
    if n.len() < 4 { Rect::default() } else { Rect::new(n[0], n[1], n[2], n[3]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_packer_plist_and_geometry_strings() -> Result<()> {
        let doc = br#"<?xml version="1.0"?><plist version="1.0"><dict><key>frames</key><dict>
            <key>a.png</key><dict><key>frame</key><string>{{768,1342},{154,46}}</string><key>rotated</key><true/></dict></dict>
            <key>metadata</key><dict><key>format</key><integer>2</integer><key>size</key><string>{2047,1390}</string></dict></dict></plist>"#;
        let p = parse(doc)?;
        let a = p.get("frames").and_then(|f| f.get("a.png")).context("frame")?;
        assert_eq!(rect(a.text("frame")), Rect::new(768., 1342., 154., 46.));
        assert_eq!(a.get("rotated").and_then(Plist::bool), Some(true));
        assert_eq!(p.get("metadata").map(|m| m.num("format")), Some(2.));
        assert_eq!(point("{-2,2}"), Vec2::new(-2., 2.));
        Ok(())
    }
}
