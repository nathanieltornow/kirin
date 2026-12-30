use kirin_ir::{Block, SSAValue};

use crate::{Checker, VerifyType, Violation};

/// Name what one argument or one yield of a block must fit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slot<T> {
    Type(T),
    /// Hold an operand that goes to an argument, or a result that receives a yield.
    Value(SSAValue),
}

/// Hold an integer constant of the program, so a condition can compare it with a Rust integer of any size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Integer(pub i64);

macro_rules! compare {
    ($($ty:ty),*) => {$(
        impl PartialEq<$ty> for Integer {
            fn eq(&self, other: &$ty) -> bool {
                i128::from(self.0) == *other as i128
            }
        }

        impl PartialOrd<$ty> for Integer {
            fn partial_cmp(&self, other: &$ty) -> Option<std::cmp::Ordering> {
                i128::from(self.0).partial_cmp(&(*other as i128))
            }
        }
    )*};
}

compare!(i32, i64, u32, u64, usize);

impl<T: VerifyType> Checker<'_, T> {
    /// Return the integer that defines `value`, if an integer constant defines it.
    pub fn integer(&self, value: impl Into<SSAValue>) -> Option<Integer> {
        self.integer_constant(value).map(Integer)
    }

    /// Return `test`, and record a violation with the text `condition` if it is false.
    pub fn holds(&mut self, test: bool, condition: &str) -> bool {
        if !test {
            let statement = self.site();
            self.record(Violation::Condition {
                statement,
                condition: condition.into(),
            });
        }
        test
    }

    /// Check a block that runs at most once: its arguments receive `takes`, and its yields go to `gives`.
    pub fn block(&mut self, body: Block, takes: Vec<Slot<T>>, gives: Vec<Slot<T>>) {
        let arguments = self.arguments(body);
        self.receive(&takes, &arguments);
        if !self.ends(body) {
            return;
        }
        let yields = self.block_yields(body);
        self.give(&yields, &gives);
    }

    /// Check a block that repeats: each run receives the values that the run before it yields.
    ///
    /// The values in `takes` start the first run, and the values in `gives` receive the yields of the last run. The types in `takes` and in `gives` come first, and they name the arguments and the yields that no run passes on.
    pub fn loop_block(&mut self, body: Block, takes: Vec<Slot<T>>, gives: Vec<Slot<T>>) {
        let is_type = |slot: &&Slot<T>| matches!(slot, Slot::Type(_));
        let leading = takes.iter().take_while(is_type).count();
        let flags = gives.iter().take_while(is_type).count();
        if !self.carries(body, leading, gives.len() - flags) {
            return;
        }
        let arguments = self.arguments(body);
        if !self.receive(&takes, &arguments) {
            return;
        }
        let carried = &arguments[leading..];
        for (value, slot) in carried.iter().zip(&gives[flags..]) {
            self.fill(*value, slot);
        }
        if !self.ends(body) {
            return;
        }
        let yields = self.block_yields(body);
        if self.arity(gives.len(), yields.len()) {
            self.give(&yields[..flags], &gives[..flags]);
            self.flows(&yields[flags..], carried);
        }
    }

    /// Return whether the block has one argument for each of `takes`, and check the type of each argument.
    fn receive(&mut self, takes: &[Slot<T>], arguments: &[SSAValue]) -> bool {
        if !self.arity(arguments.len(), takes.len()) {
            return false;
        }
        for (slot, argument) in takes.iter().zip(arguments) {
            match slot {
                Slot::Type(ty) => self.exact(*argument, ty.clone()),
                Slot::Value(value) => self.expect(*value, self.ty(*argument)),
            }
        }
        true
    }

    fn give(&mut self, yields: &[SSAValue], gives: &[Slot<T>]) {
        if self.arity(gives.len(), yields.len()) {
            for (value, slot) in yields.iter().zip(gives) {
                self.fill(*value, slot);
            }
        }
    }

    fn fill(&mut self, value: SSAValue, slot: &Slot<T>) {
        match slot {
            Slot::Type(ty) => self.expect(value, ty.clone()),
            Slot::Value(target) => self.expect(value, self.ty(*target)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Integer;

    #[test]
    fn an_integer_compares_by_value() {
        assert!(Integer(-1) < 0usize);
        assert!(Integer(2) < 3u64);
        assert!(Integer(3) >= 3);
        assert!(Integer(-1) != u64::MAX);
    }
}
