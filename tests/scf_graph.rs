//! Test the graph-bodied statements of `kirin_scf::graph` in a small language.
//!
//! The tests use `GraphScfLanguage` from `kirin-test-languages`. They check
//! that programs survive a print and parse round trip. They also run constant
//! propagation through the sparse forward engine on each statement.

use kirin::prelude::*;
use kirin_arith::ArithType;
use kirin_constprop::{ConstPropContext, ConstPropValue};
use kirin_interpreter::{
    AbstractBlockFrame, AbstractCallFrame, AbstractDiGraphFrame, Frame, InterpreterError,
    SameStageLinker, SparseForwardInterpreter, expect_single,
};
use kirin_scf::graph::GraphScfError;
use kirin_scf::{AbstractGraphScfForFrame, AbstractGraphScfIfFrame, AbstractGraphScfWhileFrame};
use kirin_test_languages::GraphScfLanguage;

/// Hold every frame that the analysis of this language can push.
#[derive(Frame)]
enum AnalysisFrame<V, E> {
    Block(AbstractBlockFrame<V, E>),
    Call(AbstractCallFrame<V, E>),
    DiGraph(AbstractDiGraphFrame<V, E>),
    If(AbstractGraphScfIfFrame<V, E, ArithType>),
    For(AbstractGraphScfForFrame<V, E, ArithType>),
    While(AbstractGraphScfWhileFrame<V, E, ArithType>),
    BlockIf(kirin_scf::AbstractScfIfFrame<V, E>),
    BlockFor(kirin_scf::AbstractScfForFrame<V, E>),
}

#[derive(Debug)]
#[allow(dead_code)]
enum TestError {
    Core(InterpreterError),
    Verify(GraphScfError<ArithType>),
    DivisionByZero,
}

impl From<GraphScfError<ArithType>> for TestError {
    fn from(error: GraphScfError<ArithType>) -> Self {
        Self::Verify(error)
    }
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

// ===========================================================================
// Verifier
// ===========================================================================

/// Return each graph statement of `stage` with its id, found through the
/// parent of each graph.
fn graph_statements(
    stage: &L,
) -> Vec<(
    Statement,
    &kirin_scf::graph::StructuredControlFlow<ArithType>,
)> {
    let mut statements: Vec<Statement> = Vec::new();
    for statement in stage
        .digraph_arena()
        .iter()
        .filter_map(|graph| graph.parent())
    {
        if !statements.contains(&statement) {
            statements.push(statement);
        }
    }
    statements
        .into_iter()
        .filter_map(
            |statement| match statement.expect_info(stage).definition() {
                GraphScfLanguage::Graph(op) => Some((statement, op)),
                _ => None,
            },
        )
        .collect()
}

/// Parse a function `@f(i64, i64) -> i64` with the graph `body` and return the
/// verifier errors of its graph statements.
fn verify_errors(body: &str) -> Vec<(Statement, GraphScfError<ArithType>)> {
    let source = format!(
        "stage @test fn @f(i64, i64) -> i64;\nspecialize @test fn @f(i64, i64) -> i64 digraph ^g(%c: i64, %x: i64) {{\n{body}\n}}\n"
    );
    let mut program: Program<L> = Program::new();
    ParseProgramText::parse(&mut program, &source).expect("program parses");
    let mut errors = Vec::new();
    for stage in program.stages() {
        for (statement, op) in graph_statements(stage) {
            if let Err(error) = op.verify(stage, statement) {
                errors.push((statement, error));
            }
        }
    }
    errors
}

/// Assert that the verifier reports exactly one error for `body`, that the
/// error names the broken statement in its message, and return the error.
fn single_error(body: &str) -> GraphScfError<ArithType> {
    let mut errors = verify_errors(body);
    assert_eq!(errors.len(), 1, "{errors:?}");
    let (statement, error) = errors.pop().unwrap();
    let message = error.to_string();
    assert!(message.starts_with(&format!("{statement:?} ")), "{message}");
    error
}

#[test]
fn verifier_accepts_the_valid_program() {
    let program = parse();
    let mut count = 0;
    for stage in program.stages() {
        for (statement, op) in graph_statements(stage) {
            op.verify(stage, statement).expect("valid statement");
            count += 1;
        }
    }
    assert_eq!(count, 6);
}

#[test]
fn verifier_rejects_if_arms_with_different_ports() {
    let error = single_error(
        "%r = graph.if %c (%x) then digraph ^t(%a: i64) { yield %a; } else digraph ^e(%a: f64) { %z = constant 0 -> i64; yield %z; } -> i64;\nyield %r;",
    );
    assert!(
        matches!(error, GraphScfError::ArmPortsDiffer { .. }),
        "{error:?}"
    );
}

#[test]
fn verifier_rejects_if_arms_whose_ports_differ_from_the_inputs() {
    let error = single_error(
        "%r = graph.if %c (%x, %x) then digraph ^t(%a: i64) { yield %a; } else digraph ^e(%a: i64) { yield %a; } -> i64;\nyield %r;",
    );
    assert!(
        matches!(
            error,
            GraphScfError::PortCount {
                expected: 2,
                actual: 1,
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn verifier_rejects_if_arms_with_the_wrong_yield_count() {
    let error = single_error(
        "%r = graph.if %c (%x) then digraph ^t(%a: i64) { yield %a, %a; } else digraph ^e(%a: i64) { yield %a, %a; } -> i64;\nyield %r;",
    );
    assert!(
        matches!(
            error,
            GraphScfError::YieldCount {
                expected: 1,
                actual: 2,
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn verifier_rejects_a_for_graph_without_an_index_port() {
    let error = single_error(
        "%one = constant 1 -> i64;\n%r = graph.for %c..%x step %one () do digraph ^b() { %z = constant 0 -> i64; yield %z; } -> i64;\nyield %r;",
    );
    assert!(
        matches!(error, GraphScfError::MissingIndexPort { .. }),
        "{error:?}"
    );
}

#[test]
fn verifier_rejects_a_for_index_port_of_the_wrong_type() {
    let error = single_error(
        "%one = constant 1 -> i64;\n%r = graph.for %c..%x step %one (%x) do digraph ^b(%i: f64, %acc: i64) { yield %acc; } -> i64;\nyield %r;",
    );
    assert!(
        matches!(
            error,
            GraphScfError::IndexPortType {
                expected: ArithType::I64,
                actual: ArithType::F64,
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn verifier_rejects_a_for_graph_whose_edge_ports_differ_from_the_results() {
    // The graph puts the carried value in a capture, so it has only the index
    // as an edge port.
    let error = single_error(
        "%one = constant 1 -> i64;\n%r = graph.for %c..%x step %one (%x) do digraph ^b(%i: i64) capture(%acc: i64) { yield %acc; } -> i64;\nyield %r;",
    );
    assert!(
        matches!(
            error,
            GraphScfError::EdgePortCount {
                expected: 2,
                actual: 1,
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn verifier_rejects_a_for_graph_whose_ports_differ_from_the_inputs() {
    let error = single_error(
        "%one = constant 1 -> i64;\n%r = graph.for %c..%x step %one (%x, %x) do digraph ^b(%i: i64, %acc: i64) { yield %acc; } -> i64;\nyield %r;",
    );
    assert!(
        matches!(
            error,
            GraphScfError::PortCount {
                expected: 3,
                actual: 2,
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn verifier_rejects_a_for_graph_with_the_wrong_yield_count() {
    let error = single_error(
        "%one = constant 1 -> i64;\n%r = graph.for %c..%x step %one (%x) do digraph ^b(%i: i64, %acc: i64) { yield %acc, %i; } -> i64;\nyield %r;",
    );
    assert!(
        matches!(
            error,
            GraphScfError::YieldCount {
                expected: 1,
                actual: 2,
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn verifier_rejects_a_while_graph_without_a_stop_flag() {
    let error = single_error("graph.while (%x) do digraph ^b(%v: i64) { yield; };\nyield %x;");
    assert!(
        matches!(error, GraphScfError::MissingStopFlag { .. }),
        "{error:?}"
    );
}

#[test]
fn verifier_rejects_a_while_graph_with_the_wrong_yield_count() {
    // The graph yields a carried value and no stop flag before it.
    let error = single_error(
        "%r = graph.while (%x) do digraph ^b(%v: i64) { yield %v; } -> i64;\nyield %r;",
    );
    assert!(
        matches!(
            error,
            GraphScfError::YieldCount {
                expected: 2,
                actual: 1,
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn verifier_rejects_a_while_graph_whose_ports_differ_from_the_inputs() {
    let error = single_error(
        "%r = graph.while (%x, %c) do digraph ^b(%v: i64) { yield %v, %v; } -> i64;\nyield %r;",
    );
    assert!(
        matches!(
            error,
            GraphScfError::PortCount {
                expected: 2,
                actual: 1,
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn verifier_rejects_a_while_graph_whose_edge_ports_differ_from_the_results() {
    let error = single_error(
        "%r = graph.while (%x, %c) do digraph ^b(%v: i64, %w: i64) { yield %v, %v; } -> i64;\nyield %r;",
    );
    assert!(
        matches!(
            error,
            GraphScfError::EdgePortCount {
                expected: 1,
                actual: 2,
                ..
            }
        ),
        "{error:?}"
    );
}

// ===========================================================================
// The frames run the shape checks
// ===========================================================================

/// Run constant propagation on `@f` of a program with the graph `body`, as
/// [`verify_errors`] builds it. Return the one graph statement of `@f` and the
/// analysis error.
fn analysis_error(body: &str) -> (Statement, GraphScfError<ArithType>) {
    let source = format!(
        "stage @test fn @f(i64, i64) -> i64;\nspecialize @test fn @f(i64, i64) -> i64 digraph ^g(%c: i64, %x: i64) {{\n{body}\n}}\n"
    );
    let mut program: Program<L> = Program::new();
    ParseProgramText::parse(&mut program, &source).expect("program parses");
    let statements: Vec<Statement> = program
        .stages()
        .flat_map(|stage| {
            graph_statements(stage)
                .into_iter()
                .map(|(statement, _)| statement)
        })
        .collect();
    let &[statement] = statements.as_slice() else {
        panic!("expected one graph statement, found {statements:?}");
    };
    let engine: Engine<'_> = SparseForwardInterpreter::new(&program).with_linker(SameStageLinker);
    let args = [ConstPropValue::Const(1), ConstPropValue::Const(5)];
    match engine.analyze_by_name("test", "f", args) {
        Ok(_) => panic!("the analysis runs a malformed statement"),
        Err(TestError::Verify(error)) => (statement, error),
        Err(error) => panic!("expected a verify error, got {error:?}"),
    }
}

/// Check that a `graph.if` whose arms yield too many values fails before its
/// arm runs, although the condition picks one arm.
#[test]
fn analysis_rejects_a_malformed_if() {
    let (statement, error) = analysis_error(
        "%r = graph.if %c (%x) then digraph ^t(%a: i64) { yield %a, %a; } else digraph ^e(%a: i64) { yield %a, %a; } -> i64;\nyield %r;",
    );
    assert!(
        matches!(error, GraphScfError::YieldCount { statement: s, expected: 1, actual: 2, .. } if s == statement),
        "{error:?}"
    );
    assert!(
        error.to_string().starts_with(&format!("{statement:?} ")),
        "{error}"
    );
}

/// Check that a `graph.for` without an index port fails, although its bound
/// lets it run zero times.
#[test]
fn analysis_rejects_a_malformed_for() {
    let (statement, error) = analysis_error(
        "%one = constant 1 -> i64;\n%r = graph.for %x..%c step %one () do digraph ^b() { %z = constant 0 -> i64; yield %z; } -> i64;\nyield %r;",
    );
    assert_eq!(error, GraphScfError::MissingIndexPort { statement });
    assert!(
        error.to_string().starts_with(&format!("{statement:?} ")),
        "{error}"
    );
}

#[test]
fn analysis_rejects_a_malformed_while() {
    let (statement, error) =
        analysis_error("graph.while (%x) do digraph ^b(%v: i64) { yield; };\nyield %x;");
    assert_eq!(error, GraphScfError::MissingStopFlag { statement });
    assert!(
        error.to_string().starts_with(&format!("{statement:?} ")),
        "{error}"
    );
}
