//! Build one statement for a call, an operator or another Python syntax.

use std::collections::{HashMap, VecDeque};

use kirin_ir::{Block, CFG, ResultValue, SSAValue, Signature};

use super::context::Object;
use super::statement::StatementCall;
use super::{Arguments, Lowering, PyValue};
use crate::{Literal, LowerError, PyLanguage, PyLower};

/// Hold what a syntax gives its statement besides operands.
pub(super) struct Parts<T> {
    pub(super) blocks: VecDeque<Block>,
    pub(super) results: Option<Vec<ResultValue>>,
    pub(super) function: Option<(CFG, Signature<T>)>,
    /// Hold the name of the function that a call runs.
    pub(super) target: Option<String>,
}

impl<T> Default for Parts<T> {
    fn default() -> Self {
        Self {
            blocks: VecDeque::new(),
            results: None,
            function: None,
            target: None,
        }
    }
}

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Build the definition for `name`, and return it with the values that the statement gives to Python. The result is `None` if the language has no such statement.
    pub(super) fn build(
        &mut self,
        name: &str,
        arguments: &Arguments,
        parts: Parts<L::Type>,
    ) -> Result<Option<(L, Vec<ResultValue>)>, LowerError> {
        let mut call = StatementCall {
            cx: self,
            arguments,
            parts,
            bound: Vec::new(),
            lists: HashMap::new(),
            updates: Vec::new(),
            outputs: Vec::new(),
        };
        let Some(definition) = <L as PyLower>::lower_call(name, &mut call)? else {
            return Ok(None);
        };
        let StatementCall {
            updates, outputs, ..
        } = call;
        for (value, result) in updates {
            let PyValue::Object(object) = value else {
                return Err(LowerError::new(
                    "The call changes an argument, so that argument must be a linear value.",
                ));
            };
            self.objects[object] = Object::Live(result.into());
        }
        Ok(Some((definition, outputs)))
    }

    /// Add the statement for `name` to the block and return its value, or return `None` if the language has no such statement.
    pub(super) fn syntax(
        &mut self,
        name: &str,
        arguments: impl Into<Arguments>,
    ) -> Result<Option<PyValue>, LowerError> {
        let mut found = true;
        let value = self.with_elements(arguments.into(), |cx, arguments| {
            let value = cx.statement_for(name, &arguments)?;
            found = value.is_some();
            Ok(value.unwrap_or(PyValue::Literal(Literal::None)))
        })?;
        Ok(found.then_some(value))
    }

    fn statement_for(
        &mut self,
        name: &str,
        arguments: &Arguments,
    ) -> Result<Option<PyValue>, LowerError> {
        arguments.check_distinct()?;
        let Some((definition, outputs)) = self.build(name, arguments, Parts::default())? else {
            return Ok(None);
        };
        self.push_definition(definition);
        let mut values: Vec<PyValue> = outputs.into_iter().map(|value| self.wrap(value)).collect();
        Ok(Some(match values.len() {
            0 => PyValue::Literal(Literal::None),
            1 => values.remove(0),
            _ => PyValue::Sequence(values),
        }))
    }

    /// Lower a call of the operation `name`, and return the value of the call.
    pub(super) fn call(&mut self, name: &str, arguments: Arguments) -> Result<PyValue, LowerError> {
        self.with_elements(arguments, |cx, arguments| {
            let value = match cx.expand(name, &arguments)? {
                Some(value) => Some(value),
                None => cx.statement_for(name, &arguments)?,
            };
            value.ok_or_else(|| LowerError::new(format!("The language has no operation `{name}`.")))
        })
    }

    /// Write the statement for a syntax such as `call`. `list` holds the values that enter the function or the blocks.
    pub(super) fn control(
        &mut self,
        name: &str,
        operands: Vec<SSAValue>,
        list: Vec<SSAValue>,
        parts: Parts<L::Type>,
    ) -> Result<(), LowerError> {
        let list = PyValue::Sequence(list.into_iter().map(PyValue::Ssa).collect());
        let operands = operands.into_iter().map(PyValue::Ssa);
        let arguments = Arguments::of(operands.chain([list]));
        let built = self.build(name, &arguments, parts)?;
        let (definition, _) =
            built.ok_or_else(|| LowerError::new(format!("The language has no `{name}`.")))?;
        self.push_definition(definition);
        Ok(())
    }

    /// Return the terminator `return` or `yield` with `values`.
    pub(super) fn end(&mut self, name: &str, values: Vec<SSAValue>) -> Result<L, LowerError> {
        let values = PyValue::Sequence(values.into_iter().map(PyValue::Ssa).collect());
        let built = self.build(name, &[values].into(), Parts::default())?;
        let built = built.map(|(definition, _)| definition);
        built.ok_or_else(|| LowerError::new(format!("The language has no statement for `{name}`.")))
    }

    pub(super) fn known_ty(&self, value: SSAValue) -> Result<L::Type, LowerError> {
        self.ty(value)
            .ok_or_else(|| LowerError::new("The lowering does not know the type of a value."))
    }

    /// Create the results of a control flow statement.
    pub(super) fn results(&mut self, types: Vec<L::Type>) -> Vec<kirin_ir::ResultValue> {
        let create = |ty| self.builder().statement_result().ty(ty).new();
        types.into_iter().map(create).collect()
    }

    /// Add a statement with `definition` to the end of the current block.
    pub(super) fn push_definition(&mut self, definition: L) {
        let statement = self.builder().statement().definition(definition).new();
        self.push(statement);
    }
}
