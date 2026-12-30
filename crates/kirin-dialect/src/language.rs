//! Generate a language: the enum of its dialects, its stage and its program type.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::{Error, LitStr, Result, Token, Type, token};

use crate::statement::camel_case;
use crate::syntax::*;

mod kw {
    syn::custom_keyword!(language);
    syn::custom_keyword!(stage);
}

/// Hold a definition such as `pub language Toy: Ty = Core + Tokens(TokenOp) in stage "main";`.
pub struct Language {
    /// Hold the language as a dialect that defines no statement itself.
    dialect: Dialect,
    stage: LitStr,
}

impl Parse for Language {
    fn parse(input: ParseStream) -> Result<Self> {
        let attrs = Attrs::parse(input)?;
        if let Some(format) = &attrs.format {
            return Err(Error::new(format.span(), "A language has no format."));
        }
        let vis = input.parse()?;
        input.parse::<kw::language>()?;
        let name = input.parse()?;
        input.parse::<Token![:]>()?;
        let ty = input.parse()?;
        input.parse::<Token![=]>()?;
        let mut wrapped = Vec::new();
        loop {
            wrapped.push(part(input)?);
            if !input.peek(Token![+]) {
                break;
            }
            input.parse::<Token![+]>()?;
        }
        input.parse::<Token![in]>()?;
        input.parse::<kw::stage>()?;
        let stage = input.parse()?;
        input.parse::<Token![;]>()?;
        let dialect = Dialect {
            attrs,
            vis,
            traits: Traits::default(),
            name,
            generics: syn::Generics::default(),
            ty,
            types: None,
            aliases: Vec::new(),
            statements: Vec::new(),
            wrapped,
            rewrites: Vec::new(),
        };
        Ok(Self { dialect, stage })
    }
}

/// Parse one dialect, such as `Arith<Ty>`, or `Tokens(TokenOp)` to name the variant.
fn part(input: ParseStream) -> Result<Wrapped> {
    let attrs = Attrs::parse(input)?;
    if input.peek2(token::Paren) {
        let variant = input.parse()?;
        let content;
        syn::parenthesized!(content in input);
        let ty = content.parse()?;
        return Ok(Wrapped { attrs, variant, ty });
    }
    let ty = input.call(Type::without_plus)?;
    let last = match &ty {
        Type::Path(path) => path.path.segments.last(),
        _ => None,
    };
    let Some(last) = last else {
        let message = "Name the variant, as in `Tokens(TokenOp)`.";
        return Err(Error::new_spanned(ty, message));
    };
    let variant = last.ident.clone();
    Ok(Wrapped { attrs, variant, ty })
}

impl Language {
    pub fn expand(&self) -> Result<TokenStream> {
        let Self { dialect, stage } = self;
        let language = dialect.wrapper()?;
        let Dialect {
            attrs, vis, name, ..
        } = dialect;
        let stage_name = format_ident!("{name}Stage");
        let program = format_ident!("{name}Program");
        let label = stage.value();
        let variant: syn::Ident = syn::parse_str(&label)
            .map(|label| camel_case(&label))
            .map_err(|_| Error::new(stage.span(), "The name of a stage must be an identifier."))?;
        let interpret = attrs
            .derives("Interpretable")
            .then(|| quote! { ::kirin_interpreter::InterpDispatch, });
        let each = &attrs.each;
        let stage_doc = format!("Hold the stage `@{label}` of a program in [`{name}`].");
        let program_doc = format!("Hold a program whose stage `@{label}` uses [`{name}`].");
        Ok(quote! {
            #language

            #[doc = #stage_doc]
            #[derive(
                Debug,
                ::kirin::prelude::StageMeta,
                ::kirin::prelude::ParseDispatch,
                ::kirin::prelude::RenderDispatch,
                #interpret
            )]
            #(#[#each])*
            #vis enum #stage_name {
                #[stage(name = #stage)]
                #variant(::kirin::prelude::StageInfo<#name>),
            }

            #[doc = #program_doc]
            #vis type #program = ::kirin::prelude::Program<#stage_name>;
        })
    }
}
