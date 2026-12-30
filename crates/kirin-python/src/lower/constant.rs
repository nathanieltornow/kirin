use std::cmp::Ordering;

use ruff_python_ast::{CmpOp, Number, Operator, UnaryOp};

use crate::{FromLiteral, Literal, LowerError};

impl Literal {
    /// Read a number literal of the Python source.
    pub(super) fn from_number(number: &Number) -> Result<Self, LowerError> {
        match number {
            Number::Int(value) => value
                .as_i64()
                .map(Literal::Int)
                .ok_or_else(|| LowerError::new("The integer does not fit in 64 bits.")),
            Number::Float(value) => Ok(Literal::Float(*value)),
            Number::Complex { .. } => Err(LowerError::new("Complex numbers are not supported.")),
        }
    }

    /// Compute `op self`.
    pub(super) fn unary(&self, op: UnaryOp) -> Result<Self, LowerError> {
        match (op, self) {
            (UnaryOp::USub, Literal::Int(value)) => value
                .checked_neg()
                .map(Literal::Int)
                .ok_or_else(|| LowerError::new("The integer does not fit in 64 bits.")),
            (UnaryOp::USub, Literal::Float(value)) => Ok(Literal::Float(-value)),
            (UnaryOp::UAdd, Literal::Int(_) | Literal::Float(_)) => Ok(self.clone()),
            _ => Err(LowerError::new(format!(
                "The operator `{}` does not support the constant `{self}`.",
                op.as_str()
            ))),
        }
    }

    /// Return the truth value that Python gives the constant.
    pub(super) fn truth(&self) -> bool {
        match self {
            Literal::None => false,
            Literal::Bool(value) => *value,
            Literal::Int(value) => *value != 0,
            Literal::Float(value) => *value != 0.0,
            Literal::Str(value) => !value.is_empty(),
        }
    }

    /// Compute the comparison `self op other`. Python compares a bool as the integer 0 or 1.
    pub(super) fn compare(&self, op: CmpOp, other: &Self) -> Result<bool, LowerError> {
        let widen = |literal: &Self| match literal {
            Literal::Bool(value) => Literal::Int(i64::from(*value)),
            other => other.clone(),
        };
        let ordering = match (widen(self), widen(other)) {
            (Literal::Int(left), Literal::Int(right)) => Some(left.cmp(&right)),
            (Literal::Str(left), Literal::Str(right)) => Some(left.cmp(&right)),
            (Literal::Int(left), Literal::Float(right)) => order(left, right),
            (Literal::Float(left), Literal::Int(right)) => {
                order(right, left).map(Ordering::reverse)
            }
            (left, right) => match (f64::from_literal(&left), f64::from_literal(&right)) {
                (Some(left), Some(right)) => left.partial_cmp(&right),
                _ if matches!(op, CmpOp::Eq | CmpOp::NotEq) => {
                    return Ok((left == right) == (op == CmpOp::Eq));
                }
                _ => {
                    return Err(LowerError::new(format!(
                        "Python cannot order the constants `{self}` and `{other}`."
                    )));
                }
            },
        };
        match op {
            CmpOp::Eq => Ok(ordering.is_some_and(|ordering| ordering.is_eq())),
            CmpOp::NotEq => Ok(ordering.is_none_or(|ordering| ordering.is_ne())),
            CmpOp::Lt => Ok(ordering.is_some_and(|ordering| ordering.is_lt())),
            CmpOp::LtE => Ok(ordering.is_some_and(|ordering| ordering.is_le())),
            CmpOp::Gt => Ok(ordering.is_some_and(|ordering| ordering.is_gt())),
            CmpOp::GtE => Ok(ordering.is_some_and(|ordering| ordering.is_ge())),
            _ => Err(LowerError::new(format!(
                "The lowering does not support the operator `{}`.",
                op.as_str()
            ))),
        }
    }

    /// Compute `self op other` with the number rules of Python.
    pub(super) fn binary(&self, op: Operator, other: &Self) -> Result<Self, LowerError> {
        let unsupported = || {
            LowerError::new(format!(
                "The operator `{}` does not support the constants `{self}` and `{other}`.",
                op.as_str()
            ))
        };
        if let (Literal::Int(left), Literal::Int(right)) = (self, other) {
            let value = match op {
                Operator::Add => left.checked_add(*right),
                Operator::Sub => left.checked_sub(*right),
                Operator::Mult => left.checked_mul(*right),
                Operator::Div => return divide(*left as f64, *right as f64),
                _ => return Err(unsupported()),
            };
            return value
                .map(Literal::Int)
                .ok_or_else(|| LowerError::new("The integer does not fit in 64 bits."));
        }
        let number = |literal| f64::from_literal(literal).ok_or_else(unsupported);
        let (left, right) = (number(self)?, number(other)?);
        match op {
            Operator::Add => Ok(Literal::Float(left + right)),
            Operator::Sub => Ok(Literal::Float(left - right)),
            Operator::Mult => Ok(Literal::Float(left * right)),
            Operator::Div => divide(left, right),
            _ => Err(unsupported()),
        }
    }
}

fn divide(left: f64, right: f64) -> Result<Literal, LowerError> {
    match right == 0.0 {
        true => Err(LowerError::new("The expression divides by zero.")),
        false => Ok(Literal::Float(left / right)),
    }
}

/// Compare an integer with a float without rounding, as Python does.
fn order(left: i64, right: f64) -> Option<Ordering> {
    // Every i64 is below 2^63, and -2^63 is the smallest one. Both are exact floats.
    const LIMIT: f64 = 9_223_372_036_854_775_808.0;
    if right.is_nan() {
        None
    } else if right >= LIMIT {
        Some(Ordering::Less)
    } else if right < -LIMIT {
        Some(Ordering::Greater)
    } else {
        let whole = left.cmp(&(right.trunc() as i64));
        Some(whole.then_with(|| 0.0_f64.total_cmp(&(right.fract() + 0.0))))
    }
}
