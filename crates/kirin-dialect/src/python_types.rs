//! Compute the types that a Python form of a statement needs.

use std::collections::BTreeSet;

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, Ident, Result};

use crate::statement::Field;
use crate::syntax::*;

impl Dialect {
    /// Return the type of each result that depends on a type variable, and add an operand to `binds` for each variable that the lowering needs. The set holds the names of these variables.
    pub fn open_results(
        &self,
        statement: &Statement,
        binds: &mut Vec<TokenStream>,
    ) -> Result<(Vec<TokenStream>, BTreeSet<String>)> {
        let mut types = Vec::new();
        let mut used = self.shared_variables(statement);
        for field in statement.fields() {
            let Field::Result(name, ty) = field else {
                continue;
            };
            if ty.list {
                continue;
            }
            let Some(value) = self.value_type(statement, ty, &TokenStream::new()) else {
                let message = format!(
                    "Nothing gives the result `{name}` a type in Python. Put `#[python(skip)]` on the statement."
                );
                return Err(Error::new(name.span(), message));
            };
            if statement.has_variable(ty) {
                types.push(quote! { #name = #value });
                used.append(&mut ty.names());
            }
        }
        for var in &statement.vars {
            if !used.contains(&var.to_string()) {
                continue;
            }
            let operand = statement
                .operands()
                .find(|(_, ty)| ty.name.as_ref() == Some(var));
            let Some((operand, _)) = operand else {
                let message = format!(
                    "No operand gives `{var}` a type in Python. Put `#[python(skip)]` on the statement."
                );
                return Err(Error::new(var.span(), message));
            };
            binds.push(quote! { #var = #operand });
        }
        Ok((types, used))
    }

    /// Return each type variable that two single operands share. The first operand then decides the type of the second one.
    fn shared_variables(&self, statement: &Statement) -> BTreeSet<String> {
        let is_shared = |var: &&Ident| {
            let single = |ty: &ValueType| !ty.list && ty.name.as_ref() == Some(*var);
            statement.operands().filter(|(_, ty)| single(ty)).count() > 1
        };
        let shared = statement.vars.iter().filter(is_shared);
        shared.map(ToString::to_string).collect()
    }

    /// Return the type of each operand that the lowering checks. `open` holds the type variables that an operand decides.
    ///
    /// A type that depends on a `const` value or on a list has no entry, so only the type rule checks it.
    pub fn needs(&self, statement: &Statement, open: &BTreeSet<String>) -> Vec<TokenStream> {
        let known = statement.operands().filter(|(_, ty)| {
            let names = ty.names();
            let mut vars = statement.vars.iter();
            !statement.depends_on_values(ty)
                && vars
                    .all(|var| !names.contains(&var.to_string()) || open.contains(&var.to_string()))
        });
        known
            .filter_map(|(name, ty)| {
                let value = self.value_type(statement, ty, &TokenStream::new())?;
                Some(quote! { #name = #value })
            })
            .collect()
    }

    /// Return the type of each operand that has the same type in every use of the statement.
    pub fn accepts(&self, statement: &Statement) -> Vec<TokenStream> {
        let fixed = statement.operands().filter(|(_, ty)| {
            !ty.list && !statement.depends_on_values(ty) && !statement.has_variable(ty)
        });
        fixed
            .filter_map(|(name, ty)| {
                let value = self.value_type(statement, ty, &TokenStream::new())?;
                Some(quote! { #name = #value })
            })
            .collect()
    }
}

impl Statement {
    /// Return true if `ty` names a `const` value or an operand of the statement.
    fn depends_on_values(&self, ty: &ValueType) -> bool {
        let names = ty.names();
        self.fields().iter().any(|field| match field {
            Field::Const(name, _) => names.contains(&name.to_string()),
            Field::Operand(name, _) => names.contains(&name.to_string()),
            _ => false,
        })
    }
}
