use ruff_python_ast::ExprListComp;
use ruff_text_size::Ranged;

use super::range::{MAX_COPIES, count};
use super::{Lowering, PyValue};
use crate::{Literal, LowerError, PyLanguage};

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Lower a list such as `[alloc() for _ in range(4)]`. The lowering must know the number of elements.
    pub(super) fn comprehension(&mut self, list: &ExprListComp) -> Result<PyValue, LowerError> {
        let [generator] = &list.generators[..] else {
            return Err(LowerError::new("A list can have only one `for`."));
        };
        if generator.is_async || !generator.ifs.is_empty() {
            let message = "The `for` of a list cannot be `async` and cannot have an `if`.";
            return Err(LowerError::new(message));
        }
        let elements = match self.range(&generator.iter)? {
            Some(
                [
                    PyValue::Literal(Literal::Int(start)),
                    PyValue::Literal(Literal::Int(end)),
                    PyValue::Literal(Literal::Int(step)),
                ],
            ) if step != 0 => {
                let count = count(start, end, step);
                if count > MAX_COPIES {
                    let message =
                        format!("The list has {count} elements, and the limit is {MAX_COPIES}.");
                    return Err(LowerError::new(message));
                }
                let element = |run| (start as i128 + run * step as i128) as i64;
                (0..count)
                    .map(|run| PyValue::Literal(Literal::Int(element(run))))
                    .collect()
            }
            Some(_) => {
                let error = LowerError::new("The range of a list must be constant.");
                return Err(error.at(generator.iter.range()));
            }
            None => match self.expr(&generator.iter)? {
                PyValue::Sequence(values) => values,
                _ => {
                    let error =
                        LowerError::new("The `for` of a list needs a sequence or a `range`.");
                    return Err(error.at(generator.iter.range()));
                }
            },
        };
        // The target of the `for` is a name of the list only.
        let names = self.names.clone();
        let mut values = Vec::new();
        for element in elements {
            self.assign(&generator.target, element)?;
            values.push(self.expr(&list.elt)?);
        }
        self.names = names;
        Ok(PyValue::Sequence(values))
    }
}
