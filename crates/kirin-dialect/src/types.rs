//! Turn the name of a type into a Rust expression.

use std::collections::BTreeSet;

use proc_macro2::{TokenStream, TokenTree};
use quote::{ToTokens, quote};
use syn::{Error, Ident, Result};

use crate::statement::Field;
use crate::syntax::*;

impl Dialect {
    /// Check the names in the types of `statement`: a `type` line gets one argument for each parameter, and the statement declares its type variables and uses each one.
    pub fn check_types(&self, statement: &Statement) -> Result<()> {
        let fields = statement.fields().into_iter();
        let mut types: Vec<_> = fields
            .filter_map(|field| match field {
                Field::Operand(_, ty) | Field::Result(_, ty) => Some(ty),
                _ => None,
            })
            .collect();
        for var in &statement.vars {
            if !types.iter().any(|ty| ty.name.as_ref() == Some(var)) {
                let message = format!("No operand and no result has the type `{var}`.");
                return Err(Error::new(var.span(), message));
            }
        }
        for signature in statement
            .bodies
            .iter()
            .filter_map(|body| body.signature.as_ref())
        {
            let entries = signature.takes.iter().chain(&signature.gives);
            types.extend(entries.filter(|entry| statement.value_named(entry).is_none()));
        }
        for ty in types {
            let Some(name) = &ty.name else { continue };
            let is_parameter = self
                .generics
                .type_params()
                .any(|param| param.ident == *name);
            if is_parameter && !statement.vars.contains(name) {
                let message = format!(
                    "`{name}` is the type of the whole language. Declare a type variable, as in `add<A>(left: A, right: A) -> A`."
                );
                return Err(Error::new(name.span(), message));
            }
            if let Some(alias) = self.alias(name)
                && alias.params.len() != ty.args.len()
            {
                let (params, args) = (alias.params.len(), ty.args.len());
                let message =
                    format!("`{name}` has {params} parameters and gets {args} arguments.");
                return Err(Error::new(name.span(), message));
            }
        }
        Ok(())
    }

    pub fn alias(&self, name: &syn::Ident) -> Option<&Alias> {
        self.aliases.iter().find(|alias| alias.name == *name)
    }

    /// Return the Rust expression for a type, or `None` for `_`.
    ///
    /// The expression reads the fields of `statement` that the arguments name, and `owner` is the text before each field, such as `self.`.
    pub fn value_type(
        &self,
        statement: &Statement,
        ty: &ValueType,
        owner: &TokenStream,
    ) -> Option<TokenStream> {
        let name = ty.name.as_ref()?;
        let args = &ty.args;
        let is_variable = |name: &Ident| statement.vars.contains(name);
        let value = match self.alias(name) {
            _ if is_variable(name) => quote! { #name.clone() },
            Some(Alias { params, value, .. }) if params.is_empty() => quote! { #value },
            Some(Alias { params, value, .. }) => {
                quote! { { let (#(#params,)*) = (#(#args,)*); #value } }
            }
            None => {
                let language = &self.ty;
                let args = (!args.is_empty()).then(|| quote! { (#(#args),*) });
                quote! { #language::#name #args }
            }
        };
        let mut names = BTreeSet::new();
        for arg in args {
            collect_names(arg.to_token_stream(), &mut names);
        }
        Some(statement.with_fields(&names, owner, value))
    }
}

impl ValueType {
    /// Return the type of the values that a `jump` passes: a list of any types.
    pub fn any_list() -> Self {
        Self {
            name: None,
            args: Vec::new(),
            list: true,
        }
    }

    /// Return each name that the type mentions.
    pub fn names(&self) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        names.extend(self.name.as_ref().map(ToString::to_string));
        for arg in &self.args {
            collect_names(arg.to_token_stream(), &mut names);
        }
        names
    }
}

impl Statement {
    /// Put `value` in a block that first copies each constant and each list that `names` holds.
    pub fn with_fields(
        &self,
        names: &BTreeSet<String>,
        owner: &TokenStream,
        value: TokenStream,
    ) -> TokenStream {
        let fields: Vec<_> = self
            .fields()
            .into_iter()
            .filter_map(|field| match field {
                Field::Const(name, _) => Some(name),
                Field::Operand(name, ty) if ty.list => Some(name),
                _ => None,
            })
            .filter(|name| names.contains(&name.to_string()))
            .collect();
        let is_used = |name: &&Ident| names.contains(&name.to_string());
        let vars: Vec<_> = self.vars.iter().filter(is_used).collect();
        match fields.is_empty() && vars.is_empty() {
            true => value,
            // The arguments can consume a value, so each type gets its own copy.
            false => {
                quote! { { #(#[allow(non_snake_case)] let #vars = #vars.clone();)* #(let #fields = #owner #fields.clone();)* #value } }
            }
        }
    }
}

/// Add each identifier in `tokens` to `names`.
pub fn collect_names(tokens: TokenStream, names: &mut BTreeSet<String>) {
    for token in tokens {
        match token {
            TokenTree::Ident(name) => {
                names.insert(name.to_string());
            }
            TokenTree::Group(group) => collect_names(group.stream(), names),
            _ => {}
        }
    }
}
