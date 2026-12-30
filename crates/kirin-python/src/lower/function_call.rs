//! Lower a call of a function that is already in the program.

use kirin_ir::{ResultValue, SSAValue};

use super::build::Parts;
use super::context::Object;
use super::parameter::{Param, Returned};
use super::{Arguments, Lowering, PyValue};
use crate::{Literal, LowerError, PyLanguage};

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Call the function `name`. A linear argument gets its last value in the function back, unless the function consumes it.
    pub(super) fn call_function(
        &mut self,
        name: &str,
        arguments: Arguments,
    ) -> Result<PyValue, LowerError> {
        self.with_elements(arguments, |cx, arguments| {
            arguments.check_distinct()?;
            cx.write_call(name, &arguments)
        })
    }

    fn write_call(&mut self, name: &str, arguments: &Arguments) -> Result<PyValue, LowerError> {
        let functions = self.functions;
        let callable = functions.0.get(name).ok_or_else(|| {
            LowerError::new(format!("The function `{name}` is not in the program yet."))
        })?;
        let names: Vec<&str> = callable.params.iter().map(|(name, _)| &name[..]).collect();
        let bound = arguments.matched(&names)?;
        let (mut values, mut objects) = (Vec::new(), Vec::new());
        for (argument, (_, param)) in bound.iter().zip(&callable.params) {
            self.pass(&argument.value, param, &mut values, &mut objects)
                .map_err(|error| argument.locate(error))?;
        }
        let results = self.results(callable.results.clone());
        let parts = Parts {
            results: Some(results.clone()),
            target: Some(name.to_string()),
            ..Parts::default()
        };
        self.control("call", Vec::new(), values, parts)?;
        let (returned, updated) = results.split_at(results.len() - callable.updated.len());
        for (index, result) in callable.updated.iter().zip(updated) {
            self.objects[objects[*index]] = Object::Live((*result).into());
        }
        Ok(self.returned(&callable.returned, &objects, &mut returned.iter().copied()))
    }

    /// Add the SSA values of `value` to `values`, and each linear object to `objects`.
    fn pass(
        &mut self,
        value: &PyValue,
        param: &Param<L::Type>,
        values: &mut Vec<SSAValue>,
        objects: &mut Vec<usize>,
    ) -> Result<(), LowerError> {
        let ty = match (param, value) {
            (Param::One(ty), _) => ty,
            (Param::Tuple(params), PyValue::Sequence(elements))
                if params.len() == elements.len() =>
            {
                return params
                    .iter()
                    .zip(elements)
                    .try_for_each(|(param, element)| self.pass(element, param, values, objects));
            }
            (Param::Tuple(params), _) => {
                return Err(LowerError::new(format!(
                    "This argument must be a sequence of {} elements.",
                    params.len()
                )));
            }
        };
        let taken = self.take_as(value, ty)?;
        if let PyValue::Object(object) = value {
            objects.push(*object);
        }
        values.push(taken);
        Ok(())
    }

    /// Build the Python value of the call.
    fn returned(
        &mut self,
        returned: &Returned,
        objects: &[usize],
        results: &mut impl Iterator<Item = ResultValue>,
    ) -> PyValue {
        match returned {
            Returned::None => PyValue::Literal(Literal::None),
            Returned::Result => {
                let result = results
                    .next()
                    .expect("the call has a result for each value");
                self.wrap(result)
            }
            Returned::Param(index) => PyValue::Object(objects[*index]),
            Returned::Tuple(elements) => {
                let elements = elements
                    .iter()
                    .map(|element| self.returned(element, objects, results));
                PyValue::Sequence(elements.collect())
            }
        }
    }
}
