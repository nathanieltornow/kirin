//! Parse the types of the operands and the results.

use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Expr, Ident, Result, Token, bracketed, parenthesized, token};

use super::kw;
use crate::syntax::*;

type Results = Vec<(Ident, ValueType)>;

/// Parse a result such as `Bool`, or named results such as `(qubit: Qubit)`. The second list names each result with `= unknown`.
pub fn results(input: ParseStream) -> Result<(Results, Vec<Ident>)> {
    let output = |input: ParseStream| Ok((named_type(input)?, unknown(input)?));
    let outputs: Vec<_> = if input.peek(token::Paren) {
        let content;
        parenthesized!(content in input);
        let outputs = content.parse_terminated(output, Token![,])?;
        outputs.into_iter().collect()
    } else {
        let name = Ident::new("result", input.span());
        vec![((name, input.parse()?), unknown(input)?)]
    };
    let marked = outputs.iter().filter(|(_, unknown)| *unknown);
    let marked = marked.map(|((name, _), _)| name.clone()).collect();
    let results = outputs.into_iter().map(|(result, _)| result).collect();
    Ok((results, marked))
}

fn unknown(input: ParseStream) -> Result<bool> {
    let found = input.peek(Token![=]);
    if found {
        input.parse::<Token![=]>()?;
        input.parse::<kw::unknown>()?;
    }
    Ok(found)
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
