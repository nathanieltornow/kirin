//! Read one argument of a statement in the form that a field needs.

use kirin_ir::SSAValue;

use super::PyValue;
use super::statement::StatementCall;
use crate::{Literal, LowerError, PyLanguage};

impl<L: PyLanguage> StatementCall<'_, '_, '_, L> {
    pub(super) fn take(
        &mut self,
        index: usize,
        value: &PyValue,
        ty: Option<&L::Type>,
    ) -> Result<SSAValue, LowerError> {
        let taken = match ty {
            Some(ty) => self.cx.take_as(value, ty),
            None => self.cx.take(value),
        };
        taken.map_err(|error| self.bound[index].locate(error))
    }

    /// Return the constant at `index`, or an error that names the constants in `expected`.
    pub(super) fn literal(&self, index: usize, expected: &str) -> Result<Literal, LowerError> {
        let argument = &self.bound[index];
        match &argument.value {
            PyValue::Literal(literal) => Ok(literal.clone()),
            _ => Err(argument.mismatch(expected)),
        }
    }

    pub(super) fn elements(&self, index: usize) -> Result<Vec<PyValue>, LowerError> {
        let argument = &self.bound[index];
        match &argument.value {
            PyValue::Sequence(values) => Ok(values.clone()),
            _ => Err(argument.mismatch("a list or a tuple")),
        }
    }

    pub(super) fn value_ty(&self, index: usize, value: &PyValue) -> Result<L::Type, LowerError> {
        let argument = &self.bound[index];
        let value = self
            .cx
            .peek(value)
            .map_err(|error| argument.locate(error))?;
        self.cx
            .known_ty(value)
            .map_err(|error| argument.locate(error))
    }
}
