use super::*;

#[derive(Debug)]
pub(super) struct Node {
    pub kind: i32,
    pub start: usize,
    pub end: usize,
    pub text: Vec<u16>,
    pub children: Vec<usize>,
    pub name: Option<Vec<u16>>,
    pub name_start: usize,
}

#[derive(Clone, Copy, Default)]
pub(super) struct ParseOptions {
    pub max_depth: usize,
    pub trailing: bool,
    pub comments: bool,
}

fn reserve<T>(values: &mut Vec<T>, count: usize) -> Result<()> {
    values
        .try_reserve(count)
        .map_err(|_| managed("System.OutOfMemoryException", "JSON parser storage"))
}

fn syntax(message: &str) -> Error {
    managed("System.Text.Json.JsonReaderException", message)
}

struct Parser<'a> {
    input: &'a [u16],
    at: usize,
    options: ParseOptions,
    nodes: Vec<Node>,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u16> {
        self.input.get(self.at).copied()
    }

    fn skip(&mut self) -> Result<()> {
        loop {
            while matches!(self.peek(), Some(9 | 10 | 13 | 32)) {
                self.at += 1;
            }
            if self.peek() != Some(47) || !self.options.comments {
                return Ok(());
            }
            match self.input.get(self.at + 1).copied() {
                Some(47) => {
                    self.at += 2;
                    while self.peek().is_some_and(|c| c != 10 && c != 13) {
                        self.at += 1;
                    }
                }
                Some(42) => {
                    self.at += 2;
                    loop {
                        if self.input.get(self.at..self.at + 2) == Some(&[42, 47][..]) {
                            self.at += 2;
                            break;
                        }
                        if self.at == self.input.len() {
                            return Err(syntax("unterminated JSON comment"));
                        }
                        self.at += 1;
                    }
                }
                _ => return Err(syntax("invalid JSON comment")),
            }
        }
    }

    fn hex(&mut self) -> Result<u16> {
        let mut value = 0;
        for _ in 0..4 {
            let digit = match self.peek() {
                Some(c @ 48..=57) => c - 48,
                Some(c @ 65..=70) => c - 55,
                Some(c @ 97..=102) => c - 87,
                _ => return Err(syntax("invalid JSON unicode escape")),
            };
            value = (value << 4) | digit;
            self.at += 1;
        }
        Ok(value)
    }

    fn string(&mut self) -> Result<Vec<u16>> {
        if self.peek() != Some(34) {
            return Err(syntax("JSON property name must be a string"));
        }
        self.at += 1;
        let mut out = Vec::new();
        loop {
            let c = self
                .peek()
                .ok_or_else(|| syntax("unterminated JSON string"))?;
            self.at += 1;
            match c {
                34 => return Ok(out),
                0..=31 => return Err(syntax("unescaped JSON control character")),
                92 => {
                    let c = self
                        .peek()
                        .ok_or_else(|| syntax("unterminated JSON escape"))?;
                    self.at += 1;
                    let decoded = match c {
                        34 | 47 | 92 => c,
                        98 => 8,
                        102 => 12,
                        110 => 10,
                        114 => 13,
                        116 => 9,
                        117 => self.hex()?,
                        _ => return Err(syntax("invalid JSON escape")),
                    };
                    reserve(&mut out, 1)?;
                    out.push(decoded);
                }
                _ => {
                    reserve(&mut out, 1)?;
                    out.push(c);
                }
            }
        }
    }

    fn number(&mut self) -> Result<()> {
        if self.peek() == Some(45) {
            self.at += 1;
        }
        match self.peek() {
            Some(48) => self.at += 1,
            Some(49..=57) => {
                while matches!(self.peek(), Some(48..=57)) {
                    self.at += 1;
                }
            }
            _ => return Err(syntax("JSON number requires an integer part")),
        }
        if self.peek() == Some(46) {
            self.at += 1;
            let start = self.at;
            while matches!(self.peek(), Some(48..=57)) {
                self.at += 1;
            }
            if start == self.at {
                return Err(syntax("JSON fraction requires digits"));
            }
        }
        if matches!(self.peek(), Some(69 | 101)) {
            self.at += 1;
            if matches!(self.peek(), Some(43 | 45)) {
                self.at += 1;
            }
            let start = self.at;
            while matches!(self.peek(), Some(48..=57)) {
                self.at += 1;
            }
            if start == self.at {
                return Err(syntax("JSON exponent requires digits"));
            }
        }
        Ok(())
    }

    fn value(&mut self, name: Option<Vec<u16>>, name_start: usize) -> Result<usize> {
        self.skip()?;
        let start = self.at;
        let mut text = Vec::new();
        let kind = match self.peek() {
            Some(123) => {
                self.at += 1;
                1
            }
            Some(91) => {
                self.at += 1;
                2
            }
            Some(34) => {
                text = self.string()?;
                3
            }
            Some(45 | 48..=57) => {
                self.number()?;
                4
            }
            Some(116) => {
                self.literal(b"true")?;
                5
            }
            Some(102) => {
                self.literal(b"false")?;
                6
            }
            Some(110) => {
                self.literal(b"null")?;
                7
            }
            _ => return Err(syntax("invalid or missing JSON value")),
        };
        reserve(&mut self.nodes, 1)?;
        let index = self.nodes.len();
        self.nodes.push(Node {
            kind,
            start,
            end: self.at,
            text,
            children: Vec::new(),
            name,
            name_start,
        });
        Ok(index)
    }

    fn literal(&mut self, text: &[u8]) -> Result<()> {
        for &c in text {
            if self.peek() != Some(u16::from(c)) {
                return Err(syntax("invalid JSON literal"));
            }
            self.at += 1;
        }
        Ok(())
    }

    fn finish(mut self) -> Result<Vec<Node>> {
        let root = self.value(None, 0)?;
        // Each frame stores the node and whether it expects a first value,
        // a delimiter, or a value following a comma. Depth never uses Rust recursion.
        let mut stack = Vec::<(usize, u8)>::new();
        if self.nodes[root].kind <= 2 {
            reserve(&mut stack, 1)?;
            stack.push((root, 0));
        }
        let max_depth = if self.options.max_depth == 0 {
            64
        } else {
            self.options.max_depth
        };
        while let Some(&(index, state)) = stack.last() {
            if stack.len() > max_depth {
                return Err(syntax("JSON maximum depth exceeded"));
            }
            self.skip()?;
            let kind = self.nodes[index].kind;
            let close = if kind == 1 { 125 } else { 93 };
            if self.peek() == Some(close) {
                if state == 2 && !self.options.trailing {
                    return Err(syntax("JSON trailing comma is disabled"));
                }
                self.at += 1;
                self.nodes[index].end = self.at;
                stack.pop();
                continue;
            }
            if state == 1 {
                if self.peek() != Some(44) {
                    return Err(syntax(
                        "JSON container requires a comma or closing delimiter",
                    ));
                }
                self.at += 1;
                stack.last_mut().unwrap().1 = 2;
                continue;
            }
            let name_start = self.at;
            let name = if kind == 1 {
                let name = self.string()?;
                self.skip()?;
                if self.peek() != Some(58) {
                    return Err(syntax("JSON property requires a colon"));
                }
                self.at += 1;
                Some(name)
            } else {
                None
            };
            let child = self.value(name, name_start)?;
            reserve(&mut self.nodes[index].children, 1)?;
            self.nodes[index].children.push(child);
            stack.last_mut().unwrap().1 = 1;
            if self.nodes[child].kind <= 2 {
                reserve(&mut stack, 1)?;
                stack.push((child, 0));
            }
        }
        self.skip()?;
        if self.at != self.input.len() {
            return Err(syntax("content follows the JSON root"));
        }
        Ok(self.nodes)
    }
}

pub(super) fn parse(input: &[u16], options: ParseOptions) -> Result<Vec<Node>> {
    Parser {
        input,
        at: 0,
        options,
        nodes: Vec::new(),
    }
    .finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn json_iterative_parser_preserves_duplicates_raw_numbers_and_utf16() {
        let input: Vec<_> = "{\"x\":1.20e+3,\"x\":[true,null,\"\\uD83D\\uDE80\"]}"
            .encode_utf16()
            .collect();
        let nodes = parse(&input, ParseOptions::default()).unwrap();
        assert_eq!(nodes[0].children, [1, 2]);
        assert_eq!(nodes[1].name.as_ref().unwrap(), &vec![120]);
        assert_eq!(nodes[2].children, [3, 4, 5]);
        assert_eq!(nodes[5].text, [0xd83d, 0xde80]);
        assert_eq!(
            String::from_utf16(&input[nodes[1].start..nodes[1].end]).unwrap(),
            "1.20e+3"
        );
    }
    #[test]
    fn json_iterative_parser_rejects_bad_grammar_and_respects_depth() {
        for text in [
            "",
            "01",
            "+1",
            "1.",
            "1e",
            "NaN",
            "[1,]",
            "{\"a\":}",
            "{a:1}",
            "true false",
            "\"a\n\"",
            "[}",
            "{\"a\":1,,\"b\":2}",
        ] {
            assert!(
                parse(
                    &text.encode_utf16().collect::<Vec<_>>(),
                    ParseOptions::default()
                )
                .is_err(),
                "{text}"
            );
        }
        let text = format!("{}0{}", "[".repeat(2048), "]".repeat(2048));
        let input: Vec<_> = text.encode_utf16().collect();
        assert!(parse(&input, ParseOptions::default()).is_err());
        assert_eq!(
            parse(
                &input,
                ParseOptions {
                    max_depth: 2048,
                    ..ParseOptions::default()
                }
            )
            .unwrap()
            .len(),
            2049
        );
        assert!(parse(
            &"[/*x*/1,]".encode_utf16().collect::<Vec<_>>(),
            ParseOptions {
                comments: true,
                trailing: true,
                ..ParseOptions::default()
            }
        )
        .is_ok());
    }
}
