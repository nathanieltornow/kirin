//! Read a call of Python's `range`.

use ruff_python_ast::Expr;
use ruff_text_size::Ranged;

use super::{Lowering, PyValue};
use crate::{Literal, LowerError, PyLanguage};

/// Limit the number of times that the lowering copies the body of a loop or the element of a list.
pub(super) const MAX_COPIES: i128 = 100_000;

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Return the start, the end and the step if `iter` calls Python's own `range`.
    pub(super) fn range(&mut self, iter: &Expr) -> Result<Option<[PyValue; 3]>, LowerError> {
        let Expr::Call(call) = iter else {
            return Ok(None);
        };
        let Expr::Name(name) = &*call.func else {
            return Ok(None);
        };
        let shadowed = self.names.contains_key("range") || self.resolve(&call.func).is_ok();
        if name.id.as_str() != "range" || shadowed {
            return Ok(None);
        }
        let integer = |value| PyValue::Literal(Literal::Int(value));
        let mut bounds = Vec::new();
        for argument in &call.arguments.args {
            let bound = self.expr(argument)?;
            if !matches!(bound, PyValue::Literal(Literal::Int(_)) | PyValue::Ssa(_)) {
                let error = LowerError::new("A bound of `range` must be an integer.");
                return Err(error.at(argument.range()));
            }
            bounds.push(bound);
        }
        if !call.arguments.keywords.is_empty() {
            return Err(LowerError::new("`range` takes no keyword arguments."));
        }
        match <[PyValue; 3]>::try_from(bounds) {
            Ok(bounds) => Ok(Some(bounds)),
            Err(bounds) => match &bounds[..] {
                [end] => Ok(Some([integer(0), end.clone(), integer(1)])),
                [start, end] => Ok(Some([start.clone(), end.clone(), integer(1)])),
                _ => Err(LowerError::new("`range` takes 1 to 3 arguments.")),
            },
        }
    }
}

/// Return the number of integers in `range(start, end, step)`.
pub(super) fn count(start: i64, end: i64, step: i64) -> i128 {
    let (start, end, step) = (start as i128, end as i128, step as i128);
    let distance = if step > 0 { end - start } else { start - end };
    (distance + step.abs() - 1).div_euclid(step.abs()).max(0)
}
