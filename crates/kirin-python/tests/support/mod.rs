//! Lower Python source to the test language and compare the program text.

#![allow(dead_code, reason = "each test file uses some of the functions")]

#[path = "../language/mod.rs"]
mod language;

use std::collections::HashMap;

use kirin::prelude::*;
use kirin_python::{Functions, Literal, LowerError, PyLower, Resolved, lower};
pub use language::Tokens;

pub type Stage = StageInfo<Tokens>;

/// Resolve every operation by its own name, and the constant `cfg.coats` as 3.
pub fn globals() -> HashMap<String, Resolved> {
    let operations = Tokens::operations().into_iter();
    let mut globals: HashMap<_, _> = operations
        .map(|operation| (operation.name.clone(), Resolved::Operation(operation.name)))
        .collect();
    globals.insert("cfg.coats".into(), Resolved::Literal(Literal::Int(3)));
    globals
}

/// Lower the functions of `source`, which empty lines separate.
pub fn program(source: &str) -> Result<Program<Stage>, LowerError> {
    let mut program = Program::new();
    let stage = program
        .add_stage()
        .stage(Stage::default())
        .name("main")
        .new();
    let mut functions = Functions::default();
    let mut globals = globals();
    for function in source.split_inclusive("\n\n") {
        let name = lower::<Tokens, _>(&mut program, stage, function, &globals, &mut functions)?;
        globals.insert(name.clone(), Resolved::Function(name));
    }
    Ok(program)
}

/// Check that `source` gives the same program text as `expected`.
#[track_caller]
pub fn assert_lowers(source: &str, expected: &str) {
    let mut parsed: Program<Stage> = Program::new();
    parsed.parse(expected).expect("the expected text parses");
    let printed = program(source).expect("the source lowers").sprint();
    let mut again: Program<Stage> = Program::new();
    again.parse(&printed).expect("the printed text parses");
    assert_eq!(numbered(&again.sprint()), numbered(&parsed.sprint()));
}

/// Replace each SSA name and each block label with its number in the order of its function.
fn numbered(text: &str) -> String {
    let functions = text.split_inclusive("\n}");
    functions
        .map(|function| numbered_after('^', &numbered_after('%', function)))
        .collect()
}

/// Replace each name after `sigil` with its number in the order of the text.
fn numbered_after(sigil: char, text: &str) -> String {
    let mut names: Vec<&str> = Vec::new();
    let mut parts = text.split(sigil);
    let mut result = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let end = part
            .find(|c: char| !c.is_alphanumeric() && c != '_')
            .unwrap_or(part.len());
        let (name, rest) = part.split_at(end);
        let known = names.iter().position(|known| *known == name);
        let number = known.unwrap_or_else(|| {
            names.push(name);
            names.len() - 1
        });
        result += &format!("{sigil}{number}{rest}");
    }
    result
}

/// Check that the last function of `source` fails, with the error on line `line` of that function.
#[track_caller]
pub fn assert_fails(source: &str, line: usize, message: &str) {
    let error = program(source).err().expect("the lowering fails");
    assert!(error.message.contains(message), "{error}");
    let function = source.split_inclusive("\n\n").last().unwrap_or(source);
    assert_eq!(error.line(function), line, "{error}");
}

/// Check the IR of `main`, which has the lines `source` and returns `ty`.
#[track_caller]
pub fn assert_body(source: &str, ty: &str, expected: &str) {
    let source = source.replace('\n', "\n    ");
    let expected = format!(
        "stage @main fn @main() -> {ty}; specialize @main fn @main() -> {ty} {{ ^main() {{ {expected} }} }}"
    );
    assert_lowers(&format!("def main():\n    {source}\n"), &expected);
}

/// Check that line `line` of the body `source` fails, where the first line is 1.
#[track_caller]
pub fn assert_body_fails(source: &str, line: usize, message: &str) {
    let source = source.replace('\n', "\n    ");
    assert_fails(&format!("def main():\n    {source}\n"), line + 1, message);
}
