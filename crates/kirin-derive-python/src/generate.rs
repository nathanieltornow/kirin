use kirin_derive_toolkit::context::DeriveContext;
use kirin_derive_toolkit::ir::{Input, StandardLayout};
use kirin_derive_toolkit::prelude::darling;
use proc_macro2::TokenStream;
use quote::quote;

use crate::attrs::PythonAttr;
use crate::operation::Operation;

/// Generate the `PyLower` impl of the statement type `ast`.
pub fn generate(ast: &syn::DeriveInput) -> darling::Result<TokenStream> {
    let ir = Input::<StandardLayout>::from_derive_input(ast)?;
    let library = PythonAttr::parse_all(&ast.attrs)?;
    let library: Vec<_> = library
        .into_iter()
        .filter_map(|attr| attr.library)
        .collect();
    ir.compose()
        .add(move |ctx: &DeriveContext<'_, StandardLayout>| emit(ctx, &library))
        .build()
}

fn emit(
    ctx: &DeriveContext<'_, StandardLayout>,
    library: &[syn::Expr],
) -> darling::Result<Vec<TokenStream>> {
    let mut metadata = Vec::new();
    let mut libraries = Vec::new();
    for source in library {
        metadata.push(quote! {
            __operations.extend(::kirin_python::library_operations(#source));
        });
        libraries.push(quote! { __sources.push(#source); });
    }
    let mut syntax = Vec::new();
    let mut attempts = Vec::new();
    let mut arms = Vec::new();
    for statement in ctx.statements.values() {
        let stmt = statement.stmt;
        let target = if ctx.meta.is_enum {
            let variant = &stmt.name;
            quote! { Self::#variant }
        } else {
            quote! { Self }
        };
        let attrs = PythonAttr::parse_all(&stmt.raw_attrs)?;
        if attrs.iter().any(|attr| attr.skip) {
            continue;
        }
        if let Some(wrapper) = statement.wrapper {
            let inner = &wrapper.ty;
            metadata.push(quote! {
                __operations.extend(<#inner as ::kirin_python::PyLower>::operations());
            });
            let value = wrapper.store(quote! { __inner });
            let built = match &wrapper.field.ident {
                Some(field) => quote! { #target { #field: #value } },
                None => quote! { #target(#value) },
            };
            libraries.push(quote! {
                __sources.extend(<#inner as ::kirin_python::PyLower>::library());
            });
            syntax.push(quote! {
                __names.extend(<#inner as ::kirin_python::PyLower>::syntax());
            });
            attempts.push(quote! {
                if let Some(__inner) =
                    <#inner as ::kirin_python::PyLower>::lower_call(__name, __call)?
                {
                    return Ok(Some(#built));
                }
            });
            continue;
        }
        for attr in attrs.into_iter().filter(|attr| attr.library.is_none()) {
            let operation = Operation::new(stmt, attr)?;
            match operation.syntax() {
                Some(name) => syntax.push(quote! { __names.push(#name); }),
                None => metadata.push(operation.metadata()),
            }
            arms.push(operation.arm(&target));
        }
    }

    let name = &ctx.meta.name;
    let ir_type = &ctx.meta.ir_type;
    let (impl_generics, ty_generics, where_clause) = ctx.meta.generics.split_for_impl();
    Ok(vec![quote! {
        #[automatically_derived]
        impl #impl_generics ::kirin_python::PyLower for #name #ty_generics #where_clause {
            type IrType = #ir_type;

            fn operations() -> ::std::vec::Vec<::kirin_python::Operation> {
                let mut __operations = ::std::vec::Vec::new();
                #(#metadata)*
                __operations
            }

            fn library() -> ::std::vec::Vec<&'static str> {
                let mut __sources = ::std::vec::Vec::new();
                #(#libraries)*
                __sources
            }

            fn syntax() -> ::std::vec::Vec<&'static str> {
                let mut __names = ::std::vec::Vec::new();
                #(#syntax)*
                __names
            }

            fn lower_call<__C>(
                __name: &str,
                __call: &mut __C,
            ) -> ::std::result::Result<Option<Self>, ::kirin_python::LowerError>
            where
                __C: ::kirin_python::CallContext<Type = Self::IrType>,
            {
                #(#attempts)*
                #(#arms)*
                Ok(None)
            }
        }
    }])
}

#[cfg(test)]
mod tests {
    use super::generate;

    #[track_caller]
    fn assert_rejects(input: syn::DeriveInput, message: &str) {
        let error = generate(&input).expect_err("the derive fails").to_string();
        assert!(error.contains(message), "{error}");
    }

    #[test]
    fn the_derive_rejects_an_attribute_on_the_wrong_field() {
        assert_rejects(
            syn::parse_quote! {
                #[kirin(type = Ty)]
                #[python(update(qubit = basis))]
                struct Reset { basis: Basis, qubit: SSAValue }
            },
            "`basis` is no `ResultValue` field of `Reset`",
        );
        assert_rejects(
            syn::parse_quote! {
                #[kirin(type = Ty)]
                #[python(set(missing = 1))]
                struct Reset { qubit: SSAValue }
            },
            "`missing` is no plain value field of `Reset`",
        );
    }

    #[test]
    fn the_derive_rejects_a_field_without_a_python_form() {
        assert_rejects(
            syn::parse_quote! {
                #[kirin(type = Ty)]
                #[python]
                struct Loop { body: Block }
            },
            "a value to the field `body`",
        );
    }
}
