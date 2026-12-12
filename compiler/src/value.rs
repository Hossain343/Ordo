use crate::{
    ast::{Literal, Type},
    token::{Error, Result, Span},
};
use std::fmt;
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i128),
    Float(f64),
    Bool(bool),
    Str(String),
    Null,
    Void,
}
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(n) => write!(f, "{n}"),
            Self::Float(n) => write!(f, "{n:.6}"),
            Self::Bool(b) => write!(f, "{b}"),
            Self::Str(s) => write!(f, "{s}"),
            Self::Null => write!(f, "null"),
            Self::Void => write!(f, "void"),
        }
    }
}
impl From<&Literal> for Value {
    fn from(l: &Literal) -> Self {
        match l {
            Literal::Int(n) => Self::Int(*n),
            Literal::Float(n) => Self::Float(*n),
            Literal::Bool(b) => Self::Bool(*b),
            Literal::Str(s) => Self::Str(s.clone()),
            Literal::Null => Self::Null,
        }
    }
}
impl Value {
    pub fn ty(&self) -> Type {
        match self {
            Self::Int(_) => Type::Integer,
            Self::Float(_) => Type::F64,
            Self::Bool(_) => Type::Bool,
            Self::Str(_) => Type::Str,
            Self::Null => Type::Ptr,
            Self::Void => Type::Void,
        }
    }
    pub fn integer(&self, span: Span) -> Result<i128> {
        match self {
            Self::Int(n) => Ok(*n),
            Self::Bool(b) => Ok(i128::from(*b)),
            Self::Null => Ok(0),
            _ => Err(Error::new(span, "expected integer")),
        }
    }
    pub fn boolean(&self, span: Span) -> Result<bool> {
        match self {
            Self::Bool(b) => Ok(*b),
            _ => Err(Error::new(span, "expected bool condition")),
        }
    }
    pub fn coerce(&self, ty: Type, span: Span) -> Result<Self> {
        if let Some((min, max)) = ty.bounds() {
            let n = self.integer(span)?;
            if n < min || n > max {
                return Err(Error::new(
                    span,
                    format!("value {n} out of range for {ty:?}"),
                ));
            }
            return Ok(Self::Int(n));
        }
        match (ty, self) {
            (Type::F32 | Type::F64, Self::Int(_) | Self::Float(_)) => {
                let mut n = match self {
                    Self::Int(n) => *n as f64,
                    Self::Float(n) => *n,
                    _ => unreachable!(),
                };
                if ty == Type::F32 {
                    n = (n as f32) as f64;
                }
                if !n.is_finite() {
                    return Err(Error::new(span, "floating point overflow"));
                }
                Ok(Self::Float(n))
            }
            (Type::Bool, Self::Bool(_)) | (Type::Str, Self::Str(_)) | (Type::Void, Self::Void) => {
                Ok(self.clone())
            }
            (Type::Bool, Self::Int(n)) if *n == 0 || *n == 1 => Ok(Self::Bool(*n == 1)),
            _ => Err(Error::new(
                span,
                format!("cannot convert {:?} to {ty:?}", self.ty()),
            )),
        }
    }
    pub fn unary(&self, op: &str, span: Span) -> Result<Self> {
        match (op, self) {
            ("-", Self::Int(n)) => Ok(Self::Int(-n)),
            ("-", Self::Float(n)) => Ok(Self::Float(-n)),
            ("!", Self::Bool(b)) => Ok(Self::Bool(!b)),
            _ => Err(Error::new(span, "invalid unary operand")),
        }
    }
    pub fn binary(&self, op: &str, rhs: &Self, span: Span) -> Result<Self> {
        if matches!(self, Self::Null) {
            return Self::Int(0).binary(op, rhs, span);
        }
        if matches!(rhs, Self::Null) {
            return self.binary(op, &Self::Int(0), span);
        }
        let fail = || Error::new(span, "invalid operands or arithmetic overflow");
        if matches!(op, "&&" | "||") {
            let a = self.boolean(span)?;
            let b = rhs.boolean(span)?;
            return Ok(Self::Bool(if op == "&&" { a && b } else { a || b }));
        }
        if let (Self::Int(a), Self::Int(b)) = (self, rhs) {
            let n = match op {
                "+" => a.checked_add(*b),
                "-" => a.checked_sub(*b),
                "*" => a.checked_mul(*b),
                "/" => a.checked_div(*b),
                "%" => a.checked_rem(*b),
                "==" => return Ok(Self::Bool(a == b)),
                "!=" => return Ok(Self::Bool(a != b)),
                "<" => return Ok(Self::Bool(a < b)),
                ">" => return Ok(Self::Bool(a > b)),
                "<=" => return Ok(Self::Bool(a <= b)),
                ">=" => return Ok(Self::Bool(a >= b)),
                _ => return Err(fail()),
            }
            .ok_or_else(fail)?;
            return Self::Int(n).coerce(Type::Integer, span);
        }
        if matches!(self, Self::Float(_) | Self::Int(_))
            && matches!(rhs, Self::Float(_) | Self::Int(_))
        {
            let f = |v: &Self| match v {
                Self::Float(n) => *n,
                Self::Int(n) => *n as f64,
                _ => unreachable!(),
            };
            let (a, b) = (f(self), f(rhs));
            let n = match op {
                "+" => a + b,
                "-" => a - b,
                "*" => a * b,
                "/" if b != 0.0 => a / b,
                "==" => return Ok(Self::Bool(a == b)),
                "!=" => return Ok(Self::Bool(a != b)),
                "<" => return Ok(Self::Bool(a < b)),
                ">" => return Ok(Self::Bool(a > b)),
                "<=" => return Ok(Self::Bool(a <= b)),
                ">=" => return Ok(Self::Bool(a >= b)),
                _ => return Err(fail()),
            };
            if !n.is_finite() {
                return Err(fail());
            }
            return Ok(Self::Float(n));
        }
        if matches!(op, "==" | "!=") && self.ty() == rhs.ty() {
            return Ok(Self::Bool(if op == "==" {
                self == rhs
            } else {
                self != rhs
            }));
        }
        Err(fail())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn integer_math_cannot_escape_portable_u64_magnitude() {
        let s = Span::default();
        assert!(Value::Int(u64::MAX as i128)
            .binary("+", &Value::Int(1), s)
            .is_err());
        assert_eq!(
            Value::Int(-7).binary("%", &Value::Int(3), s).unwrap(),
            Value::Int(-1)
        );
        assert_eq!(
            Value::Int(i64::MIN as i128).coerce(Type::I64, s).unwrap(),
            Value::Int(i64::MIN as i128)
        );
    }
}
