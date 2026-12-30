use std::collections::HashSet;

use kirin_derive_toolkit::ir::fields::{Collection, FieldCategory, FieldInfo};
use kirin_derive_toolkit::ir::{StandardLayout, Statement};
use kirin_derive_toolkit::prelude::darling;
use proc_macro2::{TokenStream, TokenTree};
use quote::{ToTokens, quote};
use syn::Ident;

type Field = FieldInfo<StandardLayout>;

/// Return the match arm that requires the declared type of each operand and each result of `statement`.
///
/// An operand can have any type that fits the declared type. A result has exactly the declared type.
pub fn arm(
    statement: &Statement<StandardLayout>,
    path: &TokenStream,
    ty: &syn::Path,
) -> darling::Result<TokenStream> {
    let mut checks = Vec::new();
    let mut bound = vec![false; statement.fields.len()];
    for (index, field) in statement.fields.iter().enumerate() {
        let Some(expected) = declared(statement, field)? else {
            continue;
        };
        bound[index] = true;
        let used = names(expected.to_token_stream());
        let mut sources = Vec::new();
        for (index, other) in statement.fields.iter().enumerate() {
            if let Some(name) = other.ident.as_ref().filter(|name| used.contains(name)) {
                bound[index] = true;
                sources.push(name);
            }
        }
        let value = field.name_ident(statement.name.span());
        let values = match field.collection {
            Collection::Single => quote! { [*#value] },
            Collection::Vec | Collection::Option => quote! { #value.iter().copied() },
        };
        let check = match field.category() {
            FieldCategory::Result => quote! { exact },
            _ => quote! { expect },
        };
        checks.push(quote! {{
            let __expected: #ty = {
                #(let #sources = ::std::clone::Clone::clone(#sources);)*
                #expected
            };
            for __value in #values {
                __checker.#check(__value, ::std::clone::Clone::clone(&__expected));
            }
        }});
    }
    let fields = statement.fields.iter().zip(bound);
    let bindings = fields.filter(|(_, bound)| *bound).map(|(field, _)| {
        let name = field.name_ident(statement.name.span());
        let index = syn::Index::from(field.index);
        match &field.ident {
            Some(_) => quote! { #name },
            None => quote! { #index: #name },
        }
    });
    Ok(quote! { #path { #(#bindings,)* .. } => { #(#checks)* } })
}

/// Return the declared type of `field`, or `None` if the field needs no rule.
fn declared<'a>(
    statement: &Statement<StandardLayout>,
    field: &'a Field,
) -> darling::Result<Option<&'a syn::Expr>> {
    let callable = statement.callable_body.as_ref();
    let missing = match field.category() {
        FieldCategory::Argument | FieldCategory::Result => match field.ssa_type() {
            Some(ty) if !field.is_auto_placeholder() => return Ok(Some(ty)),
            _ => format!("The field `{field}` has no type. Add `#[kirin(type = ...)]`"),
        },
        FieldCategory::Block
        | FieldCategory::CFG
        | FieldCategory::DiGraph
        | FieldCategory::UnGraph
            if callable.is_none_or(|body| body.index != field.index) =>
        {
            format!("The derive knows no rule for the body `{field}`. Remove the derive")
        }
        _ => return Ok(None),
    };
    let name = &statement.name;
    let message = format!("{missing}, or implement `Verify` by hand for `{name}`.");
    let span = field.ident.as_ref().unwrap_or(name);
    Err(darling::Error::custom(message).with_span(span))
}

/// Return each identifier in `tokens`.
fn names(tokens: TokenStream) -> HashSet<Ident> {
    let mut found = HashSet::new();
    for token in tokens {
        match token {
            TokenTree::Ident(name) => {
                found.insert(name);
            }
            TokenTree::Group(group) => found.extend(names(group.stream())),
            _ => {}
        }
    }
    found
}
