use crate::{
    ast::*,
    hal::{Hal, SimHal},
    token::{Error, Result, Span},
    value::Value,
};
use std::{collections::HashMap, io::Write};
#[derive(Clone)]
struct Slot {
    ty: Type,
    value: Option<Value>,
}
#[derive(Debug, PartialEq)]
enum Flow {
    Next,
    Return(Value),
    Break,
    Continue,
}
/// A reusable, bounded interpreter. Output and HAL logs are separate and inspectable.
pub struct Interpreter<H: Hal = SimHal> {
    pub hal: H,
    pub output: Vec<String>,
    pub step_limit: u64,
    scopes: Vec<HashMap<String, Slot>>,
    functions: HashMap<String, Stmt>,
    out: Option<Value>,
    steps: u64,
    depth: usize,
    frames: usize,
    output_writer: Option<Box<dyn Write>>,
}
impl Default for Interpreter<SimHal> {
    fn default() -> Self {
        Self::new(SimHal::default())
    }
}
impl<H: Hal> Interpreter<H> {
    pub fn new(hal: H) -> Self {
        Self {
            hal,
            output: Vec::new(),
            step_limit: 1_000_000,
            scopes: vec![HashMap::new()],
            functions: HashMap::new(),
            out: None,
            steps: 0,
            depth: 0,
            frames: 0,
            output_writer: None,
        }
    }
    /// Also stream output as statements execute; useful for interactive CLI hosts.
    pub fn set_output_writer(&mut self, writer: impl Write + 'static) {
        self.output_writer = Some(Box::new(writer));
    }
    pub fn run(&mut self, p: &Program) -> Result<()> {
        crate::typeck::check(p)?;
        self.scopes = vec![HashMap::new()];
        self.functions.clear();
        self.output.clear();
        self.out = None;
        self.steps = 0;
        self.depth = 0;
        self.frames = 0;
        for s in &p.statements {
            if let StmtKind::Function { name, .. } = &s.kind {
                self.functions.insert(name.clone(), s.clone());
            }
        }
        self.block(&p.statements, false)?;
        Ok(())
    }
    fn tick(&mut self, span: Span) -> Result<()> {
        self.steps += 1;
        if self.steps > self.step_limit {
            Err(Error::new(span, "execution step limit exceeded"))
        } else {
            Ok(())
        }
    }
    fn slot(&self, n: &str, span: Span) -> Result<&Slot> {
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.get(n))
            .ok_or_else(|| Error::new(span, "undeclared variable"))
    }
    fn assign(&mut self, n: &str, value: Value, span: Span) -> Result<()> {
        let s = self
            .scopes
            .iter_mut()
            .rev()
            .find_map(|s| s.get_mut(n))
            .ok_or_else(|| Error::new(span, "undeclared variable"))?;
        s.value = Some(value.coerce(s.ty, span)?);
        Ok(())
    }
    fn enter_frame(&mut self, span: Span) -> Result<()> {
        if self.frames >= 64 {
            return Err(Error::new(span, "evaluation nesting limit (64) exceeded"));
        }
        self.frames += 1;
        Ok(())
    }
    fn expr(&mut self, e: &Expr) -> Result<Value> {
        self.enter_frame(e.span)?;
        let result = self.expr_inner(e);
        self.frames -= 1;
        result
    }
    fn expr_inner(&mut self, e: &Expr) -> Result<Value> {
        self.tick(e.span)?;
        match &e.kind {
            ExprKind::Literal(l) => Ok(Value::from(l)),
            ExprKind::Var(n) => self
                .slot(n, e.span)?
                .value
                .clone()
                .ok_or_else(|| Error::new(e.span, "uninitialized variable")),
            ExprKind::Out => self
                .out
                .clone()
                .ok_or_else(|| Error::new(e.span, "missing _out")),
            ExprKind::Unary(op, a) => self.expr(a)?.unary(op, e.span),
            ExprKind::Binary(a, op, b) => {
                let a = self.expr(a)?;
                if op == "&&" && !a.boolean(e.span)? {
                    return Ok(Value::Bool(false));
                }
                if op == "||" && a.boolean(e.span)? {
                    return Ok(Value::Bool(true));
                }
                let b = self.expr(b)?;
                a.binary(op, &b, e.span)
            }
            ExprKind::Call(name, args) => {
                let mut values = Vec::new();
                for a in args {
                    values.push(self.expr(a)?);
                }
                let f = self
                    .functions
                    .get(name)
                    .cloned()
                    .ok_or_else(|| Error::new(e.span, "unknown function"))?;
                let StmtKind::Function {
                    params,
                    result,
                    body,
                    ..
                } = f.kind
                else {
                    unreachable!()
                };
                if self.depth >= 128 {
                    return Err(Error::new(e.span, "call depth limit (128) exceeded"));
                }
                self.depth += 1;
                let saved = self.scopes.split_off(1);
                self.scopes.push(HashMap::new());
                let out = self.out.take();
                let value = (|| {
                    for ((n, t), v) in params.into_iter().zip(values) {
                        self.scopes.last_mut().unwrap().insert(
                            n,
                            Slot {
                                ty: t,
                                value: Some(v.coerce(t, e.span)?),
                            },
                        );
                    }
                    let flow = self.block(&body, false)?;
                    match flow {
                        Flow::Return(v) => v.coerce(result, e.span),
                        _ if result == Type::Void => Ok(Value::Void),
                        _ => Err(Error::new(e.span, "function did not return")),
                    }
                })();
                self.scopes.truncate(1);
                self.scopes.extend(saved);
                self.out = out;
                self.depth -= 1;
                value
            }
        }
    }
    fn block(&mut self, b: &Block, scoped: bool) -> Result<Flow> {
        self.enter_frame(b.first().map(|s| s.span).unwrap_or(Span {
            line: 1,
            column: 1,
            ..Default::default()
        }))?;
        if scoped {
            self.scopes.push(HashMap::new());
        }
        let result = (|| {
            for s in b {
                let flow = self.stmt(s)?;
                if flow != Flow::Next {
                    return Ok(flow);
                }
            }
            Ok(Flow::Next)
        })();
        if scoped {
            self.scopes.pop();
        }
        self.frames -= 1;
        result
    }
    fn stmt(&mut self, s: &Stmt) -> Result<Flow> {
        self.tick(s.span)?;
        let span = s.span;
        match &s.kind {
            StmtKind::Declare(n, t, e) => {
                let value = e
                    .as_ref()
                    .map(|e| self.expr(e).and_then(|v| v.coerce(*t, span)))
                    .transpose()?;
                self.scopes
                    .last_mut()
                    .unwrap()
                    .insert(n.clone(), Slot { ty: *t, value });
            }
            StmtKind::Assign(n, e) => {
                let v = self.expr(e)?;
                self.assign(n, v, span)?;
            }
            StmtKind::Print(e) => {
                let v = self.expr(e)?;
                let line = v.to_string();
                if let Some(writer) = &mut self.output_writer {
                    writeln!(writer, "{line}")
                        .and_then(|_| writer.flush())
                        .map_err(|e| Error::new(span, format!("output failed: {e}")))?;
                }
                self.output.push(line);
            }
            StmtKind::If(c, a, b) => {
                let cond = self.expr(c)?.boolean(c.span)?;
                return self.block(if cond { a } else { b }, true);
            }
            StmtKind::While(c, b) => {
                while self.expr(c)?.boolean(c.span)? {
                    match self.block(b, true)? {
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        Flow::Break => break,
                        _ => (),
                    }
                }
            }
            StmtKind::Loop(b) => loop {
                self.tick(span)?;
                match self.block(b, true)? {
                    Flow::Return(v) => return Ok(Flow::Return(v)),
                    Flow::Break => break,
                    _ => (),
                }
            },
            StmtKind::Function { .. } => (),
            StmtKind::Return(e) => {
                return Ok(Flow::Return(match e {
                    Some(e) => self.expr(e)?,
                    None => Value::Void,
                }))
            }
            StmtKind::Break => return Ok(Flow::Break),
            StmtKind::Continue => return Ok(Flow::Continue),
            StmtKind::Command { name, args, out } => {
                let mut values = Vec::new();
                for a in args {
                    values.push(self.expr(a)?);
                }
                let int = |i: usize, t: Type| -> Result<u64> {
                    Ok(values[i].coerce(t, span)?.integer(span)? as u64)
                };
                let value = match name.as_str() {
                    "call" => values[0].clone(),
                    "pin_read" => {
                        Value::Int(self.hal.pin_read(int(0, Type::U8)? as u8, span)? as i128)
                    }
                    "pin_write" => {
                        self.hal.pin_write(
                            int(0, Type::U8)? as u8,
                            values[1].coerce(Type::Bool, span)?.boolean(span)?,
                            span,
                        )?;
                        Value::Void
                    }
                    "mem_read" => Value::Int(self.hal.mem_read(int(0, Type::Ptr)?, span)? as i128),
                    "mem_write" | "memory_write" => {
                        self.hal
                            .mem_write(int(0, Type::Ptr)?, int(1, Type::U32)? as u32, span)?;
                        Value::Void
                    }
                    "sleep" => {
                        self.hal.sleep(int(0, Type::U64)?, span)?;
                        Value::Void
                    }
                    _ => return Err(Error::new(span, "unknown command")),
                };
                if let Some(b) = out {
                    self.scopes.push(HashMap::new());
                    let previous = self.out.replace(value.clone());
                    let flow = (|| {
                        let mut offset = 0;
                        if let Some(Stmt {
                            kind: StmtKind::Declare(n, t, None),
                            ..
                        }) = b.first()
                        {
                            if self.scopes.iter().rev().any(|s| s.contains_key(n)) {
                                self.assign(n, value.clone(), span)?;
                            } else {
                                self.scopes.last_mut().unwrap().insert(
                                    n.clone(),
                                    Slot {
                                        ty: *t,
                                        value: Some(value.coerce(*t, span)?),
                                    },
                                );
                            }
                            offset = 1;
                        }
                        for s in &b[offset..] {
                            let f = self.stmt(s)?;
                            if f != Flow::Next {
                                return Ok(f);
                            }
                        }
                        Ok(Flow::Next)
                    })();
                    self.out = previous;
                    self.scopes.pop();
                    return flow;
                }
            }
        }
        Ok(Flow::Next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rerun_cleans_scopes_and_restores_context_after_errors() {
        let p = crate::compile("set $v$ : u8 = 255\n$v$ = $v$ + 1").unwrap();
        let mut i = Interpreter::default();
        assert!(i.run(&p).is_err());
        let good = crate::compile("set $v$ : u8 = 1\nprint $v$").unwrap();
        i.run(&good).unwrap();
        i.run(&good).unwrap();
        assert_eq!(i.output, ["1"]);
    }
}
