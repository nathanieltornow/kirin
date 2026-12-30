use std::collections::HashMap;

use crate::Literal;

/// Hold what a global name of a Python function means to the lowering.
#[derive(Debug, Clone, PartialEq)]
pub enum Resolved {
    /// Hold the name of an operation, as [`Operation::name`](crate::Operation::name) gives it.
    Operation(String),
    Literal(Literal),
    /// Hold the name of a function that the lowering already added to the [`Functions`](crate::Functions).
    Function(String),
}

/// Look up the names that a Python function reads from outside its body.
pub trait Resolver {
    /// Resolve a dotted path, such as `["math", "pi"]` for `math.pi`.
    fn resolve(&self, path: &[&str]) -> Option<Resolved>;
}

/// Look up dotted paths as text, such as `math.pi`.
impl Resolver for HashMap<String, Resolved> {
    fn resolve(&self, path: &[&str]) -> Option<Resolved> {
        self.get(&path.join(".")).cloned()
    }
}
