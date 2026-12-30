//! Generate the checks of the type classes and of the `where` clause.

use std::collections::BTreeSet;

use proc_macro2::TokenStream;
use quote::{ToTokens, quote};

use crate::statement::Field;
use crate::syntax::*;
use crate::types::collect_names;

impl Statement {
    /// Return one check for each class of a type variable, and then one for each condition. A failed check sets `holds` to false.
    pub fn conditions(&self) -> Vec<TokenStream> {
        let bounds = self.bounds.iter().map(|(var, class)| {
            let (method, words) = class.method();
            let message = format!("the type `{var}` must be {words}");
            quote! {
                #[allow(non_snake_case)]
                if let Some(#var) = &#var {
                    let test = ::kirin_verify::VerifyType::#method(#var);
                    holds &= checker.holds(test, #message);
                }
            }
        });
        let conditions = self.conditions.iter().map(|item| self.condition(item));
        bounds.chain(conditions).collect()
    }

    /// Return the check of one condition. The check passes if an operand in the condition is no integer constant.
    fn condition(&self, condition: &Condition) -> TokenStream {
        let Condition { test, message } = condition;
        let mut names = BTreeSet::new();
        collect_names(test.to_token_stream(), &mut names);
        let operands = self.fields().into_iter().filter_map(|field| match field {
            Field::Operand(name, ty) if !ty.list && names.contains(&name.to_string()) => {
                Some(name.clone())
            }
            _ => None,
        });
        let operands: Vec<_> = operands.collect();
        let failure = match message {
            Some(message) => quote! { #message },
            None => {
                let text = format!("the condition `{}` must hold", text(test));
                quote! { #text }
            }
        };
        let test = self.with_fields(&names, &quote! { self. }, quote! { #test });
        let check = quote! { holds &= checker.holds(#test, #failure); };
        let check = match operands.is_empty() {
            true => check,
            false => quote! {
                if let (#(Some(#operands),)*) = (#(checker.integer(self.#operands),)*) { #check }
            },
        };
        self.with_variables(&names, check)
    }
}

/// Return the source text of `test`, or its tokens if the compiler has no source text.
fn text(test: &syn::Expr) -> String {
    use syn::spanned::Spanned;
    let tokens = test.to_token_stream().to_string();
    test.span().source_text().unwrap_or(tokens)
}
