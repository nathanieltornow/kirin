//! Generate the methods `keyword`, `value_types` and `updates`.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::ext::IdentExt;

use crate::statement::{Field, updated};
use crate::syntax::*;

const KEYWORD: &str = "Return the keyword of the statement, such as `sqrt_x`.";
const VALUE_TYPES: &str = "Return each operand and each result with the type that the definition of the statement gives it. A value with an open type has no entry.";
const UPDATES: &str = "Return each `update` operand with the result that continues it.";

pub fn of_struct(dialect: &Dialect, statement: &Statement) -> TokenStream {
    let name = statement.struct_name();
    let values = statement.fields().into_iter().filter_map(|field| {
        let (field, ty) = match field {
            Field::Operand(name, ty) => (name.clone(), ty),
            Field::Result(name, ty) => (name, ty),
            Field::Const(..) | Field::Body(_) | Field::Jump(_) => return None,
        };
        if statement.has_variable(ty) {
            return None;
        }
        let value = dialect.value_type(statement, ty, &quote! { self. })?;
        Some(match ty.list {
            true => quote! {
                values.extend(self.#field.iter().map(|&value| (value.into(), #value)));
            },
            false => quote! { values.push((self.#field.into(), #value)); },
        })
    });
    let updates = statement.updates().map(|(name, ty)| {
        let result = updated(name);
        match ty.list {
            true => quote! {
                values.extend(self.#name.iter().copied().zip(self.#result.iter().copied()));
            },
            false => quote! { values.push((self.#name, self.#result)); },
        }
    });
    methods(
        dialect,
        &name,
        keyword(statement),
        collected(values.collect()),
        collected(updates.collect()),
    )
}

/// Return the methods of the wrapper enum. The macro cannot see the types of a wrapped statement, so an enum with one gets no methods.
pub fn of_enum(dialect: &Dialect) -> TokenStream {
    if !dialect.wrapped.is_empty() || dialect.statements.is_empty() {
        return TokenStream::new();
    }
    let delegate = |method: TokenStream| {
        let variants = dialect.statements.iter().map(|statement| {
            let name = statement.struct_name();
            quote! { Self::#name(statement) => statement.#method(), }
        });
        quote! { match self { #(#variants)* } }
    };
    let (keyword, types, updates) = (
        delegate(quote! { keyword }),
        delegate(quote! { value_types }),
        delegate(quote! { updates }),
    );
    methods(dialect, &dialect.name, keyword, types, updates)
}

/// Return the expression that gives the keyword of a statement.
fn keyword(statement: &Statement) -> TokenStream {
    let word = |keyword: &syn::Ident| keyword.unraw().to_string();
    match &statement.keyword {
        Keyword::One(keyword) => {
            let word = word(keyword);
            quote! { #word }
        }
        Keyword::Family(family, members) => {
            let names = format_ident!("{family}Name");
            let variants = members.iter().map(|member| &member.variant);
            let words = members.iter().map(|member| word(&member.keyword));
            quote! { match self.name { #(#names::#variants => #words,)* } }
        }
    }
}

fn collected(lines: Vec<TokenStream>) -> TokenStream {
    match lines.is_empty() {
        true => quote! { Vec::new() },
        false => quote! { let mut values = Vec::new(); #(#lines)* values },
    }
}

fn methods(
    dialect: &Dialect,
    name: &syn::Ident,
    keyword: TokenStream,
    value_types: TokenStream,
    updates: TokenStream,
) -> TokenStream {
    let Dialect { vis, ty, .. } = dialect;
    let (impl_generics, ty_generics, where_clause) = dialect.generics.split_for_impl();
    quote! {
        #[allow(dead_code, clippy::vec_init_then_push)]
        impl #impl_generics #name #ty_generics #where_clause {
            #[doc = #KEYWORD]
            #vis fn keyword(&self) -> &'static str { #keyword }

            #[doc = #VALUE_TYPES]
            #vis fn value_types(&self) -> Vec<(::kirin::prelude::SSAValue, #ty)> { #value_types }

            #[doc = #UPDATES]
            #vis fn updates(
                &self,
            ) -> Vec<(::kirin::prelude::SSAValue, ::kirin::prelude::ResultValue)> { #updates }
        }
    }
}
