//! Check one statement or one value at a time.
//!
//! [`verify`](crate::verify) runs these rules on every statement of a stage. Run [`outer_reads`] first, because [`single_use`] assumes that no body reads a linear value of another body.

use std::collections::HashMap;

use kirin_ir::{Body, Dialect, GetInfo, HasCallableBody, SSAValue, Signature, Statement};
use kirin_ir::{StatementParent, Use};

use crate::{Checker, Verify, VerifyType, View, Violation};

type Found<L> = Vec<Violation<<L as Dialect>::Type>>;

/// Find each linear value that `statement`, or the `yield` of a graph that it owns, reads from another body.
pub fn outer_reads<L>(view: View<'_, L>, statement: Statement) -> Found<L>
where
    L: Dialect<Type: VerifyType>,
{
    let here = *statement.parent(view.stage());
    let mut reads: Vec<_> = view
        .operands(statement)
        .map(|operand| (operand, here))
        .collect();
    for graph in view.definition(statement).digraphs() {
        let yields = graph.expect_info(view.stage()).yields().iter();
        reads.extend(yields.map(|value| (*value, Some(StatementParent::DiGraph(*graph)))));
    }
    let outer =
        |(value, body): &(SSAValue, _)| view.ty(*value).is_linear() && view.home(*value) != *body;
    reads
        .into_iter()
        .filter(outer)
        .map(|(value, _)| Violation::OuterRead {
            value: view.named(value),
        })
        .collect()
}

/// Run the rule that `statement` states through [`Verify`].
pub fn statement<L>(view: View<'_, L>, statement: Statement) -> Found<L>
where
    L: Dialect<Type: VerifyType> + Verify<L::Type>,
{
    Checker::run(&view, statement, |checker| {
        view.definition(statement).verify(checker);
    })
}

/// Check that `statement` passes each target block one fitting value for each block argument.
///
/// The rule reads the passed values from [`BranchStatement`](kirin_ir::BranchStatement). If `BranchStatement` gives no list for a target, the target must have no arguments.
pub fn branch<L>(view: View<'_, L>, statement: Statement) -> Found<L>
where
    L: Dialect<Type: VerifyType> + Verify<L::Type>,
{
    let definition = view.definition(statement);
    Checker::run(&view, statement, |checker| {
        for (index, successor) in definition.successors().enumerate() {
            let passed = definition.successor_operands(index).unwrap_or_default();
            checker.flows(passed, &view.arguments(successor.target()));
        }
    })
}

/// Check the body of `function` against `signature`: the inputs have the parameter types, and each returned value fits its return type.
///
/// A terminator without a target block returns its operands, unless [`Verify::never_returns`] says that it stops the program. A directed graph returns its yields. Each block of the body needs a terminator. A definition without a callable body passes.
pub fn signature<L>(
    view: View<'_, L>,
    function: Statement,
    signature: &Signature<L::Type>,
) -> Found<L>
where
    L: Dialect<Type: VerifyType> + HasCallableBody + Verify<L::Type>,
{
    let Some(body) = view.definition(function).callable_body() else {
        return Vec::new();
    };
    let blocks = match body {
        Body::Block(block) => vec![block],
        Body::CFG(cfg) => cfg.blocks(view.stage()).collect(),
        Body::DiGraph(_) | Body::UnGraph(_) => Vec::new(),
    };
    let returns = |statement: &Statement| {
        let definition = view.definition(*statement);
        definition.successors().next().is_none() && !definition.never_returns()
    };
    let exits = blocks.iter().filter_map(|block| view.terminator(*block));
    let mut returned: Vec<Vec<SSAValue>> = exits
        .filter(returns)
        .map(|exit| view.operands(exit).collect())
        .collect();
    if let Body::DiGraph(graph) = body {
        returned.push(graph.expect_info(view.stage()).yields().to_vec());
    }
    let inputs: Vec<SSAValue> = body.inputs(view.stage()).into_iter().flatten().collect();
    Checker::run(&view, function, |checker| {
        for block in blocks {
            checker.ends(block);
        }
        if checker.arity(signature.params().len(), inputs.len()) {
            for (input, expected) in inputs.iter().zip(signature.params()) {
                checker.exact(*input, expected.clone());
            }
        }
        for values in returned {
            if checker.arity(signature.rets().len(), values.len()) {
                checker.declared(values.into_iter().zip(signature.rets().iter().cloned()));
            }
        }
    })
}

/// Check that every path uses `value` exactly once, if its type is linear.
///
/// A branch runs one of its targets, so the passes to different targets are on different paths.
pub fn single_use<L>(view: View<'_, L>, value: SSAValue) -> Option<Violation<L::Type>>
where
    L: Dialect<Type: VerifyType>,
{
    let ty = view.ty(value);
    if !ty.is_linear() {
        return None;
    }
    let (least, most) = path_uses(view, value);
    let uses = if most > 1 { most } else { least };
    (uses != 1).then(|| Violation::Uses {
        value: view.named(value),
        ty: ty.clone(),
        uses,
    })
}

/// Return the smallest and the largest number of uses of `value` on one path.
fn path_uses<L: Dialect>(view: View<'_, L>, value: SSAValue) -> (usize, usize) {
    let (mut least, mut most) = (0, 0);
    let mut reads: HashMap<Statement, usize> = HashMap::new();
    for user in view.uses(value) {
        match user {
            Use::StatementOperand { stmt, .. } => *reads.entry(*stmt).or_default() += 1,
            Use::DiGraphYield { .. } => (least, most) = (least + 1, most + 1),
        }
    }
    for (statement, reads) in reads {
        let definition = view.definition(statement);
        let targets = 0..definition.successors().count();
        let passes: Vec<usize> = targets
            .map(|index| {
                let passed = definition.successor_operands(index).unwrap_or_default();
                passed.iter().filter(|operand| **operand == value).count()
            })
            .collect();
        let always = reads - passes.iter().sum::<usize>();
        least += always + passes.iter().min().unwrap_or(&0);
        most += always + passes.iter().max().unwrap_or(&0);
    }
    (least, most)
}
