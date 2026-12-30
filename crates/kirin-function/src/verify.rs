//! State the types that the function statements need.

use kirin_verify::{Checker, Verify, VerifyType};

use crate::{Call, Function, Return};

/// Check nothing, because `kirin_verify::verify` compares the body with the signature.
impl<T: VerifyType> Verify<T> for Function<T> {
    fn verify(&self, _checker: &mut Checker<'_, T>) {}
}

/// Check nothing, because `kirin_verify::verify` compares the returned values with the signature.
impl<T: VerifyType> Verify<T> for Return<T> {
    fn verify(&self, _checker: &mut Checker<'_, T>) {}
}

/// Check nothing, because the signature of the callee can be in another stage.
impl<T: VerifyType> Verify<T> for Call<T> {
    fn verify(&self, _checker: &mut Checker<'_, T>) {}
}
