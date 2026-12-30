//! Hold the parts of a `dialect!` definition.

mod dialect;
mod rewrite;

pub use dialect::*;
pub use rewrite::{RewriteBlock, RewriteRule, Term};
