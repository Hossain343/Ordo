//! Ordo's zero-dependency compiler and runtime.
//! Use `compile` for checked ASTs; `parse_source` for syntax-only tooling.
pub mod ast;
pub mod codegen_c;
pub mod hal;
pub mod interpreter;
pub mod lexer;
pub mod parser;
pub mod token;
pub mod typeck;
pub mod value;

pub fn parse_source(source: &str) -> token::Result<ast::Program> {
    parser::parse(lexer::lex(source)?)
}
pub fn compile(source: &str) -> token::Result<ast::Program> {
    let program = parse_source(source)?;
    typeck::check(&program)?;
    Ok(program)
}
