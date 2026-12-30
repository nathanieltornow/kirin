//! Check the type rules that `dialect!` generates from type variables, `where` clauses, block signatures and target blocks.

// The Kirin derives repeat the bounds of a type parameter, and clippy reports that code at the dialect.
#![allow(clippy::multiple_bound_locations)]

use kirin::prelude::*;
use kirin_dialect::dialect;
use kirin_verify::{Checker, Verify, VerifyType, verify};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, HasParser, PrettyPrint)]
enum Ty {
    #[default]
    #[chumsky(format = "Int")]
    Int,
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

dialect! {
    /// Hold statements that work for the type `T` of any language.
    #[verify]
    dialect Math<T: VerifyType + Placeholder>: T {
        type Truth = T::bool_type().unwrap_or_else(T::placeholder);

        #[format = "{name} {left}, {right} -> {result:type}"]
        pure family Binary<N: number> [add, mul](left: N, right: N) -> N;
        same<A>(left: A, right: A) -> Truth;
    }
}

dialect! {
    #[verify]
    dialect Core: Ty {
        types { linear Token; bool Bool; integer Int; }
        type Not(other) = if other == Ty::Int { Ty::Bool } else { Ty::Int };

        #[format = "fn {:name}{sig} {body:callable}"]
        function(const sig: Signature<Ty>) { callable body: CFG };
        #[format = "fn {:name}{sig} {body:callable}"]
        graph(const sig: Signature<Ty>) { callable body: DiGraph };
        #[format = "$ret[ {values}]"]
        terminator ret(values: [_]);
        #[format = "$yield[ {values}]"]
        terminator yield(values: [_]);
        terminator stop() -> !;
        #[format = "$goto {target}({args})"]
        goto(jump target(args));
        #[format = "$choose {test} {yes}({yes_args}) {no}"]
        choose(test: Bool, jump yes(yes_args), jump no);

        create() -> Token;
        drop(token: Token);
        /// Take the element at `index` of a list with `len` elements.
        pick(const len: usize, index: Int) -> Int
            where index >= 0, index < len else "the index must be below the length";
        #[format = "$flip {value} -> {result:type}"]
        flip<V>(value: V) -> Not(V);
        #[format = "$gather {values} -> {results:type}"]
        gather<V>(values: [V]) -> (results: [V]);
        #[format = "$if {test} ({inputs}) {then_body} {else_body}[ -> {results:type}]"]
        if(test: Bool, inputs: [_]) { then_body(inputs) -> results, else_body(inputs) -> results } -> (results: [_]);
        #[format = "$repeat ({inputs}) {body}[ -> {results:type}]"]
        repeat(inputs: [_]) { loop body(Int, inputs) -> (Bool, results) } -> (results: [_]);
        wrap Math(Math<Ty>);
        wrap Literal(Literal);
    }
}

/// Define an integer constant.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint)]
#[kirin(type = Ty)]
#[chumsky(format = "$literal {value}")]
struct Literal {
    value: usize,
    #[kirin(type = Ty::Int)]
    result: ResultValue,
}

impl Verify<Ty> for Literal {
    fn verify(&self, _checker: &mut Checker<'_, Ty>) {}

    fn integer_constant(&self) -> Option<i64> {
        i64::try_from(self.value).ok()
    }
}

#[track_caller]
fn messages(header: &str, body: &str) -> Vec<String> {
    let text = format!("stage @main fn @main{header}; specialize @main fn @main{header} {body}");
    let mut program: Program<StageInfo<Core>> = Program::new();
    program.parse(&text).expect("the program parses");
    let printed = program.sprint();
    let mut again: Program<StageInfo<Core>> = Program::new();
    again.parse(&printed).expect("the printed text parses");
    assert_eq!(again.sprint(), printed);
    let stage = program.stages().next().expect("the program has a stage");
    let found = verify(stage).err().unwrap_or_default();
    found.iter().map(ToString::to_string).collect()
}

/// Verify a function whose arguments are the integer `%n`, the truth value `%b` and the token `%t`.
#[track_caller]
fn block(body: &str) -> Vec<String> {
    let body = format!("{{ ^main(%n: Int, %b: Bool, %t: Token) {{ {body} }} }}");
    messages("(Int, Bool, Token) -> Int", &body)
}

#[test]
fn a_type_variable_stands_for_one_type() {
    let good = "%m = add %n, %n -> Int; %s = same %b, %b; %v = flip %n -> Bool; %x, %y = gather %n, %m -> Int, Int; drop %t; ret %x;";
    assert_eq!(block(good), [""; 0]);
    assert_eq!(
        block("%s = same %n, %b; drop %t; ret %n;"),
        ["%b has the type Bool, and its statement needs Int."]
    );
    assert_eq!(
        block("%v = flip %n -> Int; drop %t; ret %v;"),
        ["%v has the type Int, and its statement needs Bool."]
    );
    assert_eq!(
        block("%x = gather %n, %b -> Int; drop %t; ret %x;"),
        ["%b has the type Bool, and its statement needs Int."]
    );
}

#[test]
fn a_condition_can_read_a_type() {
    assert_eq!(
        block("%c = add %b, %b -> Bool; drop %t; ret %n;"),
        ["At the statement that defines %c, the type `N` must be a numeric type."]
    );
}

#[test]
fn a_condition_reads_an_operand_only_if_it_is_a_constant() {
    let pick = |index: usize| {
        block(&format!(
            "%i = literal {index}; %e = pick 3 %i; drop %t; ret %e;"
        ))
    };
    assert_eq!(pick(2), [""; 0]);
    assert_eq!(
        pick(3),
        ["At the statement that defines %e, the index must be below the length."]
    );
    assert_eq!(block("%e = pick 3 %n; drop %t; ret %e;"), [""; 0]);
}

#[test]
fn a_block_gets_and_gives_the_values_in_its_signature() {
    let arms = |then_yield: &str, else_arguments: &str| {
        format!(
            "%r, %k = if %b (%t, %n) block ^a(%u: Token, %i: Int) {{ yield {then_yield}; }} block ^e({else_arguments}) {{ yield %v, %j; }} -> Token, Int; drop %r; ret %k;"
        )
    };
    assert_eq!(block(&arms("%u, %i", "%v: Token, %j: Int")), [""; 0]);
    assert_eq!(
        block(&arms("%u, %b", "%v: Token, %j: Int")),
        ["%b has the type Bool, and its statement needs Int."]
    );
    assert_eq!(
        block(&arms("%u, %i", "%v: Token, %j: Bool")),
        [
            "%n has the type Int, and its statement needs Bool.",
            "%j has the type Bool, and its statement needs Int."
        ]
    );
}

#[test]
fn a_loop_passes_its_yields_to_the_next_run() {
    let body = |arguments: &str, yields: &str, results: &str| {
        format!(
            "{results} = repeat (%t) block ^r({arguments}) {{ yield {yields}; }} -> Token; drop %r; ret %n;"
        )
    };
    assert_eq!(block(&body("%i: Int, %u: Token", "%b, %u", "%r")), [""; 0]);
    assert_eq!(
        block(&body("%i: Bool, %u: Token", "%n, %u", "%r")),
        [
            "%i has the type Bool, and its statement needs Int.",
            "%n has the type Int, and its statement needs Bool."
        ]
    );
    assert_eq!(
        block(&body("%i: Int, %u: Token", "%u", "%r")),
        ["At the statement that defines %r, 1 values arrive where 2 must arrive."]
    );
    assert_eq!(
        block(&body("%i: Int", "%b", "%r"))[0],
        "At the statement that defines %r, the loop has 1 results, and its block carries 0 values. Give the loop one result for each carried value."
    );
}

#[test]
fn a_jump_passes_values_to_its_target() {
    let program = |passed: &str| {
        format!(
            "{{ ^main(%n: Int, %b: Bool, %t: Token) {{ drop %t; choose %b ^one({passed}) ^two; }}
            ^one(%m: Int) {{ goto ^one(%m); }} ^two() {{ ret %n; }} }}"
        )
    };
    let header = "(Int, Bool, Token) -> Int";
    assert_eq!(messages(header, &program("%n")), [""; 0]);
    assert_eq!(
        messages(header, &program("%b")),
        ["%b has the type Bool, and its statement needs Int."]
    );
}

#[test]
fn a_statement_of_type_never_ends_a_function_without_values() {
    assert_eq!(block("drop %t; stop;"), [""; 0]);
}

#[test]
fn a_graph_can_be_the_body_of_a_function() {
    let graph = |body: &str| {
        messages(
            "(Token) -> Token",
            &format!("digraph ^g(%t: Token) {{ {body} }}"),
        )
    };
    assert_eq!(graph("drop %t; %u = create; yield %u;"), [""; 0]);
    assert_eq!(graph("%u = create; yield %u;").len(), 1);
}
