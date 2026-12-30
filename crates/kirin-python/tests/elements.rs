//! Check the IR of operations on the elements of a linear array.

mod support;

use support::{assert_body, assert_body_fails, assert_fails, assert_lowers};

#[test]
fn an_operation_moves_the_element_out_and_back() {
    assert_body(
        "t = make_tray()\na = t[1]\nred(2, a)\nreturn t",
        "Tray",
        "%t = tray; %i = int 1; %u, %a = lend %t, %i; %b = paint red 2 %a; %v = put %u, %i, %b; ret %v;",
    );
}

#[test]
fn an_operation_can_use_two_elements() {
    assert_body(
        "t = make_tray()\nswap(t[0], t[1], 1)\nreturn t",
        "Tray",
        "%t = tray; %i = int 0; %u, %a = lend %t, %i; %j = int 1; %v, %b = lend %u, %j; %s = int 2; %c, %d = swap %a, %b, %s; %w = put %v, %i, %c; %x = put %w, %j, %d; ret %x;",
    );
}

#[test]
fn a_loop_carries_the_array_and_a_call_changes_an_element() {
    let helper = "def helper(t: Token):\n    red(1, t)";
    let main =
        "def main(t: kernels.Tray[2], n: int):\n    for i in range(n):\n        helper(t[i])";
    assert_lowers(
        &format!("{helper}\n\n{main}\n"),
        "stage @main fn @helper(Token) -> Token; specialize @main fn @helper(Token) -> Token { ^helper(%t: Token) { %a = paint red 1 %t; ret %a; } }
         stage @main fn @main(Tray, Int) -> Tray; specialize @main fn @main(Tray, Int) -> Tray { ^main(%t: Tray, %n: Int) { %l = int 0; %s = int 1; %r = for %l..%n step %s iter_args(%t) do block ^b(%i: Int, %x: Tray) { %y, %e = lend %x, %i; %f = call.named @helper(%e) -> Token; %z = put %y, %i, %f; yield %z; } -> Tray; ret %r; } }",
    );
}

#[test]
fn an_array_keeps_each_element() {
    assert_body_fails(
        "t = make_tray()\ncount(t[0])",
        2,
        "the array must keep every element",
    );
    assert_body_fails("t = make_tray()\nswap(t[0], t[0], 1)", 2, "twice");
    assert_body_fails("t = make_tray()\nreturn t[0]", 2, "Only an operation");
    assert_body_fails("t = make_tray()\nred(1, t[-1])", 2, "negative index");
    assert_body_fails("t = new()\nred(1, t[0])", 2, "cannot move an element out");
    assert_fails(
        "def main(t: Tray[3]):\n    pass\n",
        1,
        "must know the length",
    );
}

#[test]
fn a_call_cannot_use_an_array_and_its_element() {
    let helper = "def helper(t: Tray[2], a: Token):\n    red(1, a)\n    red(1, t[1])";
    for call in ["helper(t, t[0])", "helper(a=t[0], t=t)"] {
        let main = format!("def main(t: Tray[2]):\n    {call}");
        assert_fails(
            &format!("{helper}\n\n{main}\n"),
            2,
            "uses an array and one of its elements",
        );
    }
}

#[test]
fn a_function_can_return_the_element_that_it_gets() {
    assert_lowers(
        "def same(t: Token):\n    return t\n\ndef main(t: Tray[2]):\n    a = same(t[0])\n    red(1, a)\n",
        "stage @main fn @same(Token) -> Token; specialize @main fn @same(Token) -> Token { ^same(%t: Token) { ret %t; } }
         stage @main fn @main(Tray) -> Tray; specialize @main fn @main(Tray) -> Tray { ^main(%t: Tray) { %i = int 0; %u, %a = lend %t, %i; %b = call.named @same(%a) -> Token; %v = put %u, %i, %b; %j = int 0; %w, %c = lend %v, %j; %d = paint red 1 %c; %x = put %w, %j, %d; ret %x; } }",
    );
}
