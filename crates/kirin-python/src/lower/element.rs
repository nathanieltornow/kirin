//! Lower the use of one element of a linear array, such as `x(array[i])`.
//!
//! A linear array is one value, so no statement can change an element in place. The lowering moves the element out of the array, passes it to the statement, and moves the new value back to the same index.

use kirin_ir::SSAValue;

use super::context::Object;
use super::{Arguments, Lowering, PyValue};
use crate::{Literal, LowerError, PyLanguage};

/// Hold an element that is outside its array.
struct Borrowed {
    array: usize,
    index: PyValue,
    /// Hold the value of the index that both statements read.
    position: SSAValue,
    element: usize,
}

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Run `write` with each array element in `arguments` moved out of its array, and move the elements back.
    ///
    /// If `write` returns a borrowed element, the result names its place in the array.
    ///
    /// The lowering rejects equal constant indices. Two run-time indices can be equal only when the program runs, so a rule of the language or the statement for `[] borrow` must reject that case.
    pub(super) fn with_elements(
        &mut self,
        mut arguments: Arguments,
        write: impl FnOnce(&mut Self, Arguments) -> Result<PyValue, LowerError>,
    ) -> Result<PyValue, LowerError> {
        let mut whole = Vec::new();
        for argument in &arguments.0 {
            argument.value.collect_whole(&mut whole);
        }
        let mut borrowed = Vec::new();
        for argument in &mut arguments.0 {
            let value = self.borrow(argument.value.clone(), &whole, &mut borrowed);
            argument.value = value.map_err(|error| argument.locate(error))?;
        }
        let result = write(self, arguments)?;
        for element in &borrowed {
            self.restore(element)?;
        }
        Ok(named(result, &borrowed))
    }

    /// Return `value` with an object in place of each array element.
    fn borrow(
        &mut self,
        value: PyValue,
        whole: &[usize],
        borrowed: &mut Vec<Borrowed>,
    ) -> Result<PyValue, LowerError> {
        let (array, index) = match value {
            PyValue::Element { array, index } => (array, *index),
            PyValue::Sequence(values) => {
                let values = values
                    .into_iter()
                    .map(|value| self.borrow(value, whole, borrowed));
                return values.collect::<Result<_, _>>().map(PyValue::Sequence);
            }
            value => return Ok(value),
        };
        if whole.contains(&array) {
            return Err(LowerError::new(
                "The call uses an array and one of its elements. Pass only the array.",
            ));
        }
        if borrowed
            .iter()
            .any(|other| other.array == array && other.index == index)
        {
            return Err(LowerError::new("The call uses one array element twice."));
        }
        let position = self.take(&index)?;
        let operands = [PyValue::Object(array), PyValue::Ssa(position)];
        let Some(PyValue::Object(element)) = self.syntax("[] borrow", operands)? else {
            return Err(LowerError::new(
                "The language cannot move an element out of this value.",
            ));
        };
        borrowed.push(Borrowed {
            array,
            index,
            position,
            element,
        });
        Ok(PyValue::Object(element))
    }

    /// Move the element back to its place in the array.
    fn restore(&mut self, borrowed: &Borrowed) -> Result<(), LowerError> {
        if self.objects[borrowed.element] == Object::Consumed {
            return Err(LowerError::new(
                "The call consumes one element of an array, and the array must keep every element.",
            ));
        }
        let operands = [
            PyValue::Object(borrowed.array),
            PyValue::Ssa(borrowed.position),
            PyValue::Object(borrowed.element),
        ];
        match self.syntax("[] restore", operands)? {
            Some(PyValue::Literal(Literal::None)) => Ok(()),
            _ => Err(LowerError::new(
                "The language cannot move an element back into this value.",
            )),
        }
    }
}

/// Return `value` with the place in the array in place of each borrowed element.
fn named(value: PyValue, borrowed: &[Borrowed]) -> PyValue {
    match value {
        PyValue::Object(object) => {
            let element = borrowed.iter().find(|other| other.element == object);
            element.map_or(value, |element| PyValue::Element {
                array: element.array,
                index: Box::new(element.index.clone()),
            })
        }
        PyValue::Sequence(values) => {
            let values = values.into_iter().map(|value| named(value, borrowed));
            PyValue::Sequence(values.collect())
        }
        value => value,
    }
}
