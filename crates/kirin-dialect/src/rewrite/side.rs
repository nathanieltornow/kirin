//! Collect what one side of a rewrite rule needs.

use std::collections::BTreeSet;

use proc_macro2::TokenStream;
use quote::format_ident;
use syn::Ident;

/// Hold one value of a rule, with its type if the definition names a variant of the language type.
pub struct Value {
    pub name: Ident,
    pub ty: Option<Ident>,
}

/// Collect the code of one side of a rule, with one line for each statement.
#[derive(Default)]
pub struct Side {
    pub lines: Vec<TokenStream>,
    /// Hold each variable of the pattern, with its type.
    pub variables: Vec<Value>,
    /// Hold a variable once for each place that uses it.
    pub uses: Vec<Ident>,
    /// Hold the struct of each statement.
    pub structs: BTreeSet<Ident>,
    count: usize,
}

impl Side {
    /// Start the right side of a rule whose left side is `pattern`.
    pub fn after(pattern: &Side) -> Self {
        let variables = pattern.variables.iter().map(|variable| Value {
            name: variable.name.clone(),
            ty: variable.ty.clone(),
        });
        Self {
            variables: variables.collect(),
            ..Self::default()
        }
    }

    /// Return the type of the variable `name`, or `None` if the pattern has no such variable.
    pub fn variable(&self, name: &Ident) -> Option<Option<Ident>> {
        let found = self
            .variables
            .iter()
            .find(|variable| variable.name == *name);
        found.map(|variable| variable.ty.clone())
    }

    pub fn fresh(&mut self, count: usize) -> Vec<Ident> {
        let first = self.count;
        self.count += count;
        let names = first..self.count;
        names
            .map(|index| format_ident!("__value_{index}"))
            .collect()
    }
}
