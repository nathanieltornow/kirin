//! Lower the loops of the program, which carry values from one run of the body to the next.

use kirin_ir::SSAValue;
use ruff_python_ast::{Expr, Stmt};
use ruff_text_size::Ranged;

use super::build::Parts;
use super::context::Object;
use super::scan::Scan;
use super::{Lowering, PyValue};
use crate::{LowerError, PyLanguage};

/// Hold a `for` over a range, or the body of a `while` after its test passed once.
pub(super) struct Loop<'s> {
    pub(super) counted: Option<Bounds<'s>>,
    /// Hold the test of a `while`. The loop stops when the test fails at the end of the body.
    pub(super) test: Option<&'s Expr>,
    pub(super) body: &'s [Stmt],
}

/// Hold the start, the end and the step of a `for`, and the name of its index.
pub(super) struct Bounds<'s> {
    pub(super) values: [PyValue; 3],
    pub(super) index: &'s str,
}

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Lower the body and write the `for` or the `while` statement.
    ///
    /// The loop carries each linear value that the body uses and each classical name that the body changes. Code after the loop cannot read a name that only the body defines.
    pub(super) fn carried_loop(&mut self, source: Loop<'_>) -> Result<(), LowerError> {
        let cx = self;
        let mut scan = Scan::default().body(source.body);
        if let Some(test) = source.test {
            scan = scan.test(test);
        }
        let index = source.counted.as_ref().map(|bounds| bounds.index);
        let mut bounds = Vec::new();
        for value in source.counted.iter().flat_map(|bounds| &bounds.values) {
            bounds.push(cx.take(value)?);
        }
        let first = bounds.first().map(|start| cx.known_ty(*start));
        let mut leading: Vec<L::Type> = first.into_iter().collect::<Result<_, _>>()?;
        let indices = leading.len();
        let mut carried = Vec::new();
        let mut initial = Vec::new();
        for name in scan.assigned.iter().filter(|name| Some(**name) != index) {
            if let Some(Ok(value)) = cx.local(name)
                && value.is_classical()
            {
                let value = cx.take(&value)?;
                carried.push(*name);
                initial.push(value);
                leading.push(cx.known_ty(value)?);
            }
        }
        let objects = cx.used_objects(&scan);
        let (inputs, input_types) = cx.take_objects(&objects)?;

        let mut yields = Vec::new();
        let mut region = cx.region(&leading, &input_types, |cx, arguments| {
            for name in &scan.assigned {
                if let Some(value) = cx.names.get_mut(*name) {
                    *value = Err(format!(
                        "The loop changes `{name}`, and its value before the loop cannot enter the body."
                    ));
                }
            }
            let names = index.iter().chain(&carried);
            for (name, argument) in names.zip(arguments) {
                cx.names.insert(name.to_string(), Ok(PyValue::Ssa(*argument)));
            }
            let flow = cx.body(source.body)?;
            if let Some(test) = source.test {
                let stop = cx.stop_flag(test);
                yields.push(stop.map_err(|error| error.at(test.range()))?);
            }
            Ok(flow)
        })?;

        for (name, ty) in carried.iter().zip(&leading[indices..]) {
            let value = cx.inside(&mut region, |cx| match cx.local(name) {
                Some(Ok(value)) if value.is_classical() => cx.take(&value).ok(),
                _ => None,
            });
            match value {
                Some(value) if cx.ty(value).as_ref() == Some(ty) => yields.push(value),
                _ => {
                    return Err(LowerError::new(format!(
                        "The loop must keep `{name}` a classical value of one type."
                    )));
                }
            }
        }
        for (object, ty) in &input_types {
            let Object::Live(value) = region.objects[*object] else {
                return Err(LowerError::new(
                    "The loop consumes a linear value from outside, and the next run needs it.",
                ));
            };
            if cx.known_ty(value)? != *ty {
                return Err(LowerError::new(
                    "The loop changes the type of a linear value, and the next run needs the old type.",
                ));
            }
            yields.push(value);
        }

        let mut types = leading.split_off(indices);
        types.extend(input_types.into_iter().map(|(_, ty)| ty));
        let body = cx.close(region, yields)?;
        let results = cx.results(types);
        let parts = Parts {
            blocks: [body].into(),
            results: Some(results.clone()),
            ..Parts::default()
        };
        let name = if index.is_some() { "for" } else { "while" };
        initial.extend(inputs);
        cx.control(name, bounds, initial, parts)?;
        for name in &scan.assigned {
            let reason = format!(
                "The loop does not pass on the value of `{name}`. Give `{name}` a value before the loop."
            );
            cx.names.insert(name.to_string(), Err(reason));
        }
        let (classical, linear) = results.split_at(carried.len());
        for (name, result) in carried.into_iter().zip(classical) {
            let value = PyValue::Ssa((*result).into());
            cx.names.insert(name.to_string(), Ok(value));
        }
        for (object, result) in objects.into_iter().zip(linear) {
            cx.objects[object] = Object::Live((*result).into());
        }
        if let Some(index) = index {
            let reason = format!(
                "The loop can run zero times, so the index `{index}` has no value after it."
            );
            cx.names.insert(index.to_string(), Err(reason));
        }
        Ok(())
    }

    /// Return the negation of `test` as a run-time value.
    fn stop_flag(&mut self, test: &Expr) -> Result<SSAValue, LowerError> {
        let value = self.expr(test)?;
        if let PyValue::Literal(_) = value {
            return Err(LowerError::new(
                "The test of this `while` is a constant, so the loop never ends.",
            ));
        }
        let value = self.condition(value)?;
        let stop = self.negated(PyValue::Ssa(value))?;
        self.condition(stop)
    }
}
