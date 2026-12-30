//! State the types that the bitwise statements need.

use kirin_verify::{Checker, Verify, VerifyType};

use crate::Bitwise;

/// Check that a statement reads and gives values of one type that [`VerifyType::is_bits`] accepts. A shift needs an integer.
impl<T: VerifyType> Verify<T> for Bitwise<T> {
    fn verify(&self, checker: &mut Checker<'_, T>) {
        let (operands, result, is_shift) = match *self {
            Bitwise::And { lhs, rhs, result }
            | Bitwise::Or { lhs, rhs, result }
            | Bitwise::Xor { lhs, rhs, result } => (vec![lhs, rhs], result, false),
            Bitwise::Not { operand, result } => (vec![operand], result, false),
            Bitwise::Shl { lhs, rhs, result } | Bitwise::Shr { lhs, rhs, result } => {
                (vec![lhs, rhs], result, true)
            }
            Bitwise::__Phantom(_) => return,
        };
        let ty = checker.ty(result);
        if is_shift && !(ty.is_bits() && ty.is_integer()) {
            checker.fail(result, "an integer type for bits");
        } else if !ty.is_bits() {
            checker.fail(result, "a type for bits or a truth value");
        } else {
            checker.each(operands, ty);
        }
    }
}
