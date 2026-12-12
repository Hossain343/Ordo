use crate::{
    ast::*,
    token::{Error, Result, Span},
    value::Value,
};
use std::collections::{HashMap, HashSet};
#[derive(Debug, Clone)]
pub struct Signature {
    pub params: Vec<Type>,
    pub result: Type,
}
#[derive(Clone)]
struct Binding {
    ty: Type,
    init: bool,
}
#[derive(Clone)]
struct Info {
    ty: Type,
    constant: Option<Value>,
}
pub fn check(program: &Program) -> Result<()> {
    let mut checker = Checker {
        scopes: vec![HashMap::new()],
        functions: HashMap::new(),
        out: None,
        loops: 0,
        result: None,
    };
    for s in &program.statements {
        if let StmtKind::Function {
            name,
            params,
            result,
            ..
        } = &s.kind
        {
            if reserved(name) || checker.functions.contains_key(name) {
                return Err(Error::new(s.span, "duplicate or reserved function name"));
            }
            checker.functions.insert(
                name.clone(),
                Signature {
                    params: params.iter().map(|(_, t)| *t).collect(),
                    result: *result,
                },
            );
        }
    }
    checker.block(&program.statements, false)?;
    Ok(())
}
pub fn reserved(s: &str) -> bool {
    matches!(
        s,
        "set"
            | "print"
            | "return"
            | "call"
            | "pin_read"
            | "pin_write"
            | "mem_read"
            | "mem_write"
            | "memory_write"
            | "sleep"
            | "break"
            | "continue"
            | "true"
            | "false"
            | "on"
            | "off"
            | "null"
            | "_out"
    ) || Type::parse(s).is_some()
}
struct Checker {
    scopes: Vec<HashMap<String, Binding>>,
    functions: HashMap<String, Signature>,
    out: Option<Type>,
    loops: usize,
    result: Option<Type>,
}
impl Checker {
    fn lookup(&self, n: &str, span: Span) -> Result<&Binding> {
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.get(n))
            .ok_or_else(|| Error::new(span, format!("undeclared variable ${n}$")))
    }
    fn assign(&mut self, n: &str, span: Span) -> Result<()> {
        let b = self
            .scopes
            .iter_mut()
            .rev()
            .find_map(|s| s.get_mut(n))
            .ok_or_else(|| Error::new(span, format!("undeclared variable ${n}$")))?;
        b.init = true;
        Ok(())
    }
    fn compatible(&self, info: &Info, target: Type, span: Span) -> Result<()> {
        if let Some(v) = &info.constant {
            v.coerce(target, span)?;
            return Ok(());
        }
        if info.ty.widens_to(target)
            || (info.ty == Type::Integer && target.numeric())
            || (info.ty == Type::Bool && target.integer())
            || (info.ty.integer() && target == Type::Bool)
        {
            Ok(())
        } else {
            Err(Error::new(
                span,
                format!(
                    "type mismatch: {:?} cannot be assigned to {target:?}",
                    info.ty
                ),
            ))
        }
    }
    fn expr(&self, e: &Expr) -> Result<Info> {
        self.expr_in(e, true)
    }
    fn expr_in(&self, e: &Expr, fold: bool) -> Result<Info> {
        let span = e.span;
        match &e.kind {
            ExprKind::Literal(l) => {
                let v = Value::from(l);
                Ok(Info {
                    ty: v.ty(),
                    constant: Some(v),
                })
            }
            ExprKind::Var(n) => {
                let b = self.lookup(n, span)?;
                if !b.init {
                    return Err(Error::new(
                        span,
                        format!("variable ${n}$ may be uninitialized"),
                    ));
                }
                Ok(Info {
                    ty: b.ty,
                    constant: None,
                })
            }
            ExprKind::Out => self
                .out
                .map(|ty| Info { ty, constant: None })
                .ok_or_else(|| Error::new(span, "_out is only available inside capture blocks")),
            ExprKind::Call(n, args) => {
                let sig = self
                    .functions
                    .get(n)
                    .ok_or_else(|| Error::new(span, format!("unknown function {n}")))?;
                if args.len() != sig.params.len() {
                    return Err(Error::new(span, "wrong number of function arguments"));
                }
                for (a, t) in args.iter().zip(&sig.params) {
                    self.compatible(&self.expr_in(a, fold)?, *t, a.span)?;
                }
                Ok(Info {
                    ty: sig.result,
                    constant: None,
                })
            }
            ExprKind::Unary(op, a) => {
                let a = self.expr_in(a, fold)?;
                if (op == "!" && a.ty != Type::Bool) || (op == "-" && !a.ty.numeric()) {
                    return Err(Error::new(span, "invalid unary operand type"));
                }
                let constant = a.constant.map(|v| v.unary(op, span)).transpose()?;
                Ok(Info { ty: a.ty, constant })
            }
            ExprKind::Binary(a, op, b) => {
                let a = self.expr_in(a, fold)?;
                let skip = matches!(
                    (op.as_str(), &a.constant),
                    ("&&", Some(Value::Bool(false))) | ("||", Some(Value::Bool(true)))
                );
                let b = self.expr_in(b, fold && !skip)?;
                let logic = matches!(op.as_str(), "&&" | "||");
                let comparison = matches!(op.as_str(), "==" | "!=" | "<" | ">" | "<=" | ">=");
                let ty = if logic {
                    if a.ty != Type::Bool || b.ty != Type::Bool {
                        return Err(Error::new(span, "logical operators require bool operands"));
                    }
                    Type::Bool
                } else if a.ty.numeric() && b.ty.numeric() {
                    let common = if a.ty == Type::Integer {
                        b.ty
                    } else if b.ty == Type::Integer || a.ty == b.ty {
                        a.ty
                    } else if a.ty.widens_to(b.ty) {
                        b.ty
                    } else if b.ty.widens_to(a.ty) {
                        a.ty
                    } else if a.constant.is_some() && b.constant.is_none() {
                        b.ty
                    } else if b.constant.is_some() && a.constant.is_none() {
                        a.ty
                    } else {
                        return Err(Error::new(
                            span,
                            "mixed numeric types have no lossless common type",
                        ));
                    };
                    self.compatible(&a, common, span)?;
                    self.compatible(&b, common, span)?;
                    if op == "%" && !common.integer() {
                        return Err(Error::new(span, "remainder requires integer operands"));
                    }
                    if comparison {
                        Type::Bool
                    } else {
                        common
                    }
                } else if a.ty == b.ty && matches!(op.as_str(), "==" | "!=") && a.ty != Type::Void {
                    Type::Bool
                } else {
                    return Err(Error::new(span, "incompatible binary operands"));
                };
                let constant = if !fold {
                    None
                } else if skip {
                    a.constant
                } else {
                    match (a.constant, b.constant) {
                        (Some(a), Some(b)) => Some(a.binary(op, &b, span)?),
                        _ => None,
                    }
                };
                Ok(Info { ty, constant })
            }
        }
    }
    fn condition(&self, e: &Expr) -> Result<()> {
        let info = self.expr(e)?;
        if info.ty != Type::Bool {
            return Err(Error::new(e.span, "condition must have type bool"));
        }
        Ok(())
    }
    fn block(&mut self, b: &Block, scoped: bool) -> Result<()> {
        if scoped {
            self.scopes.push(HashMap::new());
        }
        for s in b {
            self.stmt(s)?;
        }
        if scoped {
            self.scopes.pop();
        }
        Ok(())
    }
    fn stmt(&mut self, s: &Stmt) -> Result<()> {
        let span = s.span;
        match &s.kind {
            StmtKind::Declare(n, t, e) => {
                if *t == Type::Void {
                    return Err(Error::new(span, "variables cannot have type void"));
                }
                if self.scopes.last().unwrap().contains_key(n) {
                    return Err(Error::new(span, "duplicate declaration in this scope"));
                }
                if let Some(e) = e {
                    self.compatible(&self.expr(e)?, *t, e.span)?;
                }
                self.scopes.last_mut().unwrap().insert(
                    n.clone(),
                    Binding {
                        ty: *t,
                        init: e.is_some(),
                    },
                );
            }
            StmtKind::Assign(n, e) => {
                let t = self.lookup(n, span)?.ty;
                self.compatible(&self.expr(e)?, t, e.span)?;
                self.assign(n, span)?;
            }
            StmtKind::Print(e) => {
                if self.expr(e)?.ty == Type::Void {
                    return Err(Error::new(span, "cannot print void"));
                }
            }
            StmtKind::If(c, a, b) => {
                self.condition(c)?;
                let before = self.scopes.clone();
                self.block(a, true)?;
                let yes = self.scopes.clone();
                self.scopes = before;
                self.block(b, true)?;
                for (scope, other) in self.scopes.iter_mut().zip(yes) {
                    for (n, b) in scope {
                        b.init &= other[n].init;
                    }
                }
            }
            StmtKind::While(c, b) => {
                self.condition(c)?;
                let before = self.scopes.clone();
                self.loops += 1;
                self.block(b, true)?;
                self.loops -= 1;
                self.scopes = before;
            }
            StmtKind::Loop(b) => {
                let before = self.scopes.clone();
                self.loops += 1;
                self.block(b, true)?;
                self.loops -= 1;
                self.scopes = before;
            }
            StmtKind::Break | StmtKind::Continue => {
                if self.loops == 0 {
                    return Err(Error::new(span, "break/continue require an enclosing loop"));
                }
            }
            StmtKind::Return(e) => {
                let t = self
                    .result
                    .ok_or_else(|| Error::new(span, "return outside function"))?;
                match e {
                    Some(e) => self.compatible(&self.expr(e)?, t, e.span)?,
                    None if t != Type::Void => {
                        return Err(Error::new(span, "missing return value"))
                    }
                    None => (),
                }
            }
            StmtKind::Function {
                name: _,
                params,
                result,
                body,
            } => {
                if self.result.is_some() || self.scopes.len() != 1 {
                    return Err(Error::new(span, "functions must be declared at top level"));
                }
                let mut names = HashSet::new();
                let saved = self.scopes.clone();
                self.scopes = vec![saved[0].clone(), HashMap::new()];
                for (n, t) in params {
                    if *t == Type::Void || !names.insert(n) {
                        return Err(Error::new(
                            span,
                            "duplicate parameter or void parameter type",
                        ));
                    }
                    self.scopes
                        .last_mut()
                        .unwrap()
                        .insert(n.clone(), Binding { ty: *t, init: true });
                }
                self.result = Some(*result);
                self.block(body, false)?;
                if *result != Type::Void && !returns(body) {
                    return Err(Error::new(
                        span,
                        "non-void function must return on every path",
                    ));
                }
                self.result = None;
                self.scopes = saved;
            }
            StmtKind::Command { name, args, out } => {
                let result = match name.as_str() {
                    "call" => self.expr(&args[0])?.ty,
                    "pin_read" | "pin_write" => {
                        self.compatible(&self.expr(&args[0])?, Type::U8, span)?;
                        if name == "pin_write" {
                            self.compatible(&self.expr(&args[1])?, Type::Bool, span)?;
                            Type::Void
                        } else {
                            Type::U8
                        }
                    }
                    "sleep" => {
                        self.compatible(&self.expr(&args[0])?, Type::U64, span)?;
                        Type::Void
                    }
                    "mem_read" | "mem_write" | "memory_write" => {
                        self.compatible(&self.expr(&args[0])?, Type::Ptr, span)?;
                        if name == "mem_read" {
                            Type::U32
                        } else {
                            self.compatible(&self.expr(&args[1])?, Type::U32, span)?;
                            Type::Void
                        }
                    }
                    _ => return Err(Error::new(span, "unknown command")),
                };
                if let Some(body) = out {
                    if result == Type::Void {
                        return Err(Error::new(span, "cannot capture a void command"));
                    }
                    let previous = self.out.replace(result);
                    self.scopes.push(HashMap::new());
                    let mut offset = 0;
                    if let Some(Stmt {
                        kind: StmtKind::Declare(n, t, None),
                        span,
                    }) = body.first()
                    {
                        self.compatible(
                            &Info {
                                ty: result,
                                constant: None,
                            },
                            *t,
                            *span,
                        )?;
                        if let Ok(b) = self.lookup(n, *span) {
                            if b.ty != *t {
                                return Err(Error::new(
                                    *span,
                                    "capture redeclaration must match existing type",
                                ));
                            }
                            self.assign(n, *span)?;
                        } else {
                            self.scopes
                                .last_mut()
                                .unwrap()
                                .insert(n.clone(), Binding { ty: *t, init: true });
                        }
                        offset = 1;
                    }
                    for s in &body[offset..] {
                        self.stmt(s)?;
                    }
                    self.scopes.pop();
                    self.out = previous;
                }
            }
        }
        Ok(())
    }
}
fn returns(b: &Block) -> bool {
    for s in b {
        match &s.kind {
            StmtKind::Return(_) => return true,
            StmtKind::If(_, a, b) if returns(a) && returns(b) => return true,
            StmtKind::Command { out: Some(b), .. } if returns(b) => return true,
            _ => (),
        }
    }
    false
}

#[cfg(test)]
mod tests {
    #[test]
    fn check_does_not_execute_hardware() {
        assert!(crate::compile("sleep 18446744073709551615us\npin_write 4 on").is_ok());
    }
}
