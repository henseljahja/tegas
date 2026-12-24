//! The Python module `tegas._native`: one function, JSON in and out.

#![forbid(unsafe_code)]

use pyo3::prelude::*;

/// Answers one request of `tegas-api`. Other Python threads go on meanwhile.
#[pyfunction]
fn call(py: Python<'_>, request: &str) -> String {
    py.detach(|| tegas_api::call(request))
}

#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(call, module)?)
}
