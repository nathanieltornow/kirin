//! Handle the type parameters of a dialect.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, GenericParam, Result};

use crate::syntax::*;

impl Dialect {
    pub fn check_generics(&self) -> Result<()> {
        for param in &self.generics.params {
            if !matches!(param, GenericParam::Type(_)) {
                let message = "A dialect can only have type parameters, such as `T`.";
                return Err(Error::new_spanned(param, message));
            }
        }
        Ok(())
    }

    /// Return the field that uses every type parameter, because Rust rejects a struct with an unused one.
    pub fn marker(&self) -> Option<TokenStream> {
        let params: Vec<_> = self
            .generics
            .type_params()
            .map(|param| &param.ident)
            .collect();
        let vis = &self.vis;
        (!params.is_empty()).then(|| {
            quote! {
                #[kirin(default)]
                #vis marker: ::std::marker::PhantomData<(#(#params,)*)>
            }
        })
    }
}
