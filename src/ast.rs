use crate::token::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    U8,
    U16,
    U32,
    U64,
    I8,
    I16,
    I32,
    I64,
    F32,
    F64,
    Bool,
    Str,
    Ptr,
    Void,
    Integer,
}
impl Type {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "u8" => Self::U8,
            "u16" => Self::U16,
            "u32" => Self::U32,
            "u64" => Self::U64,
            "i8" => Self::I8,
            "i16" => Self::I16,
            "i32" => Self::I32,
            "i64" => Self::I64,
            "f32" => Self::F32,
            "f64" => Self::F64,
            "bool" => Self::Bool,
            "str" => Self::Str,
            "ptr" => Self::Ptr,
            "void" => Self::Void,
            _ => return None,
        })
    }
    pub fn integer(self) -> bool {
        matches!(
            self,
            Self::U8
                | Self::U16
                | Self::U32
                | Self::U64
                | Self::I8
                | Self::I16
                | Self::I32
                | Self::I64
                | Self::Ptr
                | Self::Integer
        )
    }
    /// Implicit conversions that cannot lose integer range or float precision.
    pub fn widens_to(self, target: Self) -> bool {
        if self == target || (self == Self::F32 && target == Self::F64) {
            return true;
        }
        match (self.bounds(), target.bounds()) {
            (Some((a, b)), Some((c, d))) => c <= a && b <= d,
            _ => false,
        }
    }
    pub fn numeric(self) -> bool {
        self.integer() || matches!(self, Self::F32 | Self::F64)
    }
    pub fn bounds(self) -> Option<(i128, i128)> {
        Some(match self {
            Self::U8 => (0, u8::MAX as i128),
            Self::U16 => (0, u16::MAX as i128),
            Self::U32 => (0, u32::MAX as i128),
            Self::U64 | Self::Ptr => (0, u64::MAX as i128),
            Self::I8 => (i8::MIN as i128, i8::MAX as i128),
            Self::I16 => (i16::MIN as i128, i16::MAX as i128),
            Self::I32 => (i32::MIN as i128, i32::MAX as i128),
            Self::I64 => (i64::MIN as i128, i64::MAX as i128),
            Self::Integer => (-(u64::MAX as i128), u64::MAX as i128),
            _ => return None,
        })
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum Literal {
    Int(i128),
    Float(f64),
    Bool(bool),
    Str(String),
    Null,
}
#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}
#[derive(Debug, Clone)]
pub enum ExprKind {
    Literal(Literal),
    Var(String),
    Out,
    Unary(String, Box<Expr>),
    Binary(Box<Expr>, String, Box<Expr>),
    Call(String, Vec<Expr>),
}
#[derive(Debug, Clone)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}
pub type Block = Vec<Stmt>;
#[derive(Debug, Clone)]
pub enum StmtKind {
    Declare(String, Type, Option<Expr>),
    Assign(String, Expr),
    Print(Expr),
    If(Expr, Block, Block),
    While(Expr, Block),
    Loop(Block),
    Function {
        name: String,
        params: Vec<(String, Type)>,
        result: Type,
        body: Block,
    },
    Return(Option<Expr>),
    Break,
    Continue,
    Command {
        name: String,
        args: Vec<Expr>,
        out: Option<Block>,
    },
}
#[derive(Debug, Clone)]
pub struct Program {
    pub statements: Block,
}
