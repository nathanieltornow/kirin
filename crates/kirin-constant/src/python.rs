//! Lower the constants of a Python function to this dialect.

use kirin::prelude::*;
use kirin_python::{CallContext, FromLiteral, LowerError, PyLower};

use crate::Constant;

impl<T, Ty> PyLower for Constant<T, Ty>
where
    T: CompileTimeValue + Typeof<Ty> + PrettyPrint + FromLiteral,
    Ty: CompileTimeValue,
{
    type IrType = Ty;

    fn syntax() -> Vec<&'static str> {
        vec!["constant"]
    }

    fn lower_call<C>(name: &str, call: &mut C) -> Result<Option<Self>, LowerError>
    where
        C: CallContext<Type = Ty>,
    {
        if name != "constant" {
            return Ok(None);
        }
        call.bind(&["value"])?;
        let Some(value) = call.constant::<T>(0) else {
            return Ok(None);
        };
        let result = call.result(value.type_of());
        call.output(result);
        let marker = std::marker::PhantomData;
        Ok(Some(Constant {
            value,
            result,
            marker,
        }))
    }
}
