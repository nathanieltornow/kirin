//! Generate the `VerifyType` and the `PyAnnotation` impls from the `types` block.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{Error, Ident, Result};

use crate::syntax::*;

impl Class {
    /// Hold the word of each class, its method of `VerifyType`, and what a type of the class is.
    pub const ALL: [(Self, &str, &str, &str); 7] = [
        (Self::Linear, "linear", "is_linear", "a linear type"),
        (Self::Bool, "bool", "is_bool", "a truth value"),
        (Self::Integer, "integer", "is_integer", "an integer type"),
        (Self::Float, "float", "is_float", "a float type"),
        (Self::Number, "number", "is_number", "a numeric type"),
        (Self::Index, "index", "is_index", "a type for an index"),
        (Self::Bits, "bits", "is_bits", "a type for bits"),
    ];

    /// Return the method that tests a type, and what a type of the class is.
    pub fn method(self) -> (Ident, &'static str) {
        let (_, _, method, words) = Self::ALL
            .into_iter()
            .find(|(class, ..)| *class == self)
            .expect("the table holds every class");
        (Ident::new(method, Span::call_site()), words)
    }
}

impl Dialect {
    pub fn verify_type(&self) -> Result<Option<TokenStream>> {
        let Some(lines) = &self.types else {
            return Ok(None);
        };
        if !self.generics.params.is_empty() {
            let message =
                "A dialect with type parameters has no type to implement `VerifyType` for.";
            return Err(Error::new(self.name.span(), message));
        }
        let ty = &self.ty;
        let mut classes = Vec::new();
        for (class, ..) in Class::ALL {
            let mut tests = Vec::new();
            for line in lines {
                match line {
                    TypeLine::Class(own, patterns) if *own == class => {
                        for pattern in patterns {
                            tests.push(self.test(pattern)?);
                        }
                    }
                    _ => {}
                }
            }
            if !tests.is_empty() {
                let (method, _) = class.method();
                classes.push(quote! { fn #method(&self) -> bool { #(#tests)||* } });
            }
        }
        let is_plain =
            |pattern: &&TypePattern| pattern.fields.is_empty() && pattern.guard.is_none();
        let mut names = Vec::new();
        for line in lines {
            let TypeLine::Class(class, patterns) = line else {
                continue;
            };
            let python = match class {
                Class::Bool => Some("bool"),
                Class::Integer => Some("int"),
                Class::Float => Some("float"),
                _ => None,
            };
            for (index, TypePattern { name, .. }) in patterns.iter().filter(is_plain).enumerate() {
                names.extend(
                    python
                        .filter(|_| index == 0)
                        .map(|word| (word.to_string(), name)),
                );
                names.push((name.to_string(), name));
            }
        }
        // The first line that gives a word its type wins.
        let mut seen = std::collections::BTreeSet::new();
        names.retain(|(word, _)| seen.insert(word.clone()));
        let truth = names.iter().find(|(word, _)| word == "bool");
        let bool_type = truth.map(|(_, name)| {
            quote! { fn bool_type() -> Option<Self> { Some(#ty::#name) } }
        });
        let annotations = (!self.attrs.python.is_empty()).then(|| {
            let arms = names
                .iter()
                .map(|(word, name)| quote! { #word => Some(#ty::#name) });
            quote! {
                impl ::kirin_python::PyAnnotation for #ty {
                    fn named(name: &str) -> Option<Self> {
                        match name { #(#arms,)* _ => None }
                    }
                }
            }
        });
        let mut subtypes = Vec::new();
        for line in lines {
            if let TypeLine::Subtype(name, target) = line {
                self.check_variant(name)?;
                self.check_variant(target)?;
                subtypes.push(quote! {
                    || (*self == #ty::#name && *target == #ty::#target)
                });
            }
        }
        let fits = (!subtypes.is_empty()).then(|| {
            quote! {
                fn fits(&self, target: &Self) -> bool {
                    self.is_linear() == target.is_linear() && (self == target #(#subtypes)*)
                }
            }
        });
        Ok(Some(quote! {
            impl ::kirin_verify::VerifyType for #ty { #(#classes)* #bool_type #fits }

            #annotations
        }))
    }

    /// Return the Rust expression that tests whether `self` matches `pattern`.
    fn test(&self, pattern: &TypePattern) -> Result<TokenStream> {
        let TypePattern {
            name,
            fields,
            guard,
        } = pattern;
        self.check_variant(name)?;
        let ty = &self.ty;
        let fields = (!fields.is_empty()).then(|| quote! { (#(#fields),*) });
        let guard = guard.as_ref().map(|guard| quote! { if #guard });
        Ok(quote! { ::std::matches!(self, #ty::#name #fields #guard) })
    }

    fn check_variant(&self, name: &Ident) -> Result<()> {
        match self.alias(name) {
            None => Ok(()),
            Some(_) => {
                let message = format!(
                    "`{name}` is a `type` line. Name a variant of the type of the language."
                );
                Err(Error::new(name.span(), message))
            }
        }
    }
}
