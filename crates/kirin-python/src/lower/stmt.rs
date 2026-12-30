use ruff_python_ast::{Expr, Stmt};
use ruff_text_size::{Ranged, TextRange};

use super::{Lowering, PyValue};
use crate::{Literal, LowerError, PyLanguage};

/// Tell what follows a list of statements.
#[derive(Debug)]
pub(super) enum Flow {
    Next,
    /// Hold the value of a `return` and its place in the source.
    Return(PyValue, TextRange),
}

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Lower `statements` up to the first `return`.
    pub(super) fn body(&mut self, statements: &[Stmt]) -> Result<Flow, LowerError> {
        for statement in statements {
            let flow = self
                .statement(statement)
                .map_err(|error| error.at(statement.range()))?;
            if let Flow::Return(..) = flow {
                return Ok(flow);
            }
        }
        Ok(Flow::Next)
    }

    fn statement(&mut self, statement: &Stmt) -> Result<Flow, LowerError> {
        match statement {
            Stmt::Pass(_) => {}
            Stmt::Expr(expr) if expr.value.is_string_literal_expr() => {}
            Stmt::Expr(expr) => {
                self.expr(&expr.value)?;
            }
            Stmt::Assign(assign) => {
                let value = self.expr(&assign.value)?;
                for target in &assign.targets {
                    self.assign(target, value.clone())?;
                }
            }
            Stmt::AugAssign(assign) if assign.target.is_name_expr() => {
                let value = self.expr(&assign.target)?;
                let operand = self.expr(&assign.value)?;
                let value = self.binary(assign.op, value, operand)?;
                self.assign(&assign.target, value)?;
            }
            Stmt::While(stmt) => self.while_statement(stmt)?,
            Stmt::If(branch) => {
                return self.if_statement(&branch.test, &branch.body, &branch.elif_else_clauses);
            }
            Stmt::For(counted) => return self.for_statement(counted),
            Stmt::Return(_) if self.depth > 0 => {
                return Err(LowerError::new(
                    "A `return` inside a run-time `if`, `for` or `while` is not supported.",
                ));
            }
            Stmt::Return(ret) => {
                let value = match &ret.value {
                    Some(value) => self.expr(value)?,
                    None => PyValue::Literal(Literal::None),
                };
                return Ok(Flow::Return(value, ret.range()));
            }
            _ => {
                return Err(LowerError::new(
                    "The lowering does not support this statement.",
                ));
            }
        }
        Ok(Flow::Next)
    }

    /// Bind a name, or each name of a tuple, to `value`.
    pub(super) fn assign(&mut self, target: &Expr, value: PyValue) -> Result<(), LowerError> {
        let targets = match target {
            Expr::Name(name) => {
                self.names.insert(name.id.to_string(), Ok(value));
                return Ok(());
            }
            Expr::Tuple(tuple) => &tuple.elts,
            Expr::List(list) => &list.elts,
            _ => {
                let error = LowerError::new("An assignment needs a name or a tuple of names.");
                return Err(error.at(target.range()));
            }
        };
        let PyValue::Sequence(values) = value else {
            return Err(LowerError::new(format!(
                "The assignment needs a sequence, and the value is {}.",
                value.kind()
            )));
        };
        if values.len() != targets.len() {
            return Err(LowerError::new(format!(
                "The assignment has {} names for {} values.",
                targets.len(),
                values.len()
            )));
        }
        for (target, value) in targets.iter().zip(values) {
            self.assign(target, value)?;
        }
        Ok(())
    }
}
