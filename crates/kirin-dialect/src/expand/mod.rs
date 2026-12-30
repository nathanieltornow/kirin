//! Generate the structs, the name enums and the wrapper enum of a dialect.

mod dialect;
#[cfg(test)]
mod tests;

pub use dialect::expand;
