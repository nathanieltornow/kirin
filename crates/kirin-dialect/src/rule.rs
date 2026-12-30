//! Generate the type rule of one statement from its definition.

use std::collections::BTreeSet;

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, Ident, Result};

use crate::statement::Field;
use crate::syntax::*;

impl Dialect {
    /// Return the checks in the order in which they run: the conditions, the types of the values, then the blocks.
    ///
    /// If a condition fails, the rule stops, because a type can depend on what the condition promises.
    pub fn rule(&self, statement: &Statement) -> Result<TokenStream> {
        let variables = statement.vars.iter().map(|var| statement.bind(var));
        let conditions = statement.conditions();
        let stop = (!conditions.is_empty()).then(|| {
            quote! {
                #[allow(unused_imports)]
                use ::kirin_verify::VerifyType as _;
                let mut holds = true;
                #(#conditions)*
                if !holds {
                    return;
                }
            }
        });
        let open = self.open_types(statement);
        let bodies = statement.bodies.iter();
        let blocks = bodies
            .map(|body| self.block(statement, body))
            .collect::<Result<Vec<_>>>()?;
        Ok(quote! {
            #(#variables)*
            #stop
            checker.declared(self.value_types());
            #open
            #(#blocks)*
        })
    }

    /// Return the checks of the values whose type depends on a type variable.
    fn open_types(&self, statement: &Statement) -> TokenStream {
        let checks = statement.fields().into_iter().filter_map(|field| {
            let (name, ty, method) = match field {
                Field::Operand(name, ty) => (name.clone(), ty, quote! { expect }),
                Field::Result(name, ty) => (name, ty, quote! { exact }),
                _ => return None,
            };
            if !statement.has_variable(ty) {
                return None;
            }
            let expected = self.value_type(statement, ty, &quote! { self. })?;
            let values = values(&name, ty);
            let check = quote! {
                for value in #values {
                    checker.#method(value, #expected);
                }
            };
            Some(statement.with_variables(&ty.names(), check))
        });
        quote! { #(#checks)* }
    }

    /// Return the check of the arguments and the yields of one block.
    fn block(&self, statement: &Statement, body: &Body) -> Result<Option<TokenStream>> {
        let Some(signature) = &body.signature else {
            return Ok(None);
        };
        let name = &body.name;
        let mut variables = BTreeSet::new();
        let mut sides = Vec::new();
        for entries in [&signature.takes, &signature.gives] {
            let mut seen_value = false;
            let mut slots = Vec::new();
            for entry in entries {
                if let Some((value, ty)) = statement.value_named(entry) {
                    seen_value = true;
                    let values = values(&value, ty);
                    slots.push(quote! {
                        slots.extend(#values.into_iter().map(::kirin_verify::Slot::Value));
                    });
                    continue;
                }
                if signature.repeats && seen_value {
                    let message = "In a `loop`, write the types before the values.";
                    return Err(Error::new(name.span(), message));
                }
                let Some(ty) = self.value_type(statement, entry, &quote! { self. }) else {
                    let message = "Name a type, an operand or a result in a block signature.";
                    return Err(Error::new(name.span(), message));
                };
                if entry.list {
                    let message = "A block signature takes single types and the names of lists.";
                    return Err(Error::new(name.span(), message));
                }
                variables.append(&mut entry.names());
                slots.push(quote! { slots.push(::kirin_verify::Slot::Type(#ty)); });
            }
            sides.push(quote! { { let mut slots = Vec::new(); #(#slots)* slots } });
        }
        let method = match signature.repeats {
            true => quote! { loop_block },
            false => quote! { block },
        };
        let check = quote! { checker.#method(self.#name, #(#sides),*); };
        Ok(Some(statement.with_variables(&variables, check)))
    }
}

impl Statement {
    /// Return the `let` that finds the type of `var` in the program: the type of the first result that has the variable, or else of the first operand.
    fn bind(&self, var: &Ident) -> TokenStream {
        let (mut results, mut operands) = (Vec::new(), Vec::new());
        for field in self.fields() {
            match field {
                Field::Result(name, ty) if ty.name.as_ref() == Some(var) => {
                    results.push(values(&name, ty));
                }
                Field::Operand(name, ty) if ty.name.as_ref() == Some(var) => {
                    operands.push(values(name, ty));
                }
                _ => {}
            }
        }
        let all = results.iter().chain(&operands);
        quote! {
            #[allow(non_snake_case)]
            let #var = [#(#all),*].into_iter().flatten().next().map(|value| checker.ty(value));
        }
    }

    /// Run `check` with each type variable in `names`. A variable has no type if its lists are empty, and then nothing needs the check.
    pub fn with_variables(&self, names: &BTreeSet<String>, check: TokenStream) -> TokenStream {
        let is_used = |var: &&Ident| names.contains(&var.to_string());
        let vars: Vec<_> = self.vars.iter().filter(is_used).collect();
        match vars.is_empty() {
            true => check,
            false => quote! {
                #[allow(non_snake_case)]
                if let (#(Some(#vars),)*) = (#(&#vars,)*) { #check }
            },
        }
    }
}

/// Return an expression for the SSA values in the field `name`.
fn values(name: &Ident, ty: &ValueType) -> TokenStream {
    let value = quote! { ::kirin::prelude::SSAValue };
    match ty.list {
        true => quote! { self.#name.iter().map(|&value| value.into()).collect::<Vec<#value>>() },
        false => quote! { Vec::<#value>::from([self.#name.into()]) },
    }
}
