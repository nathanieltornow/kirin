use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Expr, Ident, LitStr, Path, Token};

/// Hold one `#[python(...)]` attribute: one Python form of a statement.
#[derive(Default)]
pub struct PythonAttr {
    pub skip: bool,
    /// Hold the Python source of the functions that belong to the dialect.
    pub library: Option<Expr>,
    pub name: Option<LitStr>,
    /// Hold the Python syntax that builds the statement, such as `+` or `if`. A statement without one is a call.
    pub syntax: Option<LitStr>,
    pub set: Vec<(Ident, Expr)>,
    pub update: Vec<(Ident, Ident)>,
    pub convert: Vec<(Ident, Path)>,
    /// Name the type of an operand for the expressions in `infer` and `types`.
    pub bind: Vec<(Ident, Ident)>,
    pub infer: Vec<(Ident, Expr)>,
    pub types: Vec<(Ident, Expr)>,
    pub accepts: Vec<(Ident, Expr)>,
    pub needs: Vec<(Ident, Expr)>,
}

const KEYS: &str = "expected `skip`, `library`, `name`, `set`, `update`, `convert`, `bind`, `infer`, `types`, `accepts`, `needs`, `operator`, `unary`, `index`, `borrow`, `restore`, `not`, `constant`, `discard`, `return`, `yield`, `if`, `for` or `while`";

impl PythonAttr {
    /// Parse every `#[python(...)]` attribute in `attrs`.
    pub fn parse_all(attrs: &[syn::Attribute]) -> syn::Result<Vec<Self>> {
        attrs
            .iter()
            .filter(|attr| attr.path().is_ident("python"))
            .map(|attr| match attr.meta {
                syn::Meta::Path(_) => syn::parse2(proc_macro2::TokenStream::new()),
                _ => attr.parse_args(),
            })
            .collect()
    }
}

impl Parse for PythonAttr {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut attr = PythonAttr::default();
        while !input.is_empty() {
            let key = input.call(Ident::parse_any)?;
            let word = key.to_string();
            let mut syntax = |name: &str| {
                let name = LitStr::new(name, key.span());
                match attr.syntax.replace(name) {
                    None => Ok(()),
                    Some(_) => Err(syn::Error::new(
                        key.span(),
                        "One attribute gives one Python syntax. Write another `#[python(...)]`.",
                    )),
                }
            };
            match word.as_str() {
                "operator" => {
                    let symbol = string(input)?;
                    syntax(&symbol.value())?;
                }
                "unary" => {
                    let symbol = string(input)?;
                    syntax(&format!("unary {}", symbol.value()))?;
                }
                "index" => syntax("[]")?,
                "borrow" => syntax("[] borrow")?,
                "restore" => syntax("[] restore")?,
                "discard" => syntax("del")?,
                "not" | "constant" | "return" | "yield" | "if" | "for" | "while" => syntax(&word)?,
                "skip" => attr.skip = true,
                "library" => {
                    input.parse::<Token![=]>()?;
                    attr.library = Some(input.parse()?);
                }
                "name" => attr.name = Some(string(input)?),
                "set" => attr.set.extend(entries(input)?),
                "update" => attr.update.extend(entries(input)?),
                "convert" => attr.convert.extend(entries(input)?),
                "bind" => attr.bind.extend(entries(input)?),
                "infer" => attr.infer.extend(entries(input)?),
                "types" => attr.types.extend(entries(input)?),
                "accepts" => attr.accepts.extend(entries(input)?),
                "needs" => attr.needs.extend(entries(input)?),
                _ => return Err(syn::Error::new(key.span(), KEYS)),
            }
            if !input.is_empty() {
                input.parse::<Token![,]>()?;
            }
        }
        Ok(attr)
    }
}

fn string(input: ParseStream) -> syn::Result<LitStr> {
    input.parse::<Token![=]>()?;
    input.parse()
}

/// Parse a parenthesized list of `field = value` entries.
fn entries<T: Parse>(input: ParseStream) -> syn::Result<Vec<(Ident, T)>> {
    let content;
    syn::parenthesized!(content in input);
    let entry = |input: ParseStream| {
        let field: Ident = input.parse()?;
        input.parse::<Token![=]>()?;
        Ok((field, input.parse()?))
    };
    let list = Punctuated::<_, Token![,]>::parse_terminated_with(&content, entry)?;
    Ok(list.into_iter().collect())
}
