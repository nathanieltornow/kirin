use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyTuple};

use crate::{Operation, PyLanguage};

/// Stand for one operation in Python code. Only a function that Kirin lowers can call it.
#[pyclass(name = "Operation", frozen)]
pub struct PyOperation(pub(super) Operation);

#[pymethods]
impl PyOperation {
    #[getter]
    fn name(&self) -> &str {
        &self.0.name
    }

    #[getter]
    fn params(&self) -> Vec<String> {
        self.0.params.clone()
    }

    #[getter]
    fn doc(&self) -> &str {
        &self.0.doc
    }

    fn __repr__(&self) -> String {
        format!("{}({})", self.0.name, self.0.params.join(", "))
    }

    #[pyo3(signature = (*_args, **_kwargs))]
    fn __call__(
        &self,
        _args: &Bound<'_, PyTuple>,
        _kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        Err(PyRuntimeError::new_err(format!(
            "`{}` can only run inside a function that Kirin lowers.",
            self.0.name
        )))
    }
}

/// Return every operation of the language `L` by its name.
pub fn operations<L: PyLanguage>(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
    let operations = PyDict::new(py);
    for operation in L::operations() {
        let name = operation.name.clone();
        if operations.contains(&name)? {
            let message = format!("The language has two operations with the name `{name}`.");
            return Err(PyValueError::new_err(message));
        }
        operations.set_item(name, Py::new(py, PyOperation(operation))?)?;
    }
    Ok(operations)
}
