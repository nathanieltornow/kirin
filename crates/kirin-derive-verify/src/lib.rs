//! Derive the type check of a statement.

mod generate;
mod rule;

use proc_macro::TokenStream;
use syn::parse_macro_input;

/// Derive `Verify` for a statement, or for a type that wraps other statements.
///
/// A `#[wraps]` variant runs the rule of the statement that it wraps. Every other variant needs a type in `#[kirin(type = ...)]` for each operand and each result. The rule requires these types, and a type can read the other fields.
///
/// The derive gives an error for a field that has no type, and for a body other than the `callable_body` of a function. In these cases, implement `Verify` by hand. A statement that stops the program or defines an integer constant also needs an implementation by hand.
#[proc_macro_derive(Verify, attributes(kirin, wraps))]
pub fn derive_verify(input: TokenStream) -> TokenStream {
    let ast = parse_macro_input!(input as syn::DeriveInput);
    match generate::generate(&ast) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.write_errors().into(),
    }
}
