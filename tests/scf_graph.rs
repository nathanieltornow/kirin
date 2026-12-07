//! Test the graph-bodied statements of `kirin_scf::graph` in a small language.
//!
//! The language holds graph-bodied functions, constants, arithmetic,
//! comparisons and the three graph statements. The tests check that programs
//! survive a print and parse round trip. They also run constant propagation
//! through the sparse forward engine on each statement.

use kirin::prelude::*;
use kirin_arith::{Arith, ArithType, ArithValue};
use kirin_cmp::Cmp;
use kirin_constant::Constant;
use kirin_constprop::{ConstPropContext, ConstPropValue};
use kirin_interpreter::{
    AbstractBlockFrame, AbstractCallFrame, AbstractDiGraphFrame, ForwardEval, Frame, Interpretable,
    InterpreterError, SameStageLinker, SparseForwardEffect, SparseForwardInterp,
    SparseForwardInterpreter, expect_single,
};
use kirin_scf::graph::{
    self, AbstractGraphScfForFrame, AbstractGraphScfIfFrame, AbstractGraphScfWhileFrame,
};

/// Define a function whose body is a dataflow graph. The graph's yields are
/// the return values.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint)]
#[kirin(builders, type = ArithType)]
#[chumsky(format = "fn {:name}{sig} {body:callable}")]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
struct GraphFunction {
    #[kirin(callable_body)]
    body: DiGraph,
    sig: Signature<ArithType>,
}

/// Give the function statement no effect: the engine enters the body through
/// the call protocol.
impl<I: SparseForwardInterp> Interpretable<I, ForwardEval> for GraphFunction {
    fn interpret(&self, _interp: &mut I) -> Result<I::Effect, I::Error> {
        Ok(SparseForwardEffect::Next)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Dialect, HasParser, PrettyPrint, Interpretable)]
#[kirin(builders, type = ArithType)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
enum GraphScfLanguage {
    #[wraps]
    Function(GraphFunction),
    #[wraps]
    Constant(Constant<ArithValue, ArithType>),
    #[wraps]
    Arith(Arith<ArithType>),
    #[wraps]
    Cmp(Cmp<ArithType>),
    #[wraps]
    Scf(graph::StructuredControlFlow<ArithType>),
    #[wraps]
    BlockScf(kirin_scf::StructuredControlFlow<ArithType>),
}

/// Hold every frame that the analysis of this language can push.
#[derive(Frame)]
enum AnalysisFrame<V, E> {
    Block(AbstractBlockFrame<V, E>),
    Call(AbstractCallFrame<V, E>),
    DiGraph(AbstractDiGraphFrame<V, E>),
    If(AbstractGraphScfIfFrame<V, E>),
    For(AbstractGraphScfForFrame<V, E>),
    While(AbstractGraphScfWhileFrame<V, E>),
    BlockIf(kirin_scf::AbstractScfIfFrame<V, E>),
    BlockFor(kirin_scf::AbstractScfForFrame<V, E>),
}

#[derive(Debug)]
#[allow(dead_code)]
enum TestError {
    Core(InterpreterError),
    DivisionByZero,
}

impl From<InterpreterError> for TestError {
    fn from(error: InterpreterError) -> Self {
        Self::Core(error)
    }
}

impl From<kirin_arith::interpreter::DivisionByZero> for TestError {
    fn from(_: kirin_arith::interpreter::DivisionByZero) -> Self {
        Self::DivisionByZero
    }
}

impl From<std::convert::Infallible> for TestError {
    fn from(never: std::convert::Infallible) -> Self {
        match never {}
    }
}

type L = StageInfo<GraphScfLanguage>;
type Value = ConstPropValue<i64>;
type Engine<'ir> = SparseForwardInterpreter<
    'ir,
    L,
    Value,
    TestError,
    SameStageLinker,
    ConstPropContext<i64>,
    AnalysisFrame<Value, TestError>,
>;

const PROGRAM: &str = r#"
stage @test fn @pick(i64, i64) -> i64;
stage @test fn @same(i64, i64) -> i64;
stage @test fn @sum(i64) -> i64;
stage @test fn @keep(i64) -> i64;
stage @test fn @once(i64) -> i64;
stage @test fn @countdown(i64) -> i64;

specialize @test fn @pick(i64, i64) -> i64 digraph ^g0(%c: i64, %x: i64) {
  %r = graph.if %c (%x) then digraph ^t0(%a: i64) {
    %one = constant 1 -> i64;
    %b = add %a, %one -> i64;
    yield %b;
  } else digraph ^e0(%a: i64) {
    %two = constant 2 -> i64;
    %b = add %a, %two -> i64;
    yield %b;
  } -> i64;
  yield %r;
}

specialize @test fn @same(i64, i64) -> i64 digraph ^g1(%c: i64, %x: i64) {
  %r = graph.if %c (%x) then digraph ^t1(%a: i64) {
    yield %a;
  } else digraph ^e1(%a: i64) {
    yield %a;
  } -> i64;
  yield %r;
}

specialize @test fn @sum(i64) -> i64 digraph ^g2(%n: i64) {
  %zero = constant 0 -> i64;
  %one = constant 1 -> i64;
  %ten = constant 10 -> i64;
  %r = graph.for %zero..%n step %one (%zero, %ten) do digraph ^b2(%i: i64, %acc: i64) capture(%k: i64) {
    %s = add %acc, %i -> i64;
    %t = add %s, %k -> i64;
    yield %t;
  } -> i64;
  yield %r;
}

specialize @test fn @keep(i64) -> i64 digraph ^g5(%n: i64) {
  %zero = constant 0 -> i64;
  %one = constant 1 -> i64;
  %seven = constant 7 -> i64;
  %ten = constant 10 -> i64;
  %r = graph.for %zero..%n step %one (%seven, %ten) do digraph ^b5(%i: i64, %acc: i64) capture(%k: i64) {
    yield %k;
  } -> i64;
  yield %r;
}

specialize @test fn @once(i64) -> i64 digraph ^g3(%x: i64) {
  %r = graph.while (%x) do digraph ^b3(%v: i64) {
    %stop = constant 1 -> i64;
    %one = constant 1 -> i64;
    %w = add %v, %one -> i64;
    yield %stop, %w;
  } -> i64;
  yield %r;
}

specialize @test fn @countdown(i64) -> i64 digraph ^g4(%x: i64) {
  %r = graph.while (%x) do digraph ^b4(%v: i64) {
    %one = constant 1 -> i64;
    %zero = constant 0 -> i64;
    %w = sub %v, %one -> i64;
    %stop = le %w, %zero -> i64;
    yield %stop, %w;
  } -> i64;
  yield %r;
}
"#;

fn parse() -> Program<L> {
    let mut program: Program<L> = Program::new();
    ParseProgramText::parse(&mut program, PROGRAM).expect("program parses");
    program
}

/// Run constant propagation on `function` and return the fact for its single
/// return value.
fn analyze(program: &Program<L>, function: &str, args: &[Value]) -> Value {
    let engine: Engine<'_> = SparseForwardInterpreter::new(program).with_linker(SameStageLinker);
    let analyzed = engine
        .analyze_by_name("test", function, args.iter().cloned())
        .expect("analysis succeeds");
    expect_single::<Value, TestError>(analyzed.response(analyzed.root()).unwrap_or_default())
        .expect("one return value")
}

#[test]
fn graph_statements_roundtrip() {
    kirin_test_utils::roundtrip::assert_program_roundtrip::<GraphScfLanguage>(PROGRAM);
}

/// Check that the graph keywords leave the block keywords free in one language.
#[test]
fn graph_and_block_statements_share_a_language() {
    let source = r#"
stage @test fn @mixed(i64, i64) -> i64;
specialize @test fn @mixed(i64, i64) -> i64 digraph ^g9(%c: i64, %x: i64) {
  %r = graph.if %c (%x) then digraph ^t9(%a: i64) {
    yield %a;
  } else digraph ^e9(%a: i64) {
    yield %a;
  } -> i64;
  %s = if %c then block ^bt() {
    yield %x;
  } else block ^be() {
    yield %r;
  } -> i64;
  yield %s;
}
"#;
    kirin_test_utils::roundtrip::assert_program_roundtrip::<GraphScfLanguage>(source);
}

#[test]
fn graph_statements_print_their_keywords() {
    let printed = parse().sprint();
    assert!(
        printed.contains("graph.if %c (%x) then digraph"),
        "{printed}"
    );
    assert!(
        printed.contains("graph.for %zero .. %n step %one (%zero, %ten) do digraph"),
        "{printed}"
    );
    assert!(printed.contains("graph.while (%x) do digraph"), "{printed}");
    assert!(printed.contains("capture(%k: i64)"), "{printed}");
}

#[test]
fn if_runs_the_known_arm() {
    let program = parse();
    let five = ConstPropValue::Const(5);
    assert_eq!(
        analyze(&program, "pick", &[ConstPropValue::Const(1), five.clone()]),
        ConstPropValue::Const(6)
    );
    assert_eq!(
        analyze(&program, "pick", &[ConstPropValue::Const(0), five]),
        ConstPropValue::Const(7)
    );
}

#[test]
fn if_joins_both_arms_for_an_unknown_condition() {
    let program = parse();
    let five = ConstPropValue::Const(5);
    assert_eq!(
        analyze(&program, "pick", &[ConstPropValue::Top, five.clone()]),
        ConstPropValue::Top
    );
    assert_eq!(
        analyze(&program, "same", &[ConstPropValue::Top, five]),
        ConstPropValue::Const(5)
    );
}

/// Check that a known bound decides whether the zero-run exit joins the
/// results, and that the capture reaches the runs.
#[test]
fn for_with_a_known_bound_decides_the_exit() {
    let program = parse();
    assert_eq!(
        analyze(&program, "keep", &[ConstPropValue::Const(3)]),
        ConstPropValue::Const(10)
    );
    assert_eq!(
        analyze(&program, "keep", &[ConstPropValue::Const(0)]),
        ConstPropValue::Const(7)
    );
    // If the bound is unknown, the loop can run zero times, so the inputs
    // join the yields.
    assert_eq!(
        analyze(&program, "keep", &[ConstPropValue::Top]),
        ConstPropValue::Top
    );
}

/// Check that a carried value that changes in each run rises to the top of
/// the lattice.
///
/// The engine joins the facts of every run into the same SSA values, so the
/// index port holds the join of all indices.
#[test]
fn for_joins_a_changing_carried_value() {
    let program = parse();
    assert_eq!(
        analyze(&program, "sum", &[ConstPropValue::Const(4)]),
        ConstPropValue::Top
    );
    assert_eq!(
        analyze(&program, "sum", &[ConstPropValue::Const(0)]),
        ConstPropValue::Const(0)
    );
}

#[test]
fn while_with_a_true_stop_flag_runs_once() {
    let program = parse();
    assert_eq!(
        analyze(&program, "once", &[ConstPropValue::Const(5)]),
        ConstPropValue::Const(6)
    );
}

/// Check that a loop whose carried value changes in each run reaches a
/// fixpoint.
#[test]
fn while_joins_the_runs_until_the_facts_stop_changing() {
    let program = parse();
    assert_eq!(
        analyze(&program, "countdown", &[ConstPropValue::Const(3)]),
        ConstPropValue::Top
    );
}
