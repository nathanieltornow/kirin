//! Lower the operators and the indexing of run-time values.

use kirin_verify::VerifyType;
use ruff_python_ast::{ExprSubscript, Operator, UnaryOp};
use ruff_text_size::Ranged;

use super::{Lowering, PyValue};
use crate::{Arithmetic, Literal, LowerError, PyLanguage};

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Compute `op value` for a constant or a run-time value.
    pub(super) fn unary(&mut self, op: UnaryOp, value: PyValue) -> Result<PyValue, LowerError> {
        if let PyValue::Literal(literal) = value {
            return literal.unary(op).map(PyValue::Literal);
        }
        if op == UnaryOp::Invert && self.is_class(&value, |ty| ty.is_bool()) {
            return Err(LowerError::new(
                "Python computes `~` of a truth value as an integer. Write `not`.",
            ));
        }
        let name = format!("unary {}", op.as_str());
        let result = self.syntax(&name, [value])?;
        result.ok_or_else(|| missing(op.as_str()))
    }

    /// Compute `left op right` for constants or run-time values.
    pub(super) fn binary(
        &mut self,
        op: Operator,
        left: PyValue,
        right: PyValue,
    ) -> Result<PyValue, LowerError> {
        if let (PyValue::Literal(left), PyValue::Literal(right)) = (&left, &right) {
            return left.binary(op, right).map(PyValue::Literal);
        }
        let no_float = [&left, &right]
            .into_iter()
            .all(|value| !self.is_class(value, |ty| ty.is_float()));
        if op == Operator::Div && no_float {
            return Err(LowerError::new(
                "Python divides integers as floats, and the lowering needs a float operand for `/`.",
            ));
        }
        self.operator(op.as_str(), left, right)
    }

    /// Write the statement for `left name right`. An integer constant next to a float becomes a float, as in Python.
    pub(super) fn operator(
        &mut self,
        name: &str,
        left: PyValue,
        right: PyValue,
    ) -> Result<PyValue, LowerError> {
        let left = self.widen(left, &right);
        let right = self.widen(right, &left);
        let result = self.syntax(name, [left, right])?;
        result.ok_or_else(|| missing(name))
    }

    fn widen(&self, value: PyValue, other: &PyValue) -> PyValue {
        match value {
            PyValue::Literal(Literal::Int(integer)) if self.is_class(other, |ty| ty.is_float()) => {
                PyValue::Literal(Literal::Float(integer as f64))
            }
            value => value,
        }
    }

    /// Tell whether `value` is a run-time value whose type passes `test`.
    fn is_class(&self, value: &PyValue, test: impl Fn(&L::Type) -> bool) -> bool {
        match value {
            PyValue::Ssa(value) => self.ty(*value).is_some_and(|ty| test(&ty)),
            _ => false,
        }
    }

    /// Lower `value[index]`. A sequence needs a constant index, and a negative index counts from the end.
    pub(super) fn subscript(&mut self, subscript: &ExprSubscript) -> Result<PyValue, LowerError> {
        let value = self.expr(&subscript.value)?;
        let index = self.expr(&subscript.slice)?;
        match (value, index) {
            (PyValue::Sequence(elements), PyValue::Literal(Literal::Int(index))) => {
                let element = position(index, elements.len()).map(|index| elements[index].clone());
                element.ok_or_else(|| {
                    LowerError::new(format!(
                        "The index {index} is outside the sequence of {} elements.",
                        elements.len()
                    ))
                })
            }
            (PyValue::Sequence(_), _) => {
                let error = LowerError::new(
                    "The index of a sequence must be a constant integer. Only an array can have an index that the program computes.",
                );
                Err(error.at(subscript.slice.range()))
            }
            (value @ PyValue::Ssa(_), index) => {
                let result = self.syntax("[]", [value, nonnegative(index)?])?;
                result.ok_or_else(|| missing("[]"))
            }
            (PyValue::Object(array), index) if L::syntax().contains(&"[] borrow") => {
                let index = Box::new(nonnegative(index)?);
                Ok(PyValue::Element { array, index })
            }
            (value, _) => Err(LowerError::new(format!(
                "An index needs a sequence or an array, and this value is {}.",
                value.kind()
            ))),
        }
    }
}

impl<L: PyLanguage> Arithmetic for Lowering<'_, '_, L> {
    fn multiply(&mut self, left: PyValue, right: PyValue) -> Result<PyValue, LowerError> {
        self.binary(Operator::Mult, left, right)
    }

    fn divide(&mut self, left: PyValue, right: PyValue) -> Result<PyValue, LowerError> {
        self.binary(Operator::Div, left, right)
    }
}

/// Return the position that `index` names in a sequence of `length` elements.
pub(super) fn position(index: i64, length: usize) -> Option<usize> {
    let position = match index < 0 {
        true => index + length as i64,
        false => index,
    };
    usize::try_from(position)
        .ok()
        .filter(|position| *position < length)
}

/// Return `index`, or an error for a negative constant, because the statement counts from the start only.
fn nonnegative(index: PyValue) -> Result<PyValue, LowerError> {
    match index {
        PyValue::Literal(Literal::Int(value)) if value < 0 => Err(LowerError::new(
            "A negative index works only on a sequence.",
        )),
        index => Ok(index),
    }
}

fn missing(name: &str) -> LowerError {
    LowerError::new(format!(
        "The language has no statement for `{name}` on run-time values."
    ))
}
