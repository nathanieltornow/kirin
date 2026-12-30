//! Define a language with prebaked type classes and Python syntax, then lower Python code to it and verify the result.

use std::collections::HashMap;

use kirin::prelude::*;
use kirin_arith::Arith;
use kirin_bitwise::Bitwise;
use kirin_cmp::Cmp;
use kirin_dialect::dialect;
use kirin_function::{Call, Function, Return};
use kirin_python::{Functions, LowerError, PyLanguage, PyLower, Resolved, lower};
use kirin_scf::{For, Yield};
use kirin_verify::verify;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, HasParser, PrettyPrint)]
enum Ty {
    #[default]
    #[chumsky(format = "Int")]
    Int,
    #[chumsky(format = "Even")]
    Even,
    #[chumsky(format = "Bool")]
    Bool,
    #[chumsky(format = "Row2")]
    Row2,
    #[chumsky(format = "Token")]
    Token,
    #[chumsky(format = "Box")]
    Box,
}

impl Ty {
    /// Return the length of a row.
    fn len(&self) -> Option<usize> {
        (*self == Ty::Row2).then_some(2)
    }
}

impl Placeholder for Ty {
    fn placeholder() -> Self {
        Ty::Int
    }
}

dialect! {
    #[python]
    #[verify]
    dialect Core: Ty {
        types {
            linear Token, Box;
            bool Bool;
            integer Int, Even;
            subtype Even: Int;
        }

        constant int(const value: i64) -> Int;
        constant truth(const value: bool) -> Bool;

        flip() -> Bool;
        /// Create a token.
        new() -> (token: Token);
        turn(update token: Token);
        #[format = "$turn_all {tokens} -> {tokens_out:type}"]
        turn_all(update tokens: [Token]);
        count(token: Token) -> Int;
        #[python]
        #[python(discard)]
        drop(token: Token);
        #[python(discard)]
        burn(full: Box);
        #[format = "$pack {tokens}"]
        pack(tokens: [Token]) -> Box;
        #[python(borrow)]
        lend<I: index>(update full: Box, index: I) -> (token: Token);
        #[python(restore)]
        put<I: index>(update full: Box, index: I, token: Token);
        double(value: Int) -> Even;

        #[format = "$row {values}"]
        row(values: [Int]) -> Row2
            where values.len() == 2 else "a row has two elements";
        #[python(index)]
        get<I: index>(const len: usize = row.len()?, row: Row2, index: I) -> Int
            where index >= 0, index < len else "the index must be below the length";

        #[format = "{name} {left}, {right} -> {result:type}"]
        pure family Extreme<T: number> [least, #[python(operator = "@")] most](left: T, right: T) -> T;

        #[python(if)]
        #[format = "$if {test} ({inputs}) {then_body} {else_body}[ -> {results:type}]"]
        if(test: Bool, inputs: [_]) { then_body(inputs) -> results, else_body(inputs) -> results } -> (results: [_]);
        #[python(while)]
        #[format = "$until ({inputs}) {body}[ -> {results:type}]"]
        until(inputs: [_]) { loop body(inputs) -> (Bool, results) } -> (results: [_]);

        wrap Arith(Arith<Ty>);
        wrap Cmp(Cmp<Ty>);
        wrap Bitwise(Bitwise<Ty>);
        wrap For(For<Ty>);
        wrap Yield(Yield<Ty>);
        wrap Function(Function<Ty>);
        wrap Return(Return<Ty>);
        wrap Call(Call<Ty>);
    }
}

impl PyLanguage for Core {}

/// Lower the lines `body` of a Python function, and return the text of the program with the violations that the verifier finds.
#[track_caller]
fn lowered(body: &str) -> (String, Vec<String>) {
    let program = program(body).expect("the source lowers");
    let text = program.sprint();
    let mut again: Program<StageInfo<Core>> = Program::new();
    again.parse(&text).expect("the printed text parses");
    let stage = program.stages().next().expect("the program has a stage");
    let found = verify(stage).err().unwrap_or_default();
    (text, found.iter().map(ToString::to_string).collect())
}

fn program(body: &str) -> Result<Program<StageInfo<Core>>, LowerError> {
    let mut program: Program<StageInfo<Core>> = Program::new();
    let stage = program
        .add_stage()
        .stage(StageInfo::default())
        .name("main")
        .new();
    let globals: HashMap<String, Resolved> = Core::operations()
        .into_iter()
        .map(|operation| (operation.name.clone(), Resolved::Operation(operation.name)))
        .collect();
    let source = format!("def main():\n    {}\n", body.replace('\n', "\n    "));
    lower(
        &mut program,
        stage,
        &source,
        &globals,
        &mut Functions::default(),
    )?;
    Ok(program)
}

/// Check that the lowering finds the wrong type of an operand.
#[track_caller]
fn assert_refused(body: &str, message: &str) {
    let error = program(body).err().expect("the lowering fails");
    assert!(error.message.contains(message), "{error}");
}

#[track_caller]
fn assert_verifies(body: &str, statements: &[&str]) {
    let (text, found) = lowered(body);
    assert_eq!(found, [""; 0], "{text}");
    for statement in statements {
        assert!(text.contains(statement), "{statement} is not in {text}");
    }
}

#[track_caller]
fn assert_violates(body: &str, message: &str) {
    let (text, found) = lowered(body);
    assert!(
        found.iter().any(|violation| violation.contains(message)),
        "{found:?} for {text}"
    );
}

#[test]
fn python_syntax_lowers_to_the_statements_of_the_definition() {
    assert_verifies(
        "n = count(new())\nm = (n + 1) * 2 @ n\nif 1 < m and True:\n    pass\nreturn m"
            .replace(" and True", "")
            .as_str(),
        &["add", "mul", "most", "lt", "if"],
    );
    assert_verifies(
        "r = row([1, count(new())])\nreturn r[0] - r[1]",
        &["row", "get 2 ", "sub"],
    );
    assert_verifies(
        "a, b = flip(), flip()\nreturn a & b, a ^ b, not a, a == b",
        &["and", "xor", "not", "eq"],
    );
}

#[test]
fn python_loops_carry_linear_values() {
    assert_verifies(
        "t, n = new(), count(new())\nwhile n < 9:\n    turn(t)\n    n += 1\nreturn t, n",
        &["until", "-> Int, Token"],
    );
    assert_verifies(
        "t = [new(), new()]\nfor _ in range(count(new())):\n    turn_all(t)\nreturn t",
        &["for", "turn_all"],
    );
}

#[test]
fn the_type_of_a_linear_value_selects_the_statement_that_ends_it() {
    assert_verifies(
        "t = new()\ndrop(new())\nb = pack([new(), new()])\nreturn 1",
        &["drop", "burn"],
    );
}

#[test]
fn an_operation_on_an_element_moves_it_out_of_its_array_and_back() {
    assert_verifies(
        "b, n = pack([new(), new()]), count(new())\nfor i in range(n):\n    turn_all([b[i], b[i + 1]])\nturn(b[0])\nreturn b",
        &["for", "lend", "turn_all", "put", "turn "],
    );
}

#[test]
fn a_subtype_goes_where_its_supertype_is_needed() {
    assert_verifies("return double(double(1))", &["-> Even"]);
    assert_verifies("return least(1, double(1))", &["least"]);
    assert_refused("return least(1, double(1)) + (1 == 1)", "needs Int");
}

#[test]
fn the_prebaked_rules_find_wrong_programs() {
    let row = "r = row([1, 2])\n";
    assert_violates(&format!("{row}return r[2]"), "below the length");
    assert_violates(&format!("{row}return r[flip()]"), "a type for an index");
    assert_refused(&format!("{row}return r + 1"), "needs Row2");
    assert_violates(&format!("{row}return r + r"), "a numeric type");
    assert_violates("return least(flip(), flip())", "must be a numeric type");
    assert_violates("return row([1])", "two elements");
    assert_refused("return flip() < 1 * count(new())", "needs Bool");
    assert_refused("return flip() << 1", "needs Bool");
    assert_refused("return least(1, flip())", "needs Int");
    assert_refused("return count(1)", "needs Token");
    assert_refused("return row([1, flip()])", "needs Int");
}
