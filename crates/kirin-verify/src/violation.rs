use std::fmt;

use kirin_ir::{CompileTimeValue, SSAValue, Statement};

/// Hold an SSA value with its name in the program text, such as `%q1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub value: SSAValue,
    pub name: String,
}

impl fmt::Display for Named {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

/// Hold a statement with a description of its place in the program text, such as `the statement that defines %q1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    pub statement: Statement,
    pub name: String,
}

impl fmt::Display for Site {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

/// Describe one place where a program breaks a rule.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Violation<T: CompileTimeValue> {
    #[error(
        "A body reads the linear value {value}, which another body defines. Pass it through a block argument or a port."
    )]
    OuterRead { value: Named },
    #[error("{value} has the type {found}, and its statement needs {expected}.")]
    Type {
        value: Named,
        found: T,
        expected: String,
    },
    #[error("At {statement}, {found} values arrive where {expected} must arrive.")]
    Arity {
        statement: Site,
        expected: usize,
        found: usize,
    },
    #[error(
        "At {statement}, the loop has {results} results, and its block carries {carried} values. Give the loop one result for each carried value."
    )]
    Carried {
        statement: Site,
        carried: usize,
        results: usize,
    },
    #[error(
        "A path uses the value {value} of the linear type {ty} {uses} times. Use it exactly once on every path."
    )]
    Uses { value: Named, ty: T, uses: usize },
    #[error("The block {block} has no terminator.")]
    NoTerminator { block: String },
    #[error("At {statement}, {condition}.")]
    Condition { statement: Site, condition: String },
}
