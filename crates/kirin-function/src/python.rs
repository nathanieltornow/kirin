//! Lower the `def` of a Python function and the calls of other functions to this dialect.

use kirin::prelude::*;
use kirin_python::{CallContext, LowerError, PyLower};

use crate::{Call, CallNamed, Function};

impl<T: CompileTimeValue> PyLower for Function<T> {
    type IrType = T;

    fn syntax() -> Vec<&'static str> {
        vec!["def"]
    }

    fn lower_call<C>(name: &str, call: &mut C) -> Result<Option<Self>, LowerError>
    where
        C: CallContext<Type = T>,
    {
        if name != "def" {
            return Ok(None);
        }
        let (body, sig) = call.function()?;
        let marker = std::marker::PhantomData;
        Ok(Some(Function { body, sig, marker }))
    }
}

/// Build a call that names its target by a symbol of the stage.
impl<T: CompileTimeValue> PyLower for Call<T> {
    type IrType = T;

    fn syntax() -> Vec<&'static str> {
        vec!["call"]
    }

    fn lower_call<C>(name: &str, call: &mut C) -> Result<Option<Self>, LowerError>
    where
        C: CallContext<Type = T>,
    {
        if name != "call" {
            return Ok(None);
        }
        let target = call.target()?;
        call.bind(&["args"])?;
        let (args, results) = (call.operands(0, None)?, call.results()?);
        Ok(Some(Call::Named(CallNamed::new(target, args, results))))
    }
}
