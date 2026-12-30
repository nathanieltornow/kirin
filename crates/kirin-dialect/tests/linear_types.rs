//! Check the linear types that the `types` block of `dialect!` names.

use std::fmt;

use kirin::parsers::chumsky::prelude::*;
use kirin::parsers::{BoxedParser, DirectlyParsable, HasParser, Token, TokenInput};
use kirin::prelude::*;
use kirin::pretty::PrettyPrintViaDisplay;
use kirin_dialect::dialect;
use kirin_function::{Function, Return};
use kirin_verify::{Verify, VerifyType, Violation, verify};

/// Name an integer, a token, or a list of one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Ty {
    Int,
    Token,
    List(Element),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, HasParser, PrettyPrint)]
enum Element {
    #[chumsky(format = "int")]
    Int,
    #[chumsky(format = "token")]
    Token,
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Ty::Int => "Int",
            Ty::Token => "Token",
            Ty::List(Element::Int) => "Ints",
            Ty::List(Element::Token) => "Tokens",
        })
    }
}

impl PrettyPrintViaDisplay for Ty {}
impl DirectlyParsable for Ty {}

impl<'t> HasParser<'t> for Ty {
    type Output = Self;

    fn parser<I: TokenInput<'t>>() -> BoxedParser<'t, I, Self> {
        select! {
            Token::Identifier("Int") => Ty::Int,
            Token::Identifier("Token") => Ty::Token,
            Token::Identifier("Ints") => Ty::List(Element::Int),
            Token::Identifier("Tokens") => Ty::List(Element::Token),
        }
        .boxed()
    }
}

impl Placeholder for Ty {
    fn placeholder() -> Self {
        Ty::Int
    }
}

dialect! {
    #[verify]
    dialect TokenOp: Ty {
        types {
            linear Token;
            linear List(element) if *element == Element::Token;
        }

        create() -> Token;
        #[format = "$list {element}"]
        list(const element: Element) -> List(element);
        drop(token: Token);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint, Verify)]
#[wraps]
#[kirin(builders, type = Ty)]
enum Language {
    Function(Function<Ty>),
    Return(Return<Ty>),
    Token(TokenOp),
}

#[test]
fn the_types_block_names_the_linear_types() {
    assert!(Ty::Token.is_linear());
    assert!(Ty::List(Element::Token).is_linear());
    assert!(!Ty::List(Element::Int).is_linear());
    assert!(!Ty::Int.is_linear());
}

#[test]
fn a_program_uses_each_value_of_a_linear_type_once() {
    let text =
        "stage @main fn @main(Int) -> Int; specialize @main fn @main(Int) -> Int { ^main(%n: Int) {
        %a = create; %b = list int; %c = list token; %d = create; drop %d; ret %n;
    } }";
    let mut program: Program<StageInfo<Language>> = Program::new();
    program.parse(text).expect("the program parses");
    let stage = program.stages().next().expect("the program has a stage");
    let found = verify(stage).expect_err("two values have no use");
    let unused = found.iter().map(|violation| match violation {
        Violation::Uses { value, uses: 0, .. } => value.name.as_str(),
        other => panic!("{other}"),
    });
    assert_eq!(unused.collect::<Vec<_>>(), ["%a", "%c"]);
}
