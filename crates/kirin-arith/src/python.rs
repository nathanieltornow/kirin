//! Lower the arithmetic of a Python function to this dialect.
//!
//! Python rounds the results of `//` and `%` down, and `div` and `rem` round toward zero. So these two operators have no statement here. The lowering accepts `/` only for floats.

use kirin::prelude::*;
use kirin_python::{CallContext, LowerError, PyLower};

use crate::Arith;

impl<T: CompileTimeValue> PyLower for Arith<T> {
    type IrType = T;

    fn syntax() -> Vec<&'static str> {
        vec!["+", "-", "*", "/", "unary -"]
    }

    fn lower_call<C>(name: &str, call: &mut C) -> Result<Option<Self>, LowerError>
    where
        C: CallContext<Type = T>,
    {
        if name == "unary -" {
            let ([operand], result) = call.operator(["operand"], None)?;
            return Ok(Some(Arith::Neg { operand, result }));
        }
        if !Self::syntax().contains(&name) {
            return Ok(None);
        }
        let ([lhs, rhs], result) = call.operator(["lhs", "rhs"], None)?;
        Ok(Some(match name {
            "+" => Arith::Add { lhs, rhs, result },
            "-" => Arith::Sub { lhs, rhs, result },
            "*" => Arith::Mul { lhs, rhs, result },
            _ => Arith::Div { lhs, rhs, result },
        }))
    }
}
