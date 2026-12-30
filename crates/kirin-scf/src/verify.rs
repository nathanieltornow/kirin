//! State the types that the control flow statements need.

use kirin_verify::{Checker, Verify, VerifyType};

use crate::{For, If, Yield};

/// Check that each arm takes no argument and yields the types of the results.
///
/// If the language has a type for truth values, the condition must have it.
impl<T: VerifyType> Verify<T> for If<T> {
    fn verify(&self, checker: &mut Checker<'_, T>) {
        checker.truth(self.condition);
        for arm in [self.then_body, self.else_body] {
            checker.arity(0, checker.arguments(arm).len());
            if checker.ends(arm) {
                checker.flows(&checker.block_yields(arm), &self.results);
            }
        }
    }
}

/// Check that the bounds, the step and the index have one type that can count a loop, that a constant step is positive, and that each carried value keeps its type.
impl<T: VerifyType> Verify<T> for For<T> {
    fn verify(&self, checker: &mut Checker<'_, T>) {
        let integer = checker.ty(self.start);
        if !integer.is_index() {
            checker.fail(self.start, "a type that can count a loop");
        }
        let step = checker.integer_constant(self.step);
        if step.is_some_and(|step| step <= 0) {
            checker.fail(self.step, "a positive loop step");
        }
        checker.each([self.end, self.step], integer.clone());
        if !checker.carries(self.body, 1, self.results.len()) {
            return;
        }
        let arguments = checker.arguments(self.body);
        let Some((index, carried)) = arguments.split_first() else {
            checker.arity(1 + self.results.len(), 0);
            return;
        };
        checker.exact(*index, integer);
        checker.flows(&self.init_args, carried);
        if checker.ends(self.body) {
            checker.flows(&checker.block_yields(self.body), carried);
        }
        checker.flows(carried, &self.results);
    }
}

/// Check nothing, because the statement that owns the block checks the yielded values.
impl<T: VerifyType> Verify<T> for Yield<T> {
    fn verify(&self, _checker: &mut Checker<'_, T>) {}
}
