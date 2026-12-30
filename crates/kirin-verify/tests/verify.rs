//! Check the violations that `verify` finds in a small language with a linear token.

use kirin::ir::DiGraph;
use kirin::prelude::*;
use kirin_cf::ControlFlow;
use kirin_function::{Function, Return};
use kirin_scf::StructuredControlFlow;
use kirin_verify::{Checker, Verify, VerifyType, Violation, verify};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, HasParser, PrettyPrint)]
enum Ty {
    #[default]
    #[chumsky(format = "Int")]
    Int,
    #[chumsky(format = "Even")]
    Even,
    #[chumsky(format = "Bool")]
    Bool,
    #[chumsky(format = "Token")]
    Token,
}

impl Placeholder for Ty {
    fn placeholder() -> Self {
        Ty::Int
    }
}

/// An `Even` is an `Int`, and a `Token` is linear.
impl VerifyType for Ty {
    fn is_linear(&self) -> bool {
        *self == Ty::Token
    }

    fn is_bool(&self) -> bool {
        *self == Ty::Bool
    }

    fn bool_type() -> Option<Self> {
        Some(Ty::Bool)
    }

    fn is_integer(&self) -> bool {
        matches!(self, Ty::Int | Ty::Even)
    }

    fn fits(&self, target: &Self) -> bool {
        self == target || (*self, *target) == (Ty::Even, Ty::Int)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint, Verify)]
#[kirin(type = Ty)]
enum TokenOp {
    #[chumsky(format = "$create")]
    Create {
        #[kirin(type = Ty::Token)]
        result: ResultValue,
    },
    #[chumsky(format = "$merge {left}, {right}")]
    Merge {
        #[kirin(type = Ty::Token)]
        left: SSAValue,
        #[kirin(type = Ty::Token)]
        right: SSAValue,
        #[kirin(type = Ty::Token)]
        result: ResultValue,
    },
    #[chumsky(format = "$drop {token}")]
    Drop {
        #[kirin(type = Ty::Token)]
        token: SSAValue,
    },
    /// Read a count that must be even.
    #[chumsky(format = "$bulk({count})")]
    Bulk {
        #[kirin(type = Ty::Even)]
        count: SSAValue,
    },
    /// Read a list of integers. The type of the result follows from the length of the list.
    #[chumsky(format = "$pack({values}) -> {size:type}")]
    Pack {
        #[kirin(type = Ty::Int)]
        values: Vec<SSAValue>,
        #[kirin(type = if values.len() == 2 { Ty::Even } else { Ty::Int })]
        size: ResultValue,
    },
    #[wraps]
    Stop(Stop),
}

/// Stop the program.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint)]
#[kirin(type = Ty, terminator)]
#[chumsky(format = "$stop")]
struct Stop;

impl Verify<Ty> for Stop {
    fn verify(&self, _checker: &mut Checker<'_, Ty>) {}

    fn never_returns(&self) -> bool {
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint, Verify)]
#[wraps]
#[kirin(builders, type = Ty)]
enum Language {
    Function(Function<Ty>),
    Return(Return<Ty>),
    Branch(ControlFlow<Ty>),
    Control(StructuredControlFlow<Ty>),
    Token(TokenOp),
}

/// Define a function with a directed graph as its body. `verify` compares the graph with the signature.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint, Verify)]
#[kirin(type = Ty)]
#[chumsky(format = "fn {:name}{sig} {body:callable}")]
struct GraphFunction {
    #[kirin(callable_body)]
    body: DiGraph,
    sig: Signature<Ty>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint, Verify)]
#[wraps]
#[kirin(type = Ty)]
enum Graphs {
    Function(GraphFunction),
    Token(TokenOp),
}

/// Verify a function with `signature` and `body`, and return the message of each violation.
#[track_caller]
fn violations(signature: &str, body: &str) -> Vec<Violation<Ty>> {
    let text = format!(
        "stage @main fn @main{signature}; specialize @main fn @main{signature} {{ {body} }}"
    );
    let mut program: Program<StageInfo<Language>> = Program::new();
    program.parse(&text).expect("the program parses");
    let stage = program.stages().next().expect("the program has a stage");
    verify(stage).err().unwrap_or_default()
}

#[track_caller]
fn assert_messages(signature: &str, body: &str, expected: &[&str]) {
    let found = violations(signature, body);
    let found: Vec<String> = found.iter().map(ToString::to_string).collect();
    assert_eq!(found, expected);
}

#[test]
fn a_correct_program_passes() {
    assert_messages(
        "(Bool) -> Token",
        "^main(%n: Bool) {
            %a = create; %b = create;
            cond_br %n then=^one(%a, %b) else=^two(%b, %a);
        }
        ^one(%c: Token, %d: Token) { %e = merge %c, %d; %x = create; br ^two(%e, %x); }
        ^two(%f: Token, %g: Token) { drop %g; ret %f; }",
        &[],
    );
}

#[test]
fn a_linear_value_has_one_use() {
    assert_messages(
        "() -> Token",
        "^main() { %a = create; %b = create; %c = merge %a, %a; ret %c; }",
        &[
            "A path uses the value %a of the linear type Token 2 times. Use it exactly once on every path.",
            "A path uses the value %b of the linear type Token 0 times. Use it exactly once on every path.",
        ],
    );
}

#[test]
fn each_path_of_a_branch_uses_a_linear_value() {
    let found = violations(
        "(Bool) -> Bool",
        "^main(%n: Bool) { %a = create; cond_br %n then=^one(%a) else=^two(); }
        ^one(%b: Token) { drop %b; ret %n; }
        ^two() { ret %n; }",
    );
    let [Violation::Uses { value, uses: 0, .. }] = found.as_slice() else {
        panic!("{found:?}")
    };
    assert_eq!(value.name, "%a");
}

#[test]
fn a_block_reads_no_linear_value_of_another_block() {
    let message = "A body reads the linear value %a, which another body defines. Pass it through a block argument or a port.";
    assert_messages(
        "() -> Token",
        "^main() { %a = create; br ^next(); } ^next() { ret %a; }",
        &[message],
    );
    assert_messages(
        "(Int) -> Int",
        "^main(%n: Int) { %a = create; if %n then block ^t() { drop %a; yield; } else block ^e() { yield; }; ret %n; }",
        &[message],
    );
}

#[test]
fn a_statement_gets_the_types_of_its_definition() {
    assert_messages(
        "(Int, Token) -> Token",
        "^main(%n: Int, %a: Token) { %b = merge %a, %n; ret %b; }",
        &["%n has the type Int, and its statement needs Token."],
    );
    assert_messages(
        "(Even) -> Int",
        "^main(%n: Even) { bulk(%n); ret %n; }",
        &[],
    );
    assert_messages(
        "(Int) -> Int",
        "^main(%n: Int) { bulk(%n); ret %n; }",
        &["%n has the type Int, and its statement needs Even."],
    );
}

#[test]
fn a_declared_type_can_read_another_field() {
    let pack = |values: &str, ty: &str| {
        format!("^main(%n: Even, %b: Bool) {{ %p = pack({values}) -> {ty}; ret %p; }}")
    };
    let signature = "(Even, Bool) -> Int";
    assert_messages(signature, &pack("%n, %n", "Even"), &[]);
    assert_messages(signature, &pack("%n", "Int"), &[]);
    assert_messages(
        signature,
        &pack("%n, %n", "Int"),
        &["%p has the type Int, and its statement needs Even."],
    );
    assert_messages(
        signature,
        &pack("%n, %b, %n", "Even"),
        &[
            "%b has the type Bool, and its statement needs Int.",
            "%p has the type Even, and its statement needs Int.",
        ],
    );
}

#[test]
fn a_branch_passes_the_types_of_its_target() {
    assert_messages(
        "(Int) -> Int",
        "^main(%n: Int) { br ^next(%n); } ^next(%m: Even) { ret %m; }",
        &["%n has the type Int, and its statement needs Even."],
    );
    assert_messages(
        "(Int) -> Int",
        "^main(%n: Int) { br ^next(); } ^next(%m: Int) { ret %m; }",
        &["At a statement of ^main, 0 values arrive where 1 must arrive."],
    );
}

#[test]
fn a_function_has_the_types_of_its_signature() {
    assert_messages(
        "(Int) -> Even",
        "^main(%n: Even) { ret %n; }",
        &["%n has the type Even, and its statement needs Int."],
    );
    assert_messages(
        "(Int) -> Even",
        "^main(%n: Int) { ret %n; }",
        &["%n has the type Int, and its statement needs Even."],
    );
    assert_messages(
        "(Int) -> Int",
        "^main(%n: Int) { ret; }",
        &["At the statement that owns ^main, 0 values arrive where 1 must arrive."],
    );
}

#[test]
fn a_statement_that_stops_the_program_returns_nothing() {
    assert_messages("() -> Int", "^main() { stop; }", &[]);
}

#[test]
fn a_block_ends_with_a_terminator() {
    let message = |block: &str| format!("The block {block} has no terminator.");
    assert_messages("() -> Int", "^main() { }", &[&message("^main")]);
    assert_messages(
        "() -> Int",
        "^main() { br ^next(); } ^next() { }",
        &[&message("^next")],
    );
    assert_messages(
        "(Bool) -> Bool",
        "^main(%b: Bool) { if %b then block ^t() { } else block ^e() { yield; }; ret %b; }",
        &[&message("^t")],
    );
}

#[test]
fn a_condition_is_a_truth_value() {
    let message = "%n has the type Int, and its statement needs a truth value.";
    assert_messages(
        "(Int) -> Int",
        "^main(%n: Int) { cond_br %n then=^one() else=^one(); } ^one() { ret %n; }",
        &[message],
    );
    assert_messages(
        "(Int) -> Int",
        "^main(%n: Int) { if %n then block ^t() { yield; } else block ^e() { yield; }; ret %n; }",
        &[message],
    );
}

#[test]
fn a_loop_keeps_the_type_of_each_carried_value() {
    let body = |yields: &str| {
        format!(
            "^main(%n: Int, %a: Token) {{
                %r = for %n..%n step %n iter_args(%a) do block ^body(%i: Int, %t: Token) {{ {yields} }} -> Token;
                ret %r;
            }}"
        )
    };
    assert_messages("(Int, Token) -> Token", &body("yield %t;"), &[]);
    assert_messages(
        "(Int, Token) -> Token",
        &body("drop %t; yield %i;"),
        &["%i has the type Int, and its statement needs Token."],
    );
}

#[test]
fn a_graph_body_has_the_same_rules() {
    let graph = |body: &str| {
        let text = format!(
            "stage @main fn @main(Token) -> Token; specialize @main fn @main(Token) -> Token digraph ^main(%a: Token) {{ {body} }}"
        );
        let mut program: Program<StageInfo<Graphs>> = Program::new();
        program.parse(&text).expect("the program parses");
        let stage = program.stages().next().expect("the program has a stage");
        let found = verify(stage).err().unwrap_or_default();
        found.iter().map(ToString::to_string).collect::<Vec<_>>()
    };
    assert!(graph("%b = create; %c = merge %a, %b; yield %c;").is_empty());
    assert_eq!(
        graph("%b = create; yield %b;"),
        [
            "A path uses the value %a of the linear type Token 0 times. Use it exactly once on every path."
        ]
    );
    assert_eq!(
        graph("drop %a; yield;"),
        ["At a statement without operands or results, 0 values arrive where 1 must arrive."]
    );
}
