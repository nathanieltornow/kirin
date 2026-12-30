//! Check the IR of parameters and calls.

mod support;

use support::{assert_fails, assert_lowers, program};

/// Check the IR of `helper` and of `main`, whose bodies stand after their signatures.
#[track_caller]
fn assert_calls(
    helper: &str,
    main: &str,
    expected_helper: (&str, &str),
    expected_main: (&str, &str),
) {
    let expected: String = [("helper", expected_helper), ("main", expected_main)]
        .into_iter()
        .map(|(name, (ty, body))| {
            format!("stage @main fn @{name}{ty}; specialize @main fn @{name}{ty} {body}")
        })
        .collect();
    assert_lowers(&format!("{helper}\n\n{main}\n"), &expected);
}

#[test]
fn a_call_gives_a_linear_argument_its_last_value() {
    assert_calls(
        "def helper(n: int, t: Token):\n    red(1, t)\n    return n + 1",
        "def main():\n    t = new()\n    n = helper(t=t, n=2)\n    return n, count(t)",
        (
            "(Int, Token) -> Int, Token",
            "{ ^helper(%n: Int, %t: Token) { %a = paint red 1 %t; %o = int 1; %m = add %n, %o -> Int; ret %m, %a; } }",
        ),
        (
            "() -> Int, Int",
            "{ ^main() { %t = new; %n = int 2; %m, %a = call.named @helper(%n, %t) -> Int, Token; %c = count %a; ret %m, %c; } }",
        ),
    );
}

#[test]
fn a_function_can_return_its_argument_and_consume_another() {
    assert_calls(
        "def helper(pair: tuple[Token, Token]):\n    a, b = pair\n    return a, count(b)",
        "def main():\n    t = tokens(2)\n    a, n = helper(t)\n    red(1, a)\n    return t[0], n",
        (
            "(Token, Token) -> Int, Token",
            "{ ^helper(%a: Token, %b: Token) { %n = count %b; ret %n, %a; } }",
        ),
        (
            "() -> Token, Int",
            "{ ^main() { %a = new; %b = new; %n, %c = call.named @helper(%a, %b) -> Int, Token; %d = paint red 1 %c; ret %d, %n; } }",
        ),
    );
}

#[test]
fn a_function_without_a_return_gives_none() {
    assert_calls(
        "def helper(t: Token, side: bool):\n    if side:\n        red(1, t)",
        "def main():\n    t = new()\n    for _ in range(3):\n        helper(t, flip())\n    return t",
        (
            "(Token, Bool) -> Token",
            "{ ^helper(%t: Token, %s: Bool) { %r = when %s (%t) then block ^t(%x: Token) { %y = paint red 1 %x; yield %y; } else block ^e(%u: Token) { yield %u; } -> Token; ret %r; } }",
        ),
        (
            "() -> Token",
            "{ ^main() { %t = new; %l = int 0; %h = int 3; %s = int 1; %r = for %l..%h step %s iter_args(%t) do block ^l(%i: Int, %x: Token) { %f = flip; %y = call.named @helper(%x, %f) -> Token; yield %y; } -> Token; ret %r; } }",
        ),
    );
}

#[test]
fn a_wrong_parameter_or_call_gives_an_error() {
    assert_fails("def main(t):\n    pass\n", 1, "needs a type");
    assert_fails("def main(t: Ghost):\n    pass\n", 1, "no type `Ghost`");
    assert_fails(
        "def main(t: list[Token]):\n    pass\n",
        1,
        "must know the length",
    );
    assert_fails(
        "def main(n: int = 1):\n    pass\n",
        1,
        "cannot have a default",
    );
    assert_fails("def main(*n: int):\n    pass\n", 1, "no `*args`");
    let helper = "def helper(t: Token, n: int):\n    count(t)\n\n";
    let call = |call: &str| format!("{helper}def main():\n    t = new()\n    {call}\n");
    assert_fails(&call("helper(t)"), 3, "needs the argument `n`");
    assert_fails(&call("helper(t, 'a')"), 3, "no constant");
    assert_fails(&call("helper(t, flip())"), 3, "the call needs Int");
    assert_fails(&call("helper(t, 1); red(1, t)"), 3, "already consumed");
    assert_fails(&call("return helper"), 3, "Call the function");
}

#[test]
fn a_return_annotation_gives_the_type_of_the_result() {
    let fails = |annotation: &str, value: &str, message: &str| {
        let source = format!("def main(n: int, t: Token) -> {annotation}:\n    return {value}\n");
        assert_fails(&source, 2, message);
    };
    fails("float", "n", "has the type Int");
    fails("Token", "n", "has the type Int");
    fails("int", "t", "has the type Token");
    fails("None", "n", "returns a value");
    fails("int", "None", "returns nothing");
    fails("tuple[int, int]", "n", "a sequence of 2 elements");
    fails("list[Token]", "[n]", "has the type Int");
    let source = "def main() -> tuple[int, float]:\n    return 1, half(2)\n";
    program(source).expect("the types fit");
    program("def main(t: Token) -> list[Token]:\n    return [t, new()]\n").expect("the types fit");
    program("def main(t: Token) -> None:\n    red(1, t)\n").expect("the function returns nothing");
    assert_fails("def main() -> Other:\n    return 1\n", 1, "no type `Other`");
    assert_fails("def main() -> int:\n    new()\n", 1, "returns nothing");
}

#[test]
fn a_name_that_the_function_assigns_later_is_not_global() {
    assert_fails(
        "def main():\n    n = count\n    count = 1\n",
        2,
        "assigns `count` later",
    );
    assert_fails(
        "def main():\n    count(new())\n    count = 1\n",
        2,
        "assigns `count` later",
    );
    program("def main():\n    t = [new() for new_token in range(2)]\n    return t\n")
        .expect("the name of a list comprehension is no local name");
    program("def main():\n    t = [count for count in range(2)]\n    n = count(new())\n")
        .expect("the name of a list comprehension is no local name");
}
