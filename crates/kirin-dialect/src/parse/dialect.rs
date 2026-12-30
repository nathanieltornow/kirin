use syn::parse::{Parse, ParseStream};
use syn::{Error, Ident, Result, Token, braced, parenthesized, token};

use super::kw;
use super::types::types;
use crate::syntax::*;

impl Parse for Dialect {
    fn parse(input: ParseStream) -> Result<Self> {
        let attrs = Attrs::parse(input)?;
        if let Some(format) = &attrs.format {
            return Err(Error::new(
                format.span(),
                "Only a statement can have a format.",
            ));
        }
        let vis = input.parse()?;
        let traits: Traits = input.parse()?;
        if traits.constant {
            return Err(input.error("Only a statement can be a `constant`."));
        }
        input.parse::<kw::dialect>()?;
        let name = input.parse()?;
        let generics = input.parse()?;
        input.parse::<Token![:]>()?;
        let ty = input.parse()?;
        let body;
        braced!(body in input);
        let types = match body.peek(kw::types) && body.peek2(token::Brace) {
            true => Some(types(&body)?),
            false => None,
        };
        let mut aliases = Vec::new();
        while body.peek(Token![type]) {
            aliases.push(body.parse()?);
        }
        let mut statements = Vec::new();
        let mut wrapped = Vec::new();
        let mut rewrites = Vec::new();
        while !body.is_empty() {
            let attrs = Attrs::parse(&body)?;
            if let Some(each) = attrs.each.first() {
                let message = "Only a dialect can have `#[each(...)]`.";
                return Err(Error::new_spanned(each, message));
            }
            if body.peek(kw::rewrite) && body.peek2(Ident) {
                rewrites.push(RewriteBlock::parse(&body, attrs)?);
            } else if body.peek(kw::wrap) && !body.peek2(token::Paren) {
                wrapped.push(Wrapped::parse(&body, attrs)?);
            } else {
                statements.push(Statement::parse(&body, attrs)?);
            }
        }
        if statements.is_empty() {
            return Err(body.error("A dialect needs at least one statement."));
        }
        Ok(Self {
            attrs,
            vis,
            traits,
            name,
            generics,
            ty,
            types,
            aliases,
            statements,
            wrapped,
            rewrites,
        })
    }
}

impl Parse for Alias {
    fn parse(input: ParseStream) -> Result<Self> {
        input.parse::<Token![type]>()?;
        let name = input.parse()?;
        let mut params = Vec::new();
        if input.peek(token::Paren) {
            let content;
            parenthesized!(content in input);
            params.extend(content.parse_terminated(Ident::parse, Token![,])?);
        }
        input.parse::<Token![=]>()?;
        let value = input.parse()?;
        input.parse::<Token![;]>()?;
        Ok(Self {
            name,
            params,
            value,
        })
    }
}
