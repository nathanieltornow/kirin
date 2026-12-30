use kirin_ir::{Block, Dialect, GetInfo, SSAKind, SSAValue, Statement};

use crate::facts::Facts;
use crate::{Site, Verify, VerifyType, View, Violation};

impl<L> View<'_, L>
where
    L: Dialect + Verify<L::Type>,
    L::Type: VerifyType,
{
    /// Return the integer that defines `value`, if an integer constant defines it.
    pub fn integer_constant(self, value: SSAValue) -> Option<i64> {
        match *value.expect_info(self.stage()).kind() {
            SSAKind::Result(statement, _) => self.definition(statement).integer_constant(),
            _ => None,
        }
    }
}

/// Give the rule of one statement the types of the program, and collect the violations that it finds.
pub struct Checker<'a, T: VerifyType> {
    facts: &'a dyn Facts<T>,
    statement: Statement,
    found: Vec<Violation<T>>,
}

impl<'a, T: VerifyType> Checker<'a, T> {
    /// Run `rule` for `statement` and return the violations that it finds.
    pub(crate) fn run<L>(
        view: &'a View<'_, L>,
        statement: Statement,
        rule: impl FnOnce(&mut Self),
    ) -> Vec<Violation<T>>
    where
        L: Dialect<Type = T> + Verify<T>,
    {
        let mut checker = Self {
            facts: view,
            statement,
            found: Vec::new(),
        };
        rule(&mut checker);
        checker.found
    }

    pub(crate) fn record(&mut self, violation: Violation<T>) {
        self.found.push(violation);
    }

    pub(crate) fn site(&self) -> Site {
        self.facts.site(self.statement)
    }

    pub fn ty(&self, value: impl Into<SSAValue>) -> T {
        self.facts.ty(value.into()).clone()
    }

    pub fn arguments(&self, block: Block) -> Vec<SSAValue> {
        self.facts.arguments(block)
    }

    /// Return the operands of the terminator of `block`, in order.
    pub fn block_yields(&self, block: Block) -> Vec<SSAValue> {
        self.facts.block_yields(block)
    }

    /// Return the integer that defines `value`, if an integer constant defines it.
    pub fn integer_constant(&self, value: impl Into<SSAValue>) -> Option<i64> {
        self.facts.integer_constant(value.into())
    }

    /// Record that `value` has another type than the type that `expected` names, such as `a positive step`.
    pub fn fail(&mut self, value: impl Into<SSAValue>, expected: impl Into<String>) {
        let value = value.into();
        self.found.push(Violation::Type {
            value: self.facts.named(value),
            found: self.ty(value),
            expected: expected.into(),
        });
    }

    /// Require `value` to fit the type `expected`.
    pub fn expect(&mut self, value: impl Into<SSAValue>, expected: T) {
        let value = value.into();
        if !self.facts.ty(value).fits(&expected) {
            self.fail(value, expected.to_string());
        }
    }

    /// Require `value` to be a truth value, if the language has a type for truth values.
    pub fn truth(&mut self, value: impl Into<SSAValue>) {
        let value = value.into();
        if T::bool_type().is_some() && !self.facts.ty(value).is_bool() {
            self.fail(value, "a truth value");
        }
    }

    /// Require each value to fit the type `expected`.
    pub fn each<V: Into<SSAValue>>(&mut self, values: impl IntoIterator<Item = V>, expected: T) {
        for value in values {
            self.expect(value, expected.clone());
        }
    }

    /// Require each value to fit the type next to it, such as the pairs that `value_types` of `dialect!` returns.
    pub fn declared(&mut self, values: impl IntoIterator<Item = (SSAValue, T)>) {
        for (value, expected) in values {
            self.expect(value, expected);
        }
    }

    /// Require the type of `value` to equal `expected`.
    pub fn exact(&mut self, value: impl Into<SSAValue>, expected: T) {
        let value = value.into();
        if *self.facts.ty(value) != expected {
            self.fail(value, expected.to_string());
        }
    }

    /// Require one source for each target, and require each source to fit the type of its target.
    pub fn flows<S, V>(&mut self, sources: &[S], targets: &[V])
    where
        S: Copy + Into<SSAValue>,
        V: Copy + Into<SSAValue>,
    {
        if self.arity(targets.len(), sources.len()) {
            for (source, target) in sources.iter().zip(targets) {
                self.expect(*source, self.ty(*target));
            }
        }
    }

    /// Return whether `block` has a terminator, and record a violation if it has none.
    pub fn ends(&mut self, block: Block) -> bool {
        let ends = self.facts.has_terminator(block);
        if !ends {
            let block = self.facts.block_name(block);
            self.found.push(Violation::NoTerminator { block });
        }
        ends
    }

    /// Return whether `found` equals `expected`, and record a violation if it does not.
    pub fn arity(&mut self, expected: usize, found: usize) -> bool {
        if expected != found {
            self.found.push(Violation::Arity {
                statement: self.facts.site(self.statement),
                expected,
                found,
            });
        }
        expected == found
    }

    /// Return whether the loop block `body` carries one argument for each of `results`, and record a violation if it does not.
    ///
    /// `leading` counts the arguments before the carried ones, such as the index of a counted loop.
    pub fn carries(&mut self, body: Block, leading: usize, results: usize) -> bool {
        let carried = self.arguments(body).len().saturating_sub(leading);
        if carried != results {
            self.found.push(Violation::Carried {
                statement: self.facts.site(self.statement),
                carried,
                results,
            });
        }
        carried == results
    }
}
