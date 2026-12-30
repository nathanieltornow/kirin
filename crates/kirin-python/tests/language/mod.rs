//! Define a small language with a linear type `Token` for the lowering tests.

use kirin::prelude::*;
use kirin_arith::Arith;
use kirin_cmp::Cmp;
use kirin_function::{Call, Function, Return};
use kirin_python::{
    Arithmetic, CallContext, Literal, LowerError, PyAnnotation, PyLanguage, PyLower, PyValue,
};
use kirin_scf::{For, Yield};
use kirin_verify::VerifyType;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, HasParser, PrettyPrint)]
pub enum Ty {
    #[default]
    #[chumsky(format = "Int")]
    Int,
    #[chumsky(format = "Token")]
    Token,
    #[chumsky(format = "Bool")]
    Bool,
    #[chumsky(format = "Float")]
    Float,
    #[chumsky(format = "Row")]
    Row,
    /// Hold a linear array of two tokens.
    #[chumsky(format = "Tray")]
    Tray,
}

impl VerifyType for Ty {
    fn is_linear(&self) -> bool {
        matches!(self, Ty::Token | Ty::Tray)
    }

    fn is_bool(&self) -> bool {
        *self == Ty::Bool
    }

    fn is_integer(&self) -> bool {
        *self == Ty::Int
    }

    fn is_float(&self) -> bool {
        *self == Ty::Float
    }

    fn bool_type() -> Option<Self> {
        Some(Ty::Bool)
    }
}

impl PyAnnotation for Ty {
    fn named(name: &str) -> Option<Self> {
        match name {
            "bool" => Some(Ty::Bool),
            "int" => Some(Ty::Int),
            "float" => Some(Ty::Float),
            "Token" => Some(Ty::Token),
            _ => None,
        }
    }

    fn sized(name: &str, length: usize) -> Option<Self> {
        (name == "Tray" && length == 2).then_some(Ty::Tray)
    }
}

impl Placeholder for Ty {
    fn placeholder() -> Self {
        Ty::Int
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, HasParser, PrettyPrint)]
pub enum Color {
    #[chumsky(format = "red")]
    Red,
    #[chumsky(format = "blue")]
    Blue,
}

/// Write an integer.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint, PyLower)]
#[kirin(builders, type = Ty)]
#[chumsky(format = "$int {value}")]
#[python(constant)]
pub struct Int {
    pub value: i64,
    #[kirin(type = Ty::Int)]
    pub result: ResultValue,
}

/// Write a float as the text that Python prints for it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint)]
#[kirin(builders, type = Ty)]
#[chumsky(format = "$float {text}")]
pub struct Float {
    pub text: String,
    #[kirin(type = Ty::Float)]
    pub result: ResultValue,
}

impl PyLower for Float {
    type IrType = Ty;

    fn syntax() -> Vec<&'static str> {
        vec!["constant"]
    }

    fn lower_call<C>(name: &str, call: &mut C) -> Result<Option<Self>, LowerError>
    where
        C: CallContext<Type = Ty>,
    {
        if name != "constant" {
            return Ok(None);
        }
        call.bind(&["value"])?;
        let Some(value) = call.constant::<f64>(0) else {
            return Ok(None);
        };
        let text = format!("{value:?}");
        let result = call.result(Ty::Float);
        call.output(result);
        Ok(Some(Self { text, result }))
    }
}

/// Create a token.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint, PyLower)]
#[kirin(builders, type = Ty)]
#[chumsky(format = "$new")]
#[python]
pub struct New {
    #[kirin(type = Ty::Token)]
    pub token: ResultValue,
}

/// Paint a token.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint, PyLower)]
#[kirin(builders, type = Ty)]
#[chumsky(format = "$paint {color} {coats} {token}")]
#[python(name = "red", set(color = Color::Red), update(token = token_out))]
#[python(name = "blue", set(color = Color::Blue), update(token = token_out))]
pub struct Paint {
    pub color: Color,
    pub coats: i64,
    pub token: SSAValue,
    #[kirin(type = Ty::Token)]
    pub token_out: ResultValue,
}

/// Hold the statements on two tokens and the statements that end a token.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint, PyLower)]
#[kirin(builders, type = Ty)]
pub enum TokenOp {
    #[chumsky(format = "$swap {left}, {right}, {steps}")]
    #[python(update(left = left_out, right = right_out), convert(steps = double))]
    Swap {
        left: SSAValue,
        right: SSAValue,
        steps: SSAValue,
        #[kirin(type = Ty::Token)]
        left_out: ResultValue,
        #[kirin(type = Ty::Token)]
        right_out: ResultValue,
    },
    #[chumsky(format = "$count {token}")]
    #[python(needs(token = Ty::Token))]
    Count {
        token: SSAValue,
        #[kirin(type = Ty::Int)]
        count: ResultValue,
    },
    #[chumsky(format = "$drop {token}")]
    #[python(discard)]
    Drop { token: SSAValue },
    #[chumsky(format = "$flip")]
    #[python]
    Flip {
        #[kirin(type = Ty::Bool)]
        side: ResultValue,
    },
    #[chumsky(format = "$negate {side}")]
    #[python(not)]
    Negate {
        side: SSAValue,
        #[kirin(type = Ty::Bool)]
        other: ResultValue,
    },
    /// Paint a list of tokens in one color.
    #[chumsky(format = "$paint_all {color} {tokens} -> {tokens_out:type}")]
    #[python(set(color = Color::Red), update(tokens = tokens_out))]
    PaintAll {
        color: Color,
        tokens: Vec<SSAValue>,
        tokens_out: Vec<ResultValue>,
    },
    /// Put integers in a row.
    #[chumsky(format = "$row {values}")]
    #[python(needs(values = Ty::Int))]
    Row {
        values: Vec<SSAValue>,
        #[kirin(type = Ty::Row)]
        row: ResultValue,
    },
    #[chumsky(format = "$get {row}, {index}")]
    #[python(index, accepts(row = Ty::Row))]
    Get {
        row: SSAValue,
        index: SSAValue,
        #[kirin(type = Ty::Int)]
        value: ResultValue,
    },
    #[chumsky(format = "$tray")]
    #[python]
    MakeTray {
        #[kirin(type = Ty::Tray)]
        tray: ResultValue,
    },
    /// Turn a token into a tray, which changes the type of the value in place.
    #[chumsky(format = "$widen {token}")]
    #[python(update(token = tray))]
    Widen {
        token: SSAValue,
        #[kirin(type = Ty::Tray)]
        tray: ResultValue,
    },
    #[chumsky(format = "$lend {tray}, {index}")]
    #[python(borrow, update(tray = tray_out), accepts(tray = Ty::Tray))]
    Lend {
        tray: SSAValue,
        index: SSAValue,
        #[kirin(type = Ty::Tray)]
        tray_out: ResultValue,
        #[kirin(type = Ty::Token)]
        token: ResultValue,
    },
    #[chumsky(format = "$put {tray}, {index}, {token}")]
    #[python(restore, update(tray = tray_out))]
    Put {
        tray: SSAValue,
        index: SSAValue,
        token: SSAValue,
        #[kirin(type = Ty::Tray)]
        tray_out: ResultValue,
    },
    /// Return the value that it receives.
    #[chumsky(format = "$copy {value} -> {copied:type}")]
    #[python(bind(T = value), types(copied = T))]
    Copy {
        value: SSAValue,
        copied: ResultValue,
    },
    #[chumsky(format = "$weigh {weight}")]
    #[python(needs(weight = Ty::Float))]
    Weigh { weight: SSAValue },
    #[chumsky(format = "$half {value}")]
    #[python]
    Half {
        value: SSAValue,
        #[kirin(type = Ty::Float)]
        half: ResultValue,
    },
    /// Run a block until it yields a true flag.
    #[chumsky(format = "$until ({inputs}) {body}[ -> {results:type}]")]
    #[python(while)]
    Until {
        inputs: Vec<SSAValue>,
        body: Block,
        results: Vec<ResultValue>,
    },
    /// Run one block with the tokens of `inputs`.
    #[chumsky(
        format = "$when {side} ({inputs}) then {then_body} else {else_body}[ -> {results:type}]"
    )]
    #[python(if)]
    When {
        side: SSAValue,
        inputs: Vec<SSAValue>,
        then_body: Block,
        else_body: Block,
        results: Vec<ResultValue>,
    },
}

fn double(cx: &mut dyn Arithmetic, steps: PyValue) -> Result<PyValue, LowerError> {
    match steps {
        PyValue::Literal(Literal::Int(_)) | PyValue::Ssa(_) => {
            cx.multiply(steps, PyValue::Literal(Literal::Int(2)))
        }
        _ => Err(LowerError::new("The steps must be an integer.")),
    }
}

/// Hold every token statement.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint, PyLower)]
#[wraps]
#[kirin(builders, type = Ty)]
pub enum Token {
    New(New),
    Paint(Paint),
    Op(TokenOp),
}

/// Hold one statement of the test language.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint, PyLower)]
#[wraps]
#[kirin(builders, type = Ty)]
#[python(library = include_str!("library.py"))]
pub enum Tokens {
    Function(Function<Ty>),
    Return(Return<Ty>),
    Call(Call<Ty>),
    Int(Int),
    Float(Float),
    Arith(Arith<Ty>),
    Cmp(Cmp<Ty>),
    Token(Token),
    For(For<Ty>),
    Yield(Yield<Ty>),
}

impl PyLanguage for Tokens {}
