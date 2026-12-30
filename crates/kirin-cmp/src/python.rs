//! Lower the comparisons of a Python function to this dialect.

use kirin_python::{CallContext, LowerError, PyLower};
use kirin_verify::VerifyType;

use crate::Cmp;

impl<T: VerifyType> PyLower for Cmp<T> {
    type IrType = T;

    fn syntax() -> Vec<&'static str> {
        vec!["==", "!=", "<", "<=", ">", ">="]
    }

    /// Build a comparison. If the language has no type for truth values, the result has the type of the operands.
    fn lower_call<C>(name: &str, call: &mut C) -> Result<Option<Self>, LowerError>
    where
        C: CallContext<Type = T>,
    {
        if !Self::syntax().contains(&name) {
            return Ok(None);
        }
        let ([lhs, rhs], result) = call.operator(["lhs", "rhs"], T::bool_type())?;
        Ok(Some(match name {
            "==" => Cmp::Eq { lhs, rhs, result },
            "!=" => Cmp::Ne { lhs, rhs, result },
            "<" => Cmp::Lt { lhs, rhs, result },
            "<=" => Cmp::Le { lhs, rhs, result },
            ">" => Cmp::Gt { lhs, rhs, result },
            _ => Cmp::Ge { lhs, rhs, result },
        }))
    }
}
