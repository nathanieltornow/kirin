//! Parse a `rewrite` block.

use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{
    Error, GenericParam, Generics, Ident, Result, Token, braced, ext::IdentExt, parenthesized,
    token,
};

use super::kw;
use crate::syntax::*;

impl RewriteBlock {
    pub fn parse(input: ParseStream, attrs: Attrs) -> Result<Self> {
        input.parse::<kw::rewrite>()?;
        let name: Ident = input.parse()?;
        let generics: Generics = input.parse()?;
        let mut params = generics.params.into_iter();
        let (language, bounds) = match (params.next(), params.next()) {
            (None, _) => (Ident::new("L", name.span()), Vec::new()),
            (Some(GenericParam::Type(param)), None) => {
                (param.ident, param.bounds.into_iter().collect())
            }
            (Some(param), _) => {
                let message =
                    "A `rewrite` block has one parameter for the language, such as `L: MyTrait`.";
                return Err(Error::new(param.span(), message));
            }
        };
        let content;
        braced!(content in input);
        let mut rules = Vec::new();
        while !content.is_empty() {
            rules.push(content.parse()?);
        }
        Ok(Self {
            docs: attrs.item,
            name,
            language,
            bounds,
            rules,
        })
    }
}

impl Parse for RewriteRule {
    fn parse(input: ParseStream) -> Result<Self> {
        let pattern = input.parse()?;
        if !matches!(pattern, Term::Call(..)) {
            return Err(input.error("A rule starts with a statement, as in `x(x(q)) => q;`."));
        }
        input.parse::<Token![=>]>()?;
        let results = if input.peek(token::Paren) {
            terms(input)?
        } else {
            vec![input.parse()?]
        };
        input.parse::<Token![;]>()?;
        Ok(Self { pattern, results })
    }
}

impl Parse for Term {
    fn parse(input: ParseStream) -> Result<Self> {
        if input.peek(Token![_]) {
            return Ok(Self::Any(input.parse::<Token![_]>()?.span()));
        }
        let name = input.call(Ident::parse_any)?;
        if !input.peek(token::Paren) {
            return Ok(Self::Variable(name));
        }
        Ok(Self::Call(name, terms(input)?))
    }
}

fn terms(input: ParseStream) -> Result<Vec<Term>> {
    let content;
    parenthesized!(content in input);
    let terms = Punctuated::<Term, Token![,]>::parse_terminated(&content)?;
    Ok(terms.into_iter().collect())
}
