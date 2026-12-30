use std::collections::BTreeSet;

use kirin_ir::SSAValue;
use ruff_python_ast::{ElifElseClause, Expr, Stmt, StmtWhile};
use ruff_text_size::Ranged;

use super::build::Parts;
use super::context::Object;
use super::region::Region;
use super::scan::Scan;
use super::stmt::Flow;
use super::{Lowering, PyValue};
use crate::{LowerError, PyLanguage};

/// Hold the statements that run if the condition of an `if` holds.
#[derive(Clone, Copy)]
pub(super) enum Arm<'s> {
    Body(&'s [Stmt]),
    /// Hold a `while` whose test passed once.
    Loop(&'s StmtWhile),
}

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Lower an `if`. A constant condition selects one arm, and the program keeps no trace of the other.
    pub(super) fn if_statement(
        &mut self,
        test: &Expr,
        then_body: &[Stmt],
        else_clauses: &[ElifElseClause],
    ) -> Result<Flow, LowerError> {
        let condition = match self.expr(test)? {
            PyValue::Literal(literal) if literal.truth() => return self.body(then_body),
            PyValue::Literal(_) => return self.else_clauses(else_clauses),
            value => self
                .condition(value)
                .map_err(|error| error.at(test.range()))?,
        };
        self.branch(condition, Arm::Body(then_body), else_clauses)?;
        Ok(Flow::Next)
    }

    /// Lower the `elif` and `else` clauses. An `elif` is an `if` inside the `else` arm.
    fn else_clauses(&mut self, clauses: &[ElifElseClause]) -> Result<Flow, LowerError> {
        match clauses {
            [] => Ok(Flow::Next),
            [clause, rest @ ..] => match &clause.test {
                Some(test) => self.if_statement(test, &clause.body, rest),
                None => self.body(&clause.body),
            },
        }
    }

    /// Return the SSA value of `value` if it can decide an `if` or a `while`.
    pub(super) fn condition(&self, value: PyValue) -> Result<SSAValue, LowerError> {
        match value {
            PyValue::Ssa(value) if self.is_condition(value) => Ok(value),
            other => Err(LowerError::new(format!(
                "The test must be a condition, and this value is {}.",
                other.kind()
            ))),
        }
    }

    /// Lower both arms and write the `if` statement.
    ///
    /// The blocks take the linear values that the arms use as arguments, because a block can read only the other outer values directly. A linear value that only one arm consumes ends in the other arm too. A classical name that both arms define becomes a result. Code after the `if` cannot read any other name whose value depends on the arm.
    pub(super) fn branch(
        &mut self,
        condition: SSAValue,
        then: Arm<'_>,
        else_clauses: &[ElifElseClause],
    ) -> Result<(), LowerError> {
        let scan = Scan::default().clauses(else_clauses);
        let scan = match then {
            Arm::Body(body) => scan.body(body),
            Arm::Loop(stmt) => scan.test(&stmt.test).body(&stmt.body),
        };
        let cx = self;
        let objects = cx.used_objects(&scan);
        let (inputs, input_types) = cx.take_objects(&objects)?;
        let mut then_arm = cx.region(&[], &input_types, |cx, _| match then {
            Arm::Body(body) => cx.body(body),
            Arm::Loop(stmt) => cx.repeat(stmt),
        })?;
        let mut else_arm = cx.region(&[], &input_types, |cx, _| cx.else_clauses(else_clauses))?;

        let mut kept = Vec::new();
        let mut types = Vec::new();
        let (mut then_yields, mut else_yields) = (Vec::new(), Vec::new());
        for (object, _) in input_types {
            match (then_arm.objects[object], else_arm.objects[object]) {
                (Object::Live(left), Object::Live(right)) => {
                    let ty = cx.known_ty(left)?;
                    if cx.known_ty(right)? != ty {
                        return Err(LowerError::new(
                            "The arms of this `if` give one linear value two types.",
                        ));
                    }
                    kept.push(object);
                    types.push(ty);
                    then_yields.push(left);
                    else_yields.push(right);
                }
                _ => {
                    cx.inside(&mut then_arm, |cx| cx.discard_object(object))?;
                    cx.inside(&mut else_arm, |cx| cx.discard_object(object))?;
                }
            }
        }

        let names: BTreeSet<String> = then_arm
            .names
            .keys()
            .chain(else_arm.names.keys())
            .cloned()
            .collect();
        let mut joined = Vec::new();
        for name in names {
            match join(cx, &name, &mut then_arm, &mut else_arm) {
                Join::Same(value) => {
                    cx.names.insert(name, value);
                }
                Join::Yield(left, right, ty) => {
                    joined.push(name);
                    types.push(ty);
                    then_yields.push(left);
                    else_yields.push(right);
                }
            }
        }

        let then_block = cx.close(then_arm, then_yields)?;
        let else_block = cx.close(else_arm, else_yields)?;
        let results = cx.results(types);
        let parts = Parts {
            blocks: [then_block, else_block].into(),
            results: Some(results.clone()),
            ..Parts::default()
        };
        cx.control("if", vec![condition], inputs, parts)?;
        let (linear, classical) = results.split_at(kept.len());
        for (object, result) in kept.into_iter().zip(linear) {
            cx.objects[object] = Object::Live((*result).into());
        }
        for (name, result) in joined.into_iter().zip(classical) {
            let value = PyValue::Ssa((*result).into());
            cx.names.insert(name, Ok(value));
        }
        Ok(())
    }
}

/// Tell how a name gets its value after an `if`.
enum Join<T> {
    /// Hold a value that does not depend on the arm, or the reason why code cannot read the name.
    Same(Result<PyValue, String>),
    /// Hold the value that each arm yields.
    Yield(SSAValue, SSAValue, T),
}

fn join<L: PyLanguage>(
    cx: &mut Lowering<'_, '_, L>,
    name: &str,
    then_arm: &mut Region,
    else_arm: &mut Region,
) -> Join<L::Type> {
    let unusable = Join::Same(Err(format!(
        "`{name}` has no value here that both arms of the `if` define. Only a classical value of one type can leave an arm."
    )));
    let (left, right) = match (then_arm.names.get(name), else_arm.names.get(name)) {
        (Some(Ok(left)), Some(Ok(right))) => (left.clone(), right.clone()),
        (Some(Err(reason)), Some(Err(_))) => return Join::Same(Err(reason.clone())),
        _ => return unusable,
    };
    // The arms number their own objects from the same index, so equal indices can mean different objects.
    let mut objects = Vec::new();
    left.collect_objects(&mut objects);
    let is_outer = objects.iter().all(|object| *object < cx.objects.len());
    if left == right && is_outer {
        return Join::Same(Ok(left));
    }
    if !left.is_classical() || !right.is_classical() {
        return unusable;
    }
    let left = cx.inside(then_arm, |cx| cx.take(&left));
    let right = cx.inside(else_arm, |cx| cx.take(&right));
    match (left, right) {
        (Ok(left), Ok(right)) => match (cx.ty(left), cx.ty(right)) {
            (Some(ty), Some(other)) if ty == other => Join::Yield(left, right, ty),
            _ => unusable,
        },
        _ => unusable,
    }
}
