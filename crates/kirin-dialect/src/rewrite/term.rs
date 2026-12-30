//! Translate the two sides of a rewrite rule, such as `rx(b, rx(a, q)) => rx(sum(a, b), q)`.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::ext::IdentExt;
use syn::{Error, Ident, Result};

use super::block::tuple;
use super::constructor::constructor_name;
use super::side::{Side, Value};
use crate::statement::Field;
use crate::syntax::*;

impl Dialect {
    /// Match `term` at a place that needs the type `needed`, and return each value that it gives.
    pub fn matched(
        &self,
        term: &Term,
        needed: Option<Ident>,
        side: &mut Side,
    ) -> Result<Vec<Value>> {
        let (keyword, terms) = match term {
            Term::Any(span) => {
                if needed.as_ref().is_some_and(|ty| self.is_linear(ty)) {
                    let message = "`_` drops a linear value. Give the value a name, and use it on the right side.";
                    return Err(Error::new(*span, message));
                }
                let name = Ident::new("_", *span);
                return Ok(vec![Value { name, ty: None }]);
            }
            Term::Variable(name) => {
                if name.to_string().starts_with("__") {
                    let message = "The macro uses the names that start with `__`.";
                    return Err(Error::new(name.span(), message));
                }
                side.uses.push(name.clone());
                match side.variable(name) {
                    Some(ty) => self.check_flow(name, ty.as_ref(), needed.as_ref())?,
                    None => side.variables.push(Value {
                        name: name.clone(),
                        ty: needed.clone(),
                    }),
                }
                let name = name.clone();
                return Ok(vec![Value { name, ty: needed }]);
            }
            Term::Call(keyword, terms) => (keyword, terms),
        };
        let statement = self.statement_named(keyword)?.ok_or_else(|| {
            let message = format!("`{keyword}` is no statement of this dialect.");
            Error::new(keyword.span(), message)
        })?;
        let types = self.operand_types(statement);
        let mut operands = Vec::new();
        for term in terms {
            let needed = types.get(operands.len()).cloned().flatten();
            operands.extend(self.matched(term, needed, side)?);
        }
        statement.check_operands(keyword, operands.len())?;
        self.check_flows(keyword, &operands, &types)?;
        let operands = operands.iter().map(|operand| &operand.name);
        let name = statement.struct_name();
        let results = side.fresh(statement.result_types().count());
        let names = tuple(&results);
        let pattern = format_ident!("pattern_{}", keyword.unraw());
        side.lines
            .push(quote! { let #names = match_stmt![#name::#pattern(#(#operands),*)]; });
        side.structs.insert(name);
        let types = statement.result_types();
        let types = types.map(|ty| self.variant(statement, ty));
        let values = results.into_iter().zip(types);
        Ok(values.map(|(name, ty)| Value { name, ty }).collect())
    }

    /// Build `term` at the place `__at`, and return each value that it gives. A name that is no keyword calls a Rust function.
    pub fn built(&self, term: &Term, side: &mut Side) -> Result<Vec<Value>> {
        let (keyword, terms) = match term {
            Term::Any(span) => {
                return Err(Error::new(*span, "Only a pattern can hold `_`."));
            }
            Term::Variable(name) => {
                let Some(ty) = side.variable(name) else {
                    let message = format!("The pattern has no variable `{name}`.");
                    return Err(Error::new(name.span(), message));
                };
                side.uses.push(name.clone());
                let name = name.clone();
                return Ok(vec![Value { name, ty }]);
            }
            Term::Call(keyword, terms) => (keyword, terms),
        };
        let mut operands = Vec::new();
        for term in terms {
            operands.extend(self.built(term, side)?);
        }
        let names: Vec<_> = operands.iter().map(|operand| &operand.name).collect();
        let Some(statement) = self.statement_named(keyword)? else {
            let value = side.fresh(1);
            side.lines.push(quote! {
                let #(#value)* = #keyword(__rewriter, __at, #(::kirin::ir::SSAValue::from(#names)),*)?;
            });
            let values = value.into_iter().map(|name| Value { name, ty: None });
            return Ok(values.collect());
        };
        statement.check_operands(keyword, operands.len())?;
        self.check_flows(keyword, &operands, &self.operand_types(statement))?;
        let name = statement.struct_name();
        let mut results = Vec::new();
        for ty in statement.result_types() {
            let variant = self.variant(statement, ty);
            let ty = self.value_type(statement, ty, &TokenStream::new());
            let ty = ty.filter(|_| !statement.has_open_result()).ok_or_else(|| {
                let message = "A rule cannot build this statement, because its definition leaves the type of a result open.";
                Error::new(keyword.span(), message)
            })?;
            let result = side.fresh(1);
            side.lines
                .push(quote! { let #(#result)* = __rewriter.new_result(#ty); });
            results.extend(result.into_iter().map(|name| Value {
                name,
                ty: variant.clone(),
            }));
        }
        let constructor = constructor_name(keyword);
        let created = results.iter().map(|result| &result.name);
        side.lines.push(quote! {
            let __statement = #name::#constructor(#(::kirin::ir::SSAValue::from(#names),)* #(#created),*);
            __rewriter.create(__at, ::kirin::ir::Embed::embed(__statement))?;
        });
        side.structs.insert(name);
        Ok(results)
    }

    fn statement_named(&self, keyword: &Ident) -> Result<Option<&Statement>> {
        let statement = self
            .statements
            .iter()
            .find(|statement| statement.members().any(|(own, _)| own == keyword));
        let Some(statement) = statement else {
            return Ok(None);
        };
        let plain = statement.fields().iter().all(|field| match field {
            Field::Operand(_, ty) => !ty.list,
            Field::Result(_, ty) => !ty.list,
            Field::Const(..) | Field::Body(_) | Field::Jump(_) => false,
        });
        if !plain || !(self.traits.pure || statement.traits.pure) {
            let message = format!(
                "A rule can use `{keyword}` only if the statement is `pure` and its fields are single operands and results."
            );
            return Err(Error::new(keyword.span(), message));
        }
        Ok(Some(statement))
    }
}
