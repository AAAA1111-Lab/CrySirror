// SPDX-License-Identifier: MPL-2.0
//! Syntax shared by the standalone loose YST loader and runtime.
use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;

pub(super) type Args = BTreeMap<String, String>;

/// Read space-separated KEY=VALUE arguments without cutting quoted strings
/// or expressions which contain spaces or parentheses.
pub(super) fn args(source: &str) -> Result<Args> {
    let key_name = |c: &u8| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'#';
    let key_len = |text: &str| {
        let name = text.bytes().take_while(key_name).count();
        name + usize::from(
            name > 0
                && text
                    .as_bytes()
                    .get(name)
                    .is_some_and(|c| matches!(c, b'+' | b'-')),
        )
    };
    let mut fields = Args::new();
    let mut source = source.trim();
    while !source.is_empty() {
        let equal = source.find('=').context("YST expected a named argument")?;
        let key = source[..equal].trim();
        ensure!(
            !key.is_empty() && key_len(key) == key.len(),
            "invalid YST argument key {key}"
        );
        let rest = source[equal + 1..].trim_start();
        let mut parens = 0i16;
        let mut quoted = false;
        let mut end = rest.len();
        for (idx, c) in rest.char_indices() {
            if c == '"' {
                quoted = !quoted;
            } else if !quoted {
                match c {
                    '(' => parens += 1,
                    ')' => parens -= 1,
                    c if c.is_whitespace() && parens == 0 => {
                        let following = rest[idx..].trim_start();
                        let k = key_len(following);
                        if k > 0 && following[k..].trim_start().starts_with('=') {
                            end = idx;
                            break;
                        }
                    }
                    _ => {}
                }
                ensure!(
                    (0..=32).contains(&parens),
                    "unbalanced YST argument expression"
                );
            }
        }
        ensure!(!quoted && parens == 0 && end > 0, "incomplete YST argument");
        ensure!(
            fields
                .insert(key.to_ascii_uppercase(), rest[..end].trim().into())
                .is_none(),
            "duplicate YST argument {key}"
        );
        source = rest[end..].trim_start();
    }
    Ok(fields)
}

pub(super) fn value(raw: &str) -> &str {
    raw.strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(raw)
}

pub(super) fn command(line: &str) -> Result<Option<(&str, &str, &str)>> {
    let Some(open) = line.find('[') else {
        return Ok(None);
    };
    let opcode = &line[..open];
    // The authored prose interpolation _[expr] may start the line.
    if opcode.is_empty()
        || opcode == "_"
        || !opcode.bytes().all(|c| c.is_ascii_alphabetic() || c == b'_')
    {
        return Ok(None);
    }
    let mut quoted = false;
    for (i, ch) in line[open + 1..].char_indices() {
        if ch == '"' {
            quoted = !quoted;
        } else if ch == ']' && !quoted {
            let end = open + 1 + i;
            return Ok(Some((
                opcode,
                &line[open + 1..end],
                line[end + 1..].trim_start(),
            )));
        }
    }
    bail!("unterminated YST command {opcode}")
}

/// YST permits parenthesized index expressions, semicolon-delimited
/// assignments and native commands after an assignment on the same line.
pub(super) fn assignment(source: &str) -> Result<(&str, &str)> {
    ensure!(source.starts_with(['@', '$']), "expected a YST assignment");
    let mut nesting = 0u8;
    let mut quoted = false;
    for (i, c) in source.char_indices() {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '(' => {
                ensure!(nesting < 32, "YST assignment nesting budget");
                nesting += 1;
            }
            ')' => {
                nesting = nesting
                    .checked_sub(1)
                    .context("unbalanced YST assignment")?
            }
            ';' if nesting == 0 => {
                return Ok((source[..i].trim_end(), source[i + 1..].trim_start()));
            }
            c if c.is_whitespace() && nesting == 0 => {
                let rest = source[i..].trim_start();
                let opcode_len = rest
                    .bytes()
                    .take_while(|c| c.is_ascii_alphabetic() || *c == b'_')
                    .count();
                if opcode_len > 0 && rest[opcode_len..].starts_with('[') {
                    return Ok((source[..i].trim_end(), rest));
                }
            }
            _ => {}
        }
    }
    ensure!(!quoted && nesting == 0, "unbalanced YST assignment");
    Ok((source, ""))
}

#[derive(Clone, Copy)]
struct Num(f64, bool);
impl Num {
    fn binary(self, other: Self, op: &str) -> Result<Self> {
        let (a, b, float) = (self.0, other.0, self.1 || other.1);
        let n = match op {
            "+" => a + b,
            "-" => a - b,
            "*" => a * b,
            "/" => {
                ensure!(b != 0., "YST division by zero");
                a / b
            }
            "%" => {
                ensure!(b != 0., "YST remainder by zero");
                a % b
            }
            "||" => return Ok(Self(f64::from(u8::from(a != 0. || b != 0.)), false)),
            "&&" => return Ok(Self(f64::from(u8::from(a != 0. && b != 0.)), false)),
            "==" => return Ok(Self(f64::from(u8::from(a == b)), false)),
            "!=" => return Ok(Self(f64::from(u8::from(a != b)), false)),
            "<=" => return Ok(Self(f64::from(u8::from(a <= b)), false)),
            ">=" => return Ok(Self(f64::from(u8::from(a >= b)), false)),
            "<" => return Ok(Self(f64::from(u8::from(a < b)), false)),
            ">" => return Ok(Self(f64::from(u8::from(a > b)), false)),
            _ => bail!("unsupported YST arithmetic operation"),
        };
        ensure!(
            n.is_finite() && n.abs() <= 9_007_199_254_740_992.,
            "YST numeric range"
        );
        Ok(Self(if float { n } else { n.trunc() }, float))
    }
}

pub(super) fn expr(
    source: &str,
    var: impl Fn(&str, &[i64]) -> Result<(f64, bool)>,
) -> Result<(f64, bool)> {
    ensure!(source.len() <= 384, "YST expression budget");
    let mut p = Expr { rest: source, var };
    let n = p.parse(0, 0, true)?;
    ensure!(p.rest.trim().is_empty(), "invalid YST expression: {source}");
    Ok((n.0, n.1))
}

struct Expr<'a, F> {
    rest: &'a str,
    var: F,
}
impl<F: Fn(&str, &[i64]) -> Result<(f64, bool)>> Expr<'_, F> {
    fn take(&mut self, token: &str) -> bool {
        self.rest = self.rest.trim_start();
        if let Some(r) = self.rest.strip_prefix(token) {
            self.rest = r;
            true
        } else {
            false
        }
    }
    fn parse(&mut self, minimum: u8, depth: u8, evaluate: bool) -> Result<Num> {
        ensure!(depth <= 32, "YST expression nesting budget");
        let mut lhs = if self.take("(") {
            let n = self.parse(0, depth + 1, evaluate)?;
            ensure!(self.take(")"), "unclosed YST parenthesis");
            n
        } else if self.take("-") {
            let n = self.parse(6, depth + 1, evaluate)?;
            Num(-n.0, n.1)
        } else if self.take("+") {
            self.parse(6, depth + 1, evaluate)?
        } else if self.take("@") {
            let len = self
                .rest
                .bytes()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(*c, b'_' | b'.'))
                .count();
            ensure!(len > 0, "missing YST variable name");
            let name = self.rest[..len].to_ascii_uppercase();
            self.rest = &self.rest[len..];
            let mut indices = [0i64; 2];
            let mut count = 0;
            if self.take("(") {
                loop {
                    ensure!(count < indices.len(), "YST variable selector budget");
                    indices[count] = self.parse(0, depth + 1, evaluate)?.0 as i64;
                    count += 1;
                    if !self.take(",") {
                        break;
                    }
                }
                ensure!(self.take(")"), "unclosed YST variable index");
            }
            if evaluate {
                let (value, float) = (self.var)(&name, &indices[..count])?;
                Num(value, float)
            } else {
                Num(0., false)
            }
        } else if self.take("0x") || self.take("0X") {
            let len = self.rest.bytes().take_while(u8::is_ascii_hexdigit).count();
            let value = u32::from_str_radix(&self.rest[..len], 16).context("YST hex literal")?;
            self.rest = &self.rest[len..];
            Num(f64::from(value), false)
        } else {
            let len = self
                .rest
                .bytes()
                .take_while(|c| c.is_ascii_digit() || *c == b'.')
                .count();
            let literal = &self.rest[..len];
            let value = literal.parse::<f64>().context("YST decimal literal")?;
            ensure!(
                value.is_finite() && value.abs() <= 9_007_199_254_740_992.,
                "YST literal range"
            );
            self.rest = &self.rest[len..];
            Num(value, literal.contains('.'))
        };
        loop {
            self.rest = self.rest.trim_start();
            let Some((op, prec)) = [
                ("||", 1),
                ("&&", 2),
                ("==", 3),
                ("!=", 3),
                ("<=", 3),
                (">=", 3),
                ("<", 3),
                (">", 3),
                ("+", 4),
                ("-", 4),
                ("*", 5),
                ("/", 5),
                ("%", 5),
            ]
            .into_iter()
            .find(|(op, _)| self.rest.starts_with(op)) else {
                break;
            };
            if prec < minimum {
                break;
            }
            self.take(op);
            let short_circuit = (op == "||" && lhs.0 != 0.) || (op == "&&" && lhs.0 == 0.);
            let rhs = self.parse(prec + 1, depth + 1, evaluate && !short_circuit)?;
            if evaluate {
                lhs = lhs.binary(rhs, op)?;
            }
        }
        Ok(lhs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chained_assignments_and_inline_native_block_ends() {
        let (int, tail) =
            assignment(r#"@V((@J-1)*4+@I) = 3; $S(@I)="a;b IFEND[]" IFEND[]"#).unwrap();
        assert_eq!(int, "@V((@J-1)*4+@I) = 3");
        let (text, tail) = assignment(tail).unwrap();
        assert_eq!(text, r#"$S(@I)="a;b IFEND[]""#);
        assert_eq!(tail, "IFEND[]");
        assert_eq!(assignment("@A=1 IFEND[]").unwrap(), ("@A=1", "IFEND[]"));
        assert!(assignment("@A=(1").is_err());
    }

    #[test]
    fn argument_boundaries_keep_spaces_and_quotes() {
        let fields = args(r#"NO=@COUNT+1 X=(640 - @ZX) / 2 FILE="cg/cg 2" Z=2"#).unwrap();
        assert_eq!(fields["X"], "(640 - @ZX) / 2");
        assert_eq!(value(&fields["FILE"]), "cg/cg 2");
        assert!(args("NO=1 NO=2").is_err());
        assert!(args("NO=(1").is_err());
    }
    #[test]
    fn authored_macros_preserve_quoted_arguments_defaults_and_inline_controls() {
        let mut macros = Macros::default();
        macros
            .read(
                r#"MACRO[NAME=r STR="TEXT[RETURN=1]"]
MACRO[NAME=CG STR="GOSUB[#=FADE PSTR=$_M PINT2=$_M2]" DEF="''" DEF2="0"]"#,
            )
            .unwrap();
        assert_eq!(
            macros
                .expand(r#"\CG("cg/a,b.jpg", (2+3))"#)
                .unwrap()
                .as_deref(),
            Some(r#"GOSUB[#=FADE PSTR="cg/a,b.jpg" PINT2=(2+3)]"#)
        );
        assert_eq!(
            macros.expand(r#"\CG()"#).unwrap().as_deref(),
            Some(r#"GOSUB[#=FADE PSTR="" PINT2=0]"#)
        );
        assert!(macros.expand(r"\rOriginal line text").unwrap().is_none());
    }

    #[test]
    fn integer_promotion_comparison_and_index() {
        let resolve = |name: &str, index: &[i64]| match (name, index) {
            ("REAL", []) => Ok((0.51, true)),
            ("INDEXED", [2]) => Ok((2., false)),
            _ => bail!("unknown test variable"),
        };
        assert_eq!(expr("7/3*4 == 8", resolve).unwrap(), (1., false));
        assert_eq!(expr("2*(1.0+@REAL)", resolve).unwrap(), (3.02, true));
        assert_eq!(expr("@INDEXED(1+1) - 0x4", resolve).unwrap(), (-2., false));
        assert!(expr("1/0", resolve).is_err());
        assert!(expr("2 .. 3", resolve).is_err());
        assert_eq!(
            expr("1 || 0 && @SKIPPED(0,2)", resolve).unwrap(),
            (1., false)
        );
        assert_eq!(
            expr("1 + 2 > 2 && 0 || @INDEXED(2) == 2", resolve).unwrap(),
            (1., false)
        );
        assert_eq!(expr("0 && 1/0", resolve).unwrap(), (0., false));
    }
}

#[derive(Default)]
pub(super) struct Macros(BTreeMap<String, (String, [Option<String>; 8])>);

impl Macros {
    pub fn read(&mut self, text: &str) -> Result<()> {
        for line in text.lines().map(super::source::line_code).map(str::trim) {
            let Ok(Some((name, args, tail))) = command(line) else {
                continue;
            };
            if !name.eq_ignore_ascii_case("MACRO") || !tail.is_empty() {
                continue;
            }
            let Ok(a) = self::args(args) else { continue };
            let Some(key) = a.get("NAME").map(|v| value(v)) else {
                continue;
            };
            let Some(body) = a.get("STR").map(|v| value(v)) else {
                continue;
            };
            if key.is_empty() || key.len() > 64 || body.len() > 4096 || self.0.len() >= 128 {
                continue;
            }
            let defaults = std::array::from_fn(|i| {
                let field = if i == 0 {
                    "DEF".into()
                } else {
                    format!("DEF{}", i + 1)
                };
                a.get(&field).map(|v| {
                    let raw = value(v);
                    if raw == "''" {
                        "\"\"".into()
                    } else {
                        raw.into()
                    }
                })
            });
            if let Some(alias) = a.get("NAME2").map(|v| value(v)).filter(|v| {
                !v.is_empty()
                    && v.len() < 64
                    && v.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.'))
            }) {
                self.0
                    .insert(format!("_{alias}"), (body.to_owned(), defaults.clone()));
            }
            self.0.insert(key.to_owned(), (body.to_owned(), defaults));
        }
        Ok(())
    }

    pub fn is_click(&self) -> bool {
        self.0.get("c").is_some_and(|(body, defaults)| {
            body.eq_ignore_ascii_case("TEXT[CLICK=1]") && defaults.iter().all(Option::is_none)
        })
    }

    /// Bounded whole-line source macro expansion. Parameters retain their
    /// original YST quoting and expression syntax; no raw runtime data or
    /// shell execution enters this preprocessor.
    pub fn expand(&self, line: &str) -> Result<Option<String>> {
        let Some(src) = line.strip_prefix('\\') else {
            return Ok(None);
        };
        let size = src
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(*c, b'_' | b'.'))
            .count();
        let Some((body, defaults)) = self.0.get(&src[..size]) else {
            return Ok(None);
        };
        let tail = src[size..].trim_start();
        let mut suffix = "";
        let mut args = Vec::new();
        if let Some(inner) = tail.strip_prefix('(') {
            let mut depth = 0;
            let mut quote = false;
            let mut start = 0;
            let mut end = None;
            for (i, c) in inner.char_indices() {
                if c == '"' {
                    quote = !quote;
                    continue;
                }
                if quote {
                    continue;
                }
                match c {
                    '(' => depth += 1,
                    ')' if depth > 0 => depth -= 1,
                    ',' | ')' if depth == 0 => {
                        let arg = inner[start..i].trim();
                        if !arg.is_empty() || !args.is_empty() || c == ',' {
                            args.push(arg);
                        }
                        ensure!(args.len() <= 8, "YST macro argument budget");
                        if c == ')' {
                            end = Some(i);
                            break;
                        }
                        start = i + 1;
                    }
                    _ => {}
                }
                ensure!(depth <= 32, "YST macro nesting budget");
            }
            let end = end.context("unclosed YST macro invocation")?;
            let after = inner[end + 1..].trim();
            if !after.is_empty() {
                if let Some(separated) = after.strip_prefix(';') {
                    suffix = separated.trim_start();
                } else {
                    ensure!(
                        command(after)?.is_some(),
                        "unsupported YST trailing macro source"
                    );
                    suffix = after;
                }
            }
        } else if !tail.is_empty() {
            // As in the original tutorial's "\r<text>", a single
            // character text-control macro can be the first token of a
            // display line. Leave that line to the runtime text scanner.
            return Ok(None);
        }
        let mut out = String::new();
        let mut rest = body.as_str();
        while let Some(i) = rest.find("$_M") {
            out.push_str(&rest[..i]);
            rest = &rest[i + 3..];
            let n = match rest.as_bytes().first() {
                Some(b'2'..=b'8') => {
                    let n = usize::from(rest.as_bytes()[0] - b'1');
                    rest = &rest[1..];
                    n
                }
                _ => 0,
            };
            let replacement = args
                .get(n)
                .copied()
                .filter(|v| !v.is_empty())
                .or(defaults[n].as_deref())
                .context("missing YST macro argument")?;
            out.push_str(replacement);
            ensure!(out.len() <= 8192, "YST expanded macro budget");
        }
        out.push_str(rest);
        if !suffix.is_empty() {
            out.push(';');
            out.push_str(suffix);
        }
        ensure!(out.len() <= 8192, "YST expanded macro budget");
        Ok(Some(out))
    }
}
