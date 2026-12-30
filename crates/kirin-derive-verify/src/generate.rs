use kirin_derive_toolkit::context::DeriveContext;
use kirin_derive_toolkit::ir::{Input, StandardLayout};
use kirin_derive_toolkit::prelude::darling;
use proc_macro2::TokenStream;
use quote::quote;

use crate::rule;

/// Generate the `Verify` impl of the type `ast`.
pub fn generate(ast: &syn::DeriveInput) -> darling::Result<TokenStream> {
    let ir = Input::<StandardLayout>::from_derive_input(ast)?;
    ir.compose().add(emit).build()
}

fn emit(ctx: &DeriveContext<'_, StandardLayout>) -> darling::Result<Vec<TokenStream>> {
    let ty = &ctx.meta.ir_type;
    let mut rules = Vec::new();
    let mut constants = Vec::new();
    let mut ends = Vec::new();
    let mut wrapped = Vec::new();
    for statement in ctx.statements.values() {
        let name = &statement.stmt.name;
        let path = match ctx.meta.is_enum {
            true => quote! { Self::#name },
            false => quote! { Self },
        };
        let Some(wrapper) = statement.wrapper else {
            rules.push(rule::arm(statement.stmt, &path, ty)?);
            constants.push(quote! { #path { .. } => ::std::option::Option::None, });
            ends.push(quote! { #path { .. } => false, });
            continue;
        };
        let pattern = match &wrapper.field.ident {
            Some(field) => quote! { #path { #field: __inner, .. } },
            None => quote! { #path(__inner, ..) },
        };
        let inner = &wrapper.ty;
        rules.push(quote! {
            #pattern => <#inner as ::kirin_verify::Verify<#ty>>::verify(__inner, __checker),
        });
        constants.push(quote! {
            #pattern => <#inner as ::kirin_verify::Verify<#ty>>::integer_constant(__inner),
        });
        ends.push(quote! {
            #pattern => <#inner as ::kirin_verify::Verify<#ty>>::never_returns(__inner),
        });
        wrapped.push(inner);
    }

    let name = &ctx.meta.name;
    let (_, ty_generics, _) = ctx.meta.generics.split_for_impl();
    let mut generics = ctx.meta.generics.clone();
    let predicates = &mut generics.make_where_clause().predicates;
    predicates.push(syn::parse_quote! { #ty: ::kirin_verify::VerifyType });
    for inner in wrapped {
        predicates.push(syn::parse_quote! { #inner: ::kirin_verify::Verify<#ty> });
    }
    let (impl_generics, _, where_clause) = generics.split_for_impl();
    Ok(vec![quote! {
        #[automatically_derived]
        impl #impl_generics ::kirin_verify::Verify<#ty> for #name #ty_generics #where_clause {
            #[allow(unused_variables)]
            fn verify(&self, __checker: &mut ::kirin_verify::Checker<'_, #ty>) {
                match self { #(#rules)* }
            }

            fn integer_constant(&self) -> ::std::option::Option<i64> {
                match self { #(#constants)* }
            }

            fn never_returns(&self) -> bool {
                match self { #(#ends)* }
            }
        }
    }])
}

#[cfg(test)]
mod tests {
    use super::generate;

    fn error(input: syn::DeriveInput) -> String {
        generate(&input).expect_err("the derive fails").to_string()
    }

    #[test]
    fn the_derive_needs_the_type_of_each_value() {
        let operand = error(syn::parse_quote! {
            #[kirin(type = Ty)]
            struct Reset { qubit: SSAValue }
        });
        assert!(operand.contains("`qubit` has no type"), "{operand}");
        assert!(operand.contains("by hand for `Reset`"), "{operand}");
        let result = error(syn::parse_quote! {
            #[kirin(type = Ty)]
            struct Create { qubit: ResultValue }
        });
        assert!(result.contains("`qubit` has no type"), "{result}");
    }

    #[test]
    fn the_derive_rejects_a_block_without_a_rule() {
        let body = error(syn::parse_quote! {
            #[kirin(type = Ty)]
            struct Repeat { body: Block }
        });
        assert!(body.contains("no rule for the body `body`"), "{body}");
    }
}
