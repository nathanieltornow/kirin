//! Generate the `#[python(...)]` attributes of a statement.

use std::collections::BTreeSet;

use proc_macro2::{TokenStream, TokenTree};
use quote::{ToTokens, format_ident, quote};
use syn::ext::IdentExt;
use syn::{Error, Ident, Result};

use crate::statement::{Field, updated};
use crate::syntax::*;
use crate::types::collect_names;

impl Dialect {
    /// Return one `#[python(...)]` attribute for each keyword of the statement.
    pub fn python(&self, statement: &Statement) -> Result<TokenStream> {
        let family = statement.struct_name();
        let members: &[Member] = match &statement.keyword {
            Keyword::One(_) => &[],
            Keyword::Family(_, members) => members,
        };
        let has_attr = !statement.attrs.python.is_empty()
            || members.iter().any(|member| !member.python.is_empty());
        if self.attrs.python.is_empty() {
            return match has_attr {
                false => Ok(TokenStream::new()),
                true => {
                    let message = "Put `#[python]` on the dialect to use it on a statement.";
                    Err(Error::new(family.span(), message))
                }
            };
        }
        let names = format_ident!("{family}Name");
        let mut forms = Vec::new();
        match &statement.keyword {
            Keyword::One(keyword) => forms.push((keyword, &statement.attrs.python, None)),
            Keyword::Family(..) => {
                for member in members {
                    let python = match member.python.is_empty() {
                        true => &statement.attrs.python,
                        false => &member.python,
                    };
                    let variant = &member.variant;
                    let set = quote! { name = #names::#variant };
                    forms.push((&member.keyword, python, Some(set)));
                }
            }
        }
        let mut attrs = Vec::new();
        for (keyword, python, set) in forms {
            let default = [match statement.traits.constant {
                true => Python::Syntax(quote! { constant }),
                false => Python::Include,
            }];
            let python = if python.is_empty() {
                &default[..]
            } else {
                python
            };
            for form in python {
                let syntax = match form {
                    Python::Skip => continue,
                    Python::Library(_) => {
                        let message = "Only a dialect or a language can have a Python library.";
                        return Err(Error::new(family.span(), message));
                    }
                    Python::Syntax(syntax) => syntax.clone(),
                    Python::Include => {
                        let name = keyword.unraw().to_string();
                        quote! { name = #name }
                    }
                };
                let entries = self.entries(statement, form, set.clone())?;
                attrs.push(quote! { #[python(#syntax #entries)] });
            }
        }
        Ok(quote! { #(#attrs)* })
    }

    /// Return the entries that tell the derive how to fill the fields that the caller does not pass.
    fn entries(
        &self,
        statement: &Statement,
        python: &Python,
        name: Option<TokenStream>,
    ) -> Result<TokenStream> {
        let (mut sets, mut converts, mut infers) = (Vec::from_iter(name), Vec::new(), Vec::new());
        let mut names = BTreeSet::new();
        for param in &statement.params {
            match param {
                Param::Const {
                    name,
                    default: Some(value),
                    ..
                } => {
                    let mut used = BTreeSet::new();
                    collect_names(value.to_token_stream(), &mut used);
                    let entry = quote! { #name = #value };
                    if statement
                        .operands()
                        .any(|(own, _)| used.contains(&own.to_string()))
                    {
                        infers.push(entry);
                        names.append(&mut used);
                    } else {
                        sets.push(entry);
                    }
                }
                Param::Operand {
                    name,
                    convert: Some(function),
                    ..
                } => converts.push(quote! { #name = #function }),
                _ => {}
            }
        }
        let updates = statement.updates().map(|(name, _)| {
            let result = updated(name);
            quote! { #name = #result }
        });
        let updates: Vec<_> = updates.collect();
        let mut binds: Vec<_> = statement
            .operands()
            .filter(|(name, _)| names.contains(&name.to_string()))
            .map(|(name, _)| quote! { #name = #name })
            .collect();
        let (types, open) = self.open_results(statement, &mut binds)?;
        let needs = self.needs(statement, &open);
        let accepts = match python {
            Python::Syntax(syntax) if tries_types(syntax) => self.accepts(statement),
            _ => Vec::new(),
        };
        let entries = [
            ("set", sets),
            ("infer", infers),
            ("convert", converts),
            ("update", updates),
            ("bind", binds),
            ("types", types),
            ("accepts", accepts),
            ("needs", needs),
        ];
        let entries = entries.into_iter().filter(|(_, list)| !list.is_empty());
        let entries = entries.map(|(key, list)| {
            let key = format_ident!("{key}");
            quote! { , #key(#(#list),*) }
        });
        Ok(quote! { #(#entries)* })
    }
}

impl Statement {
    pub fn operands(&self) -> impl Iterator<Item = (&Ident, &ValueType)> {
        self.fields().into_iter().filter_map(|field| match field {
            Field::Operand(name, ty) => Some((name, ty)),
            _ => None,
        })
    }
}

/// Tell whether several statements can share the syntax, so that the types of the operands decide between them.
fn tries_types(syntax: &TokenStream) -> bool {
    match syntax.clone().into_iter().next() {
        Some(TokenTree::Ident(word)) => [
            "operator", "unary", "index", "borrow", "restore", "not", "discard",
        ]
        .iter()
        .any(|own| word == own),
        _ => false,
    }
}
