//! Check the IR of operators, indexing, and lists.

mod support;

use support::{assert_body, assert_body_fails, assert_fails};

#[test]
fn an_operator_on_run_time_values_becomes_a_statement() {
    assert_body(
        "n = count(new())\nm = n + 2 * 3\nm -= n\nreturn -m * n",
        "Int",
        "%t = new; %n = count %t; %six = int 6; %a = add %n, %six -> Int; %b = sub %a, %n -> Int;
         %c = neg %b -> Int; %d = mul %c, %n -> Int; ret %d;",
    );
}

#[test]
fn a_statement_takes_a_list_and_gives_its_elements_new_values() {
    assert_body(
        "t = tokens(2)\npaint_all(t)\nn = row((1, 2))\nreturn n[1], n[count(t[0])], t[1]",
        "Int, Int, Token",
        "%a = new; %b = new; %a1, %b1 = paint_all red %a, %b -> Token, Token;
         %x = int 1; %y = int 2; %n = row %x, %y; %i = int 1; %p = get %n, %i;
         %j = count %a1; %q = get %n, %j; ret %p, %q, %b1;",
    );
}

#[test]
fn a_result_type_can_follow_from_an_operand() {
    assert_body(
        "a, b = copy(3), copy(flip())\nreturn a, b",
        "Int, Bool",
        "%n = int 3; %a = copy %n -> Int; %f = flip; %b = copy %f -> Bool; ret %a, %b;",
    );
}

#[test]
fn an_operator_without_a_statement_gives_an_error() {
    assert_body_fails("n = count(new())\nn = n % 2", 2, "no statement for `%`");
    assert_body_fails("n = count(new())\nn = n / 2", 2, "needs a float operand");
    assert_body_fails("n = count(new())\nn = n[0]", 2, "no statement for `[]`");
    assert_body_fails("n = row([1])\nn = n[-1]", 2, "only on a sequence");
}

#[test]
fn an_operand_has_the_type_of_the_statement() {
    let fails = |line: &str, message: &str| {
        let source = format!("def main(n: int, x: float, t: Token):\n    {line}\n");
        assert_fails(&source, 2, message);
    };
    let message = "converts only constants";
    fails("n * x", message);
    fails("x * n", message);
    fails("n + 2.5", message);
    fails("n < x", message);
    fails("weigh(n)", "has the type Int, and the call needs Float");
    fails("count(n)", "has the type Int, and the call needs Token");
    fails("row([1, x])", "has the type Float, and the call needs Int");
    assert_body(
        "weigh(2)\nreturn 1",
        "Int",
        "%x = float \"2.0\"; weigh %x; %n = int 1; ret %n;",
    );
}

#[test]
fn a_call_uses_a_linear_value_once() {
    assert_body_fails("t = new()\nswap(t, t, 1)", 2, "one linear value twice");
    assert_body_fails(
        "t = new()\nq = [t]\nswap(t, q[0], 1)",
        3,
        "one linear value twice",
    );
}
