//! Check the IR that the lowering builds from Python source.

mod support;

use kirin::prelude::*;
use kirin_python::{Functions, PyLower, lower};
use support::{Stage, Tokens, assert_fails, assert_lowers, globals};

#[test]
fn a_call_updates_its_linear_argument_through_every_alias() {
    assert_lowers(
        "def main():\n    t = tokens(2)\n    a = t[0]\n    red(1 + 1, a)\n    blue(cfg.coats, t[-2])\n    return count(t[0])\n",
        "stage @main fn @main() -> Int;
         specialize @main fn @main() -> Int { ^main() {
           %a = new; %b = new;
           %a1 = paint red 2 %a;
           %a2 = paint blue 3 %a1;
           %n = count %a2;
           drop %b;
           ret %n;
         } }",
    );
}

#[test]
fn a_call_converts_a_constant_and_updates_two_arguments() {
    assert_lowers(
        "def main():\n    a, b = new(), new()\n    swap(a, steps=5, right=b)\n    return a, b\n",
        "stage @main fn @main() -> Token, Token;
         specialize @main fn @main() -> Token, Token { ^main() {
           %a = new; %b = new;
           %n = int 10;
           %a1, %b1 = swap %a, %b, %n;
           ret %a1, %b1;
         } }",
    );
}

#[test]
fn the_derive_lists_each_operation_with_its_parameters() {
    let operations = Tokens::operations();
    let red = operations.iter().find(|operation| operation.name == "red");
    let red = red.expect("`red` is an operation");
    assert_eq!(red.params, ["coats", "token"]);
    assert_eq!(red.doc, "Paint a token.");
    assert!(operations.iter().all(|operation| operation.name != "drop"));
}

#[test]
fn an_error_names_the_line_of_the_source() {
    let body = |line: &str| format!("def main():\n    t = new()\n    {line}\n");
    assert_fails(&body("swap(t, t, 1)"), 3, "one linear value twice");
    assert_fails(&body("red(new(), t)"), 3, "must be an integer");
    assert_fails(&body("red(1, 2)"), 3, "must be a linear value");
    assert_fails(&body("red(1)"), 3, "needs the argument `token`");
    assert_fails(&body("red(1, t, color=2)"), 3, "no parameter `color`");
    assert_fails(&body("paint(t)"), 3, "no operation");
    assert_fails(&body("swap(t, new(), 1.5)"), 3, "must be an integer");
    assert_fails(
        &body("for i in t: pass"),
        3,
        "needs a sequence or a `range`",
    );
    assert_fails(&body("del t"), 3, "does not support this statement");
    assert_fails(&body("count(t"), 4, "");
}

#[test]
fn a_failed_lowering_leaves_the_program_unchanged() {
    let mut program: Program<Stage> = Program::new();
    let stage = program
        .add_stage()
        .stage(Stage::default())
        .name("main")
        .new();
    let mut functions = Functions::default();
    let bad = "def main():\n    t = new()\n    paint(t)\n";
    assert!(lower::<Tokens, _>(&mut program, stage, bad, &globals(), &mut functions).is_err());
    let good = "def main():\n    return count(new())\n";
    assert_eq!(
        lower::<Tokens, _>(&mut program, stage, good, &globals(), &mut functions).unwrap(),
        "main"
    );
}

#[test]
fn a_call_converts_a_run_time_value_with_a_statement() {
    assert_lowers(
        "def main(a: Token, b: Token, n: int):\n    swap(a, b, n)\n",
        "stage @main fn @main(Token, Token, Int) -> Token, Token;
         specialize @main fn @main(Token, Token, Int) -> Token, Token {
           ^main(%a: Token, %b: Token, %n: Int) {
             %two = int 2;
             %steps = mul %n, %two -> Int;
             %a1, %b1 = swap %a, %b, %steps;
             ret %a1, %b1;
           }
         }",
    );
    assert_fails(
        "def main(a: Token, b: Token):\n    swap(a, b, new())\n",
        2,
        "must be a number, and it is a linear value",
    );
}
