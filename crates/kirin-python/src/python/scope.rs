//! Find the meaning of the names that a Python function reads.

use pyo3::prelude::*;
use pyo3::types::{PyBool, PyFloat, PyInt, PyString};

use super::PyOperation;
use crate::{Literal, Resolved, Resolver};

/// Return the Python function of the kernel `object`, or `None` for another object.
pub(super) fn kernel<'py>(object: &Bound<'py, PyAny>) -> Option<Bound<'py, PyAny>> {
    object.getattr("__kirin_function__").ok()
}

/// Hold the variables that a function reads from outside its body.
pub(super) struct Scope<'py> {
    pub(super) nonlocals: Bound<'py, PyAny>,
    pub(super) globals: Bound<'py, PyAny>,
}

impl<'py> Scope<'py> {
    pub(super) fn find(&self, path: &[&str]) -> Option<Bound<'py, PyAny>> {
        let (head, attributes) = path.split_first()?;
        let mut object = self
            .nonlocals
            .get_item(head)
            .or_else(|_| self.globals.get_item(head))
            .ok()?;
        for attribute in attributes {
            object = object.getattr(*attribute).ok()?;
        }
        Some(object)
    }
}

impl Resolver for Scope<'_> {
    fn resolve(&self, path: &[&str]) -> Option<Resolved> {
        let object = self.find(path)?;
        if let Ok(operation) = object.cast::<PyOperation>() {
            return Some(Resolved::Operation(operation.get().0.name.clone()));
        }
        if let Some(function) = kernel(&object) {
            let name = function.getattr("__name__").ok()?;
            return name.extract().ok().map(Resolved::Function);
        }
        literal(&object).map(Resolved::Literal)
    }
}

/// Return the constant that `object` holds, if the lowering supports its type.
fn literal(object: &Bound<'_, PyAny>) -> Option<Literal> {
    if object.is_none() {
        Some(Literal::None)
    } else if let Ok(value) = object.cast::<PyBool>() {
        Some(Literal::Bool(value.is_true()))
    } else if object.is_instance_of::<PyInt>() {
        object.extract().ok().map(Literal::Int)
    } else if object.is_instance_of::<PyFloat>() {
        object.extract().ok().map(Literal::Float)
    } else if object.is_instance_of::<PyString>() {
        object.extract().ok().map(Literal::Str)
    } else {
        None
    }
}
