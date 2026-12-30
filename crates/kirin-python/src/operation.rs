use kirin_ir::{Block, CFG, CompileTimeValue, ResultValue, SSAValue, Signature, Symbol};

use crate::{FromLiteral, LowerError, PyValue};

/// Describe one function that Python code can call: its name, parameters and documentation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    pub name: String,
    pub params: Vec<String>,
    pub doc: String,
}

impl Operation {
    pub fn new(name: &str, params: &[&str], doc: &str) -> Self {
        Self {
            name: name.to_string(),
            params: params.iter().map(ToString::to_string).collect(),
            doc: doc.to_string(),
        }
    }
}

/// Build the statements of a dialect from Python code. `#[derive(PyLower)]` writes this impl.
///
/// The lowering asks for a statement by name. The name of a function call is an identifier, such as `measure`. The names of the Python syntax are:
///
/// - `+`, `-`, `*`, `<`, `==` and the other binary operators, `unary -` and `unary ~`, with one operand for each side.
/// - `[]` for `value[index]`.
/// - `[] borrow` for the statement that moves the element at an index out of a linear array, and `[] restore` for the statement that moves it back.
/// - `not` for the negation of a condition, and `constant` for a constant.
/// - `return` and `yield` for the statements that end a function and a block, with one list of values.
/// - `del` for the statement that ends the life of a linear value.
/// - `if` with a condition, a list of inputs, two blocks and a list of results.
/// - `for` with a start, an end, a step, a list of first values, one block and a list of results.
/// - `while` with a list of first values, one block and a list of results. The block yields a flag that stops the loop, and then the values.
/// - `def` for a function definition, and `call` for a call of such a function, with one list of values and a list of results.
pub trait PyLower: Sized {
    /// Name the type that the dialect gives its SSA values.
    type IrType: CompileTimeValue;

    /// Return every operation that Python code can call by its name.
    fn operations() -> Vec<Operation> {
        Vec::new()
    }

    /// Return Python source with functions that call the operations of the language, such as an allocation of `n` values.
    ///
    /// The lowering copies the body of such a function to each call, so a constant argument stays a constant. [`operations`](Self::operations) lists these functions too.
    fn library() -> Vec<&'static str> {
        Vec::new()
    }

    /// Return the name of each Python syntax that [`lower_call`](Self::lower_call) accepts.
    fn syntax() -> Vec<&'static str> {
        Vec::new()
    }

    /// Build the statement for a call or a syntax with the name `name`, or return `None` if the dialect has no such statement.
    fn lower_call<C>(name: &str, call: &mut C) -> Result<Option<Self>, LowerError>
    where
        C: CallContext<Type = Self::IrType>;
}

/// Compute with values during the conversion of an argument, such as an angle that Python gives in radians.
///
/// The result of two constants is a constant. For a run-time value, each method writes a statement of the language. So one conversion function works for both.
pub trait Arithmetic {
    fn multiply(&mut self, left: PyValue, right: PyValue) -> Result<PyValue, LowerError>;

    /// Divide as Python's `/` does. One of the values must be a float.
    fn divide(&mut self, left: PyValue, right: PyValue) -> Result<PyValue, LowerError>;
}

/// Give a statement its operands, blocks and results while the lowering translates a call.
///
/// An index counts the parameters in the list that [`bind`](Self::bind) received.
pub trait CallContext {
    type Type: CompileTimeValue;

    /// Match the arguments of the call with `params`, or fail if one is missing or unknown.
    fn bind(&mut self, params: &[&str]) -> Result<(), LowerError>;

    /// Return the type of an argument, or the type of the first element of a list. A constant becomes a statement, so that it has a type.
    fn ty(&mut self, index: usize) -> Result<Self::Type, LowerError>;

    /// Return false if an argument is a run-time value whose type does not fit `ty`. A constant always passes.
    fn accepts(&self, index: usize, ty: &Self::Type) -> bool;

    /// Return the SSA value of an argument, which must fit the type `ty`. An integer constant becomes a float if `ty` is a float. A linear argument loses its value until [`update`](Self::update) sets a new one.
    fn operand(&mut self, index: usize, ty: Option<&Self::Type>) -> Result<SSAValue, LowerError>;

    /// Return the SSA value of each element of a list argument, as [`operand`](Self::operand) does for one value.
    fn operands(
        &mut self,
        index: usize,
        ty: Option<&Self::Type>,
    ) -> Result<Vec<SSAValue>, LowerError>;

    /// Return the SSA value of a classical argument after `convert` changed it. The result of `convert` must fit the type `ty`.
    fn converted_operand(
        &mut self,
        index: usize,
        convert: fn(&mut dyn Arithmetic, PyValue) -> Result<PyValue, LowerError>,
        ty: Option<&Self::Type>,
    ) -> Result<SSAValue, LowerError>;

    /// Return a constant argument as a Rust value.
    fn value<V: FromLiteral>(&mut self, index: usize) -> Result<V, LowerError>;

    /// Return the argument of the syntax `constant`, or `None` if the constant is no value of the type `V`.
    fn constant<V: FromLiteral>(&mut self, index: usize) -> Option<V>;

    /// Return the next block of the `if`, `for` or `while`.
    fn block(&mut self) -> Result<Block, LowerError>;

    /// Return the results of the `if`, `for` or `while`.
    fn results(&mut self) -> Result<Vec<ResultValue>, LowerError>;

    /// Return the body and the signature of the `def`.
    fn function(&mut self) -> Result<(CFG, Signature<Self::Type>), LowerError>;

    /// Return the name of the function that the `call` runs.
    fn target(&mut self) -> Result<Symbol, LowerError>;

    /// Create a result of the statement.
    fn result(&mut self, ty: Self::Type) -> ResultValue;

    /// Give the linear argument at `index` the new value `result`.
    fn update(&mut self, index: usize, result: ResultValue);

    /// Create one result for each element of the list argument at `index`, with the type of the element, and give each linear element its new value. Call [`operands`](Self::operands) first.
    fn update_each(&mut self, index: usize) -> Result<Vec<ResultValue>, LowerError>;

    /// Return `result` to the Python caller.
    fn output(&mut self, result: ResultValue);

    /// Take the operands `params` of an operator and create its one result. Every operand must fit the type of the first one. Without a type `ty`, the result has the type of the first operand.
    fn operator<const N: usize>(
        &mut self,
        params: [&str; N],
        ty: Option<Self::Type>,
    ) -> Result<([SSAValue; N], ResultValue), LowerError> {
        self.bind(&params)?;
        let first = self.ty(0)?;
        let mut operands = Vec::new();
        for index in 0..N {
            operands.push(self.operand(index, Some(&first))?);
        }
        let result = self.result(ty.unwrap_or(first));
        self.output(result);
        let operands = operands.try_into().expect("the loop takes N operands");
        Ok((operands, result))
    }
}
