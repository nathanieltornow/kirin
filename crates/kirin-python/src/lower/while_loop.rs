use ruff_python_ast::StmtWhile;
use ruff_text_size::Ranged;

use super::branch::Arm;
use super::carried::Loop;
use super::stmt::Flow;
use super::{Lowering, PyValue};
use crate::{LowerError, PyLanguage};

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Lower a `while`.
    ///
    /// The `while` statement of a language runs its body once before it tests anything. So the lowering tests first with an `if`, and puts the loop in the arm that runs if the test passes. A constant test needs no `if`.
    pub(super) fn while_statement(&mut self, stmt: &StmtWhile) -> Result<(), LowerError> {
        if !stmt.orelse.is_empty() {
            return Err(LowerError::new(
                "The lowering does not support the `else` of a `while`.",
            ));
        }
        let condition = match self.expr(&stmt.test)? {
            PyValue::Literal(literal) if literal.truth() => return self.repeat(stmt).map(|_| ()),
            PyValue::Literal(_) => return Ok(()),
            value => self
                .condition(value)
                .map_err(|error| error.at(stmt.test.range()))?,
        };
        self.branch(condition, Arm::Loop(stmt), &[])
    }

    /// Write the loop that runs the body and then the test, until the test fails.
    pub(super) fn repeat(&mut self, stmt: &StmtWhile) -> Result<Flow, LowerError> {
        self.carried_loop(Loop {
            counted: None,
            test: Some(&stmt.test),
            body: &stmt.body,
        })?;
        Ok(Flow::Next)
    }
}
