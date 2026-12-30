//! Lower `not`, `and`, `or` and comparisons.

use kirin_ir::SSAValue;
use kirin_verify::VerifyType;
use ruff_python_ast::{BoolOp, CmpOp, ExprBoolOp, ExprCompare};

use super::{Lowering, PyValue};
use crate::{Literal, LowerError, PyLanguage};

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Compute `not value` for a constant or a run-time condition.
    pub(super) fn negated(&mut self, value: PyValue) -> Result<PyValue, LowerError> {
        match value {
            PyValue::Literal(literal) => Ok(PyValue::Literal(Literal::Bool(!literal.truth()))),
            PyValue::Ssa(value) if self.is_condition(value) => {
                let negated = self.syntax("not", [PyValue::Ssa(value)])?;
                negated.ok_or_else(|| {
                    LowerError::new("The language cannot negate a run-time condition.")
                })
            }
            other => Err(LowerError::new(format!(
                "`not` needs a condition, and this value is {}.",
                other.kind()
            ))),
        }
    }

    pub(super) fn is_condition(&self, value: SSAValue) -> bool {
        self.ty(value).is_some_and(|ty| ty.is_bool())
    }

    /// Compute `and` or `or` of constants. As in Python, the result is the operand that decides the operation.
    pub(super) fn bool_op(&mut self, operation: &ExprBoolOp) -> Result<Literal, LowerError> {
        let mut result = Literal::None;
        for operand in &operation.values {
            result = self.literal(operand)?;
            if result.truth() == (operation.op == BoolOp::Or) {
                break;
            }
        }
        Ok(result)
    }

    /// Lower a comparison. A chain such as `0 < n < 4` must hold only constants.
    pub(super) fn compare(&mut self, compare: &ExprCompare) -> Result<PyValue, LowerError> {
        if let ([op], [left, right]) = (&*compare.ops, &*compare.operands) {
            let (left, right) = (self.expr(left)?, self.expr(right)?);
            return self.compare_values(*op, left, right);
        }
        let mut operands = compare.operands.iter();
        let mut left = match operands.next() {
            Some(first) => self.literal(first)?,
            None => return Err(LowerError::new("The comparison has no operand.")),
        };
        for (op, right) in compare.ops.iter().zip(operands) {
            let right = self.literal(right)?;
            if !left.compare(*op, &right)? {
                return Ok(PyValue::Literal(Literal::Bool(false)));
            }
            left = right;
        }
        Ok(PyValue::Literal(Literal::Bool(true)))
    }

    /// Compute `left op right`. A run-time condition can equal a constant such as `0` or `True` without a statement.
    fn compare_values(
        &mut self,
        op: CmpOp,
        left: PyValue,
        right: PyValue,
    ) -> Result<PyValue, LowerError> {
        let equality = matches!(op, CmpOp::Eq | CmpOp::NotEq);
        match (left, right) {
            (PyValue::Literal(left), PyValue::Literal(right)) => {
                let result = left.compare(op, &right)?;
                Ok(PyValue::Literal(Literal::Bool(result)))
            }
            (PyValue::Ssa(value), PyValue::Literal(literal))
            | (PyValue::Literal(literal), PyValue::Ssa(value))
                if equality && self.is_condition(value) =>
            {
                let wanted = match literal {
                    Literal::Bool(wanted) => wanted,
                    Literal::Int(0) => false,
                    Literal::Int(1) => true,
                    _ => {
                        return Err(LowerError::new(
                            "Compare a run-time condition with `True`, `False`, 0 or 1.",
                        ));
                    }
                };
                match wanted == (op == CmpOp::Eq) {
                    true => Ok(PyValue::Ssa(value)),
                    false => self.negated(PyValue::Ssa(value)),
                }
            }
            (left, right) => self.operator(op.as_str(), left, right),
        }
    }
}
