//! Check the types and the linear values of a rewrite rule.
//!
//! A rule checks only what the definition states: a type that is one variant of the language type, and the `types` block of the same dialect. The type checker of the language checks the rest in the new program.

use syn::{Error, Ident, Result};

use super::side::{Side, Value};
use crate::syntax::*;

impl Dialect {
    /// Return the variant of the language type that `ty` names, or `None` for any other type.
    pub fn variant(&self, statement: &Statement, ty: &ValueType) -> Option<Ident> {
        let name = ty.name.as_ref()?;
        let Some(alias) = self.alias(name) else {
            let is_plain = ty.args.is_empty() && !statement.vars.contains(name);
            return is_plain.then(|| name.clone());
        };
        let syn::Expr::Path(path) = &alias.value else {
            return None;
        };
        let mut owner: Vec<_> = path.path.segments.iter().map(|part| &part.ident).collect();
        let variant = owner.pop()?;
        let language = self.ty.segments.iter().map(|part| &part.ident);
        (alias.params.is_empty() && language.eq(owner)).then(|| variant.clone())
    }

    pub fn operand_types(&self, statement: &Statement) -> Vec<Option<Ident>> {
        let types = statement.operands().map(|(_, ty)| ty);
        types.map(|ty| self.variant(statement, ty)).collect()
    }

    /// Tell whether the `types` block names every value of the type `ty` linear.
    pub fn is_linear(&self, ty: &Ident) -> bool {
        self.types.iter().flatten().any(|line| match line {
            TypeLine::Class(Class::Linear, patterns) => patterns
                .iter()
                .any(|pattern| pattern.name == *ty && pattern.guard.is_none()),
            _ => false,
        })
    }

    /// Require each of `values` to fit the type at the same position of `needed`.
    pub fn check_flows(
        &self,
        place: &Ident,
        values: &[Value],
        needed: &[Option<Ident>],
    ) -> Result<()> {
        let mut pairs = values.iter().zip(needed);
        pairs.try_for_each(|(value, ty)| self.check_flow(place, value.ty.as_ref(), ty.as_ref()))
    }

    /// Require a value of the type `found` to fit the type `needed`. An unknown type passes.
    pub fn check_flow(
        &self,
        place: &Ident,
        found: Option<&Ident>,
        needed: Option<&Ident>,
    ) -> Result<()> {
        let (Some(found), Some(needed)) = (found, needed) else {
            return Ok(());
        };
        let is_subtype =
            self.types.iter().flatten().any(
                |line| matches!(line, TypeLine::Subtype(sub, ty) if sub == found && ty == needed),
            );
        if found == needed || is_subtype {
            return Ok(());
        }
        let message =
            format!("A value has the type `{found}` where the rule needs the type `{needed}`.");
        Err(Error::new(place.span(), message))
    }

    /// Require both sides of a rule to use each linear variable once.
    pub fn check_linear(&self, pattern: &Side, new: &Side) -> Result<()> {
        for variable in &pattern.variables {
            let is_linear = variable.ty.as_ref().is_some_and(|ty| self.is_linear(ty));
            let uses = |side: &Side| {
                side.uses
                    .iter()
                    .filter(|name| **name == variable.name)
                    .count()
            };
            if is_linear && (uses(pattern), uses(new)) != (1, 1) {
                let name = &variable.name;
                let message = format!("Use the linear value `{name}` once on each side.");
                return Err(Error::new(name.span(), message));
            }
        }
        Ok(())
    }
}
