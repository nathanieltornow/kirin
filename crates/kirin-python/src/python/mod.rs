//! Read Python function objects and give Python the operations of a language.

mod function;
mod operation;
mod scope;

pub use function::{LoweringError, lower_function};
pub use operation::{PyOperation, operations};
