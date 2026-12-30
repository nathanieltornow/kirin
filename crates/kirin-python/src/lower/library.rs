//! Expand the functions of a language that are written in Python, such as `qalloc` made of `alloc`.

use std::collections::HashMap;

use ruff_python_ast::{Stmt, StmtFunctionDef};
use ruff_python_parser::parse_module;

use super::locals::locals;
use super::stmt::Flow;
use super::{Arguments, Lowering, PyValue};
use crate::{Literal, LowerError, Operation, PyLanguage, PyLower, Resolved, Resolver};

/// Hold the Python functions of a language by their names, and the operations that they can call.
pub(super) struct Library {
    functions: HashMap<String, StmtFunctionDef>,
    operations: HashMap<String, Resolved>,
}

impl Library {
    pub(super) fn of<L: PyLower>() -> Self {
        let functions = L::library().into_iter().flat_map(functions);
        let operations = L::operations().into_iter().map(|operation| operation.name);
        Self {
            functions: functions
                .map(|function| (function.name.to_string(), function))
                .collect(),
            operations: operations
                .map(|name| (name.clone(), Resolved::Operation(name)))
                .collect(),
        }
    }
}

/// Describe each Python function in `source`. The derived [`PyLower::operations`] calls this function.
///
/// # Panics
///
/// This function panics if `source` holds anything but functions with plain parameters, because `source` is part of the dialect.
pub fn library_operations(source: &str) -> Vec<Operation> {
    let describe = |function: StmtFunctionDef| {
        let params = parameters(&function);
        let doc = match function.body.first() {
            Some(Stmt::Expr(expr)) => expr.value.as_string_literal_expr(),
            _ => None,
        };
        let doc = doc.map(|text| text.value.to_str().trim().to_string());
        Operation::new(&function.name, &params, &doc.unwrap_or_default())
    };
    functions(source).into_iter().map(describe).collect()
}

fn functions(source: &str) -> Vec<StmtFunctionDef> {
    let module = match parse_module(source) {
        Ok(module) => module.into_syntax(),
        Err(error) => panic!("the Python library of the dialect does not parse: {error}"),
    };
    let functions = module.body.into_iter().map(|statement| match statement {
        Stmt::FunctionDef(function) => function,
        _ => panic!("the Python library of a dialect can hold only functions"),
    });
    functions.collect()
}

fn parameters(function: &StmtFunctionDef) -> Vec<&str> {
    let parameters = &function.parameters;
    let is_plain = parameters.vararg.is_none()
        && parameters.kwarg.is_none()
        && parameters
            .iter_non_variadic_params()
            .all(|parameter| parameter.default.is_none());
    assert!(
        is_plain,
        "the function `{}` of a Python library has a parameter with a default or a star",
        function.name
    );
    let parameters = parameters.iter_non_variadic_params();
    parameters
        .map(|parameter| parameter.name().as_str())
        .collect()
}

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Copy the body of the library function `name` to the place of the call, or return `None` if the library has no such function.
    pub(super) fn expand(
        &mut self,
        name: &str,
        arguments: &Arguments,
    ) -> Result<Option<PyValue>, LowerError> {
        let library = self.library;
        let Some(function) = library.functions.get(name) else {
            return Ok(None);
        };
        if self.expansions.iter().any(|open| open == name) {
            return Err(LowerError::new(format!(
                "The operation `{name}` calls itself."
            )));
        }
        let params = parameters(function);
        let values = arguments.bind(&params)?;
        let names = params
            .iter()
            .map(ToString::to_string)
            .zip(values.into_iter().map(Ok));
        let names = std::mem::replace(&mut self.names, names.collect());
        let locals = std::mem::replace(&mut self.locals, locals(&function.body));
        let resolver = std::mem::replace(&mut self.resolver, &library.operations as &dyn Resolver);
        let depth = std::mem::replace(&mut self.depth, 0);
        self.expansions.push(name.to_string());
        let flow = self.body(&function.body);
        self.expansions.pop();
        (self.names, self.locals) = (names, locals);
        (self.resolver, self.depth) = (resolver, depth);
        match flow {
            Ok(Flow::Return(value, _)) => Ok(Some(value)),
            Ok(Flow::Next) => Ok(Some(PyValue::Literal(Literal::None))),
            // The range of the error points into the library, so the error gets the range of the call.
            Err(error) => Err(LowerError::new(format!("In `{name}`: {error}"))),
        }
    }
}
