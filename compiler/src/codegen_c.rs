//! Portable C11 backend with checked operations and explicit left-to-right evaluation.
use crate::{
    ast::*,
    token::{Error, Result, Span},
};
use std::{collections::HashMap, fmt::Write};
pub fn emit(program: &Program) -> Result<String> {
    crate::typeck::check(program)?;
    let mut g = Generator {
        code: String::from(include_str!("runtime_c.h")),
        next: 0,
        indent: 0,
        loops: Vec::new(),
        scopes: vec![HashMap::new()],
        out: None,
        result: Type::Void,
    };
    for s in &program.statements {
        if let StmtKind::Declare(name, t, _) = &s.kind {
            let slot = g.fresh();
            g.line(&format!(
                "static Slot {slot} = {{ .type = {}, .init = false }};",
                ty(*t)
            ));
            g.scopes[0].insert(name.clone(), slot);
        }
    }
    let globals = g.scopes[0].clone();
    for s in &program.statements {
        if let StmtKind::Function { name, params, .. } = &s.kind {
            g.line(&format!(
                "static inline V o_f_{name}({});",
                parameters(params)
            ));
        }
    }
    for s in &program.statements {
        if let StmtKind::Function {
            name,
            params,
            result,
            body,
        } = &s.kind
        {
            g.scopes = vec![globals.clone(), HashMap::new()];
            g.result = *result;
            g.line(&format!(
                "static inline V o_f_{name}({}) {{",
                parameters(params)
            ));
            g.line(&format!(
                "o_enter({}, {});\nunsigned o_function_base = o_frames;\n(void)o_function_base;",
                s.span.line, s.span.column
            ));
            for (i, (n, t)) in params.iter().enumerate() {
                let slot = g.declare(n, *t);
                g.line(&format!(
                    "o_set(&{slot}, o_arg_{i}, {}, {});",
                    s.span.line, s.span.column
                ));
            }
            g.block(body, false)?;
            g.line("o_leave(); return o_void();\n}");
        }
    }
    g.scopes = vec![globals];
    g.out = None;
    g.result = Type::Void;
    g.line("int ordo_main(void) {\no_steps = 0;\no_depth = 0;\no_frames = 0;");
    g.block(&program.statements, false)?;
    g.line("return 0;\n}\n#ifndef ORDO_NO_MAIN\nint main(void) { return ordo_main(); }\n#endif");
    Ok(g.code)
}
fn parameters(params: &[(String, Type)]) -> String {
    if params.is_empty() {
        "void".into()
    } else {
        (0..params.len())
            .map(|i| format!("V o_arg_{i}"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}
fn ty(t: Type) -> String {
    format!("T_{t:?}").to_uppercase()
}
fn c_string(s: &str) -> String {
    let mut encoded = String::from("\"");
    for byte in s.bytes() {
        write!(encoded, "\\{byte:03o}").expect("writing to String cannot fail");
    }
    encoded.push('"');
    encoded
}

struct Generator {
    code: String,
    next: usize,
    indent: usize,
    loops: Vec<String>,
    scopes: Vec<HashMap<String, String>>,
    out: Option<String>,
    result: Type,
}
impl Generator {
    fn line(&mut self, s: &str) {
        for line in s.lines() {
            let closes = usize::from(line.starts_with('}'));
            self.indent = self.indent.saturating_sub(closes);
            self.code.push_str(&"    ".repeat(self.indent));
            self.code.push_str(line);
            self.code.push('\n');
            let opens = line.chars().filter(|c| *c == '{').count();
            let ends = line.chars().filter(|c| *c == '}').count();
            self.indent = (self.indent + opens + closes).saturating_sub(ends);
        }
    }
    fn fresh(&mut self) -> String {
        self.next += 1;
        format!("o_t_{}", self.next)
    }
    fn tick(&mut self, s: Span) {
        self.line(&format!("o_tick({}, {});", s.line, s.column));
    }
    fn temp(&mut self, expression: String) -> String {
        let v = self.fresh();
        self.line(&format!("V {v} = {expression};\n(void){v};"));
        v
    }
    fn slot(&self, n: &str, span: Span) -> Result<String> {
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.get(n))
            .cloned()
            .ok_or_else(|| Error::new(span, "unknown variable in C backend"))
    }
    fn declare(&mut self, n: &str, t: Type) -> String {
        let id = self.fresh();
        self.line(&format!(
            "Slot {id} = {{ .type = {}, .init = false }};",
            ty(t)
        ));
        self.line(&format!("(void){id};"));
        self.scopes.last_mut().unwrap().insert(n.into(), id.clone());
        id
    }
    fn expr(&mut self, e: &Expr) -> Result<String> {
        self.line(&format!(
            "o_frame_enter({}, {});",
            e.span.line, e.span.column
        ));
        self.tick(e.span);
        let loc = format!("{}, {}", e.span.line, e.span.column);
        let expression = match &e.kind {
            ExprKind::Literal(l) => match l {
                Literal::Int(n) => {
                    format!("o_int(UINT64_C({}), {})", n.unsigned_abs(), n.is_negative())
                }
                Literal::Float(n) => format!("o_float({n:.17e}, {loc})"),
                Literal::Bool(b) => format!("o_bool({b})"),
                Literal::Str(s) => format!("o_str({}, {})", c_string(s), s.len()),
                Literal::Null => "o_null()".into(),
            },
            ExprKind::Var(n) => format!("o_get(&{}, {loc})", self.slot(n, e.span)?),
            ExprKind::Out => self
                .out
                .clone()
                .ok_or_else(|| Error::new(e.span, "missing capture in C backend"))?,
            ExprKind::Unary(op, a) => {
                let a = self.expr(a)?;
                format!("o_unary(\"{op}\", {a}, {loc})")
            }
            ExprKind::Binary(a, op, b) => {
                let a = self.expr(a)?;
                if op == "&&" || op == "||" {
                    let target = self.temp(a.clone());
                    self.line(&format!(
                        "if ({}o_truth({a}, {loc})) {{",
                        if op == "||" { "!" } else { "" }
                    ));
                    let b = self.expr(b)?;
                    self.line(&format!("{target} = {b};\n}}"));
                    self.line("--o_frames;");
                    return Ok(target);
                }
                let b = self.expr(b)?;
                format!("o_binary(\"{op}\", {a}, {b}, {loc})")
            }
            ExprKind::Call(n, args) => {
                let mut values = Vec::new();
                for a in args {
                    values.push(self.expr(a)?);
                }
                format!("o_f_{n}({})", values.join(", "))
            }
        };
        let result = self.temp(expression);
        self.line("--o_frames;");
        Ok(result)
    }
    fn block(&mut self, b: &Block, scoped: bool) -> Result<()> {
        if scoped {
            self.line("{");
            self.scopes.push(HashMap::new());
        }
        let base = self.fresh();
        let span = b.first().map(|s| s.span).unwrap_or(Span {
            line: 1,
            column: 1,
            ..Default::default()
        });
        self.line(&format!(
            "unsigned {base} = o_frames;\no_frame_enter({}, {});",
            span.line, span.column
        ));
        for s in b {
            self.stmt(s)?;
        }
        self.line(&format!("o_frames = {base};"));
        if scoped {
            self.scopes.pop();
            self.line("}");
        }
        Ok(())
    }
    fn stmt(&mut self, s: &Stmt) -> Result<()> {
        self.tick(s.span);
        let loc = format!("{}, {}", s.span.line, s.span.column);
        match &s.kind {
            StmtKind::Declare(n, t, e) => {
                let value = e.as_ref().map(|e| self.expr(e)).transpose()?;
                let slot = if self.scopes.len() == 1 {
                    self.slot(n, s.span)?
                } else {
                    self.declare(n, *t)
                };
                self.line(&format!("(void){slot};"));
                if let Some(v) = value {
                    self.line(&format!("o_set(&{slot}, {v}, {loc});"));
                }
            }
            StmtKind::Assign(n, e) => {
                let value = self.expr(e)?;
                let slot = self.slot(n, s.span)?;
                self.line(&format!("o_set(&{slot}, {value}, {loc});"));
            }
            StmtKind::Print(e) => {
                let value = self.expr(e)?;
                self.line(&format!("o_print({value});"));
            }
            StmtKind::If(c, a, b) => {
                let c = self.expr(c)?;
                self.line(&format!("if (o_truth({c}, {loc}))"));
                self.block(a, true)?;
                self.line("else");
                self.block(b, true)?;
            }
            StmtKind::While(c, b) => {
                self.line("while (true) {");
                let base = self.fresh();
                self.line(&format!("unsigned {base} = o_frames;\n(void){base};"));
                self.loops.push(base);
                let c = self.expr(c)?;
                self.line(&format!("if (!o_truth({c}, {loc})) break;"));
                self.block(b, true)?;
                self.loops.pop();
                self.line("}");
            }
            StmtKind::Loop(b) => {
                self.line("while (true) {");
                let base = self.fresh();
                self.line(&format!("unsigned {base} = o_frames;\n(void){base};"));
                self.loops.push(base);
                self.tick(s.span);
                self.block(b, true)?;
                self.loops.pop();
                self.line("}");
            }
            StmtKind::Break => self.line(&format!(
                "o_frames = {}; break;",
                self.loops.last().unwrap()
            )),
            StmtKind::Continue => self.line(&format!(
                "o_frames = {}; continue;",
                self.loops.last().unwrap()
            )),
            StmtKind::Function { .. } => (),
            StmtKind::Return(e) => {
                let value = match e {
                    Some(e) => self.expr(e)?,
                    None => "o_void()".into(),
                };
                self.line(&format!(
                    "o_frames = o_function_base; o_leave(); return o_coerce({value}, {}, {loc});",
                    ty(self.result)
                ));
            }
            StmtKind::Command { name, args, out } => {
                let mut values = Vec::new();
                for a in args {
                    values.push(self.expr(a)?);
                }
                let value = if name == "call" {
                    values[0].clone()
                } else {
                    self.temp(format!(
                        "o_command(\"{name}\", {}, {}, {loc})",
                        values[0],
                        values.get(1).cloned().unwrap_or_else(|| "o_void()".into())
                    ))
                };
                if let Some(b) = out {
                    self.line("{");
                    self.scopes.push(HashMap::new());
                    let previous = self.out.replace(value.clone());
                    let mut offset = 0;
                    if let Some(Stmt {
                        kind: StmtKind::Declare(n, t, None),
                        span,
                    }) = b.first()
                    {
                        let slot = match self.slot(n, *span) {
                            Ok(slot) => slot,
                            Err(_) => self.declare(n, *t),
                        };
                        self.line(&format!("o_set(&{slot}, {value}, {loc});"));
                        offset = 1;
                    }
                    for s in &b[offset..] {
                        self.stmt(s)?;
                    }
                    self.scopes.pop();
                    self.out = previous;
                    self.line("}");
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strings_are_encoded_without_c_escape_injection() {
        assert_eq!(c_string("\"\\\n"), "\"\\042\\134\\012\"");
    }
    #[test]
    fn backend_rejects_unchecked_programs() {
        let p = crate::parse_source("print $missing$").unwrap();
        assert!(emit(&p).is_err());
    }
}
