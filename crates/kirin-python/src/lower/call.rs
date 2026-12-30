use std::collections::HashSet;

use ruff_text_size::TextRange;

use super::PyValue;
use crate::LowerError;

/// Hold one argument of a call, with its keyword and its place in the source.
#[derive(Debug, Clone)]
pub(super) struct Argument {
    pub(super) keyword: Option<String>,
    pub(super) value: PyValue,
    /// Hold the place of the argument, or `None` for a value that the lowering passes itself.
    pub(super) range: Option<TextRange>,
}

/// Hold the arguments of a call, in source order.
#[derive(Debug, Clone)]
pub struct Arguments(pub(super) Vec<Argument>);

impl<const N: usize> From<[PyValue; N]> for Arguments {
    /// Return `values` as the arguments of a Python syntax.
    fn from(values: [PyValue; N]) -> Self {
        Self::of(values)
    }
}

impl Arguments {
    pub(super) fn of(values: impl IntoIterator<Item = PyValue>) -> Self {
        let argument = |value| Argument {
            keyword: None,
            value,
            range: None,
        };
        Self(values.into_iter().map(argument).collect())
    }

    /// Fail if two places of the call hold the same linear value.
    pub(super) fn check_distinct(&self) -> Result<(), LowerError> {
        let mut seen = HashSet::new();
        for argument in &self.0 {
            let mut objects = Vec::new();
            argument.value.collect_whole(&mut objects);
            if !objects.into_iter().all(|object| seen.insert(object)) {
                return Err(argument.error("The call uses one linear value twice."));
            }
        }
        Ok(())
    }

    /// Return the arguments in the order of `params`, or fail if one is missing or unknown.
    pub fn bind(&self, params: &[&str]) -> Result<Vec<PyValue>, LowerError> {
        let bound = self.matched(params)?;
        Ok(bound.into_iter().map(|argument| argument.value).collect())
    }

    pub(super) fn matched(&self, params: &[&str]) -> Result<Vec<Argument>, LowerError> {
        let mut slots: Vec<Option<Argument>> = vec![None; params.len()];
        for (position, argument) in self.0.iter().enumerate() {
            let index = match &argument.keyword {
                None => Some(position).filter(|position| *position < params.len()),
                Some(keyword) => params.iter().position(|param| param == keyword),
            };
            let Some(index) = index else {
                let message = match &argument.keyword {
                    None => format!("The call takes {} arguments.", params.len()),
                    Some(keyword) => format!("The call has no parameter `{keyword}`."),
                };
                return Err(argument.error(message));
            };
            if slots[index].replace(argument.clone()).is_some() {
                let message = format!("The call passes `{}` twice.", params[index]);
                return Err(argument.error(message));
            }
        }
        slots
            .into_iter()
            .zip(params)
            .map(|(slot, param)| {
                slot.ok_or_else(|| {
                    LowerError::new(format!("The call needs the argument `{param}`."))
                })
            })
            .collect()
    }
}

impl Argument {
    /// Return an error at the place of the argument.
    pub(super) fn error(&self, message: impl Into<String>) -> LowerError {
        self.locate(LowerError::new(message))
    }

    /// Return an error that names what the call expects here and what it gives.
    pub(super) fn mismatch(&self, expected: &str) -> LowerError {
        let kind = self.value.kind();
        self.error(format!(
            "This argument must be {expected}, and it is {kind}."
        ))
    }

    /// Give `error` the place of the argument if it has none.
    pub(super) fn locate(&self, error: LowerError) -> LowerError {
        match self.range {
            Some(range) => error.at(range),
            None => error,
        }
    }
}
