use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
mod line;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Instruction {
    pub op: String,
    pub args: Vec<String>,
    pub line: usize,
    pub end: Option<usize>,
    pub alternate: Option<usize>,
    pub preprocess: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Program {
    pub path: String,
    pub code: Vec<Instruction>,
    pub labels: BTreeMap<String, usize>,
    pub includes: Vec<String>,
    pub inline_includes: bool,
    ///Native label origin in its physical source file (zero based). Native
    ///saved positions are relative line plus a UTF16 command column.
    #[serde(default)]
    pub native_labels: BTreeMap<String, usize>,
    #[serde(default)]
    pub native_columns: BTreeMap<usize, [usize; 2]>,
}
pub fn decode_text(bytes: &[u8]) -> Result<String> {
    ensure!(bytes.len() <= 16 * 1024 * 1024, "QLIE text size limit");
    if let Some(mut rest) = bytes.strip_prefix(&[0xfe, 0xff]) {
        if rest.len() % 2 == 1 && rest.last() == Some(&0) {
            rest = &rest[..rest.len() - 1];
        }
        ensure!(rest.len() % 2 == 0, "QLIE odd UTF16 source");
        return String::from_utf16(
            &rest
                .chunks_exact(2)
                .map(|p| u16::from_be_bytes([p[0], p[1]]))
                .collect::<Vec<_>>(),
        )
        .context("QLIE UTF16 source");
    }
    if let Some(mut rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        if rest.len() % 2 == 1 && rest.last() == Some(&0) {
            rest = &rest[..rest.len() - 1];
        }
        ensure!(rest.len() % 2 == 0, "QLIE odd UTF16 source");
        return String::from_utf16(
            &rest
                .chunks_exact(2)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect::<Vec<_>>(),
        )
        .context("QLIE UTF16 source");
    }
    if is_bomless_utf16le(bytes) {
        if let Ok(decoded) = String::from_utf16(
            &bytes
                .chunks_exact(2)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect::<Vec<_>>(),
        ) {
            return Ok(decoded);
        }
    }
    // Native 8-bit loaders stop at the first NUL byte.
    let bytes = if let Some(nul) = bytes.iter().position(|&b| b == 0) {
        if nul == 0 && bytes.iter().any(|&b| b != 0) {
            anyhow::bail!("QLIE text source starts with NUL byte before binary data");
        }
        if bytes[nul..].iter().any(|&b| b != 0) {
            log::warn!(
                "QLIE decode_text: truncating 8-bit text at NUL offset {nul} ({} trailing bytes)",
                bytes.len() - nul
            );
        }
        &bytes[..nul]
    } else {
        bytes
    };
    if let Some(rest) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return std::str::from_utf8(rest)
            .map(str::to_owned)
            .context("QLIE UTF-8 source");
    }
    if bytes.is_ascii() {
        return Ok(String::from_utf8(bytes.to_vec()).unwrap());
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        if is_plausible_unmarked_utf8(text) {
            return Ok(text.to_owned());
        }
    }
    if let Some(mixed) = try_decode_mixed_sjis_gbk(bytes) {
        return Ok(mixed);
    }
    let sjis = encoding_rs::SHIFT_JIS.decode_without_bom_handling_and_without_replacement(bytes);
    let gbk = encoding_rs::GB18030.decode_without_bom_handling_and_without_replacement(bytes);
    match (sjis, gbk) {
        (Some(s), None) => Ok(s.into_owned()),
        (None, Some(g)) => Ok(g.into_owned()),
        (Some(s), Some(g)) => {
            if score_gbk_bytes(bytes) > score_sjis_bytes(bytes) {
                Ok(g.into_owned())
            } else {
                Ok(s.into_owned())
            }
        }
        (None, None) => {
            if !has_binary_control_bytes(bytes) {
                let (s_text, _) = encoding_rs::SHIFT_JIS.decode_without_bom_handling(bytes);
                let (g_text, _) = encoding_rs::GB18030.decode_without_bom_handling(bytes);
                let count_stats = |t: &str| {
                    let repl = t.chars().filter(|&c| c == '\u{FFFD}').count();
                    let non_ascii = t.chars().filter(|&c| !c.is_ascii() && c != '\u{FFFD}').count();
                    (repl, non_ascii)
                };
                let (s_repl, s_non_ascii) = count_stats(&s_text);
                let (g_repl, g_non_ascii) = count_stats(&g_text);
                let use_gbk = g_repl < s_repl
                    || (g_repl == s_repl && score_gbk_bytes(bytes) > score_sjis_bytes(bytes));
                let (enc, text, repl, non_ascii) = if use_gbk {
                    ("GBK", g_text, g_repl, g_non_ascii)
                } else {
                    ("CP932", s_text, s_repl, s_non_ascii)
                };
                if non_ascii >= 16 && repl.saturating_mul(100) <= non_ascii {
                    log::warn!(
                        "QLIE decode_text: lossy {enc} fallback ({repl} replacement chars in {non_ascii} non-ASCII chars)"
                    );
                    return Ok(text.into_owned());
                }
            }
            anyhow::bail!("QLIE text source is neither UTF-16, UTF-8, CP932, nor GBK")
        }
    }
}

fn trim_trailing_nuls(mut bytes: &[u8]) -> &[u8] {
    while let Some((&0, rest)) = bytes.split_last() {
        bytes = rest;
    }
    bytes
}

fn is_bomless_utf16le(bytes: &[u8]) -> bool {
    if bytes.len() < 2 || bytes.len() % 2 != 0 {
        return false;
    }
    let sample = &bytes[..bytes.len().min(512)];
    if !sample.contains(&0) {
        return false;
    }
    // Pure printable 8-bit ASCII/whitespace with trailing NUL padding is not UTF-16LE.
    let trimmed = trim_trailing_nuls(bytes);
    if trimmed.len() < bytes.len()
        && !trimmed.is_empty()
        && !trimmed.contains(&0)
        && trimmed
            .iter()
            .all(|&b| matches!(b, b'\t' | b'\n' | b'\r' | 0x20..=0x7e))
    {
        return false;
    }
    let mut odd_ascii_nuls = 0usize;
    let mut good_u16 = 0usize;
    let mut bad_u16 = 0usize;
    let mut units = Vec::with_capacity(sample.len() / 2);
    for pair in sample.chunks_exact(2) {
        let u = u16::from_le_bytes([pair[0], pair[1]]);
        if u == 0 {
            return false;
        }
        let hi = pair[1];
        let lo = pair[0];
        if hi == 0 && matches!(lo, b'\t' | b'\n' | b'\r' | 0x20..=0x7e) {
            odd_ascii_nuls += 1;
            good_u16 += 1;
        } else if matches!(
            u,
            0x00A0..=0x024F
                | 0x0370..=0x04FF
                | 0x2000..=0x2BFF
                | 0x3000..=0x33FF
                | 0x4E00..=0x9FFF
                | 0xF900..=0xFAFF
                | 0xFE00..=0xFFEF
                | 0xD800..=0xDFFF
        ) {
            good_u16 += 1;
        } else {
            bad_u16 += 1;
        }
        units.push(u);
    }
    if bad_u16 > 0 || good_u16 == 0 {
        return false;
    }
    if odd_ascii_nuls == 0 && !sample.chunks_exact(2).any(|p| p[0] == 0 && p[1] >= 0x20) {
        return false;
    }
    if bytes.len() > sample.len() && matches!(units.last().copied(), Some(0xD800..=0xDBFF)) {
        units.pop();
    }
    String::from_utf16(&units).is_ok()
}

fn is_plausible_unmarked_utf8(text: &str) -> bool {
    let mut high_cjk_or_wide = 0usize;
    let mut low_non_ascii = 0usize;
    for c in text.chars() {
        if c >= '\u{2000}' {
            high_cjk_or_wide += 1;
        } else if ('\u{0080}'..'\u{2000}').contains(&c) {
            low_non_ascii += 1;
        }
    }
    high_cjk_or_wide > 0 && high_cjk_or_wide >= low_non_ascii
}

fn has_binary_control_bytes(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .any(|&b| b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r' | 0x0c | 0x1a))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LineEncoding {
    Ascii,
    Sjis,
    Gbk,
}

fn classify_sjis_gbk_line(line: &[u8]) -> Option<(LineEncoding, std::borrow::Cow<'_, str>, i64)> {
    if line.is_ascii() {
        return std::str::from_utf8(line)
            .ok()
            .map(|s| (LineEncoding::Ascii, std::borrow::Cow::Borrowed(s), 0));
    }
    let sjis = encoding_rs::SHIFT_JIS.decode_without_bom_handling_and_without_replacement(line);
    let gbk = encoding_rs::GB18030.decode_without_bom_handling_and_without_replacement(line);
    match (sjis, gbk) {
        (Some(s), None) => Some((LineEncoding::Sjis, s, i64::MAX)),
        (None, Some(g)) => Some((LineEncoding::Gbk, g, i64::MAX)),
        (Some(s), Some(g)) => {
            let delta = score_sjis_bytes(line).saturating_sub(score_gbk_bytes(line));
            if delta < 0 {
                Some((LineEncoding::Gbk, g, delta.saturating_neg()))
            } else {
                Some((LineEncoding::Sjis, s, delta))
            }
        }
        (None, None) => None,
    }
}

/// Localized 8-bit QLIE scripts frequently preserve original CP932 bytes on
/// directive/identifier lines while writing translated dialogue or captions in
/// GBK/GB18030 within the same file. Whole-file GB18030 decoding succeeds on
/// most CP932 pairs and turns internal identifiers into mojibake, breaking
/// cross-file lookups against untouched CP932 system scripts. Decode strictly
/// line-by-line (0x0A is never a CP932 or GB18030 trailing byte) only when
/// every line is valid without replacement and both encodings appear strongly.
fn try_decode_mixed_sjis_gbk(bytes: &[u8]) -> Option<String> {
    const STRONG_MARGIN: i64 = 4;
    if has_binary_control_bytes(bytes) || !bytes.contains(&b'\n') {
        return None;
    }
    let mut has_strong_sjis = false;
    let mut has_strong_gbk = false;
    let mut decoded = String::with_capacity(bytes.len());
    for line in bytes.split_inclusive(|&b| b == b'\n') {
        let (enc, text, margin) = classify_sjis_gbk_line(line)?;
        if margin >= STRONG_MARGIN {
            match enc {
                LineEncoding::Sjis => has_strong_sjis = true,
                LineEncoding::Gbk => has_strong_gbk = true,
                LineEncoding::Ascii => {}
            }
        }
        decoded.push_str(&text);
    }
    (has_strong_sjis && has_strong_gbk).then_some(decoded)
}

fn score_sjis_bytes(bytes: &[u8]) -> i64 {
    let mut score = 0i64;
    let mut i = 0;
    while i < bytes.len() {
        let b1 = bytes[i];
        if b1 < 0x80 {
            i += 1;
        } else if (0xa1..=0xdf).contains(&b1) {
            score -= 2;
            i += 1;
        } else if (matches!(b1, 0x81..=0x9f | 0xe0..=0xfc)) && i + 1 < bytes.len() {
            let b2 = bytes[i + 1];
            score += if b1 == 0x82 && (0x9f..=0xf1).contains(&b2) {
                4
            } else if b1 == 0x83 && (0x40..=0x96).contains(&b2) {
                4
            } else if b1 == 0x81 && (0x40..=0xac).contains(&b2) {
                3
            } else if b1 == 0x82 && (0x4f..=0x9a).contains(&b2) {
                2
            } else if (0x88..=0x97).contains(&b1) || (b1 == 0x98 && b2 <= 0x72) {
                2
            } else if (0x98..=0x9f).contains(&b1) || (0xe0..=0xea).contains(&b1) {
                1
            } else if b1 >= 0xed {
                -1
            } else {
                1
            };
            i += 2;
        } else {
            score -= 4;
            i += 1;
        }
    }
    score
}

fn score_gbk_bytes(bytes: &[u8]) -> i64 {
    let mut score = 0i64;
    let mut i = 0;
    while i < bytes.len() {
        let b1 = bytes[i];
        if b1 < 0x80 {
            i += 1;
        } else if (0x81..=0xfe).contains(&b1) && i + 1 < bytes.len() {
            let b2 = bytes[i + 1];
            if b2 < 0x40 || b2 == 0x7f || b2 == 0xff {
                score -= 4;
            } else if (0xb0..=0xd7).contains(&b1) && (0xa1..=0xfe).contains(&b2) {
                score += 3;
            } else if (0xa1..=0xa3).contains(&b1) && (0xa1..=0xfe).contains(&b2) {
                score += 3;
            } else if (0xa4..=0xa5).contains(&b1) && (0xa1..=0xf6).contains(&b2) {
                score += 2;
            } else if (0xd8..=0xf7).contains(&b1) && (0xa1..=0xfe).contains(&b2) {
                score += 2;
            } else if (0xa6..=0xaf).contains(&b1) && (0xa1..=0xfe).contains(&b2) {
                score += 1;
            }
            i += 2;
        } else {
            score -= 4;
            i += 1;
        }
    }
    score
}
/// Chinese repacks often transcode loose (non-packed) filenames from CP932
/// bytes to GBK while packed scripts keep the original names, leaving movie
/// and asset lookups facing a mojibake spelling. Returns the corresponding
/// transcoded spelling, or None when the name does not round-trip CP932 or
/// the transcoding is a no-op.
pub fn gbk_filename(name: &str) -> Option<String> {
    let (bytes, _, had_errors) = encoding_rs::SHIFT_JIS.encode(name);
    if had_errors {
        return None;
    }
    let (decoded, _, _) = encoding_rs::GBK.decode(&bytes);
    if decoded == name {
        return None;
    }
    Some(decoded.into_owned())
}
/// Inverse of `gbk_filename` for localized scripts that reference filenames
/// transcoded to GBK while base packs retain original CP932 names.
pub fn sjis_filename(name: &str) -> Option<String> {
    let (bytes, _, had_errors) = encoding_rs::GBK.encode(name);
    if had_errors {
        return None;
    }
    let decoded = encoding_rs::SHIFT_JIS
        .decode_without_bom_handling_and_without_replacement(&bytes)?;
    if decoded == name {
        return None;
    }
    Some(decoded.into_owned())
}
/// Commas inside quoted strings, `{...}` raw literals, expressions or array
/// subscripts are data.
pub fn arguments(source: &str) -> Result<Vec<String>> {
    split_arguments(source, true)
}
/// Script command arguments (native 6C0E28). Bracket balance never fails a
/// command: a `)` or `]` without its opener is data (reader replacements yield
/// filenames and text that end in a stray closer) and splitting continues once
/// the depth is no longer positive; an opener without its closer only
/// withholds the remaining separators.
pub fn command_arguments(source: &str) -> Result<Vec<String>> {
    split_arguments(source, false)
}
fn split_arguments(source: &str, strict: bool) -> Result<Vec<String>> {
    let mut quote = false;
    let mut depth = 0i32;
    let mut brace_depth = 0i32;
    let mut start = 0;
    let mut out = Vec::new();
    for (i, c) in source.char_indices() {
        if brace_depth > 0 {
            match c {
                '{' => brace_depth += 1,
                '}' => brace_depth -= 1,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => quote = !quote,
            '{' if !quote => brace_depth = 1,
            '}' if !quote => anyhow::bail!("QLIE expression delimiter"),
            '(' | '[' if !quote => depth += 1,
            ')' | ']' if !quote => {
                depth -= 1;
                ensure!(depth >= 0 || !strict, "QLIE expression delimiter");
            }
            ',' if !quote && depth <= 0 => {
                out.push(source[start..i].trim().into());
                start = i + 1;
            }
            _ => {}
        }
    }
    ensure!(
        !quote && (depth <= 0 || !strict) && brace_depth == 0,
        "QLIE unterminated argument"
    );
    out.push(source[start..].trim().into());
    Ok(out)
}
/// Native data splitter (4E65B4), distinct from expression argument parsing.
/// Delimiters inside quotes or balanced {}, () and [] remain part of a field;
/// quote characters are retained for the caller's subsequent format pass.
pub fn split_native(source: &str, delimiter: &str, strip_space: bool, raw: bool) -> Vec<String> {
    let separator = delimiter.chars().next();
    let mut result = Vec::new();
    let mut value = String::new();
    let mut quoted = false;
    let mut depth = 0i32;
    let mut chars = source.chars().peekable();
    let mut last = None;
    while let Some(c) = chars.next() {
        last = Some(c);
        if c == '\r' && chars.peek() == Some(&'\n') {
            chars.next();
            last = Some('\n');
            result.push(std::mem::take(&mut value));
            continue;
        }
        if strip_space && matches!(c, ' ' | '\t' | '\u{a0}') {
            continue;
        }
        if !raw {
            if c == '"' {
                quoted = !quoted;
            }
            if matches!(c, '{' | '(' | '[') {
                depth += 1;
            }
            if matches!(c, '}' | ')' | ']') {
                depth -= 1;
            }
        }
        if !quoted && depth == 0 && Some(c) == separator {
            result.push(std::mem::take(&mut value));
        } else {
            value.push(c);
        }
    }
    if !value.is_empty() {
        result.push(value);
    }
    if last.is_some() && last == separator {
        result.push(String::new());
    }
    result
}
pub fn canonical(path: &str) -> Result<String> {
    let mut components = Vec::new();
    let path = path.replace('\\', "/");
    ensure!(
        !path.starts_with('/') && !path.contains(':') && !path.contains('\0'),
        "QLIE relative resource path"
    );
    for c in path.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                ensure!(components.pop().is_some(), "QLIE path escapes game root");
            }
            _ => components.push(c),
        }
    }
    // The native CP932 namespace uses composed kana. macOS loose filenames
    // commonly arrive decomposed; normalize only the logical lookup key and
    // retain the original storage spelling separately in Config.assets.
    Ok(icu_normalizer::ComposingNormalizerBorrowed::new_nfc()
        .normalize(&components.join("/"))
        .to_ascii_lowercase())
}
impl Program {
    pub fn parse(path: &str, bytes: &[u8]) -> Result<Self> {
        Self::parse_text(path, &decode_text(bytes)?)
    }
    pub fn parse_text(path: &str, text: &str) -> Result<Self> {
        Self::parse_source(path, text, true)
    }
    pub(crate) fn parse_inline(path: &str, text: &str) -> Result<Self> {
        Self::parse_source(path, text, false)
    }
    fn parse_source(path: &str, text: &str, file_admission: bool) -> Result<Self> {
        ensure!(
            text.len() <= line::MAX_TEXT_BYTES,
            "QLIE parsed text size limit"
        );
        let mut p = Self {
            path: canonical(path)?,
            code: Vec::new(),
            labels: BTreeMap::new(),
            includes: Vec::new(),
            inline_includes: false,
            native_labels: BTreeMap::new(),
            native_columns: BTreeMap::new(),
        };
        let mut blocks: Vec<(usize, Option<usize>)> = Vec::new();
        let mut preprocess = true;
        let lines = if file_admission {
            line::admit(text)?
        } else {
            line::split(text)?
        };
        for (line, admitted) in lines.iter().enumerate() {
            let source = admitted.trim_matches(|c: char| c <= '\u{20}');
            let leading =
                admitted.len() - admitted.trim_start_matches(|c: char| c <= '\u{20}').len();
            let source_column = admitted[..leading].encode_utf16().count();
            if source.is_empty() {
                if preprocess {
                    p.code.push(Instruction {
                        op: "blank".into(),
                        args: vec![],
                        line: line + 1,
                        end: None,
                        alternate: None,
                        preprocess: true,
                    });
                }
                continue;
            }
            if let Some(include) = source.strip_prefix("@@@") {
                p.includes
                    .push(include.trim_start_matches('!').trim().to_owned());
                if !include.starts_with('!') {
                    p.inline_includes = true;
                    p.code.push(Instruction {
                        op: "include".into(),
                        args: vec![include.trim().to_owned()],
                        line: line + 1,
                        end: None,
                        alternate: None,
                        preprocess: false,
                    });
                }
                continue;
            }
            if source.starts_with("@@") {
                preprocess = !source.starts_with("@@!");
                p.labels.insert(source.to_ascii_lowercase(), p.code.len());
                p.native_labels.insert(source.to_ascii_lowercase(), line);
                continue;
            }
            // Editor profile marker at the beginning of a script, not dialogue.
            if p.labels.is_empty() && source.parse::<u8>().is_ok() {
                continue;
            }
            if source.starts_with('\\') {
                let mut starts = Vec::new();
                let mut quote = false;
                let mut brace_depth = 0i32;
                for (i, c) in source.char_indices() {
                    if brace_depth > 0 {
                        match c {
                            '{' => brace_depth += 1,
                            '}' => brace_depth -= 1,
                            _ => {}
                        }
                        continue;
                    }
                    if c == '"' {
                        quote = !quote;
                    } else if !quote && c == '{' {
                        brace_depth = 1;
                    } else if !quote && c == '\\' {
                        starts.push(i);
                    }
                }
                starts.push(source.len());
                for span in starts.windows(2) {
                    let raw = source[span[0] + 1..span[1]].trim();
                    let command = raw.split(',').next().unwrap_or("").chars().take(64).collect::<String>();
                    let mut a = command_arguments(raw).with_context(|| {
                        format!("QLIE command {command} at {path}:{}", line + 1)
                    })?;
                    // A final comma terminates a native command, including
                    // `\scp,sl,\?v,...`. Interior placeholders and quoted
                    // empty strings remain actual argument fields.
                    while a.last().is_some_and(|value| value.is_empty()) {
                        a.pop();
                    }
                    if a.is_empty() {
                        continue;
                    }
                    let op = a.remove(0).to_ascii_lowercase();
                    if op == "then" {
                        continue;
                    }
                    let pc = p.code.len();
                    p.native_columns.insert(
                        pc,
                        [
                            source_column + source[..span[0]].encode_utf16().count(),
                            source_column + source[..span[1]].encode_utf16().count(),
                        ],
                    );
                    if matches!(op.as_str(), "if" | "for" | "case") {
                        blocks.push((pc, None));
                    }
                    if op == "else" {
                        let block = blocks.last_mut().context("QLIE else without block")?;
                        ensure!(block.1.is_none(), "QLIE duplicate else");
                        p.code[block.0].alternate = Some(pc + 1);
                        block.1 = Some(pc);
                    }
                    let mut instruction = Instruction {
                        op: op.clone(),
                        args: a,
                        line: line + 1,
                        end: None,
                        alternate: None,
                        preprocess,
                    };
                    // Early QLIE engines dispatch `\fi`, `\next`, and `\end`
                    // through the same block-closing opcode handler.
                    if matches!(op.as_str(), "end" | "fi" | "next") {
                        let (start, other) = blocks.pop().context("QLIE end without block")?;
                        p.code[start].end = Some(pc + 1);
                        if let Some(other) = other {
                            p.code[other].end = Some(pc + 1);
                        }
                        instruction.end = Some(start);
                    }
                    p.code.push(instruction);
                }
            } else {
                // Reader replacements run before expression/command parsing.
                // Caret macros are raw reader text too: their field values may
                // contain punctuation such as an unmatched `]` (addpri:]).
                // Preserve the complete line for rep rules, then parse the
                // resulting native commands when Machine::inject admits them.
                let (op, args) = ("text".into(), vec![source.into()]);
                p.code.push(Instruction {
                    op,
                    args,
                    line: line + 1,
                    end: None,
                    alternate: None,
                    preprocess,
                });
            }
            ensure!(p.code.len() <= 1_000_000, "QLIE instruction count limit");
        }
        for (pc, instruction) in p.code.iter().enumerate() {
            p.native_columns.entry(pc).or_insert_with(|| {
                [
                    0,
                    lines
                        .get(instruction.line.saturating_sub(1))
                        .map_or(0, |line| line.encode_utf16().count()),
                ]
            });
        }
        if !blocks.is_empty() {
            let eof = p.code.len();
            log::warn!(
                "QLIE parse_source: auto-closing {} unclosed block(s) at EOF in {path}",
                blocks.len()
            );
            while let Some((start, other)) = blocks.pop() {
                p.code[start].end = Some(eof);
                if let Some(other) = other {
                    p.code[other].end = Some(eof);
                }
            }
        }
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_text_handles_utf16_utf8_ascii_cp932_and_gbk() {
        // UTF-16LE with and without BOM, and UTF-16BE with BOM
        let mut utf16le_bom = vec![0xff, 0xfe];
        let mut utf16le_nobom = Vec::new();
        let mut utf16be_bom = vec![0xfe, 0xff];
        for u in "テスト\n测试".encode_utf16() {
            utf16le_bom.extend_from_slice(&u.to_le_bytes());
            utf16le_nobom.extend_from_slice(&u.to_le_bytes());
            utf16be_bom.extend_from_slice(&u.to_be_bytes());
        }
        assert_eq!(decode_text(&utf16le_bom).unwrap(), "テスト\n测试");
        assert_eq!(decode_text(&utf16le_nobom).unwrap(), "テスト\n测试");
        assert_eq!(decode_text(&utf16be_bom).unwrap(), "テスト\n测试");

        // UTF-8 BOM, pure ASCII, and unmarked CJK UTF-8
        assert_eq!(decode_text(b"\xef\xbb\xbfhello UTF-8").unwrap(), "hello UTF-8");
        assert_eq!(decode_text(b"\\end\n").unwrap(), "\\end\n");
        assert_eq!(
            decode_text("日本語・中文テキスト。".as_bytes()).unwrap(),
            "日本語・中文テキスト。"
        );

        // CP932 Japanese dialogue, pure-Kanji title, fullwidth font name, halfwidth katakana
        for jp in [
            "「こんにちは、テストです。」",
            "魔導書",
            "ＭＳ ゴシック",
            "ﾃｽﾄ",
        ] {
            let (bytes, _, err) = encoding_rs::SHIFT_JIS.encode(jp);
            assert!(!err);
            assert_eq!(decode_text(&bytes).unwrap(), jp);
        }

        // GBK Chinese prose that is also byte-valid CP932 + short GBK words
        for zh in [
            "你好世界，这是中文测试。",
            "中文",
            "微软雅黑",
            "宋体",
            "一",
        ] {
            let (bytes, _, err) = encoding_rs::GB18030.encode(zh);
            assert!(!err);
            assert_eq!(decode_text(&bytes).unwrap(), zh, "failed on GBK {zh}");
        }

        // Long GBK text with a single stray invalid byte falls back cleanly via lossy decoder
        let long_zh = "中文测试".repeat(30);
        let (raw_long, _, _) = encoding_rs::GB18030.encode(&long_zh);
        let mut raw_with_err = raw_long.into_owned();
        raw_with_err.push(0xff);
        assert!(decode_text(&raw_with_err).unwrap().starts_with(&long_zh));

        // Short / binary bytes are rejected
        assert!(decode_text(&[0xff, 0xff, 0x01, 0x02]).is_err());
    }

    #[test]
    fn decode_text_handles_nul_terminated_mbcs_and_bomless_utf16le() {
        // Odd-length ASCII / GBK / CP932 with trailing NUL byte(s)
        assert_eq!(decode_text(b"\\end\r\n\0").unwrap(), "\\end\r\n");

        let (gbk_odd_raw, _, err) = encoding_rs::GB18030.encode("中文测试");
        assert!(!err);
        let mut gbk_odd = gbk_odd_raw.into_owned();
        gbk_odd.push(0);
        assert_eq!(gbk_odd.len() % 2, 1);
        assert_eq!(decode_text(&gbk_odd).unwrap(), "中文测试");

        let (sjis_odd_raw, _, err) = encoding_rs::SHIFT_JIS.encode("テスト");
        assert!(!err);
        let mut sjis_odd = sjis_odd_raw.into_owned();
        sjis_odd.push(0);
        assert_eq!(sjis_odd.len() % 2, 1);
        assert_eq!(decode_text(&sjis_odd).unwrap(), "テスト");

        // Odd-length with embedded NUL + trailing garbage truncates at NUL
        let mut with_tail = gbk_odd.clone();
        with_tail.extend_from_slice(b"tail");
        assert_eq!(decode_text(&with_tail).unwrap(), "中文测试");

        // Even-length ASCII / GBK / CP932 with trailing NUL must NOT be misdecoded as UTF-16LE
        assert_eq!(decode_text(b"\\end\n\0").unwrap(), "\\end\n");
        let movie_even = b"\\movie,\"ed.ogv\"\r\n\0";
        assert_eq!(movie_even.len() % 2, 0);
        assert_eq!(decode_text(movie_even).unwrap(), "\\movie,\"ed.ogv\"\r\n");
        let (gbk_even_raw, _, err) = encoding_rs::GB18030.encode("中文测试a");
        assert!(!err);
        let mut gbk_even = gbk_even_raw.into_owned();
        gbk_even.push(0);
        assert_eq!(gbk_even.len() % 2, 0);
        assert_eq!(decode_text(&gbk_even).unwrap(), "中文测试a");

        // BOM-less UTF-16LE (including trailing \n ending in 0x00 and U+3000 starting with 0x00)
        let to_utf16le = |s: &str| {
            s.encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>()
        };
        assert_eq!(decode_text(&to_utf16le("テスト\n")).unwrap(), "テスト\n");
        assert_eq!(decode_text(&to_utf16le("　テスト")).unwrap(), "　テスト");

        // Leading NUL before binary data is rejected; all-zero decodes to empty
        assert!(decode_text(&[0x00, 0x01, 0x02, 0x03]).is_err());
        assert_eq!(decode_text(&[0x00]).unwrap(), "");

        // Explicit UTF-16LE BOM with odd non-zero trailing byte still fails
        assert!(decode_text(&[0xff, 0xfe, b'a', 0x00, 0x41]).is_err());
    }

    #[test]
    fn decode_text_handles_mixed_cp932_and_gbk_lines() {
        let sjis = |s: &str| {
            let (raw, _, err) = encoding_rs::SHIFT_JIS.encode(s);
            assert!(!err, "CP932 fixture failed for {s}");
            raw.into_owned()
        };
        let gbk = |s: &str| {
            let (raw, _, err) = encoding_rs::GB18030.encode(s);
            assert!(!err, "GB18030 fixture failed for {s}");
            raw.into_owned()
        };

        let mut raw = Vec::new();
        raw.extend_from_slice(&sjis("@@@システム\\header.s\r\n"));
        raw.extend_from_slice(&sjis("^bg0,背景画像,cut,,,\"Filter0=モノクロ\"\r\n"));
        raw.extend_from_slice(&gbk("測試角色，「這是一段繁體與簡體混合的測試對話。」\r\n"));
        raw.extend_from_slice(&sjis("^ispeed,\"背景1\",0\r\n"));
        raw.extend_from_slice(&gbk("^select1,選擇第一個項目。,選擇第二個項目。\n"));
        raw.extend_from_slice(&sjis("\\ans,\"大\""));

        let expected = concat!(
            "@@@システム\\header.s\r\n",
            "^bg0,背景画像,cut,,,\"Filter0=モノクロ\"\r\n",
            "測試角色，「這是一段繁體與簡體混合的測試對話。」\r\n",
            "^ispeed,\"背景1\",0\r\n",
            "^select1,選擇第一個項目。,選擇第二個項目。\n",
            "\\ans,\"大\"",
        );
        assert_eq!(decode_text(&raw).unwrap(), expected);

        // A file containing binary control bytes never enters mixed-line mode.
        let mut with_ctrl = raw.clone();
        with_ctrl.push(0x01);
        assert!(try_decode_mixed_sjis_gbk(&with_ctrl).is_none());

        // Single-encoding multi-line files stay on the uniform decoder path.
        let pure_jp = sjis("@@@システム\\header.s\r\n^ispeed,\"背景1\",0\r\nテスト。\r\n");
        assert!(try_decode_mixed_sjis_gbk(&pure_jp).is_none());
        assert_eq!(
            decode_text(&pure_jp).unwrap(),
            "@@@システム\\header.s\r\n^ispeed,\"背景1\",0\r\nテスト。\r\n"
        );
        let pure_zh = gbk("第一行中文内容。\r\n第二行测试对话。\r\n");
        assert!(try_decode_mixed_sjis_gbk(&pure_zh).is_none());
        assert_eq!(
            decode_text(&pure_zh).unwrap(),
            "第一行中文内容。\r\n第二行测试对话。\r\n"
        );
    }

    #[test]
    fn gbk_and_sjis_filename_transcoding_round_trips() {
        assert_eq!(gbk_filename("ロゴ.ogv").as_deref(), Some("儘僑.ogv"));
        assert_eq!(sjis_filename("儘僑.ogv").as_deref(), Some("ロゴ.ogv"));
        assert_eq!(gbk_filename("plain.png"), None);
        assert_eq!(sjis_filename("plain.png"), None);
    }

    #[test]
    fn parse_supports_fi_and_next_block_closers() {
        let src = "\
@@top
\\if,1
\\else
\\fi
\\for,i=0,i<2,i++
\\next
\\case,1
\\ans,1
\\if,1
\\fi
\\end
";
        let program = Program::parse_text("test.s", src).expect("parse fi/next blocks");
        // pc 0: if, pc 1: else, pc 2: fi
        assert_eq!(program.code[0].alternate, Some(2));
        assert_eq!(program.code[0].end, Some(3));
        assert_eq!(program.code[1].end, Some(3));
        assert_eq!(program.code[2].op, "fi");
        assert_eq!(program.code[2].end, Some(0));
        // pc 3: for, pc 4: next
        assert_eq!(program.code[3].end, Some(5));
        assert_eq!(program.code[4].op, "next");
        assert_eq!(program.code[4].end, Some(3));
        // pc 5: case, pc 6: ans, pc 7: if, pc 8: fi, pc 9: end
        assert_eq!(program.code[5].end, Some(10));
        assert_eq!(program.code[7].end, Some(9));
        assert_eq!(program.code[8].end, Some(7));
        assert_eq!(program.code[9].end, Some(5));

        assert!(Program::parse_text("err_fi.s", "\\fi\n").is_err());
        assert!(Program::parse_text("err_next.s", "\\next\n").is_err());
    }

    #[test]
    fn parse_closes_unclosed_blocks_at_eof_and_preserves_brace_literals() {
        let src = "\
@@top
\\bmat,{m/[a-zA-Z]\\d/k,\"quoted,ok\"},s
\\if,1
\\cal,x=1
\\ret
";
        let program = Program::parse_text("eof_brace.s", src).expect("parse EOF block and braces");
        assert_eq!(program.code[0].op, "bmat");
        assert_eq!(
            program.code[0].args,
            vec!["{m/[a-zA-Z]\\d/k,\"quoted,ok\"}", "s"]
        );
        assert_eq!(program.code[1].op, "if");
        assert_eq!(program.code[1].end, Some(program.code.len()));
    }

    #[test]
    fn command_arguments_keep_a_stray_closer_as_data_like_native() {
        // Native 6C0E28 withholds splitting only while the bracket depth is
        // positive: a closer without its opener is data and never fails the
        // command, and later commas still split.
        let program = Program::parse_text(
            "stray.s",
            "\\subp,se,$LOOP,file:SE/a(b)c),tail\n\\cmd,\"a,(b\"),x\n",
        )
        .expect("stray closer is command data");
        assert_eq!(program.code[0].op, "subp");
        assert_eq!(
            program.code[0].args,
            vec!["se", "$LOOP", "file:SE/a(b)c)", "tail"]
        );
        assert_eq!(program.code[1].args, vec!["\"a,(b\")", "x"]);
        // An opener without its closer withholds the remaining commas the same
        // way, so bracket balance never fails a command at parse time.
        let program = Program::parse_text("dangling.s", "\\cmd,a,(b,c\n").expect("dangling opener");
        assert_eq!(program.code[0].args, vec!["a", "(b,c"]);
        // Subscripts and assignment lists keep reporting a malformed expression,
        // and an unclosed quote or literal is still rejected.
        assert!(arguments("a),b").is_err());
        assert!(arguments("a,b(").is_err());
        assert!(command_arguments("a{b").is_err());
        assert!(command_arguments("a,\"b").is_err());
    }
}
