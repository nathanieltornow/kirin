//! Structured control flow whose bodies are dataflow graphs.
//!
//! These statements mirror [`crate::If`] and [`crate::For`], and each body is
//! a `DiGraph`. A statement hands its `inputs` to the ports of a graph in
//! order. Kirin lists the edge ports of a graph first and its capture ports
//! after them, so the first inputs fill the edge ports and the rest fill the
//! captures. An edge port carries a value that a loop changes from one run to
//! the next. A capture carries a value that stays the same in every run.
//!
//! A graph ends in its own `yield`, which lists the outputs of the graph.
//! These statements therefore have no terminator statement of their own, and
//! they do not use [`crate::Yield`].
//!
//! | Operation | Description |
//! |-----------|-------------|
//! | `graph.if %c (%x..) then digraph {..} else digraph {..} [-> types]` | Run one arm graph on the inputs |
//! | `graph.for %lo..%hi step %s (%x..) do digraph {..} [-> types]` | Run the graph once for each index |
//! | `graph.while (%x..) do digraph {..} [-> types]` | Run the graph until its stop flag is true |
//!
//! The wrapper enum [`StructuredControlFlow`] puts the namespace `graph` in
//! front of each keyword, as `kirin_function::Call` does for `call.named`. A
//! language can therefore hold the block statements and the graph statements
//! side by side. If a language wraps a single graph statement directly, that
//! statement prints as `if`, `for` or `while`.
//!
//! The frames assume a shape for the ports and yields of each graph. Call the
//! `verify` method of a statement to check that shape first. See [`verify`].

pub mod interpreter;
pub mod verify;
pub use interpreter::{
    AbstractGraphScfForFrame, AbstractGraphScfIfFrame, AbstractGraphScfWhileFrame,
};

pub use verify::{GraphScfError, GraphShape, ShapeCheck};

use kirin::prelude::*;
use kirin_interpreter::Interpretable;

/// Hold one statement of the graph-bodied structured control flow dialect.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint, Interpretable)]
#[wraps]
#[kirin(builders, type = T)]
#[chumsky(format = "graph")]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum StructuredControlFlow<T: CompileTimeValue> {
    If(If<T>),
    For(For<T>),
    While(While<T>),
}

/// Run `then_body` if `condition` holds and `else_body` if it does not.
///
/// Both graphs have the same ports, and each graph yields one value for each
/// result. The yields of the graph that runs become `results`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint)]
#[chumsky(
    format = "$if {condition} ({inputs}) then {then_body} else {else_body}[ -> {results:type}]"
)]
#[kirin(builders, type = T)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct If<T: CompileTimeValue> {
    condition: SSAValue,
    inputs: Vec<SSAValue>,
    then_body: DiGraph,
    else_body: DiGraph,
    results: Vec<ResultValue>,
    #[kirin(default)]
    marker: std::marker::PhantomData<T>,
}

impl<T: CompileTimeValue> If<T> {
    /// Return the value that selects the arm.
    pub fn condition(&self) -> SSAValue {
        self.condition
    }

    /// Return the values that fill the ports of each arm, edge ports first.
    pub fn inputs(&self) -> &[SSAValue] {
        &self.inputs
    }

    /// Return the graph that runs if the condition holds.
    pub fn then_body(&self) -> DiGraph {
        self.then_body
    }

    /// Return the graph that runs if the condition does not hold.
    pub fn else_body(&self) -> DiGraph {
        self.else_body
    }

    /// Return the result slots, one for each yield of an arm.
    pub fn results(&self) -> &[ResultValue] {
        &self.results
    }
}

/// Run `body` once for each index from `start` up to `end`, exclusive, in
/// steps of `step`.
///
/// Port 0 of the graph receives the index. The next edge ports receive the
/// first `results.len()` inputs, and the captures receive the rest. The graph
/// yields one value for each edge port after the index, and the next run
/// receives those values. After the last run they become `results`. If the
/// loop runs zero times, the results are the first `results.len()` inputs.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint)]
#[chumsky(format = "$for {start}..{end} step {step} ({inputs}) do {body}[ -> {results:type}]")]
#[kirin(builders, type = T)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct For<T: CompileTimeValue> {
    start: SSAValue,
    end: SSAValue,
    step: SSAValue,
    inputs: Vec<SSAValue>,
    body: DiGraph,
    results: Vec<ResultValue>,
    #[kirin(default)]
    marker: std::marker::PhantomData<T>,
}

impl<T: CompileTimeValue> For<T> {
    /// Return the first index.
    pub fn start(&self) -> SSAValue {
        self.start
    }

    /// Return the bound that the index stays below.
    pub fn end(&self) -> SSAValue {
        self.end
    }

    /// Return the amount that the index grows by after each run.
    pub fn step(&self) -> SSAValue {
        self.step
    }

    /// Return the values for the ports after the index: the carried values,
    /// then the captures.
    pub fn inputs(&self) -> &[SSAValue] {
        &self.inputs
    }

    /// Return the loop graph. Its port 0 is the index.
    pub fn body(&self) -> DiGraph {
        self.body
    }

    /// Return the result slots, one for each carried value.
    pub fn results(&self) -> &[ResultValue] {
        &self.results
    }
}

/// Run `body` at least once, and again until it yields a true stop flag.
///
/// The first run receives `inputs` at the ports of the graph: the first
/// `results.len()` inputs fill the edge ports, and the rest fill the
/// captures. The graph yields the stop flag first and then one value for each
/// edge port. If the flag is false, the next run receives those values. If
/// the flag is true, they become `results`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint)]
#[chumsky(format = "$while ({inputs}) do {body}[ -> {results:type}]")]
#[kirin(builders, type = T)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct While<T: CompileTimeValue> {
    inputs: Vec<SSAValue>,
    body: DiGraph,
    results: Vec<ResultValue>,
    #[kirin(default)]
    marker: std::marker::PhantomData<T>,
}

impl<T: CompileTimeValue> While<T> {
    /// Return the values for the ports of the first run: the carried values,
    /// then the captures.
    pub fn inputs(&self) -> &[SSAValue] {
        &self.inputs
    }

    /// Return the loop graph. It yields the stop flag and then the carried
    /// values.
    pub fn body(&self) -> DiGraph {
        self.body
    }

    /// Return the result slots, one for each carried value.
    pub fn results(&self) -> &[ResultValue] {
        &self.results
    }
}
