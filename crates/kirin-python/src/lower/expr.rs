use ruff_python_ast::{Expr, ExprCall, UnaryOp};
use ruff_text_size::Ranged;

use super::call::Argument;
use super::{Arguments, Lowering, PyValue};
use crate::{Literal, LowerError, PyLanguage, Resolved};

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Lower an expression and return its value. An error without a range gets the range of `expr`.
    pub(super) fn expr(&mut self, expr: &Expr) -> Result<PyValue, LowerError> {
        self.expr_value(expr)
            .map_err(|error| error.at(expr.range()))
    }

    fn expr_value(&mut self, expr: &Expr) -> Result<PyValue, LowerError> {
        let literal = match expr {
            Expr::Name(name) if self.names.contains_key(name.id.as_str()) => {
                return self.local(&name.id).expect("the name is local");
            }
            Expr::Call(call) => return self.call_expr(call),
            Expr::Subscript(subscript) => return self.subscript(subscript),
            Expr::Tuple(tuple) => return self.sequence(&tuple.elts),
            Expr::List(list) => return self.sequence(&list.elts),
            Expr::ListComp(list) => return self.comprehension(list),
            Expr::Name(_) | Expr::Attribute(_) => match self.resolve(expr)? {
                Resolved::Literal(literal) => literal,
                Resolved::Operation(name) => {
                    return Err(LowerError::new(format!("Call the operation `{name}`.")));
                }
                Resolved::Function(name) => {
                    return Err(LowerError::new(format!("Call the function `{name}`.")));
                }
            },
            Expr::NoneLiteral(_) => Literal::None,
            Expr::BooleanLiteral(value) => Literal::Bool(value.value),
            Expr::NumberLiteral(number) => Literal::from_number(&number.value)?,
            Expr::StringLiteral(text) => Literal::Str(text.value.to_str().to_string()),
            Expr::UnaryOp(unary) if unary.op == UnaryOp::Not => {
                let operand = self.expr(&unary.operand)?;
                return self.negated(operand);
            }
            Expr::UnaryOp(unary) => {
                let operand = self.expr(&unary.operand)?;
                return self.unary(unary.op, operand);
            }
            Expr::BoolOp(operation) => self.bool_op(operation)?,
            Expr::Compare(compare) => return self.compare(compare),
            Expr::BinOp(binary) => {
                let (left, right) = (self.expr(&binary.left)?, self.expr(&binary.right)?);
                return self.binary(binary.op, left, right);
            }
            _ => {
                return Err(LowerError::new(
                    "The lowering does not support this expression.",
                ));
            }
        };
        Ok(PyValue::Literal(literal))
    }

    fn sequence(&mut self, elements: &[Expr]) -> Result<PyValue, LowerError> {
        let values = elements.iter().map(|element| self.expr(element));
        Ok(PyValue::Sequence(values.collect::<Result<_, _>>()?))
    }

    /// Lower an expression that must be a constant.
    pub(super) fn literal(&mut self, expr: &Expr) -> Result<Literal, LowerError> {
        match self.expr(expr)? {
            PyValue::Literal(literal) => Ok(literal),
            other => Err(LowerError::new(format!(
                "This expression must be a constant, and it is {}.",
                other.kind()
            ))
            .at(expr.range())),
        }
    }

    /// Look up a name or a dotted path, such as `math.pi`, outside the function body.
    pub(super) fn resolve(&self, expr: &Expr) -> Result<Resolved, LowerError> {
        let mut path = Vec::new();
        let mut head = expr;
        while let Expr::Attribute(attribute) = head {
            path.push(attribute.attr.as_str());
            head = &attribute.value;
        }
        let Expr::Name(name) = head else {
            return Err(LowerError::new(
                "The lowering does not support this expression.",
            ));
        };
        path.push(name.id.as_str());
        path.reverse();
        if self.names.contains_key(path[0]) {
            let message = format!("The local value `{}` has no attributes.", path[0]);
            return Err(LowerError::new(message));
        }
        if self.locals.contains(path[0]) {
            let message = format!(
                "The function assigns `{}` later, so the name has no value here.",
                path[0]
            );
            return Err(LowerError::new(message));
        }
        self.resolver.resolve(&path).ok_or_else(|| {
            LowerError::new(format!(
                "`{}` is no operation of the language and no constant.",
                path.join(".")
            ))
        })
    }

    fn call_expr(&mut self, call: &ExprCall) -> Result<PyValue, LowerError> {
        let callee = match &*call.func {
            Expr::Name(name) if self.names.contains_key(name.id.as_str()) => None,
            Expr::Name(_) | Expr::Attribute(_) => match self
                .resolve(&call.func)
                .map_err(|error| error.at(call.func.range()))?
            {
                Resolved::Literal(_) => None,
                callee => Some(callee),
            },
            _ => None,
        };
        let Some(callee) = callee else {
            let error = LowerError::new(
                "The function body can call only operations and lowered functions.",
            );
            return Err(error.at(call.func.range()));
        };
        let mut arguments = Vec::new();
        for argument in &call.arguments.args {
            if let Expr::Starred(_) = argument {
                let error = LowerError::new("The lowering does not support `*` arguments.");
                return Err(error.at(argument.range()));
            }
            arguments.push(Argument {
                keyword: None,
                value: self.expr(argument)?,
                range: Some(argument.range()),
            });
        }
        for keyword in &call.arguments.keywords {
            let Some(name) = &keyword.arg else {
                let error = LowerError::new("The lowering does not support `**` arguments.");
                return Err(error.at(keyword.range()));
            };
            arguments.push(Argument {
                keyword: Some(name.to_string()),
                value: self.expr(&keyword.value)?,
                range: Some(keyword.range()),
            });
        }
        let arguments = Arguments(arguments);
        match callee {
            Resolved::Function(name) => self.call_function(&name, arguments),
            Resolved::Operation(name) => self.call(&name, arguments),
            Resolved::Literal(_) => unreachable!("a constant is no callee"),
        }
    }
}
