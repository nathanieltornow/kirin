//! Parse the block `types { linear Qubit; }`.

use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Error, Ident, Pat, Result, Token, braced, parenthesized, token};

use super::kw;
use crate::syntax::*;

pub fn types(input: ParseStream) -> Result<Vec<TypeLine>> {
    input.parse::<kw::types>()?;
    let body;
    braced!(body in input);
    let mut types = Vec::new();
    while !body.is_empty() {
        types.push(body.parse()?);
    }
    Ok(types)
}

impl Parse for TypeLine {
    fn parse(input: ParseStream) -> Result<Self> {
        let line = if input.peek(kw::subtype) {
            input.parse::<kw::subtype>()?;
            let name = input.parse()?;
            input.parse::<Token![:]>()?;
            Self::Subtype(name, input.parse()?)
        } else {
            let class = input.parse()?;
            let patterns = Punctuated::<TypePattern, Token![,]>::parse_separated_nonempty(input)?;
            Self::Class(class, patterns.into_iter().collect())
        };
        input.parse::<Token![;]>()?;
        Ok(line)
    }
}

impl Parse for Class {
    fn parse(input: ParseStream) -> Result<Self> {
        let name: Ident = input.parse()?;
        let class = Self::ALL
            .into_iter()
            .find(|(_, word, ..)| name == word)
            .map(|(class, ..)| class);
        class.ok_or_else(|| {
            let words: Vec<_> = Self::ALL.iter().map(|(_, word, ..)| *word).collect();
            let message = format!("expected a type class: {}", words.join(", "));
            Error::new(name.span(), message)
        })
    }
}

impl Parse for TypePattern {
    fn parse(input: ParseStream) -> Result<Self> {
        let name = input.parse()?;
        let mut fields = Vec::new();
        if input.peek(token::Paren) {
            let content;
            parenthesized!(content in input);
            fields.extend(content.parse_terminated(Pat::parse_multi, Token![,])?);
        }
        let mut guard = None;
        if input.peek(Token![if]) {
            input.parse::<Token![if]>()?;
            guard = Some(input.parse()?);
        }
        Ok(Self {
            name,
            fields,
            guard,
        })
    }
}
