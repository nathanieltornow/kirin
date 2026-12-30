//! Parse the bodies that a statement owns.

use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Error, Ident, Result, Token, parenthesized, token};

use super::kw;
use crate::syntax::*;

impl Parse for Body {
    fn parse(input: ParseStream) -> Result<Self> {
        let callable = input.peek(kw::callable) && input.peek2(Ident);
        if callable {
            input.parse::<kw::callable>()?;
        }
        let repeats = input.peek(Token![loop]);
        if repeats {
            input.parse::<Token![loop]>()?;
        }
        let name: Ident = input.parse()?;
        let mut kind = BodyKind::Block;
        if input.peek(Token![:]) {
            input.parse::<Token![:]>()?;
            let word: Ident = input.parse()?;
            kind = match word.to_string().as_str() {
                "Block" => BodyKind::Block,
                "CFG" => BodyKind::Cfg,
                "DiGraph" => BodyKind::DiGraph,
                "UnGraph" => BodyKind::UnGraph,
                _ => {
                    let message = "A body is a `Block`, a `CFG`, a `DiGraph` or an `UnGraph`.";
                    return Err(Error::new(word.span(), message));
                }
            };
        }
        let mut signature = None;
        if input.peek(token::Paren) {
            let takes = entries(input)?;
            let mut gives = Vec::new();
            if input.peek(Token![->]) {
                input.parse::<Token![->]>()?;
                gives = match input.peek(token::Paren) {
                    true => entries(input)?,
                    false => vec![input.parse()?],
                };
            }
            signature = Some(BlockSignature {
                repeats,
                takes,
                gives,
            });
        }
        let is_block = matches!(kind, BodyKind::Block);
        if (repeats && signature.is_none()) || (signature.is_some() && !is_block) {
            let message = "Write what a `loop` takes and gives, such as `loop body(inputs) -> results`. Only a block can have this part.";
            return Err(Error::new(name.span(), message));
        }
        Ok(Self {
            name,
            kind,
            callable,
            signature,
        })
    }
}

fn entries(input: ParseStream) -> Result<Vec<ValueType>> {
    let content;
    parenthesized!(content in input);
    let entries = Punctuated::<ValueType, Token![,]>::parse_terminated(&content)?;
    Ok(entries.into_iter().collect())
}
