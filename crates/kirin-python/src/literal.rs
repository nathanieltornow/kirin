use std::fmt;

/// Hold a Python constant that the lowering knows before the program runs.
#[derive(Debug, Clone)]
pub enum Literal {
    None,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
}

/// Compare the constants themselves. `0.0` and `-0.0` differ here, because a program can tell them apart, and `1` differs from `1.0`.
impl PartialEq for Literal {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Literal::None, Literal::None) => true,
            (Literal::Bool(left), Literal::Bool(right)) => left == right,
            (Literal::Int(left), Literal::Int(right)) => left == right,
            (Literal::Float(left), Literal::Float(right)) => left.to_bits() == right.to_bits(),
            (Literal::Str(left), Literal::Str(right)) => left == right,
            _ => false,
        }
    }
}

impl Eq for Literal {}

impl fmt::Display for Literal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Literal::None => write!(f, "None"),
            Literal::Bool(true) => write!(f, "True"),
            Literal::Bool(false) => write!(f, "False"),
            Literal::Int(value) => write!(f, "{value}"),
            Literal::Float(value) => write!(f, "{value:?}"),
            Literal::Str(value) => write!(f, "{value:?}"),
        }
    }
}

/// Read a Rust value from a Python constant, for a plain value field of a statement.
pub trait FromLiteral: Sized {
    /// Name the constants that the type accepts, such as `an integer`.
    const EXPECTED: &'static str;

    /// Return the Rust value, or `None` if the constant has the wrong type or range.
    fn from_literal(literal: &Literal) -> Option<Self>;

    /// Return the Rust value only if Python gives the constant the matching type. The integer `1` is no float then.
    fn from_exact(literal: &Literal) -> Option<Self> {
        Self::from_literal(literal)
    }
}

impl FromLiteral for bool {
    const EXPECTED: &'static str = "a bool";

    fn from_literal(literal: &Literal) -> Option<Self> {
        match literal {
            Literal::Bool(value) => Some(*value),
            _ => None,
        }
    }
}

impl FromLiteral for i64 {
    const EXPECTED: &'static str = "an integer";

    fn from_literal(literal: &Literal) -> Option<Self> {
        match literal {
            Literal::Int(value) => Some(*value),
            _ => None,
        }
    }
}

impl FromLiteral for usize {
    const EXPECTED: &'static str = "a nonnegative integer";

    fn from_literal(literal: &Literal) -> Option<Self> {
        i64::from_literal(literal)?.try_into().ok()
    }
}

impl FromLiteral for f64 {
    const EXPECTED: &'static str = "a number";

    fn from_literal(literal: &Literal) -> Option<Self> {
        match literal {
            Literal::Float(value) => Some(*value),
            Literal::Int(value) => Some(*value as f64),
            _ => None,
        }
    }

    fn from_exact(literal: &Literal) -> Option<Self> {
        match literal {
            Literal::Float(value) => Some(*value),
            _ => None,
        }
    }
}

impl FromLiteral for String {
    const EXPECTED: &'static str = "a string";

    fn from_literal(literal: &Literal) -> Option<Self> {
        match literal {
            Literal::Str(value) => Some(value.clone()),
            _ => None,
        }
    }
}
