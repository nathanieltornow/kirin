//! Parse the attributes and the words before a dialect or a statement.

use proc_macro2::{TokenStream, TokenTree};
use syn::parse::{Parse, ParseStream};
use syn::{Attribute, Error, Expr, Ident, Meta, Result, token};

use super::kw;
use crate::syntax::*;

impl Parse for Attrs {
    fn parse(input: ParseStream) -> Result<Self> {
        let mut attrs = Self::default();
        for attr in input.call(Attribute::parse_outer)? {
            if attr.path().is_ident("each") {
                attrs.each.push(attr.meta.require_list()?.tokens.clone());
            } else if attr.path().is_ident("format") {
                attrs.format = Some(string(&attr.meta.require_name_value()?.value)?);
            } else if attr.path().is_ident("python") {
                attrs.python.push(python(&attr.meta)?);
            } else if attr.path().is_ident("verify") {
                attrs.verify = Some(verify(&attr.meta)?);
            } else if attr.path().is_ident("forward") {
                attrs.forward = Some(forward(&attr.meta)?);
            } else {
                attrs.item.push(attr);
            }
        }
        Ok(attrs)
    }
}

fn string(value: &Expr) -> Result<syn::LitStr> {
    match value {
        Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(text),
            ..
        }) => Ok(text.clone()),
        _ => Err(Error::new_spanned(value, "A format must be a string.")),
    }
}

pub fn python(meta: &Meta) -> Result<Python> {
    match meta {
        Meta::Path(_) => Ok(Python::Include),
        Meta::List(list) if list.parse_args::<Ident>().is_ok_and(|arg| arg == "skip") => {
            Ok(Python::Skip)
        }
        Meta::List(list) if starts_with_library(&list.tokens) => {
            Ok(Python::Library(list.tokens.clone()))
        }
        Meta::List(list) => Ok(Python::Syntax(list.tokens.clone())),
        _ => Err(Error::new_spanned(
            meta,
            "Write `#[python]`, `#[python(skip)]` or a syntax such as `#[python(operator = \"+\")]`.",
        )),
    }
}

fn starts_with_library(tokens: &TokenStream) -> bool {
    let first = tokens.clone().into_iter().next();
    matches!(first, Some(TokenTree::Ident(word)) if word == "library")
}

fn verify(meta: &Meta) -> Result<Verify> {
    let rule = match meta {
        Meta::Path(_) => None,
        _ => Some(meta.require_list()?.parse_args()?),
    };
    Ok(Verify { rule })
}

fn forward(meta: &Meta) -> Result<Forward> {
    match meta {
        Meta::Path(_) => Ok(Forward::Derive),
        Meta::List(list) if list.parse_args::<Ident>().is_ok_and(|arg| arg == "skip") => {
            Ok(Forward::Skip)
        }
        _ => Err(Error::new_spanned(
            meta,
            "Write `#[forward]` or `#[forward(skip)]`.",
        )),
    }
}

impl Parse for Traits {
    /// Parse the words before `dialect` or before a statement. A word before `(` is a statement with that keyword.
    fn parse(input: ParseStream) -> Result<Self> {
        let mut traits = Self::default();
        while !input.peek2(token::Paren) {
            if input.peek(kw::pure) {
                input.parse::<kw::pure>()?;
                traits.pure = true;
            } else if input.peek(kw::constant) {
                input.parse::<kw::constant>()?;
                traits.pure = true;
                traits.constant = true;
            } else if input.peek(kw::terminator) {
                input.parse::<kw::terminator>()?;
                traits.terminator = true;
            } else {
                break;
            }
        }
        Ok(traits)
    }
}
