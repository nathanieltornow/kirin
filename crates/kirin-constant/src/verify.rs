//! State the type that a constant needs.

use kirin::prelude::*;
use kirin_verify::{Checker, Verify, VerifyConstant, VerifyType};

use crate::Constant;

/// Check that the type of the result can hold the value.
impl<T, Ty> Verify<Ty> for Constant<T, Ty>
where
    T: CompileTimeValue + PrettyPrint + VerifyConstant<Ty>,
    Ty: VerifyType,
{
    fn verify(&self, checker: &mut Checker<'_, Ty>) {
        if !self.value.has_type(&checker.ty(self.result)) {
            checker.exact(self.result, self.value.type_of());
        }
    }

    fn integer_constant(&self) -> Option<i64> {
        self.value.integer()
    }
}
