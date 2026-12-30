use std::collections::HashMap;

use kirin_ir::{CompileStage, HasStageInfo, Program, StageMeta};
use pyo3::create_exception;
use pyo3::exceptions::{PyException, PyValueError};
use pyo3::prelude::*;

use super::scope::{Scope, kernel};
use crate::{Functions, LowerError, PyLanguage, called_names, lower};

create_exception!(
    kirin_python,
    LoweringError,
    PyException,
    "The lowering does not support a construct of the Python function."
);

/// Lower the Python function object `function` and each kernel that it calls into the stage `stage` of `program`, and return its name.
///
/// A kernel is a Python object whose attribute `__kirin_function__` holds the function. The message of a `LoweringError` starts with the file and the line of the construct.
pub fn lower_function<L, S>(
    program: &mut Program<S>,
    stage: &str,
    function: &Bound<'_, PyAny>,
) -> PyResult<String>
where
    L: PyLanguage,
    S: StageMeta + HasStageInfo<L>,
{
    let id = program
        .stage_by_name(stage)
        .ok_or_else(|| PyValueError::new_err(format!("The program has no stage `{stage}`.")))?;
    let mut module = Module::<L, S> {
        program,
        stage: id,
        functions: Functions::default(),
        lowered: HashMap::new(),
    };
    module.lower(function)
}

/// Hold the program and the functions that the lowering has seen.
struct Module<'p, L: PyLanguage, S: StageMeta> {
    program: &'p mut Program<S>,
    stage: CompileStage,
    functions: Functions<L::Type>,
    /// Map the address of each function object to whether its lowering is complete. The scopes keep the function objects alive.
    lowered: HashMap<usize, bool>,
}

impl<L: PyLanguage, S: StageMeta + HasStageInfo<L>> Module<'_, L, S> {
    fn lower(&mut self, function: &Bound<'_, PyAny>) -> PyResult<String> {
        let py = function.py();
        let name: String = function.getattr("__name__")?.extract()?;
        match self.lowered.insert(function.as_ptr() as usize, false) {
            None => {}
            Some(true) => {
                self.lowered.insert(function.as_ptr() as usize, true);
                return Ok(name);
            }
            Some(false) => {
                let message = format!("The function `{name}` calls itself.");
                return Err(LoweringError::new_err(message));
            }
        }
        let inspect = py.import("inspect")?;
        let source = inspect.call_method1("getsource", (function,))?;
        let source: String = py
            .import("textwrap")?
            .call_method1("dedent", (source,))?
            .extract()?;
        let scope = Scope {
            nonlocals: inspect
                .call_method1("getclosurevars", (function,))?
                .getattr("nonlocals")?,
            globals: function.getattr("__globals__")?,
        };
        for path in called_names(&source) {
            let path: Vec<&str> = path.iter().map(String::as_str).collect();
            if let Some(callee) = scope.find(&path).as_ref().and_then(kernel) {
                self.lower(&callee)?;
            }
        }
        let lowered = lower::<L, S>(
            self.program,
            self.stage,
            &source,
            &scope,
            &mut self.functions,
        );
        let name =
            lowered.map_err(
                |error| match location(&inspect, function, &source, &error) {
                    Ok(location) => LoweringError::new_err(format!("{location}: {error}")),
                    Err(error) => error,
                },
            )?;
        self.lowered.insert(function.as_ptr() as usize, true);
        Ok(name)
    }
}

/// Return the file and the line of `error`, such as `kernels.py:12`.
fn location(
    inspect: &Bound<'_, PyModule>,
    function: &Bound<'_, PyAny>,
    source: &str,
    error: &LowerError,
) -> PyResult<String> {
    let file: Option<String> = inspect
        .call_method1("getsourcefile", (function,))?
        .extract()?;
    // `getsource` starts at the first decorator, and so does `co_firstlineno`.
    let first: usize = function
        .getattr("__code__")?
        .getattr("co_firstlineno")?
        .extract()?;
    let file = file.unwrap_or_else(|| "<unknown>".to_string());
    Ok(format!("{file}:{}", first + error.line(source) - 1))
}
