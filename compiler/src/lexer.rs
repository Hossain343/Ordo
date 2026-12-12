use crate::token::{Error, Result, Span, Token, TokenKind as K};

pub fn lex(source: &str) -> Result<Vec<Token>> {
    Lexer {
        source,
        pos: 0,
        line: 1,
        column: 1,
    }
    .run()
}
struct Lexer<'a> {
    source: &'a str,
    pos: usize,
    line: usize,
    column: usize,
}
impl Lexer<'_> {
    fn peek(&self) -> Option<char> {
        self.source[self.pos..].chars().next()
    }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        if c == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(c)
    }
    fn span(&self) -> Span {
        Span {
            start: self.pos,
            end: self.pos,
            line: self.line,
            column: self.column,
            end_line: self.line,
            end_column: self.column,
        }
    }
    fn run(&mut self) -> Result<Vec<Token>> {
        let mut tokens = Vec::new();
        while let Some(c) = self.peek() {
            let mut span = self.span();
            let kind =
                match c {
                    ' ' | '\t' | '\r' => {
                        self.bump();
                        continue;
                    }
                    '\n' => {
                        self.bump();
                        K::Newline
                    }
                    '/' if self.source[self.pos..].starts_with("//") => {
                        while self.peek().is_some_and(|c| c != '\n') {
                            self.bump();
                        }
                        continue;
                    }
                    '$' => {
                        self.bump();
                        let start = self.pos;
                        if !self
                            .peek()
                            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                        {
                            return Err(Error::new(span, "expected variable name after '$'"));
                        }
                        while self
                            .peek()
                            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
                        {
                            self.bump();
                        }
                        let name = self.source[start..self.pos].to_string();
                        if self.bump() != Some('$') {
                            return Err(Error::new(span, "variable identifiers must end with '$'"));
                        }
                        K::Var(name)
                    }
                    '[' => {
                        self.bump();
                        let start = self.pos;
                        while self
                            .peek()
                            .is_some_and(|c| c.is_ascii_alphabetic() || c == '/')
                        {
                            self.bump();
                        }
                        let tag = self.source[start..self.pos].to_string();
                        if self.bump() != Some(']')
                            || !matches!(
                                tag.as_str(),
                                "if" | "else"
                                    | "/if"
                                    | "while"
                                    | "/while"
                                    | "loop"
                                    | "/loop"
                                    | "fn"
                                    | "/fn"
                                    | "out"
                                    | "/out"
                            )
                        {
                            return Err(Error::new(span, "unknown or malformed block tag"));
                        }
                        K::Tag(tag)
                    }
                    '"' => {
                        self.bump();
                        let mut value = String::new();
                        loop {
                            match self.bump() {
                                Some('"') => break,
                                Some('\\') => value.push(match self.bump() {
                                    Some('n') => '\n',
                                    Some('t') => '\t',
                                    Some('"') => '"',
                                    Some('\\') => '\\',
                                    _ => return Err(Error::new(span, "unsupported string escape")),
                                }),
                                Some('\n') | None => {
                                    return Err(Error::new(span, "unterminated string"))
                                }
                                Some(c) => value.push(c),
                            }
                        }
                        K::String(value)
                    }
                    '0'..='9' => {
                        let start = self.pos;
                        if self.source[start..].starts_with("0x")
                            || self.source[start..].starts_with("0X")
                        {
                            self.bump();
                            self.bump();
                            let digits = self.pos;
                            while self.peek().is_some_and(|c| c.is_ascii_hexdigit()) {
                                self.bump();
                            }
                            let value = u64::from_str_radix(&self.source[digits..self.pos], 16)
                                .map_err(|_| {
                                    Error::new(span, "invalid or overflowing hexadecimal literal")
                                })?;
                            if self
                                .peek()
                                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
                            {
                                return Err(Error::new(span, "invalid hexadecimal suffix"));
                            }
                            K::Integer(value)
                        } else {
                            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                                self.bump();
                            }
                            let mut float = false;
                            if self.peek() == Some('.') {
                                float = true;
                                self.bump();
                                if !self.peek().is_some_and(|c| c.is_ascii_digit()) {
                                    return Err(Error::new(
                                        span,
                                        "expected digits after decimal point",
                                    ));
                                }
                                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                                    self.bump();
                                }
                            }
                            if matches!(self.peek(), Some('e' | 'E')) {
                                float = true;
                                self.bump();
                                if matches!(self.peek(), Some('+' | '-')) {
                                    self.bump();
                                }
                                let exp = self.pos;
                                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                                    self.bump();
                                }
                                if exp == self.pos {
                                    return Err(Error::new(span, "missing exponent"));
                                }
                            }
                            let number = &self.source[start..self.pos];
                            let unit_start = self.pos;
                            while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
                                self.bump();
                            }
                            let suffix = &self.source[unit_start..self.pos];
                            if suffix.is_empty() {
                                if float {
                                    let n: f64 = number
                                        .parse()
                                        .map_err(|_| Error::new(span, "invalid float"))?;
                                    if !n.is_finite() {
                                        return Err(Error::new(span, "float overflow"));
                                    }
                                    K::Float(n)
                                } else {
                                    K::Integer(number.parse().map_err(|_| {
                                        Error::new(span, "integer exceeds u64 range")
                                    })?)
                                }
                            } else {
                                let scale = match suffix {
                                    "us" => 1,
                                    "ms" => 1000,
                                    "s" => 1_000_000,
                                    _ => return Err(Error::new(span, "unknown duration suffix")),
                                };
                                if float {
                                    return Err(Error::new(
                                        span,
                                        "duration literals require whole-number units",
                                    ));
                                }
                                let n = number
                                    .parse::<u64>()
                                    .ok()
                                    .and_then(|n| n.checked_mul(scale))
                                    .ok_or_else(|| Error::new(span, "duration overflow"))?;
                                K::Integer(n)
                            }
                        }
                    }
                    c if c.is_ascii_alphabetic() || c == '_' => {
                        let start = self.pos;
                        while self
                            .peek()
                            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
                        {
                            self.bump();
                        }
                        K::Word(self.source[start..self.pos].into())
                    }
                    '(' => {
                        self.bump();
                        K::LParen
                    }
                    ')' => {
                        self.bump();
                        K::RParen
                    }
                    ',' => {
                        self.bump();
                        K::Comma
                    }
                    ':' => {
                        self.bump();
                        K::Colon
                    }
                    '=' | '!' | '<' | '>' | '+' | '-' | '*' | '/' | '%' | '&' | '|' => {
                        self.bump();
                        let mut op = c.to_string();
                        if self.peek().is_some_and(|n| {
                            matches!(
                                (c, n),
                                ('=', '=')
                                    | ('!', '=')
                                    | ('<', '=')
                                    | ('>', '=')
                                    | ('&', '&')
                                    | ('|', '|')
                                    | ('-', '>')
                            )
                        }) {
                            op.push(self.bump().unwrap());
                        }
                        if matches!(op.as_str(), "&" | "|") {
                            return Err(Error::new(span, "use && or ||"));
                        }
                        K::Op(op)
                    }
                    _ => return Err(Error::new(span, format!("unexpected character {c:?}"))),
                };
            span.end = self.pos;
            span.end_line = self.line;
            span.end_column = self.column;
            tokens.push(Token { kind, span });
        }
        tokens.push(Token {
            kind: K::Eof,
            span: self.span(),
        });
        Ok(tokens)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn token_spans_are_exact_utf8_slices() {
        let source = "set $speed$ : u8 = 42 // ignored\n";
        let tokens = lex(source).unwrap();
        for token in &tokens {
            assert!(source.is_char_boundary(token.span.start));
            assert!(source.is_char_boundary(token.span.end));
        }
        assert_eq!(&source[tokens[1].span.start..tokens[1].span.end], "$speed$");
        assert_eq!(tokens.last().unwrap().span.start, source.len());
    }
}
