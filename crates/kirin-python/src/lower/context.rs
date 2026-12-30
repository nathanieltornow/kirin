use std::collections::{BTreeSet, HashMap};

use kirin_ir::{Builder, SSAValue, Statement};
use kirin_verify::VerifyType;

use super::library::Library;
use super::{Functions, PyValue};
use crate::{Literal, LowerError, PyLanguage, Resolver};

/// Tell where the current SSA value of a linear object is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Object {
    Live(SSAValue),
    /// A statement consumed the value.
    Consumed,
    /// The value is outside the block that the lowering fills now.
    Outside,
}

/// Map each local name to its value, or to the reason why code cannot read it.
pub(super) type Names = HashMap<String, Result<PyValue, String>>;

/// Hold the state of the lowering of one function: its names, its linear objects and the statements built so far.
pub struct Lowering<'a, 'b, L: PyLanguage> {
    builder: &'a mut Builder<'b, L>,
    pub(super) resolver: &'a dyn Resolver,
    pub(super) functions: &'a Functions<L::Type>,
    pub(super) names: Names,
    /// Hold each name that the function assigns somewhere.
    pub(super) locals: BTreeSet<String>,
    pub(super) objects: Vec<Object>,
    pub(super) statements: Vec<Statement>,
    /// Count the blocks around the current statement that are not the block of the function.
    pub(super) depth: usize,
    pub(super) library: &'a Library,
    /// Hold the name of each library function whose body the lowering copies now.
    pub(super) expansions: Vec<String>,
}

impl<'a, 'b, L: PyLanguage> Lowering<'a, 'b, L> {
    pub(super) fn new(
        builder: &'a mut Builder<'b, L>,
        resolver: &'a dyn Resolver,
        functions: &'a Functions<L::Type>,
        library: &'a Library,
    ) -> Self {
        Self {
            builder,
            resolver,
            functions,
            names: HashMap::new(),
            locals: BTreeSet::new(),
            objects: Vec::new(),
            statements: Vec::new(),
            depth: 0,
            library,
            expansions: Vec::new(),
        }
    }

    /// Return the builder of the stage. Pass each new statement of the body to [`push`](Self::push).
    pub fn builder(&mut self) -> &mut Builder<'b, L> {
        self.builder
    }

    /// Add `statement` to the end of the body.
    pub fn push(&mut self, statement: impl Into<Statement>) {
        self.statements.push(statement.into());
    }

    /// Return the type of `value`.
    pub fn ty(&self, value: SSAValue) -> Option<L::Type> {
        self.builder.ssa_info(value)?.ty().cloned()
    }

    /// Return the Python value for `value`: a new object if its type is linear, else the value itself.
    pub fn wrap(&mut self, value: impl Into<SSAValue>) -> PyValue {
        let value = value.into();
        if self.ty(value).is_some_and(|ty| ty.is_linear()) {
            self.objects.push(Object::Live(value));
            PyValue::Object(self.objects.len() - 1)
        } else {
            PyValue::Ssa(value)
        }
    }

    /// Return the SSA value of `value`. A constant becomes a statement, and a linear object loses its value.
    pub fn take(&mut self, value: &PyValue) -> Result<SSAValue, LowerError> {
        match value {
            PyValue::Ssa(value) => Ok(*value),
            PyValue::Object(object) => {
                let taken = self.peek(value)?;
                self.objects[*object] = Object::Consumed;
                Ok(taken)
            }
            PyValue::Literal(literal) => self.constant(literal),
            PyValue::Element { .. } | PyValue::Sequence(_) => self.peek(value),
        }
    }

    /// Take `value` as a value of the type `ty`. An integer constant becomes a float if `ty` is a float.
    pub(super) fn take_as(
        &mut self,
        value: &PyValue,
        ty: &L::Type,
    ) -> Result<SSAValue, LowerError> {
        let taken = match value {
            PyValue::Literal(Literal::Int(integer)) if ty.is_float() => {
                self.constant(&Literal::Float(*integer as f64))?
            }
            value => self.take(value)?,
        };
        self.check_ty(taken, ty)?;
        Ok(taken)
    }

    /// Fail if the type of `value` does not fit `ty`.
    pub(super) fn check_ty(&self, value: SSAValue, ty: &L::Type) -> Result<(), LowerError> {
        let found = self.known_ty(value)?;
        if found.fits(ty) {
            return Ok(());
        }
        let mut message = format!("This value has the type {found}, and the call needs {ty}.");
        if found.is_number() && ty.is_number() {
            message += " The lowering converts only constants.";
        }
        Err(LowerError::new(message))
    }

    /// Return the SSA value that `value` holds now. A linear object keeps its value.
    pub(super) fn peek(&self, value: &PyValue) -> Result<SSAValue, LowerError> {
        let message = match value {
            PyValue::Ssa(value) => return Ok(*value),
            PyValue::Object(object) => match self.objects[*object] {
                Object::Live(value) => return Ok(value),
                Object::Consumed => "An earlier use already consumed this linear value.",
                Object::Outside => "The block does not receive this linear value from outside.",
            },
            PyValue::Literal(_) => "This argument must be a run-time value, and it is a constant.",
            PyValue::Element { .. } => {
                "Only an operation or a call can use an element of a linear array."
            }
            PyValue::Sequence(_) => "A sequence is no single value. Pass one of its elements.",
        };
        Err(LowerError::new(message))
    }

    /// Write a constant and return its value.
    pub fn constant(&mut self, literal: &Literal) -> Result<SSAValue, LowerError> {
        match self.syntax("constant", [PyValue::Literal(literal.clone())])? {
            Some(PyValue::Ssa(value)) => Ok(value),
            _ => Err(LowerError::new(format!(
                "The language has no constant for `{literal}`."
            ))),
        }
    }

    /// Return the value of a local name, or `None` if the function has not assigned the name.
    pub(super) fn local(&self, name: &str) -> Option<Result<PyValue, LowerError>> {
        let value = self.names.get(name)?.clone();
        Some(value.map_err(LowerError::new))
    }

    /// End the life of every linear object from the index `first` on that still holds a value, in the order of creation.
    pub(super) fn discard_objects(&mut self, first: usize) -> Result<(), LowerError> {
        (first..self.objects.len()).try_for_each(|object| self.discard_object(object))
    }

    /// End the life of a linear object that still holds a value. If the language has no statement for that, the value stays without a use.
    pub(super) fn discard_object(&mut self, object: usize) -> Result<(), LowerError> {
        if let Object::Live(_) = self.objects[object] {
            self.syntax("del", [PyValue::Object(object)])?;
            self.objects[object] = Object::Consumed;
        }
        Ok(())
    }
}
