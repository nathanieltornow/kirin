use kirin_ir::{Dialect, GetInfo, InsertionPoint, SSAKind, SSAValue, StageInfo};

/// Tell whether some statement reads a result of the statement that defines `value`.
///
/// A rule can use this check to skip a statement that a rewrite already replaced and the cleanup has not erased yet.
pub fn is_read<L: Dialect>(stage: &StageInfo<L>, value: SSAValue) -> bool {
    let is_used = |value: SSAValue| !value.expect_info(stage).uses().is_empty();
    match *value.expect_info(stage).kind() {
        SSAKind::Result(owner, _) => owner.results(stage).any(|&result| is_used(result.into())),
        _ => is_used(value),
    }
}

/// Return the place right before the statement that defines `value`.
///
/// # Panics
///
/// This function panics if `value` is the argument of a block or a graph.
pub fn before<L: Dialect>(stage: &StageInfo<L>, value: SSAValue) -> InsertionPoint {
    match *value.expect_info(stage).kind() {
        SSAKind::Result(owner, _) => InsertionPoint::Before(owner),
        _ => panic!("no statement defines this value"),
    }
}
