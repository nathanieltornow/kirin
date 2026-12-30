//! Read the parameters of a function, and describe a lowered function to its callers.

use std::collections::HashMap;

use kirin_ir::SSAValue;
use ruff_python_ast::{Expr, StmtFunctionDef};
use ruff_text_size::Ranged;

use super::{Lowering, PyValue};
use crate::{FromLiteral, Literal, LowerError, PyAnnotation, PyLanguage, Resolved, Resolver};

/// Hold the functions that calls can name, by the name that they have in the program.
#[derive(Debug)]
pub struct Functions<T>(pub(super) HashMap<String, Callable<T>>);

impl<T> Default for Functions<T> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

/// Describe how a call passes values to a function and gets values back.
#[derive(Debug)]
pub(super) struct Callable<T> {
    pub(super) params: Vec<(String, Param<T>)>,
    /// Hold the types of all results. The first ones belong to the `return`.
    pub(super) results: Vec<T>,
    pub(super) returned: Returned,
    /// Hold each linear parameter whose last value is a result, because Python code changes an argument in place. A number counts the linear parameters, and these results come last.
    pub(super) updated: Vec<usize>,
}

/// Hold the type of one parameter, or of each element of a `tuple[...]`.
#[derive(Debug, Clone)]
pub(super) enum Param<T> {
    One(T),
    Tuple(Vec<Param<T>>),
}

/// Tell how the Python value of a call follows from the results of the statement.
#[derive(Debug)]
pub(super) enum Returned {
    None,
    /// Take the next result.
    Result,
    /// Return the linear argument itself.
    Param(usize),
    Tuple(Vec<Returned>),
}

impl<T: PyAnnotation> Param<T> {
    /// Read a type annotation, such as `int`, `Qubit` or `tuple[Qubit, Qubit]`.
    ///
    /// The length in an annotation such as `Register[N]` is an integer or a constant from outside the function.
    pub(super) fn from_annotation(
        annotation: &Expr,
        resolver: &dyn Resolver,
    ) -> Result<Self, LowerError> {
        let unknown = |message: String| Err(LowerError::new(message).at(annotation.range()));
        let name = match annotation {
            Expr::Subscript(subscript) => {
                if let Some(elements) = tuple_elements(annotation) {
                    let elements = elements
                        .iter()
                        .map(|element| Self::from_annotation(element, resolver));
                    return elements.collect::<Result<_, _>>().map(Self::Tuple);
                }
                let sized = last_name(&subscript.value)
                    .zip(length(&subscript.slice, resolver))
                    .and_then(|(name, length)| T::sized(name, length));
                return match sized {
                    Some(ty) => Ok(Self::One(ty)),
                    None => unknown(
                        "The lowering must know the length. Write `tuple[...]` with one type for each element.".into(),
                    ),
                };
            }
            _ => match last_name(annotation) {
                Some(name) => name,
                None => return unknown("The lowering does not support this annotation.".into()),
            },
        };
        match T::named(name) {
            Some(ty) => Ok(Self::One(ty)),
            None => unknown(format!("The language has no type `{name}`.")),
        }
    }

    /// Add the type of each single value to `types`.
    pub(super) fn collect_types(&self, types: &mut Vec<T>) {
        match self {
            Self::One(ty) => types.push(ty.clone()),
            Self::Tuple(elements) => elements
                .iter()
                .for_each(|element| element.collect_types(types)),
        }
    }
}

/// Return `A` and `B` for the annotation `tuple[A, B]`.
pub(super) fn tuple_elements(annotation: &Expr) -> Option<&[Expr]> {
    let Expr::Subscript(subscript) = annotation else {
        return None;
    };
    match (&*subscript.value, &*subscript.slice) {
        (Expr::Name(name), Expr::Tuple(tuple)) if name.id == *"tuple" => Some(&tuple.elts),
        (Expr::Name(name), single) if name.id == *"tuple" => Some(std::slice::from_ref(single)),
        _ => None,
    }
}

/// Return `Token` for the expressions `Token` and `module.Token`.
pub(super) fn last_name(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::Name(name) => Some(name.id.as_str()),
        Expr::Attribute(attribute) => Some(attribute.attr.as_str()),
        _ => None,
    }
}

/// Return the length that `expr` gives, or `None` if it is no constant.
fn length(expr: &Expr, resolver: &dyn Resolver) -> Option<usize> {
    let literal = match expr {
        Expr::NumberLiteral(number) => Literal::from_number(&number.value).ok()?,
        Expr::Name(name) => match resolver.resolve(&[name.id.as_str()])? {
            Resolved::Literal(literal) => literal,
            _ => return None,
        },
        _ => return None,
    };
    usize::from_literal(&literal)
}

/// Read the parameters of `function`. Each one needs a type annotation.
pub(super) fn parameters<T: PyAnnotation>(
    function: &StmtFunctionDef,
    resolver: &dyn Resolver,
) -> Result<Vec<(String, Param<T>)>, LowerError> {
    let parameters = &function.parameters;
    if function.is_async || parameters.vararg.is_some() || parameters.kwarg.is_some() {
        let message = "The lowering supports no `async` function, no `*args` and no `**kwargs`.";
        return Err(LowerError::new(message).at(function.name.range()));
    }
    let mut result = Vec::new();
    for parameter in parameters.iter_non_variadic_params() {
        let name = parameter.name().to_string();
        if parameter.default.is_some() {
            let message = format!("The parameter `{name}` cannot have a default.");
            return Err(LowerError::new(message).at(parameter.range()));
        }
        let Some(annotation) = parameter.annotation() else {
            let message = format!("The parameter `{name}` needs a type, such as `{name}: int`.");
            return Err(LowerError::new(message).at(parameter.range()));
        };
        result.push((name, Param::from_annotation(annotation, resolver)?));
    }
    Ok(result)
}

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Give each parameter its block arguments.
    pub(super) fn bind_parameters(
        &mut self,
        params: &[(String, Param<L::Type>)],
        arguments: &[SSAValue],
    ) {
        let mut arguments = arguments.iter().copied();
        for (name, param) in params {
            let value = self.parameter(param, &mut arguments);
            self.names.insert(name.clone(), Ok(value));
        }
    }

    fn parameter(
        &mut self,
        param: &Param<L::Type>,
        arguments: &mut impl Iterator<Item = SSAValue>,
    ) -> PyValue {
        match param {
            Param::One(_) => {
                let argument = arguments
                    .next()
                    .expect("the block has an argument for each type");
                self.wrap(argument)
            }
            Param::Tuple(elements) => {
                let elements = elements
                    .iter()
                    .map(|element| self.parameter(element, arguments));
                PyValue::Sequence(elements.collect())
            }
        }
    }
}
