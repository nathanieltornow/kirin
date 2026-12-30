//! Parse the keyword or the family of a statement.

use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Attribute, Ident, Result, Token, bracketed, token};

use super::{attrs, kw};
use crate::statement::camel_case;
use crate::syntax::*;

/// Parse a keyword or a family, with its type variables.
pub fn keyword(input: ParseStream) -> Result<(Keyword, Variables)> {
    if !input.peek(kw::family) || input.peek2(token::Paren) {
        let keyword = input.call(Ident::parse_any)?;
        return Ok((Keyword::One(keyword), type_variables(input)?));
    }
    input.parse::<kw::family>()?;
    let name = input.parse()?;
    let vars = type_variables(input)?;
    let content;
    bracketed!(content in input);
    let members = Punctuated::<Member, Token![,]>::parse_terminated(&content)?;
    if members.is_empty() {
        return Err(content.error("A family needs at least one keyword."));
    }
    let members = members.into_iter().collect();
    Ok((Keyword::Family(name, members), vars))
}

pub type Variables = Vec<(Ident, Option<Class>)>;

/// Parse type variables such as `<T: number, U>`.
fn type_variables(input: ParseStream) -> Result<Variables> {
    let mut vars = Vec::new();
    if input.peek(Token![<]) {
        input.parse::<Token![<]>()?;
        while !input.peek(Token![>]) {
            let name = input.parse()?;
            let mut class = None;
            if input.peek(Token![:]) {
                input.parse::<Token![:]>()?;
                class = Some(input.parse()?);
            }
            vars.push((name, class));
            if !input.peek(Token![>]) {
                input.parse::<Token![,]>()?;
            }
        }
        input.parse::<Token![>]>()?;
    }
    Ok(vars)
}

impl Parse for Member {
    fn parse(input: ParseStream) -> Result<Self> {
        let (python, docs): (Vec<_>, Vec<_>) = input
            .call(Attribute::parse_outer)?
            .into_iter()
            .partition(|attr| attr.path().is_ident("python"));
        let python = python.iter().map(|attr| attrs::python(&attr.meta));
        let python = python.collect::<Result<_>>()?;
        let keyword = input.call(Ident::parse_any)?;
        let variant = if input.peek(Token![=]) {
            input.parse::<Token![=]>()?;
            input.parse()?
        } else {
            camel_case(&keyword)
        };
        Ok(Self {
            docs,
            python,
            keyword,
            variant,
        })
    }
}
