//! Generate the `Verify` impls for the crate `kirin-verify`.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{Error, Ident, Path, Result};

use crate::syntax::*;

impl Dialect {
    /// Return the rule that requires the declared types and then runs the extra rule of the statement.
    pub fn verify_struct(&self, statement: &Statement) -> Result<TokenStream> {
        let name = statement.struct_name();
        let extra = self.extra(&statement.attrs, name.span())?;
        if self.attrs.verify.is_none() {
            let signed = |body: &Body| body.signature.is_some();
            if !statement.vars.is_empty()
                || !statement.conditions.is_empty()
                || statement.bodies.iter().any(signed)
            {
                let message = "Put `#[verify]` on the dialect to use a type variable, a `where` clause or a block signature.";
                return Err(Error::new(name.span(), message));
            }
            return Ok(TokenStream::new());
        }
        let extra = extra.map(|rule| quote! { #rule(self, checker); });
        let rule = self.rule(statement)?;
        let constant = statement.constant().map(|value| {
            quote! {
                fn integer_constant(&self) -> Option<i64> {
                    ::kirin_verify::integer_value(&self.#value)
                }
            }
        });
        let never = statement.never_returns.then(|| {
            quote! { fn never_returns(&self) -> bool { true } }
        });
        let methods = quote! { #constant #never };
        Ok(self.verify_impl(&name, quote! { #rule #extra }, methods))
    }

    /// Return the rule that runs the rule of each variant.
    pub fn verify_enum(&self) -> Result<TokenStream> {
        let ty = &self.ty;
        let trait_ = quote! { ::kirin_verify::Verify::<#ty> };
        let mut rules = Vec::new();
        let mut constants = Vec::new();
        let mut ends = Vec::new();
        let own = self
            .statements
            .iter()
            .map(|statement| (statement.struct_name(), None));
        let mut variants: Vec<_> = own.collect();
        for Wrapped { attrs, variant, .. } in &self.wrapped {
            variants.push((variant.clone(), self.extra(attrs, variant.span())?));
        }
        for (variant, extra) in variants {
            let extra = extra.map(|rule| quote! { #rule(statement, checker); });
            rules.push(quote! {
                Self::#variant(statement) => { #trait_::verify(statement, checker); #extra }
            });
            constants.push(quote! {
                Self::#variant(statement) => #trait_::integer_constant(statement),
            });
            ends.push(quote! {
                Self::#variant(statement) => #trait_::never_returns(statement),
            });
        }
        if self.attrs.verify.is_none() {
            return Ok(TokenStream::new());
        }
        let methods = quote! {
            fn integer_constant(&self) -> Option<i64> { match self { #(#constants)* } }

            fn never_returns(&self) -> bool { match self { #(#ends)* } }
        };
        Ok(self.verify_impl(&self.name, quote! { match self { #(#rules)* } }, methods))
    }

    /// Return the path in `#[verify(rule)]`, and reject the attribute if the dialect has no `#[verify]`.
    fn extra<'a>(&self, attrs: &'a Attrs, span: Span) -> Result<Option<&'a Path>> {
        match (&self.attrs.verify, &attrs.verify) {
            (_, None) => Ok(None),
            (Some(Verify { rule: None }), Some(Verify { rule: Some(rule) })) => Ok(Some(rule)),
            _ => Err(Error::new(
                span,
                "Put `#[verify]` on the dialect, and `#[verify(rule)]` on a statement that has an extra rule.",
            )),
        }
    }

    fn verify_impl(&self, name: &Ident, rule: TokenStream, methods: TokenStream) -> TokenStream {
        let ty = &self.ty;
        let (_, ty_generics, _) = self.generics.split_for_impl();
        let mut generics = self.generics.clone();
        if !generics.params.is_empty() {
            let predicates = &mut generics.make_where_clause().predicates;
            predicates.push(syn::parse_quote! { #ty: ::kirin_verify::VerifyType });
            if *name == self.name {
                for Wrapped { ty: inner, .. } in &self.wrapped {
                    predicates.push(syn::parse_quote! { #inner: ::kirin_verify::Verify<#ty> });
                }
            }
        }
        let (impl_generics, _, where_clause) = generics.split_for_impl();
        quote! {
            impl #impl_generics ::kirin_verify::Verify<#ty> for #name #ty_generics #where_clause {
                fn verify(&self, checker: &mut ::kirin_verify::Checker<'_, #ty>) { #rule }

                #methods
            }
        }
    }
}
