use kirin_ir::{Dialect, HasSignature, SSAValue};
use kirin_verify::VerifyType;

use crate::{LowerError, Lowering, PyLower};

/// Find the types that Python annotations name.
pub trait PyAnnotation: VerifyType {
    /// Return the type that a Python annotation names, such as `Qubit`. The names `bool`, `int` and `float` stand for the types of the Python values.
    fn named(name: &str) -> Option<Self>;

    /// Return the type that a Python annotation with a length names, such as `Register[5]`.
    fn sized(_name: &str, _length: usize) -> Option<Self> {
        None
    }
}

/// Mark a language that Python functions can lower to.
///
/// The derived [`PyLower`] impl gives the lowering every statement, and [`VerifyType`] tells it which types are linear and which are conditions. [`PyAnnotation`] gives the types of the parameters. So most languages need only `impl PyLanguage for Language {}`. An operation that builds several statements is a Python function in [`PyLower::library`].
pub trait PyLanguage:
    PyLower + Dialect<Type = <Self as PyLower>::IrType, Type: PyAnnotation> + HasSignature<Self>
{
    /// Write the values that a function returns if its Python body returns `None`.
    fn return_none(_cx: &mut Lowering<'_, '_, Self>) -> Result<Vec<SSAValue>, LowerError> {
        Ok(Vec::new())
    }
}
