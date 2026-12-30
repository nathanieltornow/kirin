//! Parse the types of the operands and the results.

use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Expr, Ident, Result, Token, bracketed, parenthesized, token};

use crate::syntax::*;

/// Parse a result such as `Bool`, or named results such as `(qubit: Qubit)`.
pub fn results(input: ParseStream) -> Result<Vec<(Ident, ValueType)>> {
    if input.peek(token::Paren) {
        let content;
        parenthesized!(content in input);
        let results = content.parse_terminated(named_type, Token![,])?;
        return Ok(results.into_iter().collect());
    }
    let name = Ident::new("result", input.span());
    Ok(vec![(name, input.parse()?)])
}

pub fn named_type(input: ParseStream) -> Result<(Ident, ValueType)> {
    let name = input.parse()?;
    input.parse::<Token![:]>()?;
    Ok((name, input.parse()?))
}

impl Parse for ValueType {
    fn parse(input: ParseStream) -> Result<Self> {
        if input.peek(token::Bracket) {
            let content;
            bracketed!(content in input);
            let inner: Self = content.parse()?;
            if inner.list || !content.is_empty() {
                return Err(content.error("A list holds one type."));
            }
            return Ok(Self {
                list: true,
                ..inner
            });
        }
        let name = if input.peek(Token![_]) {
            input.parse::<Token![_]>()?;
            None
        } else {
            Some(input.parse()?)
        };
        let mut args = Vec::new();
        if name.is_some() && input.peek(token::Paren) {
            let content;
            parenthesized!(content in input);
            args.extend(Punctuated::<Expr, Token![,]>::parse_terminated(&content)?);
        }
        Ok(Self {
            name,
            args,
            list: false,
        })
    }
}
