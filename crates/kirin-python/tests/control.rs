//! Check the IR of `if` and `for`.

mod support;

use support::{assert_body, assert_body_fails, assert_lowers};

#[test]
fn an_if_passes_only_the_tokens_that_an_arm_uses() {
    assert_body(
        "t = tokens(3)\nif flip():\n    red(1, t[2])\nelse:\n    blue(2, t[2])\nreturn t[0], t[1], t[2]",
        "Token, Token, Token",
        "%a = new; %b = new; %c = new; %f = flip;
         %d = when %f (%c) then block ^t(%x: Token) { %y = paint red 1 %x; yield %y; }
              else block ^e(%u: Token) { %v = paint blue 2 %u; yield %v; } -> Token;
         ret %a, %b, %d;",
    );
}

#[test]
fn an_elif_is_an_if_in_the_else_arm() {
    assert_body(
        "t, f = new(), flip()\nif not f:\n    red(1, t)\nelif f == 1:\n    blue(1, t)\nreturn t",
        "Token",
        "%a = new; %f = flip; %g = negate %f;
         %r = when %g (%a) then block ^t(%x: Token) { %y = paint red 1 %x; yield %y; }
              else block ^e(%u: Token) {
                %w = when %f (%u) then block ^t1(%p: Token) { %q = paint blue 1 %p; yield %q; }
                     else block ^e1(%s: Token) { yield %s; } -> Token;
                yield %w; } -> Token;
         ret %r;",
    );
}

#[test]
fn a_token_that_one_arm_consumes_ends_in_both() {
    let source = "t = new()\nn = 0\nif flip():\n    n = count(t)\nelse:\n    s = new()\nreturn n";
    assert_body(
        source,
        "Int",
        "%a = new; %f = flip;
         %n = when %f (%a) then block ^t(%x: Token) { %c = count %x; yield %c; }
              else block ^e(%u: Token) { %s = new; drop %s; drop %u; %z = int 0; yield %z; } -> Int;
         ret %n;",
    );
    let used = source.replace("return n", "return t");
    assert_body_fails(&used, 7, "already consumed");
    let read = source.replace("return n", "return s");
    assert_body_fails(&read, 7, "`s` has no value here");
}

#[test]
fn a_constant_condition_selects_one_arm() {
    assert_body(
        "t = tokens(2)\nif len_is_two and 1 < cfg.coats <= 3:\n    return t[0]\nreturn t[1]"
            .replace("len_is_two", "2 == 2.0")
            .as_str(),
        "Token",
        "%a = new; %b = new; drop %b; ret %a;",
    );
    assert_body(
        "if 1 > 2 or None:\n    paint(3)\nelse:\n    n = 4\nreturn n",
        "Int",
        "%n = int 4; ret %n;",
    );
}

#[test]
fn a_loop_that_needs_constants_copies_its_body() {
    assert_body(
        "t = tokens(3)\nfor i in range(2, 0, -1):\n    swap(t[i], t[i - 1], i)\nfor a in t:\n    red(1, a)\nreturn t[0], t[1], t[2]",
        "Token, Token, Token",
        "%a = new; %b = new; %c = new;
         %s = int 4; %c1, %b1 = swap %c, %b, %s;
         %r = int 2; %b2, %a1 = swap %b1, %a, %r;
         %a2 = paint red 1 %a1; %b3 = paint red 1 %b2; %c2 = paint red 1 %c1;
         ret %a2, %b3, %c2;",
    );
    assert_body(
        "n = 1\nfor i in range(5):\n    n = n * 2\nreturn n",
        "Int",
        "%n = int 32; ret %n;",
    );
}

#[test]
fn a_constant_loop_without_its_index_becomes_a_for() {
    assert_body(
        "t = tokens(2)\nfor _ in range(3, 1000, 7):\n    red(1, t[1])\nreturn t[0], t[1]",
        "Token, Token",
        "%a = new; %b = new; %l = int 0; %h = int 143; %s = int 1;
         %r = for %l..%h step %s iter_args(%b) do block ^l(%i: Int, %x: Token) {
           %y = paint red 1 %x; yield %y; } -> Token;
         ret %a, %r;",
    );
}

#[test]
fn a_run_time_loop_carries_tokens_and_changed_values() {
    let source = "t, n, m = new(), count(new()), 7\nfor i in range(n):\n    red(1, t)\n    m = i\nreturn t, m";
    assert_body(
        source,
        "Token, Int",
        "%a = new; %b = new; %n = count %b; %l = int 0; %s = int 1; %m = int 7;
         %k, %r = for %l..%n step %s iter_args(%m, %a) do block ^l(%i: Int, %o: Int, %x: Token) {
           %y = paint red 1 %x; yield %i, %y; } -> Int, Token;
         ret %r, %k;",
    );
    let index = source.replace("return t, m", "return i");
    assert_body_fails(&index, 5, "the index `i` has no value");
}

#[test]
fn a_loop_and_an_if_nest() {
    assert_body(
        "t = new()\nfor _ in range(4):\n    if flip():\n        red(1, t)\nreturn t",
        "Token",
        "%a = new; %l = int 0; %h = int 4; %s = int 1;
         %r = for %l..%h step %s iter_args(%a) do block ^l(%i: Int, %x: Token) {
           %f = flip;
           %w = when %f (%x) then block ^t(%p: Token) { %q = paint red 1 %p; yield %q; }
                else block ^e(%u: Token) { yield %u; } -> Token;
           yield %w; } -> Token;
         ret %r;",
    );
}

#[test]
fn control_flow_errors_name_their_line() {
    assert_body_fails("t = new()\nif t:\n    pass", 2, "must be a condition");
    assert_body_fails("if flip():\n    return 1", 2, "`return` inside a run-time");
    assert_body_fails(
        "for _ in range(3):\n    return 1",
        2,
        "`return` inside a run-time",
    );
    assert_body_fails(
        "t = new()\nfor _ in range(3):\n    count(t)",
        2,
        "next run needs it",
    );
    assert_body_fails(
        "for i in range(9):\n    if i == 3:\n        break",
        3,
        "does not support",
    );
    assert_body_fails(
        "for i in range(1000000):\n    n = i",
        1,
        "the limit is 100000",
    );
    assert_body_fails(
        "n = count(new())\nfor i in range(n, 0, -1):\n    pass",
        2,
        "positive step",
    );
    assert_body_fails("for i in range(1, 2, 0):\n    pass", 1, "other than 0");
    assert_body_fails(
        "for i in range(2):\n    pass\nelse:\n    pass",
        1,
        "`else` of a `for`",
    );
}

#[test]
fn the_two_zeros_of_a_float_are_different() {
    assert_body(
        "if flip():\n    x = 0.0\nelse:\n    x = -0.0\nreturn x",
        "Float",
        "%s = flip; %r = when %s () then block ^t() { %a = float \"0.0\"; yield %a; } else block ^e() { %b = float \"-0.0\"; yield %b; } -> Float; ret %r;",
    );
}

#[test]
fn a_loop_names_what_it_does_not_pass_on() {
    assert_body_fails(
        "for i in range(3):\n    m = 4\nreturn m",
        3,
        "Give `m` a value before the loop",
    );
}

#[test]
fn an_index_leaves_no_statement_before_the_block() {
    let source = "def main(n: int, t: Tray[2]):\n    if flip():\n        red(1, t[n + 1])\n";
    assert_lowers(
        source,
        "stage @main fn @main(Int, Tray) -> Tray; specialize @main fn @main(Int, Tray) -> Tray { ^main(%n: Int, %t: Tray) { %s = flip; %r = when %s (%t) then block ^a(%u: Tray) { %o = int 1; %i = add %n, %o -> Int; %v, %e = lend %u, %i; %f = paint red 1 %e; %w = put %v, %i, %f; yield %w; } else block ^b(%x: Tray) { yield %x; } -> Tray; ret %r; } }",
    );
}

#[test]
fn a_block_can_change_the_type_of_a_linear_value() {
    assert_body(
        "t = new()\nif flip():\n    widen(t)\nelse:\n    widen(t)\nreturn t",
        "Tray",
        "%t = new; %s = flip; %r = when %s (%t) then block ^a(%u: Token) { %v = widen %u; yield %v; } else block ^b(%x: Token) { %y = widen %x; yield %y; } -> Tray; ret %r;",
    );
    assert_body_fails("t = new()\nif flip():\n    widen(t)", 2, "two types");
    assert_body_fails(
        "t = new()\nfor _ in range(count(new())):\n    widen(t)",
        2,
        "needs the old type",
    );
}

#[test]
fn a_comparison_of_constants_is_exact() {
    for test in [
        "9007199254740993 == 9007199254740992.0",
        "9007199254740993 <= 9007199254740992.0",
        "9223372036854775807 >= 9223372036854775808.0",
    ] {
        assert_body(
            &format!("if {test}:\n    return 1\nreturn 2"),
            "Int",
            "%n = int 2; ret %n;",
        );
    }
}
