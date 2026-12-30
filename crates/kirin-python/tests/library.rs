//! Check the functions of a language that are written in Python.

mod support;

use kirin_python::PyLower;
use support::{Tokens, assert_body, assert_body_fails};

#[test]
fn a_call_copies_the_body_of_the_function() {
    assert_body(
        "red = 3\na, b = tokens(2)\npaint_twice(red, token=b)\nreturn a, b",
        "Token, Token",
        "%a = new; %b = new; %b1 = paint red 3 %b; %b2 = paint blue 3 %b1; ret %a, %b2;",
    );
}

#[test]
fn a_call_changes_an_element_of_a_linear_array() {
    assert_body(
        "t = make_tray()\npaint_twice(1, t[count(new())])\nreturn t",
        "Tray",
        "%t = tray; %a = new; %n = count %a;
         %t1, %b = lend %t, %n; %b1 = paint red 1 %b; %b2 = paint blue 1 %b1;
         %t2 = put %t1, %n, %b2; ret %t2;",
    );
}

#[test]
fn a_function_can_hold_a_loop_and_return_after_it() {
    let source = "t = new()\nif flip():\n    n = recount(t)\nreturn t";
    let text = support::program(&format!(
        "def main():\n    {}\n",
        source.replace('\n', "\n    ")
    ));
    assert!(
        kirin::prelude::ProgramPrintExt::sprint(&text.expect("the source lowers"))
            .contains("until")
    );
}

#[test]
fn an_error_in_the_function_has_the_line_of_the_call() {
    assert_body_fails(
        "n = count(new())\ntokens(n)",
        2,
        "In `tokens`: The range of a list must be constant",
    );
    assert_body_fails("t = new()\npaint_twice(t, t)", 2, "In `paint_twice`");
    assert_body_fails("t = new()\npaint_twice(1)", 2, "needs the argument `token`");
    assert_body_fails("endless(new())", 1, "calls itself");
}

#[test]
fn the_functions_are_operations_with_their_docstrings() {
    let operations = Tokens::operations();
    let tokens = operations
        .iter()
        .find(|operation| operation.name == "tokens");
    let tokens = tokens.expect("the library has `tokens`");
    assert_eq!(tokens.params, ["size"]);
    assert_eq!(tokens.doc, "Create `size` tokens.");
}

#[test]
fn a_list_can_have_a_for() {
    assert_body(
        "i = 7\nn = [i * 2 for i in range(3, 0, -2)]\nt = [count(x) for x in [new(), new()]]\nreturn n[0], n[1], i, t[1]",
        "Int, Int, Int, Int",
        "%a = new; %b = new; %n = count %a; %m = count %b; %x = int 6; %y = int 2; %i = int 7; ret %x, %y, %i, %m;",
    );
    assert_body_fails(
        "return [i for i in range(3) if i]",
        1,
        "cannot have an `if`",
    );
    assert_body_fails(
        "return [i for i in new()]",
        1,
        "needs a sequence or a `range`",
    );
}
