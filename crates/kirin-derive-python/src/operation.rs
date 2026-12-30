use kirin_derive_toolkit::ir::fields::{FieldCategory, FieldInfo};
use kirin_derive_toolkit::ir::{StandardLayout, Statement};
use kirin_derive_toolkit::misc::to_snake_case;
use kirin_derive_toolkit::prelude::darling;
use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Expr, Ident};

use crate::attrs::PythonAttr;
use crate::fields::entry;
use crate::shape;

pub type Field = FieldInfo<StandardLayout>;

/// Hold one Python form and the statement that it builds.
pub struct Operation<'a> {
    pub stmt: &'a Statement<StandardLayout>,
    pub attr: PythonAttr,
    name: String,
    /// Hold the fields that the caller passes, in declaration order.
    pub params: Vec<&'a Field>,
}

impl<'a> Operation<'a> {
    /// Check that `attr` fits the fields of `stmt`.
    pub fn new(stmt: &'a Statement<StandardLayout>, attr: PythonAttr) -> darling::Result<Self> {
        shape::check_attr(stmt, &attr)?;
        let is_param = |field: &&Field| match field.category() {
            FieldCategory::Argument => true,
            FieldCategory::Value => {
                let given = |entries: &[(Ident, Expr)]| entry(entries, field).is_some();
                !field.has_default() && !given(&attr.set) && !given(&attr.infer)
            }
            _ => false,
        };
        let params = stmt.fields.iter().filter(is_param).collect();
        let name = match (&attr.syntax, &attr.name) {
            (Some(name), _) | (None, Some(name)) => name.value(),
            (None, None) => to_snake_case(stmt.name.to_string()),
        };
        let operation = Self {
            stmt,
            attr,
            name,
            params,
        };
        shape::check_syntax(&operation)?;
        Ok(operation)
    }

    /// Return the name of the Python syntax, or `None` for a call.
    pub fn syntax(&self) -> Option<&str> {
        self.attr.syntax.as_ref().map(|_| self.name.as_str())
    }

    /// Return the index of `field` in the parameter list.
    pub fn index(&self, field: &Ident) -> Option<usize> {
        self.params
            .iter()
            .position(|param| param.ident.as_ref() == Some(field))
    }

    fn param_names(&self) -> Vec<String> {
        self.params.iter().map(|param| param.to_string()).collect()
    }

    /// Generate the code that adds the operation to the list `__operations`.
    pub fn metadata(&self) -> TokenStream {
        let name = &self.name;
        let params = self.param_names();
        let doc = doc(&self.stmt.raw_attrs);
        quote! {
            __operations.push(::kirin_python::Operation::new(#name, &[#(#params),*], #doc));
        }
    }

    /// Generate the code that builds the statement as `target` if the name matches.
    pub fn arm(&self, target: &TokenStream) -> TokenStream {
        let name = &self.name;
        let params = self.param_names();
        let accepts = self.attr.accepts.iter().filter_map(|(operand, ty)| {
            let index = self.index(operand)?;
            Some(quote! {
                let __type: Self::IrType = #ty;
                __accepted &= __call.accepts(#index, &__type);
            })
        });
        let is_constant = self.syntax() == Some("constant");
        let constant = is_constant.then(|| {
            let field = self.params[0];
            let (name, ty) = (&field.ident, field.value_type());
            quote! {
                let __constant: ::std::option::Option<#ty> = __call.constant(0);
                __accepted &= __constant.is_some();
                let #name = __constant;
            }
        });
        let unwrap = is_constant.then(|| {
            let name = &self.params[0].ident;
            quote! { let ::std::option::Option::Some(#name) = #name else { return Ok(None); }; }
        });
        // A type can depend on an operand, so the code reads the types before it takes the operands.
        let bound = self.attr.bind.iter().map(|(name, operand)| {
            let (local, index) = (format_ident!("__type_of_{}", name), self.index(operand));
            quote! {
                #[allow(non_snake_case)]
                let #local: Self::IrType = __call.ty(#index)?;
            }
        });
        let (results, inputs): (Vec<&Field>, Vec<&Field>) = self
            .stmt
            .fields
            .iter()
            .filter(|field| !is_constant || field.ident != self.params[0].ident)
            .partition(|field| field.category() == FieldCategory::Result);
        let inputs = inputs.into_iter().map(|field| self.input(field));
        let results = results.into_iter().map(|field| self.result(field));
        let fields = self.stmt.fields.iter().map(|field| &field.ident);
        quote! {
            if __name == #name {
                __call.bind(&[#(#params),*])?;
                #[allow(unused_mut)]
                let mut __accepted = true;
                #(#accepts)*
                #constant
                if __accepted {
                    #unwrap
                    #(#bound)*
                    #(#inputs)*
                    #(#results)*
                    return Ok(Some(#target { #(#fields),* }));
                }
            }
        }
    }
}

/// Join the doc comment lines in `attrs`.
fn doc(attrs: &[syn::Attribute]) -> String {
    let lines = attrs.iter().filter_map(|attr| match &attr.meta {
        syn::Meta::NameValue(meta) if meta.path.is_ident("doc") => match &meta.value {
            syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(text),
                ..
            }) => Some(text.value().trim().to_string()),
            _ => None,
        },
        _ => None,
    });
    lines.collect::<Vec<_>>().join("\n")
}
