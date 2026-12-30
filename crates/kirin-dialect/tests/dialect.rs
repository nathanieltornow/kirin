//! Check the code that `dialect!` generates by using a small language of tokens.

// The Kirin derives repeat the bounds of a type parameter, and clippy reports that code at the dialect.
#![allow(clippy::multiple_bound_locations)]

use kirin::prelude::*;
use kirin_dialect::dialect;
use kirin_function::{Function, Return};
use kirin_python::{Arithmetic, Literal, LowerError, PyLower, PyValue};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, HasParser, PrettyPrint)]
pub enum Ty {
    #[default]
    #[chumsky(format = "Int")]
    Int,
    #[chumsky(format = "Token")]
    Token,
    #[chumsky(format = "Box1")]
    Box1,
    #[chumsky(format = "Box2")]
    Box2,
}

impl Ty {
    /// Return the type of a box of `size` tokens.
    fn of_box(size: usize) -> Self {
        match size {
            1 => Ty::Box1,
            2 => Ty::Box2,
            _ => panic!("no box holds {size} tokens"),
        }
    }
}

impl Placeholder for Ty {
    fn placeholder() -> Self {
        Ty::Int
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, HasParser, PrettyPrint)]
pub enum Size {
    #[chumsky(format = "small")]
    Small,
    #[chumsky(format = "large")]
    Large,
}

fn double(cx: &mut dyn Arithmetic, steps: PyValue) -> Result<PyValue, LowerError> {
    match steps {
        PyValue::Literal(Literal::Int(_)) | PyValue::Ssa(_) => {
            cx.multiply(steps, PyValue::Literal(Literal::Int(2)))
        }
        _ => Err(LowerError::new("The steps must be an integer.")),
    }
}

dialect! {
    /// Hold the statements on tokens.
    #[python]
    pub dialect TokenOp: Ty {
        type Steps = Ty::Int;
        type Boxed(size) = Ty::of_box(size);

        /// Create a token.
        new_token(const size: Size = Size::Small) -> (token: Token);
        /// Count a token.
        count(token: Token) -> Int;
        /// Exchange two tokens.
        pure swap(update left: Token, update right: Token);
        /// Put tokens in a box.
        #[python(skip)]
        #[format = "$pack {tokens}"]
        pack(tokens: [Token]) -> Boxed(tokens.len());
        /// Move a token out of a box of `size` tokens.
        #[python(skip)]
        #[format = "$pop({size}) {full}"]
        pop(const size: usize, full: Boxed(size)) -> (rest: Boxed(size - 1), token: Token);
        /// Turn a token by some steps.
        #[format = "{name}({steps}) {token}"]
        pure family Turn [turn_left, turn_right = Clockwise](steps: Steps as double, update token: Token);
        /// Run one of two blocks.
        #[python(skip)]
        #[format = "$if {test} ({inputs}) then {then_body} else {else_body}[ -> {results:type}]"]
        if(test: Int, inputs: [Token]) { then_body, else_body } -> (results: [_]);
        /// End a block.
        #[python(skip)]
        #[format = "$yield {values}"]
        terminator yield(values: [_]);
    }
}

dialect! {
    /// Hold the statements that end a function or a program.
    pub dialect End: Ty {
        /// Stop the program.
        terminator stop();
        /// End a function with values.
        wrap Return(Return<Ty>);
    }
}

dialect! {
    /// Hold statements for the type `T` of any language.
    #[python]
    pub dialect LabelOp<T: CompileTimeValue + Default>: T {
        type Any = T::default();
        /// Give a label to a value.
        label(const text: usize, value: Any) -> Any;
        pure family Mark [mark_start, mark_end]();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint)]
#[wraps]
#[kirin(builders, type = Ty)]
enum Language {
    Function(Function<Ty>),
    End(End),
    Token(TokenOp),
}

const PROGRAM: &str = "stage @main fn @main() -> Token;
specialize @main fn @main() -> Token { ^main() {
    %a = new_token small;
    %b = new_token large;
    %a1, %b1 = swap %a, %b;
    %n = count %b1;
    %a2 = turn_right(%n) %a1;
    %a3 = if %n (%a2) then block ^t(%x: Token) { yield %x; } else block ^e(%y: Token) { yield %y; } -> Token;
    ret %a3;
} }";

fn parsed() -> Program<StageInfo<Language>> {
    let mut program = Program::new();
    program.parse(PROGRAM).expect("the program parses");
    program
}

/// Return each token statement of the program in the order of the text.
fn statements(program: &Program<StageInfo<Language>>) -> Vec<TokenOp> {
    let stage = program.stages().next().expect("the program has a stage");
    let statements = stage.statement_arena().iter();
    statements
        .filter_map(|statement| match statement.definition() {
            Language::Token(token) => Some(token.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_text_of_a_program_reads_back() {
    let printed = parsed().sprint();
    let mut again: Program<StageInfo<Language>> = Program::new();
    again.parse(&printed).expect("the printed text parses");
    assert_eq!(again.sprint(), printed);
    for text in ["new_token large", "turn_right(%n) %", "swap %a, %b"] {
        assert!(printed.contains(text), "{text} is not in {printed}");
    }
}

#[test]
fn a_statement_knows_its_types_and_its_updates() {
    let statements = statements(&parsed());
    let find = |is: fn(&TokenOp) -> bool| statements.iter().find(|op| is(op)).expect("it exists");
    let turn = find(|op| matches!(op, TokenOp::Turn(_)));
    let TokenOp::Turn(fields) = turn else {
        unreachable!()
    };
    assert_eq!(fields.name, TurnName::Clockwise);
    assert_eq!(turn.updates(), [(fields.token, fields.token_out)]);
    let types: Vec<Ty> = turn.value_types().into_iter().map(|(_, ty)| ty).collect();
    assert_eq!(types, [Ty::Int, Ty::Token, Ty::Token]);
    let branch = find(|op| matches!(op, TokenOp::If(_)));
    assert_eq!(branch.value_types().len(), 2);
}

#[test]
fn a_statement_has_the_attributes_of_its_definition() {
    for statement in statements(&parsed()) {
        let pure = matches!(statement, TokenOp::Swap(_) | TokenOp::Turn(_));
        assert_eq!(statement.is_pure(), pure, "{statement:?}");
        let ends = matches!(statement, TokenOp::Yield(_));
        assert_eq!(statement.is_terminator(), ends, "{statement:?}");
    }
}

#[test]
fn python_gets_an_operation_for_each_keyword() {
    let operations = TokenOp::operations();
    let names: Vec<_> = operations.iter().map(|op| op.name.as_str()).collect();
    assert_eq!(
        names,
        ["new_token", "count", "swap", "turn_left", "turn_right"]
    );
    assert!(operations[0].params.is_empty());
    assert_eq!(operations[3].params, ["steps", "token"]);
    assert_eq!(operations[3].doc, "Turn a token by some steps.");
}

#[test]
fn a_dialect_can_have_a_type_parameter() {
    let operations = <LabelOp<Ty> as PyLower>::operations();
    let names: Vec<_> = operations.iter().map(|op| op.name.as_str()).collect();
    assert_eq!(names, ["label", "mark_start", "mark_end"]);
    assert_eq!(operations[0].params, ["text", "value"]);
}

#[test]
fn a_dialect_wraps_a_statement_of_another_dialect() {
    let text =
        "stage @main fn @main() -> Int; specialize @main fn @main() -> Int { ^main() { stop; } }";
    let mut stopped: Program<StageInfo<Language>> = Program::new();
    stopped.parse(text).expect("the program parses");
    assert!(stopped.sprint().contains("stop;"));
    let program = parsed();
    let stage = program.stages().next().expect("the program has a stage");
    let mut definitions = stage.statement_arena().iter().map(|info| info.definition());
    let end = definitions.find(|definition| matches!(definition, Language::End(End::Return(_))));
    assert!(end.expect("the program returns").is_terminator());
}

#[test]
fn a_type_can_depend_on_a_value_and_on_the_length_of_a_list() {
    let text = "stage @main fn @main() -> Token; specialize @main fn @main() -> Token { ^main() {
        %a = new_token small; %b = new_token small;
        %box = pack %a, %b;
        %rest, %c = pop(2) %box;
        ret %c;
    } }";
    let mut program: Program<StageInfo<Language>> = Program::new();
    program.parse(text).expect("the program parses");
    let stage = program.stages().next().expect("the program has a stage");
    let types: Vec<Vec<Ty>> = statements(&program)
        .iter()
        .map(|statement| {
            let values = statement.value_types().into_iter();
            values
                .map(|(value, ty)| {
                    assert_eq!(*value.expect_info(stage).ty(), ty);
                    ty
                })
                .collect()
        })
        .collect();
    assert_eq!(types[2], [Ty::Token, Ty::Token, Ty::Box2]);
    assert_eq!(types[3], [Ty::Box2, Ty::Box1, Ty::Token]);
}
