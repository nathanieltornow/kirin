//! Lower Python functions to Kirin IR.
//!
//! A dialect states the Python form of its statements with `#[derive(PyLower)]`. A language implements [`PyLanguage`] for the few calls that build more than one statement. [`lower`] parses the source of one Python function and builds the IR in a stage of that language.
//!
//! Python code changes some values in place, such as a qubit in `h(q[0])`, but every SSA value has one definition. For a type that `VerifyType::is_linear` accepts, the lowering keeps an object with an identity. Each name for that value points at the object, and the object holds the current SSA value. So `a = q[0]` gives a second name for the same qubit.
//!
//! The feature `python` adds [`python`], which reads a function object from a running interpreter.

mod error;
mod language;
mod literal;
mod lower;
mod operation;
#[cfg(feature = "python")]
pub mod python;
mod resolver;

pub use error::LowerError;
pub use kirin_derive_python::PyLower;
pub use language::{PyAnnotation, PyLanguage};
pub use literal::{FromLiteral, Literal};
pub use lower::{Functions, Lowering, PyValue, called_names, library_operations, lower};
pub use operation::{Arithmetic, CallContext, Operation, PyLower};
pub use resolver::{Resolved, Resolver};
