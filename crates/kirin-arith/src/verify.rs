//! State the types that the arithmetic statements need.

use kirin_verify::{Checker, Verify, VerifyConstant, VerifyType};

use crate::{Arith, ArithType, ArithValue};

impl VerifyType for ArithType {
    fn is_integer(&self) -> bool {
        !self.is_float()
    }

    fn is_float(&self) -> bool {
        matches!(self, ArithType::F32 | ArithType::F64)
    }
}

impl VerifyConstant<ArithType> for ArithValue {
    fn integer(&self) -> Option<i64> {
        match self {
            ArithValue::F32(_) | ArithValue::F64(_) => None,
            value => i64::try_from(value.clone()).ok(),
        }
    }
}

/// Check that the operands and the result are numbers of one type.
impl<T: VerifyType> Verify<T> for Arith<T> {
    fn verify(&self, checker: &mut Checker<'_, T>) {
        let (operands, result) = match *self {
            Arith::Add { lhs, rhs, result }
            | Arith::Sub { lhs, rhs, result }
            | Arith::Mul { lhs, rhs, result }
            | Arith::Div { lhs, rhs, result }
            | Arith::Rem { lhs, rhs, result } => (vec![lhs, rhs], result),
            Arith::Neg { operand, result } => (vec![operand], result),
            Arith::__Phantom(_) => return,
        };
        let ty = checker.ty(result);
        if ty.is_number() {
            checker.each(operands, ty);
        } else {
            checker.fail(result, "a numeric type");
        }
    }
}
