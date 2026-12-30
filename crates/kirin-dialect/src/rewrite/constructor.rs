//! Generate the constructors that the patterns of a `rewrite` block call.

use std::collections::BTreeSet;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::Ident;
use syn::ext::IdentExt;

use crate::statement::Field;
use crate::syntax::*;

impl Dialect {
    /// Return one constructor for each keyword that a rule names. It takes the operands and the results, because a pattern needs a function for each keyword of a family.
    pub fn constructors(&self) -> TokenStream {
        let mut keywords = BTreeSet::new();
        for rule in self.rewrites.iter().flat_map(|block| &block.rules) {
            rule.pattern.calls(&mut keywords);
            rule.results
                .iter()
                .for_each(|term| term.calls(&mut keywords));
        }
        let constructors = self.statements.iter().flat_map(|statement| {
            let members = statement
                .members()
                .filter(|(keyword, _)| keywords.contains(*keyword));
            members
                .map(|(keyword, variant)| statement.constructor(keyword, variant))
                .collect::<Vec<_>>()
        });
        quote! { #(#constructors)* }
    }
}

impl Statement {
    fn constructor(&self, keyword: &Ident, variant: Option<&Ident>) -> TokenStream {
        let name = self.struct_name();
        let function = constructor_name(keyword);
        let set = variant.map(|variant| {
            let names = format_ident!("{name}Name");
            quote! { name: #names::#variant, }
        });
        let operands: Vec<_> = self.operands().map(|(name, _)| name).collect();
        let fields = self.fields();
        let results: Vec<_> = fields
            .iter()
            .filter_map(|field| match field {
                Field::Result(name, _) => Some(name),
                _ => None,
            })
            .collect();
        quote! {
            impl #name {
                fn #function(
                    #(#operands: ::kirin::ir::SSAValue,)*
                    #(#results: ::kirin::ir::ResultValue,)*
                ) -> Self {
                    Self { #set #(#operands,)* #(#results,)* }
                }
            }
        }
    }
}

/// Return the constructor that `match_stmt![Name::pattern_x(...)]` calls for the keyword `x`.
pub fn constructor_name(keyword: &Ident) -> Ident {
    format_ident!("new_pattern_{}", keyword.unraw())
}
