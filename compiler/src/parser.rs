use crate::{
    ast::*,
    token::{Error, Result, Token, TokenKind as K},
};

pub fn parse(tokens: Vec<Token>) -> Result<Program> {
    if tokens.is_empty()
        || tokens.last().is_some_and(|t| t.kind != K::Eof)
        || tokens[..tokens.len().saturating_sub(1)]
            .iter()
            .any(|t| t.kind == K::Eof)
    {
        return Err(Error::new(
            crate::token::Span {
                line: 1,
                column: 1,
                ..Default::default()
            },
            "token stream must end with a single EOF",
        ));
    }
    Parser {
        tokens,
        pos: 0,
        depth: 0,
    }
    .program()
}
struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
}
impl Parser {
    fn current(&self) -> &Token {
        &self.tokens[self.pos]
    }
    fn take(&mut self) -> Token {
        let t = self.current().clone();
        if t.kind != K::Eof {
            self.pos += 1;
        }
        t
    }
    fn err<T>(&self, message: impl Into<String>) -> Result<T> {
        Err(Error::new(self.current().span, message))
    }
    fn eat(&mut self, k: &K) -> bool {
        if &self.current().kind == k {
            self.take();
            true
        } else {
            false
        }
    }
    fn expect(&mut self, k: K) -> Result<()> {
        if self.eat(&k) {
            Ok(())
        } else {
            self.err(format!("expected {k:?}, found {:?}", self.current().kind))
        }
    }
    fn lines(&mut self) {
        while self.eat(&K::Newline) {}
    }
    fn word(&mut self) -> Result<String> {
        match self.take() {
            Token {
                kind: K::Word(s), ..
            } => Ok(s),
            t => Err(Error::new(t.span, "expected name")),
        }
    }
    fn variable(&mut self) -> Result<String> {
        match self.take() {
            Token {
                kind: K::Var(s), ..
            } => Ok(s),
            t => Err(Error::new(t.span, "expected $variable$")),
        }
    }
    fn ty(&mut self) -> Result<Type> {
        let span = self.current().span;
        let s = self.word()?;
        Type::parse(&s).ok_or_else(|| Error::new(span, format!("unknown type {s}")))
    }
    fn endline(&mut self) -> Result<()> {
        if matches!(self.current().kind, K::Newline | K::Eof | K::Tag(_)) {
            Ok(())
        } else {
            self.err("expected end of statement")
        }
    }
    fn program(mut self) -> Result<Program> {
        let statements = self.block(&[])?;
        self.expect(K::Eof)?;
        Ok(Program { statements })
    }
    fn block(&mut self, endings: &[&str]) -> Result<Block> {
        self.depth += 1;
        if self.depth > 128 {
            return self.err("block nesting limit (128) exceeded");
        }
        let mut b = Vec::new();
        self.lines();
        while self.current().kind != K::Eof {
            if let K::Tag(tag) = &self.current().kind {
                if endings.contains(&tag.as_str()) {
                    break;
                }
            }
            b.push(self.statement()?);
            self.endline()?;
            self.lines();
        }
        self.depth -= 1;
        Ok(b)
    }
    fn closed(&mut self, name: &str) -> Result<Block> {
        let b = self.block(&[name])?;
        self.expect(K::Tag(name.into()))?;
        Ok(b)
    }
    fn statement(&mut self) -> Result<Stmt> {
        let span = self.current().span;
        let kind = match self.take().kind {
            K::Word(w) if w == "set" => {
                let name = self.variable()?;
                if self.eat(&K::Colon) {
                    let ty = self.ty()?;
                    let init = if self.eat(&K::Op("=".into())) {
                        Some(self.expr(0)?)
                    } else {
                        None
                    };
                    StmtKind::Declare(name, ty, init)
                } else {
                    self.expect(K::Op("=".into()))?;
                    StmtKind::Assign(name, self.expr(0)?)
                }
            }
            K::Var(name) => {
                self.expect(K::Op("=".into()))?;
                StmtKind::Assign(name, self.expr(0)?)
            }
            K::Word(w) if w == "print" => StmtKind::Print(self.expr(0)?),
            K::Word(w) if w == "return" => {
                let value = if matches!(self.current().kind, K::Newline | K::Eof | K::Tag(_)) {
                    None
                } else {
                    Some(self.expr(0)?)
                };
                StmtKind::Return(value)
            }
            K::Word(w) if w == "break" => StmtKind::Break,
            K::Word(w) if w == "continue" => StmtKind::Continue,
            K::Tag(tag) if tag == "if" => {
                let cond = self.expr(0)?;
                self.endline()?;
                let yes = self.block(&["else", "/if"])?;
                let no = if self.eat(&K::Tag("else".into())) {
                    self.endline()?;
                    self.block(&["/if"])?
                } else {
                    Vec::new()
                };
                self.expect(K::Tag("/if".into()))?;
                StmtKind::If(cond, yes, no)
            }
            K::Tag(tag) if tag == "while" => {
                let cond = self.expr(0)?;
                self.endline()?;
                StmtKind::While(cond, self.closed("/while")?)
            }
            K::Tag(tag) if tag == "loop" => {
                self.endline()?;
                StmtKind::Loop(self.closed("/loop")?)
            }
            K::Tag(tag) if tag == "fn" => {
                let name = self.word()?;
                self.expect(K::LParen)?;
                let mut params = Vec::new();
                if !self.eat(&K::RParen) {
                    loop {
                        let n = self.variable()?;
                        self.expect(K::Colon)?;
                        params.push((n, self.ty()?));
                        if self.eat(&K::RParen) {
                            break;
                        }
                        self.expect(K::Comma)?;
                    }
                }
                let result = if self.eat(&K::Op("->".into())) {
                    self.ty()?
                } else {
                    Type::Void
                };
                self.endline()?;
                StmtKind::Function {
                    name,
                    params,
                    result,
                    body: self.closed("/fn")?,
                }
            }
            K::Word(name)
                if matches!(
                    name.as_str(),
                    "pin_read"
                        | "mem_read"
                        | "pin_write"
                        | "mem_write"
                        | "memory_write"
                        | "sleep"
                        | "call"
                ) =>
            {
                let args = if name == "call" {
                    let func = self.word()?;
                    vec![self.call(func, span)?]
                } else {
                    let n = if matches!(name.as_str(), "pin_write" | "mem_write" | "memory_write") {
                        2
                    } else {
                        1
                    };
                    let mut a = Vec::new();
                    for _ in 0..n {
                        a.push(self.expr(0)?);
                    }
                    a
                };
                let checkpoint = self.pos;
                self.lines();
                let out = if self.eat(&K::Tag("out".into())) {
                    self.endline()?;
                    Some(self.closed("/out")?)
                } else {
                    self.pos = checkpoint;
                    None
                };
                StmtKind::Command { name, args, out }
            }
            other => {
                return Err(Error::new(
                    span,
                    format!("unexpected statement {other:?}; check block pairing"),
                ))
            }
        };
        Ok(Stmt { kind, span })
    }
    fn call(&mut self, name: String, span: crate::token::Span) -> Result<Expr> {
        self.expect(K::LParen)?;
        let mut args = Vec::new();
        if !self.eat(&K::RParen) {
            loop {
                args.push(self.expr(0)?);
                if self.eat(&K::RParen) {
                    break;
                }
                self.expect(K::Comma)?;
            }
        }
        Ok(Expr {
            kind: ExprKind::Call(name, args),
            span,
        })
    }
    fn check_depth(e: &Expr) -> Result<()> {
        fn depth(e: &Expr) -> usize {
            1 + match &e.kind {
                ExprKind::Unary(_, a) => depth(a),
                ExprKind::Binary(a, _, b) => depth(a).max(depth(b)),
                ExprKind::Call(_, args) => args.iter().map(depth).max().unwrap_or(0),
                _ => 0,
            }
        }
        if depth(e) > 128 {
            Err(Error::new(
                e.span,
                "expression tree nesting limit (128) exceeded",
            ))
        } else {
            Ok(())
        }
    }
    fn expr(&mut self, min: u8) -> Result<Expr> {
        self.depth += 1;
        if self.depth > 128 {
            return self.err("expression nesting limit (128) exceeded");
        }
        let t = self.take();
        let span = t.span;
        let mut lhs = match t.kind {
            K::Integer(n) => Expr {
                kind: ExprKind::Literal(Literal::Int(n as i128)),
                span,
            },
            K::Float(n) => Expr {
                kind: ExprKind::Literal(Literal::Float(n)),
                span,
            },
            K::String(s) => Expr {
                kind: ExprKind::Literal(Literal::Str(s)),
                span,
            },
            K::Var(s) => Expr {
                kind: ExprKind::Var(s),
                span,
            },
            K::Word(s) if matches!(s.as_str(), "true" | "false" | "on" | "off") => Expr {
                kind: ExprKind::Literal(Literal::Bool(matches!(s.as_str(), "true" | "on"))),
                span,
            },
            K::Word(s) if s == "null" => Expr {
                kind: ExprKind::Literal(Literal::Null),
                span,
            },
            K::Word(s) if s == "_out" => Expr {
                kind: ExprKind::Out,
                span,
            },
            K::Word(s) => self.call(s, span)?,
            K::Op(op) if op == "-" || op == "!" => Expr {
                kind: ExprKind::Unary(op, Box::new(self.expr(7)?)),
                span,
            },
            K::LParen => {
                let e = self.expr(0)?;
                self.expect(K::RParen)?;
                e
            }
            _ => return Err(Error::new(span, "expected expression")),
        };
        Self::check_depth(&lhs)?;
        while let K::Op(op) = &self.current().kind {
            let prec = match op.as_str() {
                "||" => 1,
                "&&" => 2,
                "==" | "!=" => 3,
                "<" | ">" | "<=" | ">=" => 4,
                "+" | "-" => 5,
                "*" | "/" | "%" => 6,
                _ => break,
            };
            if prec < min {
                break;
            }
            let op = op.clone();
            self.take();
            let rhs = self.expr(prec + 1)?;
            lhs = Expr {
                kind: ExprKind::Binary(Box::new(lhs), op, Box::new(rhs)),
                span,
            };
            Self::check_depth(&lhs)?;
        }
        self.depth -= 1;
        Ok(lhs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_public_token_stream_is_an_error() {
        assert!(parse(Vec::new()).is_err());
        assert!(parse(vec![Token {
            kind: K::Integer(1),
            span: Default::default()
        }])
        .is_err());
    }
    #[test]
    fn ast_preserves_precedence() {
        let p = crate::parse_source("print 2 + 3 * 4").unwrap();
        let StmtKind::Print(Expr {
            kind: ExprKind::Binary(_, op, rhs),
            ..
        }) = &p.statements[0].kind
        else {
            panic!("expected binary expression")
        };
        assert_eq!(op, "+");
        assert!(matches!(&rhs.kind, ExprKind::Binary(_,op,_) if op == "*"));
    }
}
