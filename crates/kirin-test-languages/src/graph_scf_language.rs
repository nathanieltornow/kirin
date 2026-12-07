//! Test language for the graph-bodied structured control flow of `kirin_scf::graph`.
//!
//! The language holds functions whose bodies are dataflow graphs, constants,
//! arithmetic, comparisons, the graph statements `graph.if`, `graph.for` and
//! `graph.while`, and the block statements of `kirin_scf`. It holds both
//! dialects so that tests can check that their keywords do not collide.

use kirin_arith::{Arith, ArithType, ArithValue};
use kirin_cmp::Cmp;
use kirin_constant::Constant;
use kirin_ir::{DiGraph, Dialect, Signature};
use kirin_scf::StructuredControlFlow;
use kirin_scf::graph::StructuredControlFlow as GraphStructuredControlFlow;

/// Define a function whose body is a dataflow graph. The yields of the graph
/// are the return values of the function.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect)]
#[cfg_attr(feature = "parser", derive(kirin_chumsky::HasParser))]
#[cfg_attr(feature = "pretty", derive(kirin_derive_chumsky::PrettyPrint))]
#[kirin(builders, type = ArithType, crate = kirin_ir)]
#[cfg_attr(feature = "parser", chumsky(crate = kirin_chumsky))]
#[cfg_attr(feature = "pretty", pretty(crate = kirin_prettyless))]
#[cfg_attr(
    any(feature = "parser", feature = "pretty"),
    chumsky(format = "fn {:name}{sig} {body:callable}")
)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GraphScfFunction {
    #[kirin(callable_body)]
    body: DiGraph,
    sig: Signature<ArithType>,
}

/// Hold one statement of the graph control flow test language.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect)]
#[cfg_attr(feature = "parser", derive(kirin_chumsky::HasParser))]
#[cfg_attr(feature = "pretty", derive(kirin_derive_chumsky::PrettyPrint))]
#[cfg_attr(feature = "interpreter", derive(kirin_interpreter::Interpretable))]
#[kirin(builders, type = ArithType, crate = kirin_ir)]
#[cfg_attr(feature = "parser", chumsky(crate = kirin_chumsky))]
#[cfg_attr(feature = "pretty", pretty(crate = kirin_prettyless))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum GraphScfLanguage {
    #[wraps]
    Function(GraphScfFunction),
    #[wraps]
    Constant(Constant<ArithValue, ArithType>),
    #[wraps]
    Arith(Arith<ArithType>),
    #[wraps]
    Cmp(Cmp<ArithType>),
    #[wraps]
    Graph(GraphStructuredControlFlow<ArithType>),
    #[wraps]
    Block(StructuredControlFlow<ArithType>),
}

#[cfg(feature = "interpreter")]
mod interpreter {
    use kirin_interpreter::{ForwardEval, Interpretable, SparseForwardEffect, SparseForwardInterp};

    use super::GraphScfFunction;

    /// Give the function statement no effect. The engine enters the body
    /// through the call protocol.
    impl<I: SparseForwardInterp> Interpretable<I, ForwardEval> for GraphScfFunction {
        fn interpret(&self, _interp: &mut I) -> Result<I::Effect, I::Error> {
            Ok(SparseForwardEffect::Next)
        }
    }
}
