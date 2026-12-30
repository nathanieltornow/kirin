//! Generate the `BranchStatement` impl of a statement with target blocks.

use proc_macro2::TokenStream;
use quote::quote;

use crate::syntax::*;

impl Dialect {
    pub fn branch(&self, statement: &Statement) -> Option<TokenStream> {
        statement.jumps().next()?;
        let passed = statement.jumps().enumerate();
        let (indices, lists): (Vec<_>, Vec<_>) = passed
            .filter_map(|(index, (_, args))| Some((index, args?)))
            .unzip();
        let name = statement.struct_name();
        let (impl_generics, ty_generics, where_clause) = self.generics.split_for_impl();
        Some(quote! {
            impl #impl_generics ::kirin::prelude::BranchStatement for #name #ty_generics #where_clause {
                fn successor_operands(
                    &self,
                    index: usize,
                ) -> Option<&[::kirin::prelude::SSAValue]> {
                    match index {
                        #(#indices => Some(&self.#lists),)*
                        _ => None,
                    }
                }

                fn successor_operands_mut(
                    &mut self,
                    index: usize,
                ) -> Option<&mut Vec<::kirin::prelude::SSAValue>> {
                    match index {
                        #(#indices => Some(&mut self.#lists),)*
                        _ => None,
                    }
                }
            }
        })
    }
}
