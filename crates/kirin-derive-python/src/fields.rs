//! Generate the value of each field of a statement.

use kirin_derive_toolkit::ir::fields::{Collection, FieldCategory};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Expr, Ident};

use crate::operation::{Field, Operation};

impl Operation<'_> {
    /// Put `value` in a block that names the types in `bind`.
    fn with_types(&self, value: &TokenStream) -> TokenStream {
        let lets = self.attr.bind.iter().map(|(name, _)| {
            let local = format_ident!("__type_of_{}", name);
            quote! {
                #[allow(non_snake_case, unused_variables)]
                let #name = #local.clone();
            }
        });
        quote! { { #(#lets)* #value } }
    }

    /// Generate the `let` of an operand, a block or a plain value.
    pub fn input(&self, field: &Field) -> TokenStream {
        let name = field.ident.as_ref().expect("checked in `new`");
        if let Some(value) = entry(&self.attr.set, field) {
            return quote! { let #name = #value; };
        }
        if let Some(value) = entry(&self.attr.infer, field) {
            let ty = field.value_type();
            let message =
                format!("The types of the arguments do not give the statement its value `{name}`.");
            let value =
                self.with_types(&quote! { (|| -> ::std::option::Option<#ty> { Some(#value) })() });
            return quote! {
                let #name: #ty = #value.ok_or_else(|| ::kirin_python::LowerError::new(#message))?;
            };
        }
        if let Some(default) = field.default_value() {
            let default = default.to_expr();
            return quote! { let #name = #default; };
        }
        if field.category() == FieldCategory::Block {
            return quote! { let #name = __call.block()?; };
        }
        let index = self.index(name).expect("the other inputs are parameters");
        if field.category() == FieldCategory::Value {
            let ty = field.value_type();
            return quote! { let #name: #ty = __call.value(#index)?; };
        }
        let needed = entry(&self.attr.needs, field).or(entry(&self.attr.accepts, field));
        let needed = match needed {
            Some(ty) => self.with_types(&quote! { Some(#ty) }),
            None => quote! { None },
        };
        let needed = quote! { let __needed: ::std::option::Option<Self::IrType> = #needed; };
        if field.collection == Collection::Vec {
            return quote! { #needed let #name = __call.operands(#index, __needed.as_ref())?; };
        }
        let convert = self.attr.convert.iter().find(|(own, _)| own == name);
        match convert {
            Some((_, convert)) => quote! {
                #needed
                let #name = __call.converted_operand(#index, #convert, __needed.as_ref())?;
            },
            None => quote! { #needed let #name = __call.operand(#index, __needed.as_ref())?; },
        }
    }

    /// Generate the `let` of a result, and hand the result to its argument or to the caller.
    pub fn result(&self, field: &Field) -> TokenStream {
        let name = field.ident.as_ref().expect("checked in `new`");
        let update = self.attr.update.iter().find(|(_, result)| result == name);
        let update = update.and_then(|(operand, _)| self.index(operand));
        if field.collection == Collection::Vec {
            return match update {
                Some(index) => quote! { let #name = __call.update_each(#index)?; },
                None => quote! { let #name = __call.results()?; },
            };
        }
        let give = match update {
            Some(index) => quote! { __call.update(#index, #name); },
            None => quote! { __call.output(#name); },
        };
        let ty = match entry(&self.attr.types, field) {
            Some(ty) => self.with_types(&quote! { #ty }),
            None => {
                let ty = field.ssa_type();
                quote! { #ty }
            }
        };
        let ty_name = format_ident!("__{}_type", name);
        quote! {
            let #ty_name: Self::IrType = #ty;
            let #name = __call.result(#ty_name);
            #give
        }
    }
}

/// Return the value that `entries` gives to `field`.
pub fn entry<'e>(entries: &'e [(Ident, Expr)], field: &Field) -> Option<&'e Expr> {
    let found = entries
        .iter()
        .find(|(name, _)| Some(name) == field.ident.as_ref());
    found.map(|(_, value)| value)
}
