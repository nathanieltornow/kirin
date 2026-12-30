use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, Result};

use crate::methods;
use crate::statement::Field;
use crate::syntax::*;

pub fn expand(dialect: &Dialect) -> Result<TokenStream> {
    for statement in &dialect.statements {
        dialect.check_types(statement)?;
        let name = statement.struct_name();
        if name == dialect.name {
            let message =
                format!("The dialect and one of its statements both have the name `{name}`.");
            return Err(Error::new(name.span(), message));
        }
    }
    dialect.check_generics()?;
    let types = dialect.verify_type()?;
    let statements = dialect
        .statements
        .iter()
        .map(|statement| dialect.statement(statement))
        .collect::<Result<Vec<_>>>()?;
    let wrapper = dialect.wrapper()?;
    let rewrites = dialect.rewrites()?;
    Ok(quote! { #types #(#statements)* #wrapper #rewrites })
}

impl Dialect {
    fn statement(&self, statement: &Statement) -> Result<TokenStream> {
        let name = statement.struct_name();
        statement.check_constant()?;
        let format = statement.format()?;
        let python = self.python(statement)?;
        let traits = Traits {
            pure: self.traits.pure || statement.traits.pure,
            constant: statement.traits.constant,
            terminator: self.traits.terminator || statement.ends_block(),
        };
        let branch_statement = statement
            .jumps()
            .next()
            .map(|_| quote! { branch_statement, });
        let derives = self.derives(traits, branch_statement);
        let branch = self.branch(statement);
        let docs = &statement.attrs.item;
        let vis = &self.vis;
        let names = self.name_enum(statement);
        let name_field = names.as_ref().map(|(ty, _)| quote! { #vis name: #ty });
        let name_enum = names.map(|(_, tokens)| tokens);
        let fields = statement.fields().into_iter().map(|field| match field {
            Field::Const(name, ty) => quote! { #vis #name: #ty },
            Field::Operand(name, ty) => {
                let ty = list(ty, quote! { ::kirin::prelude::SSAValue });
                quote! { #vis #name: #ty }
            }
            Field::Jump(name) => quote! { #vis #name: ::kirin::ir::Successor },
            Field::Body(Body {
                name,
                kind,
                callable,
                ..
            }) => {
                let ty = match kind {
                    BodyKind::Block => quote! { ::kirin::ir::Block },
                    BodyKind::Cfg => quote! { ::kirin::ir::CFG },
                    BodyKind::DiGraph => quote! { ::kirin::ir::DiGraph },
                    BodyKind::UnGraph => quote! { ::kirin::ir::UnGraph },
                };
                let attr = callable.then(|| quote! { #[kirin(callable_body)] });
                quote! { #attr #vis #name: #ty }
            }
            Field::Result(name, ty) => {
                let value = (!statement.has_variable(ty))
                    .then(|| self.value_type(statement, ty, &TokenStream::new()))
                    .flatten();
                let attr = value.map(|value| quote! { #[kirin(type = #value)] });
                let ty = list(ty, quote! { ::kirin::prelude::ResultValue });
                quote! { #attr #vis #name: #ty }
            }
        });
        let fields: Vec<_> = name_field
            .into_iter()
            .chain(fields)
            .chain(self.marker())
            .collect();
        // The `Dialect` derive writes a statement without fields as a unit struct.
        let body = match fields.is_empty() {
            true => quote! { ; },
            false => quote! { { #(#fields,)* } },
        };
        let methods = methods::of_struct(self, statement);
        let verify = self.verify_struct(statement)?;
        let forward = self.forward_struct(statement)?;
        let (_, _, where_clause) = self.generics.split_for_impl();
        let generics = &self.generics;
        Ok(quote! {
            #name_enum

            #derives
            #(#docs)*
            #[chumsky(format = #format)]
            #python
            #vis struct #name #generics #where_clause #body

            #branch

            #methods

            #verify

            #forward
        })
    }

    /// Return the attributes that every statement struct and the wrapper enum have.
    fn derives(&self, traits: Traits, branch_statement: Option<TokenStream>) -> TokenStream {
        let ty = &self.ty;
        let each = &self.attrs.each;
        let has_python = !self.attrs.python.is_empty();
        let python = has_python.then(|| quote! { ::kirin_python::PyLower });
        let pure = traits.pure.then(|| quote! { pure, });
        let constant = traits.constant.then(|| quote! { constant, });
        let terminator = traits.terminator.then(|| quote! { terminator, });
        quote! {
            #[derive(
                Debug, Clone, PartialEq, Eq, Hash,
                ::kirin::prelude::Dialect,
                ::kirin::prelude::HasParser,
                ::kirin::prelude::PrettyPrint,
                #python
            )]
            #(#[#each])*
            #[kirin(#pure #constant #terminator #branch_statement builders, type = #ty)]
        }
    }

    pub fn wrapper(&self) -> Result<TokenStream> {
        let Self { vis, name, .. } = self;
        let derives = self.derives(self.traits, None);
        let attrs = &self.attrs.item;
        let libraries = self.attrs.python.iter().filter_map(|python| match python {
            Python::Library(library) => Some(quote! { #[python(#library)] }),
            _ => None,
        });
        let (_, args, where_clause) = self.generics.split_for_impl();
        let generics = &self.generics;
        let variants = self.statements.iter().map(|statement| {
            let name = statement.struct_name();
            let pure = statement.traits.pure.then(|| quote! { #[kirin(pure)] });
            let constant = statement
                .traits
                .constant
                .then(|| quote! { #[kirin(constant)] });
            let terminator = statement
                .ends_block()
                .then(|| quote! { #[kirin(terminator)] });
            quote! { #pure #constant #terminator #name(#name #args) }
        });
        let wrapped = self.wrapped.iter().map(|wrapped| {
            let Wrapped { attrs, variant, ty } = wrapped;
            let docs = &attrs.item;
            let skip = matches!(attrs.python[..], [Python::Skip]);
            let skip = skip.then(|| quote! { #[python(skip)] });
            quote! { #(#docs)* #skip #variant(#ty) }
        });
        let methods = methods::of_enum(self);
        let verify = self.verify_enum()?;
        let forward = self.forward_enum();
        Ok(quote! {
            #derives
            #(#libraries)*
            #(#attrs)*
            #[wraps]
            #vis enum #name #generics #where_clause { #(#variants,)* #(#wrapped,)* }

            #methods

            #verify

            #forward
        })
    }
}

fn list(ty: &ValueType, value: TokenStream) -> TokenStream {
    match ty.list {
        true => quote! { Vec<#value> },
        false => value,
    }
}
