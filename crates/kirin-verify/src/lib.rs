//! Check the types and the linear values of a program.
//!
//! A language gives two things. Its type implements [`VerifyType`], which names the linear types. Each statement implements [`Verify`], which states the types that the statement needs. A statement can derive `Verify` if `#[kirin(type = ...)]` gives the type of each operand and each result, and so can a type that wraps other statements. Then [`verify`] checks a stage of the language:
//!
//! - Each statement gets operands and results of the types that its rule needs.
//! - Each branch passes values that fit the arguments of the target block.
//! - Each function takes and returns the types of its signature.
//! - Every path uses each linear value exactly once, in the body that defines it.
//!
//! A linear value crosses into another block or graph only as a block argument or a port. The checker can therefore count the uses in one body at a time.
//!
//! `verify` reads one stage, so it checks no call against the signature of its callee.
//!
//! The macro `dialect!` of the crate `kirin-dialect` can write the first two parts, from the block `types { linear Qubit; }` and the attribute `#[verify]`. The dialects `arith`, `bitwise`, `cf`, `cmp`, `constant`, `function` and `scf` of Kirin have their rules behind the feature `verify`.
//!
//! A language with more rules can call the functions in [`rules`] itself and add its own rules between them.
//!
//! ```ignore
//! impl VerifyType for Ty {
//!     fn is_linear(&self) -> bool {
//!         *self == Ty::Qubit
//!     }
//! }
//!
//! #[derive(Dialect, Verify)]
//! #[kirin(type = Ty)]
//! struct Measure {
//!     #[kirin(type = Ty::Qubit)]
//!     qubit: SSAValue,
//!     #[kirin(type = Ty::Bool)]
//!     result: ResultValue,
//! }
//!
//! #[derive(Dialect, Verify)]
//! #[wraps]
//! #[kirin(type = Ty)]
//! enum Language {
//!     Function(Function<Ty>),
//!     Return(Return<Ty>),
//!     Measure(Measure),
//! }
//! ```

mod block;
mod checker;
mod facts;
pub mod rules;
mod traits;
mod view;
mod violation;

use kirin_ir::{Dialect, HasCallableBody, HasSignature, StageInfo};

pub use block::{Integer, Slot};
pub use checker::Checker;
/// Derive `Verify` from the types in `#[kirin(type = ...)]` and from the statements that `#[wraps]` names.
pub use kirin_derive_verify::Verify;
pub use traits::{Verify, VerifyConstant, VerifyType, integer_value};
pub use view::View;
pub use violation::{Named, Site, Violation};

/// Check every live function of `stage` and return each violation.
///
/// If a body reads a linear value of another body, the result holds only these reads. The other rules assume that no such read exists.
pub fn verify<L>(stage: &StageInfo<L>) -> Result<(), Vec<Violation<L::Type>>>
where
    L: Dialect + HasCallableBody + HasSignature<L> + Verify<L::Type>,
    L::Type: VerifyType,
{
    let view = View::new(stage);
    let functions = view.functions().into_iter();
    let statements: Vec<_> = functions
        .flat_map(|function| view.statements_below(function))
        .collect();
    let reads = statements.iter().copied();
    finish(
        reads
            .flat_map(|statement| rules::outer_reads(view, statement))
            .collect(),
    )?;
    let mut found = Vec::new();
    for statement in statements {
        if let Some(signature) = view.definition(statement).signature() {
            found.extend(rules::signature(view, statement, signature));
        }
        found.extend(rules::statement(view, statement));
        found.extend(rules::branch(view, statement));
        for value in view.definitions(statement) {
            found.extend(rules::single_use(view, value));
        }
    }
    finish(found)
}

fn finish<T: VerifyType>(found: Vec<Violation<T>>) -> Result<(), Vec<Violation<T>>> {
    match found.is_empty() {
        true => Ok(()),
        false => Err(found),
    }
}
