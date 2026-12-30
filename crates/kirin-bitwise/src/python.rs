//! Lower the bitwise operators and `not` of a Python function to this dialect.

use kirin::prelude::*;
use kirin_python::{CallContext, LowerError, PyLower};

use crate::Bitwise;

impl<T: CompileTimeValue> PyLower for Bitwise<T> {
    type IrType = T;

    fn syntax() -> Vec<&'static str> {
        vec!["&", "|", "^", "<<", ">>", "unary ~", "not"]
    }

    fn lower_call<C>(name: &str, call: &mut C) -> Result<Option<Self>, LowerError>
    where
        C: CallContext<Type = T>,
    {
        if matches!(name, "unary ~" | "not") {
            let ([operand], result) = call.operator(["operand"], None)?;
            return Ok(Some(Bitwise::Not { operand, result }));
        }
        if !Self::syntax().contains(&name) {
            return Ok(None);
        }
        let ([lhs, rhs], result) = call.operator(["lhs", "rhs"], None)?;
        Ok(Some(match name {
            "&" => Bitwise::And { lhs, rhs, result },
            "|" => Bitwise::Or { lhs, rhs, result },
            "^" => Bitwise::Xor { lhs, rhs, result },
            "<<" => Bitwise::Shl { lhs, rhs, result },
            _ => Bitwise::Shr { lhs, rhs, result },
        }))
    }
}
