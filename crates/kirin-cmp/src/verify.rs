//! State the types that the comparisons need.

use kirin_verify::{Checker, Verify, VerifyType};

use crate::Cmp;

/// Check that a comparison reads two numbers or two truth values of one type.
///
/// The result has the type [`VerifyType::bool_type`]. If the language has no such type, the result is an integer.
impl<T: VerifyType> Verify<T> for Cmp<T> {
    fn verify(&self, checker: &mut Checker<'_, T>) {
        let (lhs, rhs, result) = match *self {
            Cmp::Eq { lhs, rhs, result }
            | Cmp::Ne { lhs, rhs, result }
            | Cmp::Lt { lhs, rhs, result }
            | Cmp::Le { lhs, rhs, result }
            | Cmp::Gt { lhs, rhs, result }
            | Cmp::Ge { lhs, rhs, result } => (lhs, rhs, result),
            Cmp::__Phantom(_) => return,
        };
        let ty = checker.ty(lhs);
        if ty.is_number() || ty.is_bool() {
            checker.exact(rhs, ty);
        } else {
            checker.fail(lhs, "a numeric type or a truth value");
        }
        match T::bool_type() {
            Some(truth) => checker.expect(result, truth),
            None if checker.ty(result).is_integer() => {}
            None => checker.fail(result, "an integer type"),
        }
    }
}
