//! Find the names and the linear objects that the body of an `if` or a `for` uses.
//!
//! A block receives its linear values as arguments, and Kirin needs the arguments before the statements. So the lowering reads the body once for its names before it lowers the body.

use std::collections::BTreeSet;

use ruff_python_ast::visitor::{Visitor, walk_expr};
use ruff_python_ast::{ElifElseClause, Expr, ExprContext, Stmt};

use super::context::Object;
use super::operator::position;
use super::{Lowering, PyValue};
use crate::{Literal, PyLanguage};

/// Hold the names that some statements assign and read.
#[derive(Default)]
pub(super) struct Scan<'a> {
    pub(super) assigned: BTreeSet<&'a str>,
    /// Hold each name that code reads, with the index for an expression such as `q[0]`.
    reads: Vec<(&'a str, Option<&'a Expr>)>,
}

impl<'a> Scan<'a> {
    pub(super) fn body(mut self, statements: &'a [Stmt]) -> Self {
        statements.iter().for_each(|stmt| self.visit_stmt(stmt));
        self
    }

    pub(super) fn clauses(mut self, clauses: &'a [ElifElseClause]) -> Self {
        for clause in clauses {
            if let Some(test) = &clause.test {
                self.visit_expr(test);
            }
            self = self.body(&clause.body);
        }
        self
    }

    /// Add the names that the test of an `if` or a `while` reads.
    pub(super) fn test(mut self, test: &'a Expr) -> Self {
        self.visit_expr(test);
        self
    }

    pub(super) fn reads(&self, name: &str) -> bool {
        self.reads.iter().any(|(read, _)| *read == name)
    }
}

impl<'a> Visitor<'a> for Scan<'a> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(name) if name.ctx == ExprContext::Store => {
                self.assigned.insert(name.id.as_str());
            }
            Expr::Name(name) => self.reads.push((name.id.as_str(), None)),
            Expr::Subscript(subscript) => match &*subscript.value {
                Expr::Name(name) => {
                    let read = (name.id.as_str(), Some(&*subscript.slice));
                    self.reads.push(read);
                    self.visit_expr(&subscript.slice);
                }
                _ => walk_expr(self, expr),
            },
            _ => walk_expr(self, expr),
        }
    }
}

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Return each live object that the scanned statements can use, in the order of creation.
    ///
    /// For `q[0]` this is one element. For an index that the lowering cannot know yet, it is every element of `q`.
    pub(super) fn used_objects(&mut self, scan: &Scan<'_>) -> Vec<usize> {
        let mut objects = Vec::new();
        for (name, index) in &scan.reads {
            let Some(Ok(value)) = self.local(name) else {
                continue;
            };
            let element = index
                .filter(|index| self.is_fixed(index, scan))
                .and_then(|index| {
                    let index = self.literal(index).ok()?;
                    match (&value, index) {
                        (PyValue::Sequence(values), Literal::Int(index)) => {
                            Some(values[position(index, values.len())?].clone())
                        }
                        _ => None,
                    }
                });
            element.unwrap_or(value).collect_objects(&mut objects);
        }
        objects.sort_unstable();
        objects.dedup();
        objects.retain(|object| matches!(self.objects[*object], Object::Live(_)));
        objects
    }

    /// Tell whether the lowering knows the value of `index` now, and the statements do not change it. Such an index needs no statement.
    fn is_fixed(&self, index: &Expr, scan: &Scan<'_>) -> bool {
        match index {
            Expr::NumberLiteral(_) => true,
            Expr::Name(name) => {
                let local = self.names.get(name.id.as_str());
                !scan.assigned.contains(name.id.as_str())
                    && matches!(local, None | Some(Ok(PyValue::Literal(_))))
            }
            Expr::UnaryOp(unary) => self.is_fixed(&unary.operand, scan),
            Expr::BinOp(binary) => {
                self.is_fixed(&binary.left, scan) && self.is_fixed(&binary.right, scan)
            }
            _ => false,
        }
    }
}
