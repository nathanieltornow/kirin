//! Check the port and yield shape that the graph frames rely on.
//!
//! Kirin has no statement verifier trait today. `kirin_ir::verify_derived`
//! checks derived metadata only, and dialect crates check their own rules in
//! plain functions, such as the call check of `kirin_function`'s inliner. Each
//! statement here therefore gets a `verify` method that reads the stage and
//! returns a [`GraphScfError`]. The caller passes the statement's own id, and
//! the error names it, as `kirin_function::InlineError` names the call. A pass or a test calls the method on each
//! statement it wants to check.

use std::fmt;

use kirin::prelude::*;

use super::{For, If, StructuredControlFlow, While};

/// Describe a graph statement whose bodies do not match its operands and
/// results. Each variant names the `statement` that breaks the rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphScfError<T> {
    /// The two arms of a `graph.if` have different port types or a different
    /// split into edge ports and captures.
    ArmPortsDiffer {
        statement: Statement,
        then_body: DiGraph,
        else_body: DiGraph,
    },
    /// The graph `body` has `actual` ports, and the statement supplies
    /// `expected` values for them.
    PortCount {
        statement: Statement,
        body: DiGraph,
        expected: usize,
        actual: usize,
    },
    /// The graph `body` has `actual` edge ports, and the statement carries
    /// `expected` values through them.
    EdgePortCount {
        statement: Statement,
        body: DiGraph,
        expected: usize,
        actual: usize,
    },
    /// The graph `body` yields `actual` values, and the statement expects
    /// `expected` values.
    YieldCount {
        statement: Statement,
        body: DiGraph,
        expected: usize,
        actual: usize,
    },
    /// The graph of a `graph.for` has no edge port for the index.
    MissingIndexPort { statement: Statement },
    /// The index port of a `graph.for` has a type that differs from the type
    /// of `start`.
    IndexPortType {
        statement: Statement,
        expected: T,
        actual: T,
    },
    /// The graph of a `graph.while` yields no stop flag.
    MissingStopFlag { statement: Statement },
}

impl<T: fmt::Display> fmt::Display for GraphScfError<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ArmPortsDiffer {
                statement,
                then_body,
                else_body,
            } => write!(
                f,
                "{statement:?} has arms {then_body:?} and {else_body:?} with different ports"
            ),
            Self::PortCount {
                statement,
                body,
                expected,
                actual,
            } => write!(
                f,
                "{statement:?} supplies {expected} values to the {actual} ports of {body:?}"
            ),
            Self::EdgePortCount {
                statement,
                body,
                expected,
                actual,
            } => write!(
                f,
                "{statement:?} carries {expected} values through the {actual} edge ports of {body:?}"
            ),
            Self::YieldCount {
                statement,
                body,
                expected,
                actual,
            } => write!(
                f,
                "{statement:?} expects {expected} yields from {body:?}, which yields {actual}"
            ),
            Self::MissingIndexPort { statement } => {
                write!(f, "{statement:?} has a loop graph with no index port")
            }
            Self::IndexPortType {
                statement,
                expected,
                actual,
            } => write!(
                f,
                "{statement:?} starts at type {expected}, and its index port has type {actual}"
            ),
            Self::MissingStopFlag { statement } => {
                write!(f, "{statement:?} has a loop graph that yields no stop flag")
            }
        }
    }
}

impl<T: fmt::Debug + fmt::Display> std::error::Error for GraphScfError<T> {}

/// Return the types of the ports of `body`, edge ports first.
fn port_types<L: Dialect>(stage: &StageInfo<L>, body: DiGraph) -> Vec<L::Type> {
    body.expect_info(stage)
        .ports()
        .iter()
        .map(|&port| SSAValue::from(port).expect_info(stage).ty().clone())
        .collect()
}

/// Check that `body` has `ports` ports, `edges` edge ports and `yields` yields.
fn check_counts<L: Dialect>(
    stage: &StageInfo<L>,
    statement: Statement,
    body: DiGraph,
    ports: usize,
    edges: usize,
    yields: usize,
) -> Result<(), GraphScfError<L::Type>> {
    let info = body.expect_info(stage);
    if info.ports().len() != ports {
        return Err(GraphScfError::PortCount {
            statement,
            body,
            expected: ports,
            actual: info.ports().len(),
        });
    }
    if info.edge_count() != edges {
        return Err(GraphScfError::EdgePortCount {
            statement,
            body,
            expected: edges,
            actual: info.edge_count(),
        });
    }
    if info.yields().len() != yields {
        return Err(GraphScfError::YieldCount {
            statement,
            body,
            expected: yields,
            actual: info.yields().len(),
        });
    }
    Ok(())
}

impl<T: CompileTimeValue> If<T> {
    /// Check that both arms have the same ports, one port for each input, and
    /// one yield for each result.
    pub fn verify<L: Dialect<Type = T>>(
        &self,
        stage: &StageInfo<L>,
        statement: Statement,
    ) -> Result<(), GraphScfError<T>> {
        let (then_info, else_info) = (
            self.then_body.expect_info(stage),
            self.else_body.expect_info(stage),
        );
        if then_info.edge_count() != else_info.edge_count()
            || port_types(stage, self.then_body) != port_types(stage, self.else_body)
        {
            return Err(GraphScfError::ArmPortsDiffer {
                statement,
                then_body: self.then_body,
                else_body: self.else_body,
            });
        }
        let edges = then_info.edge_count();
        for body in [self.then_body, self.else_body] {
            check_counts(
                stage,
                statement,
                body,
                self.inputs.len(),
                edges,
                self.results.len(),
            )?;
        }
        Ok(())
    }
}

impl<T: CompileTimeValue> For<T> {
    /// Check that port 0 is an edge port of the type of `start`, that one edge
    /// port follows it for each result, that the inputs fill the rest of the
    /// ports, and that the graph yields one value for each result.
    pub fn verify<L: Dialect<Type = T>>(
        &self,
        stage: &StageInfo<L>,
        statement: Statement,
    ) -> Result<(), GraphScfError<T>> {
        let info = self.body.expect_info(stage);
        let Some(&index) = info.edge_ports().first() else {
            return Err(GraphScfError::MissingIndexPort { statement });
        };
        let expected = self.start.expect_info(stage).ty();
        let actual = SSAValue::from(index).expect_info(stage).ty();
        if expected != actual {
            return Err(GraphScfError::IndexPortType {
                statement,
                expected: expected.clone(),
                actual: actual.clone(),
            });
        }
        let carried = self.results.len();
        check_counts(
            stage,
            statement,
            self.body,
            1 + self.inputs.len(),
            1 + carried,
            carried,
        )
    }
}

impl<T: CompileTimeValue> While<T> {
    /// Check that the graph has one port for each input and one edge port for
    /// each result, and that it yields the stop flag and then one value for
    /// each result.
    pub fn verify<L: Dialect<Type = T>>(
        &self,
        stage: &StageInfo<L>,
        statement: Statement,
    ) -> Result<(), GraphScfError<T>> {
        if self.body.expect_info(stage).yields().is_empty() {
            return Err(GraphScfError::MissingStopFlag { statement });
        }
        let carried = self.results.len();
        check_counts(
            stage,
            statement,
            self.body,
            self.inputs.len(),
            carried,
            1 + carried,
        )
    }
}

impl<T: CompileTimeValue> StructuredControlFlow<T> {
    /// Check the statement with the `verify` method of its kind.
    pub fn verify<L: Dialect<Type = T>>(
        &self,
        stage: &StageInfo<L>,
        statement: Statement,
    ) -> Result<(), GraphScfError<T>> {
        match self {
            Self::If(op) => op.verify(stage, statement),
            Self::For(op) => op.verify(stage, statement),
            Self::While(op) => op.verify(stage, statement),
        }
    }
}
