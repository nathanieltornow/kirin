//! Check the value of a `return` against the return annotation of the function.

use kirin_verify::VerifyType;
use ruff_python_ast::Expr;

use super::parameter::{Param, last_name, tuple_elements};
use super::{Lowering, PyValue};
use crate::{Literal, LowerError, PyLanguage};

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Return `value` with the type that `annotation` names. A constant becomes a run-time value of that type.
    ///
    /// For `list[int]`, the check covers a list whose elements the lowering knows. An array of the language passes, because its type names no Python type.
    pub(super) fn annotated(
        &mut self,
        value: PyValue,
        annotation: &Expr,
    ) -> Result<PyValue, LowerError> {
        let is_none = value == PyValue::Literal(Literal::None);
        match (annotation, is_none) {
            (Expr::NoneLiteral(_), true) => return Ok(value),
            (Expr::NoneLiteral(_), false) => {
                let message = "The function returns a value, and its annotation is `None`.";
                return Err(LowerError::new(message));
            }
            (_, true) => {
                let message = "The function returns nothing, and its annotation names a type.";
                return Err(LowerError::new(message));
            }
            _ => {}
        }
        if let Some(element) = list_element(annotation) {
            return match value {
                PyValue::Sequence(values) => {
                    let values = values.into_iter();
                    let values = values.map(|value| self.annotated(value, element));
                    values.collect::<Result<_, _>>().map(PyValue::Sequence)
                }
                PyValue::Ssa(array) if !self.is_scalar(array) => Ok(value),
                value => Err(LowerError::new(format!(
                    "The annotation needs a sequence, and this value is {}.",
                    value.kind()
                ))),
            };
        }
        if let Some(annotations) = tuple_elements(annotation) {
            return match value {
                PyValue::Sequence(values) if values.len() == annotations.len() => {
                    let values = values.into_iter().zip(annotations);
                    let values = values.map(|(value, element)| self.annotated(value, element));
                    values.collect::<Result<_, _>>().map(PyValue::Sequence)
                }
                _ => Err(LowerError::new(format!(
                    "The annotation needs a sequence of {} elements.",
                    annotations.len()
                ))),
            };
        }
        let Param::One(ty) = Param::from_annotation(annotation, self.resolver)? else {
            unreachable!("the code above handles each tuple");
        };
        match value {
            PyValue::Object(_) => {
                let current = self.peek(&value)?;
                self.check_ty(current, &ty)?;
                Ok(value)
            }
            value => self.take_as(&value, &ty).map(PyValue::Ssa),
        }
    }

    /// Tell whether `value` is one number or one truth value.
    fn is_scalar(&self, value: kirin_ir::SSAValue) -> bool {
        let ty = self.ty(value);
        ty.is_some_and(|ty| ty.is_number() || ty.is_bool())
    }
}

/// Return `T` for the annotations `list[T]` and `tuple[T, ...]`.
fn list_element(annotation: &Expr) -> Option<&Expr> {
    if let Some([element, Expr::EllipsisLiteral(_)]) = tuple_elements(annotation) {
        return Some(element);
    }
    match annotation {
        Expr::Subscript(subscript) if last_name(&subscript.value) == Some("list") => {
            Some(&subscript.slice)
        }
        _ => None,
    }
}
