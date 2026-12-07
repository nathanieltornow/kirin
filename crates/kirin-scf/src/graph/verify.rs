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
use kirin_interpreter::{GraphWalkPlan, InterpreterError};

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

/// Report a graph verify error as a framework error, for an engine whose
/// error type is `InterpreterError`. The message drops the statement and the
/// counts, because `InterpreterError::Custom` holds a static string. An engine
/// with its own error type keeps the full error.
impl<T> From<GraphScfError<T>> for InterpreterError {
    fn from(error: GraphScfError<T>) -> Self {
        Self::Custom(match error {
            GraphScfError::ArmPortsDiffer { .. } => "the arms of a graph.if have different ports",
            GraphScfError::PortCount { .. } => {
                "a graph statement supplies the wrong number of port values"
            }
            GraphScfError::EdgePortCount { .. } => {
                "a graph statement carries the wrong number of values"
            }
            GraphScfError::YieldCount { .. } => "a graph yields the wrong number of values",
            GraphScfError::MissingIndexPort { .. } => "a graph.for graph has no index port",
            GraphScfError::IndexPortType { .. } => "a graph.for index port has the wrong type",
            GraphScfError::MissingStopFlag { .. } => "a graph.while graph yields no stop flag",
        })
    }
}

/// Return the types of the ports of `body`, edge ports first.
fn port_types<L: Dialect>(stage: &StageInfo<L>, body: DiGraph) -> Vec<L::Type> {
    body.expect_info(stage)
        .ports()
        .iter()
        .map(|&port| SSAValue::from(port).expect_info(stage).ty().clone())
        .collect()
}

/// Hold the counts of one graph that the checks compare: its ports, its edge
/// ports and its yields.
///
/// The verifier builds a shape from the graph's `DiGraphInfo`. A frame builds
/// one from the engine's `GraphWalkPlan`, because a frame cannot reach the
/// stage. Both then run [`ShapeCheck::check`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphShape {
    pub body: DiGraph,
    pub ports: usize,
    pub edges: usize,
    pub yields: usize,
}

impl GraphShape {
    /// Read the shape of `body` from `stage`.
    pub fn of<L: Dialect>(stage: &StageInfo<L>, body: DiGraph) -> Self {
        let info = body.expect_info(stage);
        Self {
            body,
            ports: info.ports().len(),
            edges: info.edge_count(),
            yields: info.yields().len(),
        }
    }

    /// Read the shape of `body` from the walk plan that an engine returns for it.
    pub fn from_plan(body: DiGraph, plan: &GraphWalkPlan) -> Self {
        Self {
            body,
            ports: plan.ports.len(),
            edges: plan.edge_count,
            yields: plan.yields.len(),
        }
    }

    /// Check that the graph has `ports` ports, `edges` edge ports and `yields`
    /// yields.
    fn expect<T>(
        self,
        statement: Statement,
        ports: usize,
        edges: usize,
        yields: usize,
    ) -> Result<(), GraphScfError<T>> {
        let body = self.body;
        if self.ports != ports {
            return Err(GraphScfError::PortCount {
                statement,
                body,
                expected: ports,
                actual: self.ports,
            });
        }
        if self.edges != edges {
            return Err(GraphScfError::EdgePortCount {
                statement,
                body,
                expected: edges,
                actual: self.edges,
            });
        }
        if self.yields != yields {
            return Err(GraphScfError::YieldCount {
                statement,
                body,
                expected: yields,
                actual: self.yields,
            });
        }
        Ok(())
    }
}

/// Hold what a graph statement expects of the shapes of its graphs.
///
/// The value holds no type `T`, so a frame can carry it. The frame builds the
/// shapes from the engine's walk plans and calls [`ShapeCheck::check`] before
/// the first run. [`If::verify`] and its siblings run the same check on shapes
/// read from the stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeCheck {
    /// Expect two arms with equal ports, `inputs` ports and `results` yields.
    If {
        statement: Statement,
        then_body: DiGraph,
        else_body: DiGraph,
        inputs: usize,
        results: usize,
    },
    /// Expect an index port, then `carried` edge ports, `1 + inputs` ports and
    /// `carried` yields.
    For {
        statement: Statement,
        body: DiGraph,
        inputs: usize,
        carried: usize,
    },
    /// Expect `carried` edge ports, `inputs` ports, and a stop flag before
    /// `carried` yields.
    While {
        statement: Statement,
        body: DiGraph,
        inputs: usize,
        carried: usize,
    },
}

impl ShapeCheck {
    /// Return the graphs whose shapes [`ShapeCheck::check`] needs, in order.
    pub fn bodies(&self) -> Vec<DiGraph> {
        match *self {
            Self::If {
                then_body,
                else_body,
                ..
            } => vec![then_body, else_body],
            Self::For { body, .. } | Self::While { body, .. } => vec![body],
        }
    }

    /// Check `shapes`, which hold one shape for each graph of
    /// [`ShapeCheck::bodies`], in the same order.
    ///
    /// A shape check never builds [`GraphScfError::IndexPortType`], so the
    /// caller picks any type `T` for the error.
    pub fn check<T>(&self, shapes: &[GraphShape]) -> Result<(), GraphScfError<T>> {
        match (*self, shapes) {
            (
                Self::If {
                    statement,
                    then_body,
                    else_body,
                    inputs,
                    results,
                },
                &[then_shape, else_shape],
            ) => {
                if then_shape.ports != else_shape.ports || then_shape.edges != else_shape.edges {
                    return Err(GraphScfError::ArmPortsDiffer {
                        statement,
                        then_body,
                        else_body,
                    });
                }
                then_shape.expect(statement, inputs, then_shape.edges, results)?;
                else_shape.expect(statement, inputs, then_shape.edges, results)
            }
            (
                Self::For {
                    statement,
                    inputs,
                    carried,
                    ..
                },
                &[shape],
            ) => {
                if shape.edges == 0 {
                    return Err(GraphScfError::MissingIndexPort { statement });
                }
                shape.expect(statement, 1 + inputs, 1 + carried, carried)
            }
            (
                Self::While {
                    statement,
                    inputs,
                    carried,
                    ..
                },
                &[shape],
            ) => {
                if shape.yields == 0 {
                    return Err(GraphScfError::MissingStopFlag { statement });
                }
                shape.expect(statement, inputs, carried, 1 + carried)
            }
            _ => panic!("a shape check needs one shape for each of its bodies"),
        }
    }

    /// Read the shapes of the bodies from `stage` and check them.
    fn check_stage<L: Dialect>(&self, stage: &StageInfo<L>) -> Result<(), GraphScfError<L::Type>> {
        let shapes: Vec<GraphShape> = self
            .bodies()
            .into_iter()
            .map(|body| GraphShape::of(stage, body))
            .collect();
        self.check(&shapes)
    }
}

impl<T: CompileTimeValue> If<T> {
    /// Return the shape check of this statement, whose id is `statement`.
    pub fn shape_check(&self, statement: Statement) -> ShapeCheck {
        ShapeCheck::If {
            statement,
            then_body: self.then_body,
            else_body: self.else_body,
            inputs: self.inputs.len(),
            results: self.results.len(),
        }
    }

    /// Check that both arms have the same ports, one port for each input, and
    /// one yield for each result.
    pub fn verify<L: Dialect<Type = T>>(
        &self,
        stage: &StageInfo<L>,
        statement: Statement,
    ) -> Result<(), GraphScfError<T>> {
        if port_types(stage, self.then_body) != port_types(stage, self.else_body) {
            return Err(GraphScfError::ArmPortsDiffer {
                statement,
                then_body: self.then_body,
                else_body: self.else_body,
            });
        }
        self.shape_check(statement).check_stage(stage)
    }
}

impl<T: CompileTimeValue> For<T> {
    /// Return the shape check of this statement, whose id is `statement`.
    pub fn shape_check(&self, statement: Statement) -> ShapeCheck {
        ShapeCheck::For {
            statement,
            body: self.body,
            inputs: self.inputs.len(),
            carried: self.results.len(),
        }
    }

    /// Check that port 0 is an edge port of the type of `start`, that one edge
    /// port follows it for each result, that the inputs fill the rest of the
    /// ports, and that the graph yields one value for each result.
    pub fn verify<L: Dialect<Type = T>>(
        &self,
        stage: &StageInfo<L>,
        statement: Statement,
    ) -> Result<(), GraphScfError<T>> {
        if let Some(&index) = self.body.expect_info(stage).edge_ports().first() {
            let expected = self.start.expect_info(stage).ty();
            let actual = SSAValue::from(index).expect_info(stage).ty();
            if expected != actual {
                return Err(GraphScfError::IndexPortType {
                    statement,
                    expected: expected.clone(),
                    actual: actual.clone(),
                });
            }
        }
        self.shape_check(statement).check_stage(stage)
    }
}

impl<T: CompileTimeValue> While<T> {
    /// Return the shape check of this statement, whose id is `statement`.
    pub fn shape_check(&self, statement: Statement) -> ShapeCheck {
        ShapeCheck::While {
            statement,
            body: self.body,
            inputs: self.inputs.len(),
            carried: self.results.len(),
        }
    }

    /// Check that the graph has one port for each input and one edge port for
    /// each result, and that it yields the stop flag and then one value for
    /// each result.
    pub fn verify<L: Dialect<Type = T>>(
        &self,
        stage: &StageInfo<L>,
        statement: Statement,
    ) -> Result<(), GraphScfError<T>> {
        self.shape_check(statement).check_stage(stage)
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
