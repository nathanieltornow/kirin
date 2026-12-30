//! Parse one statement.

use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Error, Result, Token, braced, parenthesized, token};

use super::keyword::keyword;
use super::{kw, value};
use crate::syntax::*;

impl Wrapped {
    pub fn parse(input: ParseStream, attrs: Attrs) -> Result<Self> {
        if let Some(format) = &attrs.format {
            let message = "A wrapped statement keeps its own format.";
            return Err(Error::new(format.span(), message));
        }
        input.parse::<kw::wrap>()?;
        let variant = input.parse()?;
        let content;
        parenthesized!(content in input);
        let ty = content.parse()?;
        input.parse::<Token![;]>()?;
        Ok(Self { attrs, variant, ty })
    }
}

impl Statement {
    pub fn parse(input: ParseStream, attrs: Attrs) -> Result<Self> {
        let traits: Traits = input.parse()?;
        let (keyword, variables) = keyword(input)?;
        let vars = variables.iter().map(|(name, _)| name.clone()).collect();
        let bounds = variables
            .into_iter()
            .filter_map(|(name, class)| Some((name, class?)))
            .collect();
        let content;
        parenthesized!(content in input);
        let params = Punctuated::<Param, Token![,]>::parse_terminated(&content)?;
        let mut bodies = Vec::new();
        if input.peek(token::Brace) {
            let content;
            braced!(content in input);
            bodies.extend(Punctuated::<Body, Token![,]>::parse_terminated(&content)?);
        }
        let mut never_returns = false;
        let (mut results, mut unknown) = (Vec::new(), Vec::new());
        if input.peek(Token![->]) {
            input.parse::<Token![->]>()?;
            if input.peek(Token![!]) {
                let never = input.parse::<Token![!]>()?;
                if !traits.terminator {
                    let message = "Only a `terminator` can have the type `!`.";
                    return Err(Error::new(never.span, message));
                }
                never_returns = true;
            } else {
                (results, unknown) = value::results(input)?;
            }
        }
        let mut conditions = Vec::new();
        if input.peek(Token![where]) {
            input.parse::<Token![where]>()?;
            while !input.peek(Token![;]) {
                conditions.push(input.parse()?);
                if input.peek(Token![,]) {
                    input.parse::<Token![,]>()?;
                } else if !input.peek(Token![;]) {
                    return Err(input.error("expected `,`, `else` or `;` after a condition"));
                }
            }
        }
        input.parse::<Token![;]>()?;
        Ok(Self {
            attrs,
            traits,
            keyword,
            vars,
            bounds,
            params: params.into_iter().collect(),
            bodies,
            results,
            unknown,
            conditions,
            never_returns,
        })
    }
}

impl Parse for Param {
    fn parse(input: ParseStream) -> Result<Self> {
        if input.peek(Token![const]) {
            input.parse::<Token![const]>()?;
            let name = input.parse()?;
            input.parse::<Token![:]>()?;
            let ty = input.parse()?;
            let mut default = None;
            if input.peek(Token![=]) {
                input.parse::<Token![=]>()?;
                default = Some(input.parse()?);
            }
            return Ok(Self::Const { name, ty, default });
        }
        if input.peek(kw::jump) && !input.peek2(Token![:]) {
            input.parse::<kw::jump>()?;
            let target = input.parse()?;
            let mut args = None;
            if input.peek(token::Paren) {
                let content;
                parenthesized!(content in input);
                args = Some((content.parse()?, ValueType::any_list()));
            }
            return Ok(Self::Jump { target, args });
        }
        let update = input.peek(kw::update) && !input.peek2(Token![:]);
        if update {
            input.parse::<kw::update>()?;
        }
        let (name, ty) = value::named_type(input)?;
        let mut convert = None;
        if input.peek(Token![as]) {
            input.parse::<Token![as]>()?;
            convert = Some(input.parse()?);
        }
        Ok(Self::Operand {
            name,
            ty,
            update,
            convert,
        })
    }
}

impl Parse for Condition {
    fn parse(input: ParseStream) -> Result<Self> {
        let test = input.parse()?;
        let mut message = None;
        if input.peek(Token![else]) {
            input.parse::<Token![else]>()?;
            message = Some(input.parse()?);
        }
        Ok(Self { test, message })
    }
}
