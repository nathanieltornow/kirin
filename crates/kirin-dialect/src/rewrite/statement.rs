//! Answer what a rewrite rule asks about one statement.

use syn::{Error, Ident, Result};

use crate::syntax::*;

impl Statement {
    /// Return each keyword with its variant in the name enum, if the statement is a family.
    pub fn members(&self) -> impl Iterator<Item = (&Ident, Option<&Ident>)> {
        let (one, family) = match &self.keyword {
            Keyword::One(keyword) => (Some((keyword, None)), &[][..]),
            Keyword::Family(_, members) => (None, &members[..]),
        };
        let family = family
            .iter()
            .map(|member| (&member.keyword, Some(&member.variant)));
        one.into_iter().chain(family)
    }

    pub fn result_types(&self) -> impl Iterator<Item = &ValueType> {
        let updated = self.updates().map(|(_, ty)| ty);
        updated.chain(self.results.iter().map(|(_, ty)| ty))
    }

    pub fn has_open_result(&self) -> bool {
        self.result_types().any(|ty| self.has_variable(ty))
    }

    pub fn check_operands(&self, keyword: &Ident, given: usize) -> Result<()> {
        let count = self.operands().count();
        if count == given {
            return Ok(());
        }
        let message = format!("`{keyword}` takes {count} operands, and the rule gives {given}.");
        Err(Error::new(keyword.span(), message))
    }
}
