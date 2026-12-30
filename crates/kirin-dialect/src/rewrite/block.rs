use std::collections::BTreeSet;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Error, Ident, Result};

use super::side::{Side, Value};
use crate::syntax::*;

impl Dialect {
    /// Return the function of each `rewrite` block, and the constructors that its patterns name.
    pub fn rewrites(&self) -> Result<TokenStream> {
        let Some(first) = self.rewrites.first() else {
            return Ok(TokenStream::new());
        };
        if !self.generics.params.is_empty() {
            let message = "A dialect with type parameters cannot have a `rewrite` block.";
            return Err(Error::new(first.name.span(), message));
        }
        let blocks = self.rewrites.iter().map(|block| self.rewrite(block));
        let blocks = blocks.collect::<Result<Vec<_>>>()?;
        let constructors = self.constructors();
        let name = &self.name;
        Ok(quote! {
            #constructors
            impl #name { #(#blocks)* }
        })
    }

    /// Return the function that writes every rule of `block` into a pattern stage.
    fn rewrite(&self, block: &RewriteBlock) -> Result<TokenStream> {
        let RewriteBlock { docs, name, .. } = block;
        let vis = &self.vis;
        let (mut functions, mut names) = (Vec::new(), Vec::new());
        let mut structs = BTreeSet::new();
        for (index, rule) in block.rules.iter().enumerate() {
            let rule_name = format_ident!("{name}_{index}");
            functions.push(self.rule_function(block, rule, &rule_name, &mut structs)?);
            names.push(rule_name);
        }
        let (language, params, bounds) = self.route_generics(block, &structs);
        Ok(quote! {
            #(#docs)*
            ///
            /// A call for a concrete language infers the type parameters.
            #[allow(dead_code, clippy::type_complexity)]
            #vis fn #name<#params>(
                stage: &mut ::kirin::ir::BuilderStageInfo<::kirin_wildcard::PatternLanguage<#language>>,
            ) -> Vec<::kirin_wildcard::PatternRule<#language>>
            where #bounds
            {
                #(#functions)*
                vec![#(#names(stage)),*]
            }
        })
    }

    /// Return the pattern of one rule. If the rule builds statements, a second function builds them.
    fn rule_function(
        &self,
        block: &RewriteBlock,
        rule: &RewriteRule,
        name: &Ident,
        structs: &mut BTreeSet<Ident>,
    ) -> Result<TokenStream> {
        let mut pattern = Side::default();
        let matched = self.matched(&rule.pattern, None, &mut pattern)?;
        let mut new = Side::after(&pattern);
        let mut values = Vec::new();
        for term in &rule.results {
            values.extend(self.built(term, &mut new)?);
        }
        if values.len() != matched.len() {
            let message = format!(
                "The pattern gives {} values, and the rule replaces them with {}.",
                matched.len(),
                values.len()
            );
            return Err(Error::new(rule.pattern.span(), message));
        }
        let needed: Vec<_> = matched.iter().map(|value| value.ty.clone()).collect();
        if let Term::Call(keyword, _) = &rule.pattern {
            self.check_flows(keyword, &values, &needed)?;
        }
        self.check_linear(&pattern, &new)?;
        let names = |values: Vec<Value>| values.into_iter().map(|value| value.name);
        let (matched, mut values): (Vec<_>, Vec<_>) =
            (names(matched).collect(), names(values).collect());
        let variables: Vec<_> = pattern.variables.iter().map(|value| &value.name).collect();
        let used = pattern.structs.union(&new.structs).cloned().collect();
        structs.extend(BTreeSet::clone(&used));
        let (language, params, bounds) = self.route_generics(block, &used);
        let root = &matched[0];
        let ssa = quote! { ::kirin::ir::SSAValue };
        let mut build = TokenStream::new();
        let mut call = TokenStream::new();
        if !new.lines.is_empty() {
            let build_name = format_ident!("build_{name}");
            let types = tuple(&vec![&ssa; values.len()]);
            let result = tuple(
                &values
                    .iter()
                    .map(|value| quote! { #ssa::from(#value) })
                    .collect::<Vec<_>>(),
            );
            let lines = &new.lines;
            build = quote! {
                #[allow(unused_variables)]
                fn #build_name<#params>(
                    __rewriter: &mut ::kirin::ir::Rewriter<'_, #language>,
                    __root: #ssa,
                    #(#variables: #ssa,)*
                ) -> ::std::result::Result<#types, ::kirin::ir::RewriteError>
                where #bounds
                {
                    let __at = ::kirin_rewrite::before(__rewriter.stage(), __root);
                    #(#lines)*
                    Ok(#result)
                }
            };
            values = (0..values.len())
                .map(|index| format_ident!("__new_{index}"))
                .collect();
            let names = tuple(&values);
            call = quote! { let #names = #build_name(#root, #(#variables),*)?; };
        }
        let lines = &pattern.lines;
        Ok(quote! {
            #build

            #[::kirin_wildcard::rewrite_rule(language = #language)]
            fn #name<#params>()
            where #bounds
            {
                #(#lines)*
                ::kirin_rewrite::is_read(#root);
                rewrite!(#root, { #call #(replace!(#matched, #values);)* })
            }
        })
    }

    /// Return the language parameter, the type parameters and the bounds of a function on the statements `structs`. Each statement has one parameter for its place in the language.
    fn route_generics(
        &self,
        block: &RewriteBlock,
        structs: &BTreeSet<Ident>,
    ) -> (Ident, TokenStream, TokenStream) {
        let RewriteBlock {
            language, bounds, ..
        } = block;
        let ty = &self.ty;
        let routes: Vec<_> = structs
            .iter()
            .map(|name| format_ident!("Route{name}"))
            .collect();
        let structs = structs.iter();
        (
            language.clone(),
            quote! { #language, #(#routes),* },
            quote! {
                #language: ::kirin::ir::Dialect<Type = #ty> + 'static #(+ #bounds)*,
                #(#structs: ::kirin::ir::Embed<#language, #routes>,)*
            },
        )
    }
}

/// Return the one item of `items`, or a tuple of them.
pub(super) fn tuple<T: quote::ToTokens>(items: &[T]) -> TokenStream {
    match items {
        [item] => quote! { #item },
        items => quote! { (#(#items),*) },
    }
}
