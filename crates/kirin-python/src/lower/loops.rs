use ruff_python_ast::{Expr, StmtFor};
use ruff_text_size::Ranged;

use super::carried::{Bounds, Loop};
use super::range::{MAX_COPIES, count};
use super::scan::Scan;
use super::stmt::Flow;
use super::{Lowering, PyValue};
use crate::{Literal, LowerError, PyLanguage};

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Lower a `for` over a sequence or a range.
    ///
    /// The lowering copies the body for each element of a sequence. It also copies the body for a constant range if the body reads the index or changes an outer name, because the body can then use those values as constants, as in `q[i]`. Any other range becomes a loop of the program.
    pub(super) fn for_statement(&mut self, stmt: &StmtFor) -> Result<Flow, LowerError> {
        if stmt.is_async || !stmt.orelse.is_empty() {
            return Err(LowerError::new(
                "The lowering does not support `async for` or the `else` of a `for`.",
            ));
        }
        let Some([start, end, step]) = self.range(&stmt.iter)? else {
            let PyValue::Sequence(values) = self.expr(&stmt.iter)? else {
                let error = LowerError::new("A `for` needs a sequence or a `range`.");
                return Err(error.at(stmt.iter.range()));
            };
            return self.copies(stmt, values.into_iter());
        };
        let Expr::Name(index) = &*stmt.target else {
            let error = LowerError::new("A `for` over a `range` needs one name for the index.");
            return Err(error.at(stmt.target.range()));
        };
        let index = index.id.as_str();
        let step = match step {
            PyValue::Literal(Literal::Int(step)) if step != 0 => step,
            _ => {
                let error = LowerError::new("The step must be a constant integer other than 0.");
                return Err(error.at(stmt.iter.range()));
            }
        };
        let integer = |value: i64| PyValue::Literal(Literal::Int(value));
        let (start, end, step) = match (&start, &end) {
            (PyValue::Literal(Literal::Int(first)), PyValue::Literal(Literal::Int(last))) => {
                let count = count(*first, *last, step);
                let (first, stride) = (*first as i128, step as i128);
                let scan = Scan::default().body(&stmt.body);
                let changes = scan
                    .assigned
                    .iter()
                    .any(|name| self.names.contains_key(*name));
                if count < 2 || scan.reads(index) || changes || !L::syntax().contains(&"for") {
                    if count > MAX_COPIES {
                        return Err(LowerError::new(format!(
                            "The lowering must copy the body of this loop {count} times, and the limit is {MAX_COPIES}."
                        )));
                    }
                    let values = (0..count).map(|run| integer((first + run * stride) as i64));
                    return self.copies(stmt, values);
                }
                let count = i64::try_from(count)
                    .map_err(|_| LowerError::new("The range has too many elements."))?;
                (integer(0), integer(count), integer(1))
            }
            _ if step < 0 => {
                return Err(LowerError::new(
                    "A range with a run-time bound needs a positive step.",
                ));
            }
            _ => (start, end, integer(step)),
        };
        self.carried_loop(Loop {
            counted: Some(Bounds {
                values: [start, end, step],
                index,
            }),
            test: None,
            body: &stmt.body,
        })?;
        Ok(Flow::Next)
    }

    /// Lower the body once for each of `values`.
    fn copies(
        &mut self,
        stmt: &StmtFor,
        values: impl Iterator<Item = PyValue>,
    ) -> Result<Flow, LowerError> {
        for value in values {
            self.assign(&stmt.target, value)?;
            let flow = self.body(&stmt.body)?;
            if let Flow::Return(..) = flow {
                return Ok(flow);
            }
        }
        Ok(Flow::Next)
    }
}
