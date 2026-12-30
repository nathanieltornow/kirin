//! Hold the parts of a `rewrite` block.

use std::collections::BTreeSet;

use proc_macro2::Span;
use syn::{Attribute, Ident, TypeParamBound};

/// Hold a list of rewrite rules, such as `rewrite cancel { x(x(q)) => q; }`.
pub struct RewriteBlock {
    pub docs: Vec<Attribute>,
    pub name: Ident,
    /// Hold the type parameter that stands for the language, with its bounds.
    pub language: Ident,
    pub bounds: Vec<TypeParamBound>,
    pub rules: Vec<RewriteRule>,
}

/// Replace each value that `pattern` gives by the value of `results` at the same position.
pub struct RewriteRule {
    pub pattern: Term,
    pub results: Vec<Term>,
}

/// Hold one side of a rewrite rule, or a part of it.
pub enum Term {
    /// Hold the place of `_`, which matches any value.
    Any(Span),
    Variable(Ident),
    /// Hold the keyword of a statement, or the name of a Rust function, with its operands. A term that gives several values fills several operands.
    Call(Ident, Vec<Term>),
}

impl Term {
    pub fn span(&self) -> Span {
        match self {
            Term::Any(span) => *span,
            Term::Variable(name) | Term::Call(name, _) => name.span(),
        }
    }

    /// Add each name that the term calls to `names`.
    pub fn calls(&self, names: &mut BTreeSet<Ident>) {
        if let Term::Call(name, terms) = self {
            names.insert(name.clone());
            terms.iter().for_each(|term| term.calls(names));
        }
    }
}
