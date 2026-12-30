//! Find the local names of a Python function.

use std::collections::BTreeSet;

use ruff_python_ast::visitor::{Visitor, walk_expr};
use ruff_python_ast::{Expr, ExprContext, Stmt};

/// Return each name that `body` assigns. Python never looks up such a name outside the function.
pub(super) fn locals(body: &[Stmt]) -> BTreeSet<String> {
    let mut locals = Locals::default();
    locals.visit_body(body);
    locals.0
}

#[derive(Default)]
struct Locals(BTreeSet<String>);

impl<'a> Visitor<'a> for Locals {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(name) if name.ctx == ExprContext::Store => {
                self.0.insert(name.id.to_string());
            }
            // The names that a list comprehension assigns exist only inside it.
            Expr::ListComp(_) => {}
            _ => walk_expr(self, expr),
        }
    }
}
