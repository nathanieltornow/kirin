//! Give the dialect the arguments, the blocks and the results of one statement.

use std::collections::HashMap;

use kirin_ir::{Block, CFG, ResultValue, SSAValue, Signature, Symbol};
use kirin_verify::VerifyType;

use super::build::Parts;
use super::call::Argument;
use super::{Arguments, Lowering, PyValue};
use crate::{Arithmetic, CallContext, FromLiteral, LowerError, PyLanguage};

/// Hold the state of one call while the dialect builds its statement.
pub(super) struct StatementCall<'c, 'a, 'b, L: PyLanguage> {
    pub(super) cx: &'c mut Lowering<'a, 'b, L>,
    pub(super) arguments: &'c Arguments,
    pub(super) parts: Parts<L::Type>,
    pub(super) bound: Vec<Argument>,
    /// Hold the SSA values that the statement took from each list argument.
    pub(super) lists: HashMap<usize, Vec<SSAValue>>,
    pub(super) updates: Vec<(PyValue, ResultValue)>,
    pub(super) outputs: Vec<ResultValue>,
}

impl<L: PyLanguage> CallContext for StatementCall<'_, '_, '_, L> {
    type Type = L::Type;

    fn bind(&mut self, params: &[&str]) -> Result<(), LowerError> {
        let mut arguments = self.arguments.clone();
        // An `if` statement can have no list of inputs, and the lowering always passes one.
        if !self.parts.blocks.is_empty() && params.len() < arguments.0.len() {
            let inputs = arguments.0.pop().map(|argument| argument.value);
            if inputs != Some(PyValue::Sequence(Vec::new())) {
                return Err(LowerError::new(
                    "An `if` of this language cannot use a linear value from outside.",
                ));
            }
        }
        self.bound = arguments.matched(params)?;
        Ok(())
    }

    fn ty(&mut self, index: usize) -> Result<L::Type, LowerError> {
        let value = match self.bound[index].value.clone() {
            PyValue::Sequence(values) => values.into_iter().next().ok_or_else(|| {
                self.bound[index].error(
                    "This list needs an element, because its type decides the type of the result.",
                )
            })?,
            value => value,
        };
        if let PyValue::Literal(_) = value {
            let constant = PyValue::Ssa(self.take(index, &value, None)?);
            match &mut self.bound[index].value {
                PyValue::Sequence(values) => values[0] = constant.clone(),
                single => *single = constant.clone(),
            }
            return self.value_ty(index, &constant);
        }
        self.value_ty(index, &value)
    }

    fn accepts(&self, index: usize, ty: &L::Type) -> bool {
        match &self.bound[index].value {
            PyValue::Literal(_) => true,
            PyValue::Sequence(_) => false,
            value => match self.value_ty(index, value) {
                Ok(found) => found.fits(ty),
                // The operand then gives the error for a value that code cannot read.
                Err(_) => true,
            },
        }
    }

    fn operand(&mut self, index: usize, ty: Option<&L::Type>) -> Result<SSAValue, LowerError> {
        let value = self.bound[index].value.clone();
        self.take(index, &value, ty)
    }

    fn operands(
        &mut self,
        index: usize,
        ty: Option<&L::Type>,
    ) -> Result<Vec<SSAValue>, LowerError> {
        let values = self.elements(index)?;
        let values = values.iter().map(|value| self.take(index, value, ty));
        let values = values.collect::<Result<Vec<_>, _>>()?;
        self.lists.insert(index, values.clone());
        Ok(values)
    }

    fn converted_operand(
        &mut self,
        index: usize,
        convert: fn(&mut dyn Arithmetic, PyValue) -> Result<PyValue, LowerError>,
        ty: Option<&L::Type>,
    ) -> Result<SSAValue, LowerError> {
        let value = self.bound[index].value.clone();
        if !value.is_classical() {
            return Err(self.bound[index].mismatch("a number"));
        }
        let value = convert(self.cx, value).map_err(|error| self.bound[index].locate(error))?;
        self.take(index, &value, ty)
    }

    fn value<V: FromLiteral>(&mut self, index: usize) -> Result<V, LowerError> {
        let literal = self.literal(index, V::EXPECTED)?;
        V::from_literal(&literal).ok_or_else(|| {
            self.bound[index].error(format!(
                "This argument must be {}, and it is `{literal}`.",
                V::EXPECTED
            ))
        })
    }

    fn constant<V: FromLiteral>(&mut self, index: usize) -> Option<V> {
        match &self.bound[index].value {
            PyValue::Literal(literal) => V::from_exact(literal),
            _ => None,
        }
    }

    fn block(&mut self) -> Result<Block, LowerError> {
        let block = self.parts.blocks.pop_front();
        block.ok_or_else(|| LowerError::new("This Python code has no block for the statement."))
    }

    fn results(&mut self) -> Result<Vec<ResultValue>, LowerError> {
        let missing = "A call cannot tell how many results the statement has.";
        let results = self.parts.results.take();
        results.ok_or_else(|| LowerError::new(missing))
    }

    fn function(&mut self) -> Result<(CFG, Signature<L::Type>), LowerError> {
        let function = self.parts.function.take();
        function.ok_or_else(|| LowerError::new("Only a `def` can define a function."))
    }

    fn target(&mut self) -> Result<Symbol, LowerError> {
        let missing = || LowerError::new("Only a call has a target.");
        let name = self.parts.target.take().ok_or_else(missing)?;
        Ok(self.cx.builder().symbol_table_mut().intern(name))
    }

    fn result(&mut self, ty: L::Type) -> ResultValue {
        self.cx.builder().statement_result().ty(ty).new()
    }

    fn update(&mut self, index: usize, result: ResultValue) {
        self.updates.push((self.bound[index].value.clone(), result));
    }

    fn update_each(&mut self, index: usize) -> Result<Vec<ResultValue>, LowerError> {
        let values = self.elements(index)?;
        let taken = self.lists.get(&index).into_iter().flatten();
        let types = taken.map(|value| self.cx.known_ty(*value));
        let types = types.collect::<Result<Vec<_>, _>>()?;
        let results = self.cx.results(types);
        self.updates
            .extend(values.into_iter().zip(results.iter().copied()));
        Ok(results)
    }

    fn output(&mut self, result: ResultValue) {
        self.outputs.push(result);
    }
}
