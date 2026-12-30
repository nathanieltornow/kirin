//! Generate the enum that names the keywords of a family.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::ext::IdentExt;

use crate::syntax::*;

impl Dialect {
    /// Return the type and the definition of the enum that names each keyword of a family.
    pub fn name_enum(&self, statement: &Statement) -> Option<(syn::Ident, TokenStream)> {
        let Keyword::Family(family, members) = &statement.keyword else {
            return None;
        };
        let name = format_ident!("{family}Name");
        let vis = &self.vis;
        let each = &self.attrs.each;
        let doc = format!("Name one statement of the family [`{family}`].");
        let variants = members.iter().map(|member| {
            let Member {
                docs,
                variant,
                keyword,
                ..
            } = member;
            let format = keyword.unraw().to_string();
            quote! { #(#docs)* #[chumsky(format = #format)] #variant }
        });
        let tokens = quote! {
            #[doc = #doc]
            #[derive(
                Debug, Clone, Copy, PartialEq, Eq, Hash,
                ::kirin::prelude::HasParser,
                ::kirin::prelude::PrettyPrint
            )]
            #(#[#each])*
            #vis enum #name { #(#variants,)* }
        };
        Some((name, tokens))
    }
}
