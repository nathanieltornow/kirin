use kirin_ir::SSAValue;

use crate::Literal;

/// Hold what a Python expression means during the lowering.
#[derive(Debug, Clone, PartialEq)]
pub enum PyValue {
    Literal(Literal),
    /// Hold a value that code can read any number of times.
    Ssa(SSAValue),
    /// Point at a linear value through the index of its object.
    Object(usize),
    /// Name the element at `index` of the linear array that `array` points at. An operation on it moves the element out of the array and back.
    Element {
        array: usize,
        index: Box<PyValue>,
    },
    /// Hold the elements of a tuple or a list, which the lowering knows one by one.
    Sequence(Vec<PyValue>),
}

impl PyValue {
    /// Tell whether the value is one classical value, which a block can yield.
    pub(super) fn is_classical(&self) -> bool {
        matches!(self, PyValue::Literal(_) | PyValue::Ssa(_))
    }

    /// Add the index of each linear object in the value to `objects`.
    pub(super) fn collect_objects(&self, objects: &mut Vec<usize>) {
        match self {
            PyValue::Object(object) | PyValue::Element { array: object, .. } => {
                objects.push(*object);
            }
            PyValue::Sequence(values) => {
                values
                    .iter()
                    .for_each(|value| value.collect_objects(objects));
            }
            PyValue::Literal(_) | PyValue::Ssa(_) => {}
        }
    }

    /// Add the index of each linear object that the value holds as a whole to `objects`. An array element holds only a part of its array.
    pub(super) fn collect_whole(&self, objects: &mut Vec<usize>) {
        match self {
            PyValue::Object(object) => objects.push(*object),
            PyValue::Sequence(values) => {
                values.iter().for_each(|value| value.collect_whole(objects));
            }
            _ => {}
        }
    }

    /// Describe the kind of value for an error message.
    pub(super) fn kind(&self) -> &'static str {
        match self {
            PyValue::Literal(_) => "a constant",
            PyValue::Ssa(_) => "a run-time value",
            PyValue::Object(_) => "a linear value",
            PyValue::Element { .. } => "an element of a linear array",
            PyValue::Sequence(_) => "a sequence",
        }
    }
}
