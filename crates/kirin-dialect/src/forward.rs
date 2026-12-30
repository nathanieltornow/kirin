//! Generate the rule that a forward analysis runs for a statement.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, Result};

use crate::syntax::*;

impl Dialect {
    /// Return the rule of one statement: each `update` result keeps the fact of its operand, and nothing is known about an `unknown` result.
    pub fn forward_struct(&self, statement: &Statement) -> Result<TokenStream> {
        let name = statement.struct_name();
        let fail = |message: &str| Err(Error::new(name.span(), message));
        match (self.attrs.forward, statement.attrs.forward) {
            (None, None) if statement.unknown.is_empty() => return Ok(TokenStream::new()),
            (None, _) => {
                return fail(
                    "Put `#[forward]` on the dialect to use `unknown` or `#[forward(skip)]`.",
                );
            }
            (Some(_), Some(Forward::Skip)) if statement.unknown.is_empty() => {
                return Ok(TokenStream::new());
            }
            (Some(_), Some(_)) => {
                return fail(
                    "A statement of a `#[forward]` dialect takes only `#[forward(skip)]`, and then no `unknown` result.",
                );
            }
            (Some(_), None) => {}
        }
        if !statement.bodies.is_empty() || statement.ends_block() {
            return fail(
                "The macro cannot write the rule of a statement that owns or ends a block. Write the rule in Rust and put `#[forward(skip)]` here.",
            );
        }
        for (result, _) in &statement.results {
            if !statement.unknown.contains(result) {
                let message = format!(
                    "The rule needs a fact about `{result}`. Write `= unknown` after its type, or write the rule in Rust and put `#[forward(skip)]` here."
                );
                return Err(Error::new(result.span(), message));
            }
        }
        let mut lines = Vec::new();
        if statement.updates().next().is_some() {
            lines.push(quote! {
                for (operand, result) in self.updates() {
                    let fact = interp.read(operand)?;
                    interp.write(result, fact)?;
                }
            });
        }
        let top = quote! { ::kirin::ir::HasTop::top() };
        for (result, ty) in &statement.results {
            lines.push(match ty.list {
                true => quote! { for result in &self.#result { interp.write(*result, #top)?; } },
                false => quote! { interp.write(self.#result, #top)?; },
            });
        }
        let bound =
            (!statement.results.is_empty()).then(|| quote! { __I::Value: ::kirin::ir::HasTop, });
        Ok(self.forward_impl(
            &name,
            bound.into_iter().collect(),
            quote! {
                #(#lines)*
                Ok(::kirin_interpreter::dialect::SparseForwardEffect::Next)
            },
        ))
    }

    /// Return the rule that runs the rule of each variant, unless `Interpretable` is a derive of the dialect and writes it.
    pub fn forward_enum(&self) -> TokenStream {
        if self.attrs.forward.is_none() || self.attrs.derives("Interpretable") {
            return TokenStream::new();
        }
        let (_, args, _) = self.generics.split_for_impl();
        let own = self.statements.iter().map(|statement| {
            let name = statement.struct_name();
            (name.clone(), quote! { #name #args })
        });
        let wrapped = self
            .wrapped
            .iter()
            .map(|Wrapped { variant, ty, .. }| (variant.clone(), quote! { #ty }));
        let (variants, types): (Vec<_>, Vec<_>) = own.chain(wrapped).unzip();
        let rule = quote! { ::kirin_interpreter::dialect::Interpretable };
        let key = quote! { ::kirin_interpreter::dialect::ForwardEval };
        self.forward_impl(
            &self.name,
            quote! { #(#types: #rule<__I, #key>,)* },
            quote! {
                match self {
                    #(Self::#variants(statement) => #rule::<__I, #key>::interpret(statement, interp),)*
                }
            },
        )
    }

    fn forward_impl(
        &self,
        name: &syn::Ident,
        bounds: TokenStream,
        rule: TokenStream,
    ) -> TokenStream {
        let (_, args, where_clause) = self.generics.split_for_impl();
        let params = &self.generics.params;
        let predicates = where_clause.map(|clause| &clause.predicates).into_iter();
        quote! {
            impl<__I, #params> ::kirin_interpreter::dialect::Interpretable<
                __I,
                ::kirin_interpreter::dialect::ForwardEval,
            > for #name #args
            where
                __I: ::kirin_interpreter::dialect::SparseForwardInterp,
                #bounds
                #(#predicates)*
            {
                fn interpret(&self, interp: &mut __I) -> ::std::result::Result<__I::Effect, __I::Error> {
                    #rule
                }
            }
        }
    }
}

impl Attrs {
    /// Tell whether the item has the derive `name`.
    pub fn derives(&self, name: &str) -> bool {
        let mut found = false;
        for attr in self
            .item
            .iter()
            .filter(|attr| attr.path().is_ident("derive"))
        {
            // A derive that does not parse gives its own error in the generated item.
            let _ = attr.parse_nested_meta(|meta| {
                let last = meta.path.segments.last();
                found |= last.is_some_and(|segment| segment.ident == name);
                Ok(())
            });
        }
        found
    }
}
