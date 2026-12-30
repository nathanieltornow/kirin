use super::expand;
use crate::syntax::Dialect;

#[track_caller]
fn assert_fails(body: &str, message: &str) {
    let source = format!("dialect Op: Ty {{ {body} }}");
    let error = match syn::parse_str::<Dialect>(&source) {
        Ok(dialect) => expand(&dialect).expect_err("the definition is wrong"),
        Err(error) => error,
    };
    assert!(error.to_string().contains(message), "{error}");
}

#[test]
fn a_wrong_definition_gives_an_error() {
    assert_fails("", "at least one statement");
    assert_fails("run() { body };", "needs `#[format");
    assert_fails("add(values: [Int]) -> Int;", "needs `#[format");
    assert_fails("read() -> _;", "needs `#[format");
    assert_fails("#[python] run();", "Put `#[python]` on the dialect");
    assert_fails("#[verify(rule)] run();", "Put `#[verify]` on the dialect");
    assert_fails("family Turn [](token: Token);", "at least one keyword");
    assert_fails("#[each(allow(dead_code))] run();", "Only a dialect");
    assert_fails(
        "type Of(a) = a; get(token: Of);",
        "`Of` has 1 parameters and gets 0 arguments",
    );
    assert_fails(
        "types { linear Token; } type Token = Ty::Int; run();",
        "`Token` is a `type` line",
    );
    assert_fails("types { Token; } run();", "expected a type class");
    assert_fails("types { subtype A Int; } run();", "expected `:`");
    assert_fails("add<T: big>(a: T);", "expected a type class");
    assert_fails("add<T: number>(a: T);", "Put `#[verify]` on the dialect");
    assert_fails("add<T>(a: T);", "Put `#[verify]` on the dialect");
    assert_fails("add<T>(a: Int);", "has the type `T`");
    assert_fails("run() { body: Tree };", "A body is a `Block`");
    assert_fails("run() { loop body };", "what a `loop` takes and gives");
    assert_fails("goto(jump target);", "needs `#[format");
    assert_fails("run(a: Int) where a > 0 a < 3;", "after a condition");
    assert_fails("constant one(a: Int) -> Int;", "one `const` value");
    assert_fails("stop() -> !;", "Only a `terminator`");
    assert_fails("op();", "both have the name `Op`");
    assert_fails("wrap For(For);", "at least one statement");
    assert_fails("#[format = \"for\"] wrap For(For);", "keeps its own format");
    assert_fails("run(values: [[Int]]);", "A list holds one type");
    assert_fails(
        "#[python(library = \"\")] run();",
        "Put `#[python]` on the dialect",
    );
}

#[test]
fn a_wrong_generic_dialect_gives_an_error() {
    for (source, message) in [
        (
            "dialect Op<T: Any>: T { add(a: T); }",
            "Declare a type variable",
        ),
        (
            "dialect Op<T>: T { types { linear Token; } run(); }",
            "no type to implement",
        ),
        (
            "dialect Op<'a, T>: T { run(); }",
            "only have type parameters",
        ),
    ] {
        let dialect = syn::parse_str::<Dialect>(source).expect("the grammar accepts it");
        let error = expand(&dialect)
            .expect_err("the definition is wrong")
            .to_string();
        assert!(error.contains(message), "{error}");
    }
}
