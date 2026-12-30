//! State the types that the branches need.

use kirin_verify::{Checker, Verify, VerifyType};

use crate::ControlFlow;

/// Check the condition of `cond_br`, if the language has a type for truth values.
///
/// `kirin_verify::verify` compares the passed values with the arguments of each target block.
impl<T: VerifyType> Verify<T> for ControlFlow<T> {
    fn verify(&self, checker: &mut Checker<'_, T>) {
        if let Self::ConditionalBranch { condition, .. } = self {
            checker.truth(*condition);
        }
    }
}
