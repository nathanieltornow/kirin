//! Give the graph-bodied statements their sparse forward rules and frames.
//!
//! Each rule reads its operands and pushes a frame. The frame runs the body
//! through the framework's `AbstractDiGraphFrame`, which binds the inputs to
//! the ports, walks the graph in dependency order and completes with the
//! graph's yields. The frame then joins those yields into the statement's
//! results. These frames serve the sparse forward engine only, so a language
//! that uses them adds them to its abstract frame enum.
//!
//! Each rule hands its frame the statement's [`ShapeCheck`]. On its first
//! step, the frame runs that check on the engine's walk plan of each graph. If
//! the statement is malformed, the frame fails with the [`GraphScfError`] of
//! the check, which names the statement, and the graph never runs. An engine
//! that uses these frames therefore gives its error type an
//! `impl From<GraphScfError<T>>`, where `T` is the type of the language.
//!
//! A rule cannot run the check itself: a rule that bounds its engine on
//! `DiGraphQueries` makes the engine's trait proof cyclic. The frames see no
//! stage, only walk plans, so only `verify` checks the port types.

use std::collections::VecDeque;
use std::marker::PhantomData;

use kirin::prelude::{CompileStage, CompileTimeValue, DiGraph, Lattice, Product, SSAValue};
use kirin_interpreter::dialect::{
    BranchCondition, ForwardEval, Interpretable, InterpreterError, SparseForwardEffect,
    SparseForwardInterp,
};
use kirin_interpreter::{
    AbstractCompletion, AbstractDiGraphFrame, DiGraphQueries, EnvIndex, ForwardDataflowFrameEngine,
    Frame, FrameEffect,
};

use super::verify::{GraphScfError, GraphShape, ShapeCheck};
use super::{For, If, While};
use crate::ForLoopValue;

/// Return the result slots of a statement as the product that a push expects.
fn result_slots(results: &[kirin::prelude::ResultValue]) -> Product<SSAValue> {
    results.iter().copied().map(Into::into).collect()
}

/// Run `check` on the engine's walk plans of its graphs.
///
/// If the check fails, return its error in the engine's error type.
fn check_shapes<I, E, T>(interp: &I, stage: CompileStage, check: &ShapeCheck) -> Result<(), E>
where
    I: DiGraphQueries<Error = E>,
    E: From<InterpreterError> + From<GraphScfError<T>>,
{
    let shapes = check
        .bodies()
        .into_iter()
        .map(|body| {
            let plan = interp.digraph_walk_plan(stage, body)?;
            Ok(GraphShape::from_plan(body, &plan))
        })
        .collect::<Result<Vec<_>, E>>()?;
    check.check::<T>(&shapes).map_err(E::from)
}

/// Join `values` into `acc`, or store them if `acc` is empty.
fn join_into<I, V, E>(
    interp: &mut I,
    acc: &mut Option<Product<V>>,
    values: Product<V>,
    iteration: usize,
) -> Result<(), E>
where
    I: ForwardDataflowFrameEngine<Value = V, Error = E>,
    V: Clone + PartialEq + Lattice,
{
    *acc = Some(match acc.take() {
        None => values,
        Some(current) => interp.analysis_merge(&current, &values, iteration)?,
    });
    Ok(())
}

/// Build the error for a body graph that completes in a way that a graph
/// cannot.
fn bad_completion<E: From<InterpreterError>>(message: &'static str) -> E {
    E::from(InterpreterError::Custom(message))
}

// ===========================================================================
// if
// ===========================================================================

/// Push a frame that runs the arm that the condition selects, or both arms if
/// the analysis does not know the condition.
impl<I, T> Interpretable<I, ForwardEval> for If<T>
where
    I: SparseForwardInterp,
    I::Value: BranchCondition + PartialEq,
    I::Error: From<InterpreterError> + From<GraphScfError<T>>,
    I::Frame: From<AbstractGraphScfIfFrame<I::Value, I::Error, T>>,
    T: CompileTimeValue,
{
    fn interpret(&self, interp: &mut I) -> Result<I::Effect, I::Error> {
        let arms = match interp.read(self.condition)?.is_truthy() {
            Some(true) => vec![self.then_body],
            Some(false) => vec![self.else_body],
            None => vec![self.then_body, self.else_body],
        };
        let inputs = interp.read_many(&self.inputs)?;
        let check = self.shape_check(interp.statement());
        let frame =
            AbstractGraphScfIfFrame::new(interp.stage(), interp.index(), arms, inputs, check);
        Ok(SparseForwardEffect::Push {
            frame: frame.into(),
            results: result_slots(&self.results),
        })
    }
}

/// Run each remaining arm graph on the inputs, and join the yields of the arms.
pub struct AbstractGraphScfIfFrame<V, E, T> {
    stage: CompileStage,
    env: EnvIndex,
    arms: VecDeque<DiGraph>,
    inputs: Product<V>,
    joined: Option<Product<V>>,
    /// Hold the shape check until the first step runs it.
    check: Option<ShapeCheck>,
    _marker: PhantomData<fn() -> (E, T)>,
}

impl<V, E, T> AbstractGraphScfIfFrame<V, E, T> {
    /// Build a frame that runs each graph in `arms` with `inputs` at its ports.
    /// The first step runs `check` on both arms of the statement.
    pub fn new(
        stage: CompileStage,
        env: EnvIndex,
        arms: Vec<DiGraph>,
        inputs: Product<V>,
        check: ShapeCheck,
    ) -> Self {
        Self {
            stage,
            env,
            arms: arms.into(),
            inputs,
            joined: None,
            check: Some(check),
            _marker: PhantomData,
        }
    }
}

impl<I, F, V, E, T> Frame<I, F> for AbstractGraphScfIfFrame<V, E, T>
where
    I: ForwardDataflowFrameEngine<Value = V, Error = E>,
    F: From<AbstractDiGraphFrame<V, E>>,
    V: Clone + PartialEq + Lattice,
    E: From<InterpreterError> + From<GraphScfError<T>>,
{
    type Completion = AbstractCompletion<V>;

    fn step_into(mut self, interp: &mut I) -> Result<FrameEffect<Self, Self::Completion, F>, E> {
        if let Some(check) = self.check.take() {
            check_shapes::<I, E, T>(interp, self.stage, &check)?;
        }
        let Some(arm) = self.arms.pop_front() else {
            return Ok(FrameEffect::Complete(AbstractCompletion::Finished(
                self.joined,
            )));
        };
        let body = AbstractDiGraphFrame::new(self.stage, self.env, arm, self.inputs.clone());
        Ok(FrameEffect::Push {
            parent: self,
            child: body.into(),
        })
    }

    fn resume_done_into(
        self,
        _interp: &mut I,
    ) -> Result<FrameEffect<Self, Self::Completion, F>, E> {
        Err(bad_completion(
            "an if arm graph finished without its yields",
        ))
    }

    fn resume_into(
        mut self,
        completion: Self::Completion,
        interp: &mut I,
    ) -> Result<FrameEffect<Self, Self::Completion, F>, E> {
        let AbstractCompletion::Finished(Some(values)) = completion else {
            return Err(bad_completion(
                "an if arm graph finished in a way that a graph cannot",
            ));
        };
        join_into(interp, &mut self.joined, values, 0)?;
        Ok(FrameEffect::Continue(self))
    }
}

// ===========================================================================
// for
// ===========================================================================

/// Push a frame that runs the loop graph once for each index that the
/// analysis can follow.
impl<I, T> Interpretable<I, ForwardEval> for For<T>
where
    I: SparseForwardInterp,
    I::Value: ForLoopValue + PartialEq,
    I::Error: From<InterpreterError> + From<GraphScfError<T>>,
    I::Frame: From<AbstractGraphScfForFrame<I::Value, I::Error, T>>,
    T: CompileTimeValue,
{
    fn interpret(&self, interp: &mut I) -> Result<I::Effect, I::Error> {
        let start = interp.read(self.start)?;
        let inputs = interp.read_many(&self.inputs)?;
        let frame = AbstractGraphScfForFrame::new(
            interp.stage(),
            interp.index(),
            self.body,
            self.end,
            self.step,
            start,
            inputs,
            self.results.len(),
            self.shape_check(interp.statement()),
        );
        Ok(SparseForwardEffect::Push {
            frame: frame.into(),
            results: result_slots(&self.results),
        })
    }
}

/// Run the graph of a `for` and join the yields of each run that can be the
/// last run.
///
/// The frame runs the graph again while the analysis can show that another
/// run follows, and it stops once the facts at the ports stop changing. The
/// engine joins the facts of every run into the same SSA values, so a value
/// that changes between runs rises in the lattice.
pub struct AbstractGraphScfForFrame<V, E, T> {
    stage: CompileStage,
    env: EnvIndex,
    body: DiGraph,
    end: SSAValue,
    step: SSAValue,
    /// Hold the facts at the ports of the next run: the index, the carried
    /// values, then the captures.
    entry: Product<V>,
    /// Hold the carried values before the first run. They are the results if
    /// the loop runs zero times.
    inits: Product<V>,
    /// Count the edge ports after the index.
    carried: usize,
    finish: Option<Product<V>>,
    runs: usize,
    entered: bool,
    check: ShapeCheck,
    _marker: PhantomData<fn() -> (E, T)>,
}

impl<V: Clone, E, T> AbstractGraphScfForFrame<V, E, T> {
    /// Build a frame for a loop whose first index is `start`.
    ///
    /// The first `carried` values of `inputs` fill the edge ports after the
    /// index, and the rest fill the captures. The first step runs `check`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        stage: CompileStage,
        env: EnvIndex,
        body: DiGraph,
        end: SSAValue,
        step: SSAValue,
        start: V,
        inputs: Product<V>,
        carried: usize,
        check: ShapeCheck,
    ) -> Self {
        Self {
            stage,
            env,
            body,
            end,
            step,
            entry: std::iter::once(start)
                .chain(inputs.iter().cloned())
                .collect(),
            inits: inputs.iter().take(carried).cloned().collect(),
            carried,
            finish: None,
            runs: 0,
            entered: false,
            check,
            _marker: PhantomData,
        }
    }

    fn index(&self) -> Result<V, E>
    where
        E: From<InterpreterError>,
    {
        self.entry
            .iter()
            .next()
            .cloned()
            .ok_or_else(|| bad_completion("a for graph has no index port"))
    }

    /// Return the facts for the next run: `index`, the yields, and the same
    /// captures.
    fn next_entry(&self, index: V, yielded: &Product<V>) -> Product<V> {
        let captures = self.entry.iter().skip(1 + self.carried).cloned();
        std::iter::once(index)
            .chain(yielded.iter().cloned())
            .chain(captures)
            .collect()
    }
}

impl<I, F, V, E, T> Frame<I, F> for AbstractGraphScfForFrame<V, E, T>
where
    I: ForwardDataflowFrameEngine<Value = V, Error = E>,
    F: From<AbstractDiGraphFrame<V, E>>,
    V: Clone + PartialEq + ForLoopValue + Lattice,
    E: From<InterpreterError> + From<GraphScfError<T>>,
{
    type Completion = AbstractCompletion<V>;

    fn step_into(mut self, interp: &mut I) -> Result<FrameEffect<Self, Self::Completion, F>, E> {
        if !self.entered {
            self.entered = true;
            check_shapes::<I, E, T>(interp, self.stage, &self.check)?;
            let end = interp.env_read(self.env, self.end)?;
            match self.index()?.loop_condition(&end) {
                Some(false) => {
                    return Ok(FrameEffect::Complete(AbstractCompletion::Finished(Some(
                        self.inits,
                    ))));
                }
                // The loop may run zero times, so the inputs can be the
                // results.
                None => self.finish = Some(self.inits.clone()),
                Some(true) => {}
            }
            self.runs = 1;
        }
        let body = AbstractDiGraphFrame::new(self.stage, self.env, self.body, self.entry.clone());
        Ok(FrameEffect::Push {
            parent: self,
            child: body.into(),
        })
    }

    fn resume_done_into(
        self,
        _interp: &mut I,
    ) -> Result<FrameEffect<Self, Self::Completion, F>, E> {
        Err(bad_completion("a for graph finished without its yields"))
    }

    fn resume_into(
        mut self,
        completion: Self::Completion,
        interp: &mut I,
    ) -> Result<FrameEffect<Self, Self::Completion, F>, E> {
        let AbstractCompletion::Finished(Some(yielded)) = completion else {
            return Err(bad_completion(
                "a for graph finished in a way that a graph cannot",
            ));
        };
        let step = interp.env_read(self.env, self.step)?;
        let next = self
            .index()?
            .loop_step(&step)
            .ok_or_else(|| E::from(InterpreterError::LoopStepOverflow))?;
        let end = interp.env_read(self.env, self.end)?;
        // A run can be the last run unless the analysis knows that another
        // run follows.
        let (last, again) = match next.loop_condition(&end) {
            Some(false) => (true, false),
            Some(true) => (false, true),
            None => (true, true),
        };
        if last {
            join_into(interp, &mut self.finish, yielded.clone(), 0)?;
        }
        if !again {
            return Ok(FrameEffect::Complete(AbstractCompletion::Finished(
                self.finish,
            )));
        }
        let next_entry = self.next_entry(next, &yielded);
        let joined = interp.analysis_merge(&self.entry, &next_entry, self.runs)?;
        if joined == self.entry {
            return Ok(FrameEffect::Complete(AbstractCompletion::Finished(
                self.finish,
            )));
        }
        self.entry = joined;
        self.runs += 1;
        if self.runs > interp.max_iterations() {
            return Err(E::from(InterpreterError::FixpointDiverged));
        }
        Ok(FrameEffect::Continue(self))
    }
}

// ===========================================================================
// while
// ===========================================================================

/// Push a frame that runs the loop graph until its stop flag is true or its
/// facts stop changing.
impl<I, T> Interpretable<I, ForwardEval> for While<T>
where
    I: SparseForwardInterp,
    I::Value: BranchCondition + PartialEq,
    I::Error: From<InterpreterError> + From<GraphScfError<T>>,
    I::Frame: From<AbstractGraphScfWhileFrame<I::Value, I::Error, T>>,
    T: CompileTimeValue,
{
    fn interpret(&self, interp: &mut I) -> Result<I::Effect, I::Error> {
        let inputs = interp.read_many(&self.inputs)?;
        let frame = AbstractGraphScfWhileFrame::new(
            interp.stage(),
            interp.index(),
            self.body,
            inputs,
            self.results.len(),
            self.shape_check(interp.statement()),
        );
        Ok(SparseForwardEffect::Push {
            frame: frame.into(),
            results: result_slots(&self.results),
        })
    }
}

/// Run the graph of a `while` and join the carried values of each run that
/// can stop.
///
/// The graph can run any number of times, so the facts at its ports join the
/// inputs with the yields of every earlier run. The frame stops when a run
/// yields a true stop flag or leaves the facts at the ports unchanged.
pub struct AbstractGraphScfWhileFrame<V, E, T> {
    stage: CompileStage,
    env: EnvIndex,
    body: DiGraph,
    /// Hold the facts at the ports of the next run: the carried values, then
    /// the captures.
    entry: Product<V>,
    /// Count the edge ports, which come before the captures.
    carried: usize,
    results: Option<Product<V>>,
    runs: usize,
    done: bool,
    /// Hold the shape check until the first step runs it.
    check: Option<ShapeCheck>,
    _marker: PhantomData<fn() -> (E, T)>,
}

impl<V, E, T> AbstractGraphScfWhileFrame<V, E, T> {
    /// Build a frame whose first run receives `inputs`. The first `carried`
    /// inputs fill the edge ports. The first step runs `check`.
    pub fn new(
        stage: CompileStage,
        env: EnvIndex,
        body: DiGraph,
        inputs: Product<V>,
        carried: usize,
        check: ShapeCheck,
    ) -> Self {
        Self {
            stage,
            env,
            body,
            entry: inputs,
            carried,
            results: None,
            runs: 0,
            done: false,
            check: Some(check),
            _marker: PhantomData,
        }
    }
}

impl<I, F, V, E, T> Frame<I, F> for AbstractGraphScfWhileFrame<V, E, T>
where
    I: ForwardDataflowFrameEngine<Value = V, Error = E>,
    F: From<AbstractDiGraphFrame<V, E>>,
    V: Clone + PartialEq + Lattice + BranchCondition,
    E: From<InterpreterError> + From<GraphScfError<T>>,
{
    type Completion = AbstractCompletion<V>;

    fn step_into(mut self, interp: &mut I) -> Result<FrameEffect<Self, Self::Completion, F>, E> {
        if let Some(check) = self.check.take() {
            check_shapes::<I, E, T>(interp, self.stage, &check)?;
        }
        if self.done {
            return Ok(FrameEffect::Complete(AbstractCompletion::Finished(
                self.results,
            )));
        }
        let body = AbstractDiGraphFrame::new(self.stage, self.env, self.body, self.entry.clone());
        Ok(FrameEffect::Push {
            parent: self,
            child: body.into(),
        })
    }

    fn resume_done_into(
        self,
        _interp: &mut I,
    ) -> Result<FrameEffect<Self, Self::Completion, F>, E> {
        Err(bad_completion("a while graph finished without its yields"))
    }

    fn resume_into(
        mut self,
        completion: Self::Completion,
        interp: &mut I,
    ) -> Result<FrameEffect<Self, Self::Completion, F>, E> {
        let AbstractCompletion::Finished(Some(values)) = completion else {
            return Err(bad_completion(
                "a while graph finished in a way that a graph cannot",
            ));
        };
        let mut yielded = values.into_iter();
        let stop = yielded
            .next()
            .ok_or_else(|| bad_completion::<E>("a while graph yields no stop flag"))?
            .is_truthy();
        let carried: Product<V> = yielded.collect();
        // The captures stay the same in every run, so the next run receives
        // them again.
        let captures = self.entry.iter().skip(self.carried).cloned();
        let next: Product<V> = carried.iter().cloned().chain(captures).collect();
        self.runs += 1;
        if stop != Some(false) {
            join_into(interp, &mut self.results, carried, self.runs)?;
        }
        let entry = interp.analysis_merge(&self.entry, &next, self.runs)?;
        self.done = stop == Some(true) || entry == self.entry;
        self.entry = entry;
        if !self.done && self.runs > interp.max_iterations() {
            return Err(E::from(InterpreterError::FixpointDiverged));
        }
        Ok(FrameEffect::Continue(self))
    }
}
