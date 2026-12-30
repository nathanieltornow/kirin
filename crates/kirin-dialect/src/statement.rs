//! Compute the names, the fields and the text format of one statement.

use syn::ext::IdentExt;
use syn::{Error, Ident, Result, Type};

use crate::syntax::*;

/// Describe one field of a statement struct, in the order of the struct.
pub enum Field<'a> {
    Const(&'a Ident, &'a Type),
    Operand(&'a Ident, &'a ValueType),
    Body(&'a Body),
    Jump(&'a Ident),
    Result(Ident, &'a ValueType),
}

impl Statement {
    /// Return the name of the struct, such as `SqrtX` for the keyword `sqrt_x`.
    pub fn struct_name(&self) -> Ident {
        match &self.keyword {
            Keyword::One(keyword) => camel_case(keyword),
            Keyword::Family(name, _) => name.clone(),
        }
    }

    pub fn fields(&self) -> Vec<Field<'_>> {
        let params = self.params.iter().flat_map(|param| match param {
            Param::Const { name, ty, .. } => vec![Field::Const(name, ty)],
            Param::Operand { name, ty, .. } => vec![Field::Operand(name, ty)],
            Param::Jump { target, args } => {
                let args = args.iter().map(|(name, ty)| Field::Operand(name, ty));
                [Field::Jump(target)].into_iter().chain(args).collect()
            }
        });
        let bodies = self.bodies.iter().map(Field::Body);
        let updated = self
            .updates()
            .map(|(name, ty)| Field::Result(updated(name), ty));
        let results = self
            .results
            .iter()
            .map(|(name, ty)| Field::Result(name.clone(), ty));
        params.chain(bodies).chain(updated).chain(results).collect()
    }

    /// Return the value that a `constant` statement holds.
    pub fn constant(&self) -> Option<&Ident> {
        match &self.fields()[..] {
            [Field::Const(name, _), Field::Result(..)] if self.traits.constant => Some(name),
            _ => None,
        }
    }

    pub fn check_constant(&self) -> Result<()> {
        if self.traits.constant && self.constant().is_none() {
            let message = "A `constant` has one `const` value and one result, as in `constant int(const value: i64) -> Int`.";
            return Err(Error::new(self.struct_name().span(), message));
        }
        Ok(())
    }

    /// Return the name and the type of each `update` operand.
    pub fn updates(&self) -> impl Iterator<Item = (&Ident, &ValueType)> {
        self.params.iter().filter_map(|param| match param {
            Param::Operand {
                name,
                ty,
                update: true,
                ..
            } => Some((name, ty)),
            _ => None,
        })
    }

    /// Return true if the statement ends its block. A statement with a target block always does.
    pub fn ends_block(&self) -> bool {
        self.traits.terminator || self.jumps().next().is_some()
    }

    /// Return the target block and the list of passed values of each `jump`.
    pub fn jumps(&self) -> impl Iterator<Item = (&Ident, Option<&Ident>)> {
        self.params.iter().filter_map(|param| match param {
            Param::Jump { target, args } => Some((target, args.as_ref().map(|(name, _)| name))),
            _ => None,
        })
    }

    /// Return true if `ty` is a type variable or has one in its arguments.
    pub fn has_variable(&self, ty: &ValueType) -> bool {
        let names = ty.names();
        self.vars.iter().any(|var| names.contains(&var.to_string()))
    }

    /// Return the operand or the result with the name that `entry` holds.
    pub fn value_named(&self, entry: &ValueType) -> Option<(Ident, &ValueType)> {
        self.fields().into_iter().find_map(|field| match field {
            Field::Operand(name, ty) if entry.name.as_ref() == Some(name) => {
                Some((name.clone(), ty))
            }
            Field::Result(name, ty) if entry.name.as_ref() == Some(&name) => Some((name, ty)),
            _ => None,
        })
    }

    /// Return the text format that the statement sets, or the default format.
    pub fn format(&self) -> Result<String> {
        if let Some(format) = &self.attrs.format {
            return Ok(format.value());
        }
        let is_open = |ty: &ValueType| ty.list || ty.name.is_none() || self.has_variable(ty);
        let needs_format = self.fields().iter().any(|field| match field {
            Field::Const(..) => false,
            Field::Operand(_, ty) => ty.list,
            Field::Body(_) | Field::Jump(_) => true,
            Field::Result(_, ty) => is_open(ty),
        });
        let mut format = match &self.keyword {
            Keyword::One(keyword) => format!("${}", keyword.unraw()),
            Keyword::Family(..) => "{name}".to_string(),
        };
        if needs_format {
            return Err(Error::new(
                self.struct_name().span(),
                "A statement with a body, a target block, a list or a result of an open type needs `#[format = \"...\"]`.",
            ));
        }
        let mut separator = " ";
        for field in self.fields() {
            match field {
                Field::Const(name, _) => format += &format!(" {{{name}}}"),
                Field::Operand(name, _) => {
                    format += &format!("{separator}{{{name}}}");
                    separator = ", ";
                }
                Field::Body(_) | Field::Jump(_) | Field::Result(..) => {}
            }
        }
        Ok(format)
    }
}

/// Return the name of the result that continues the operand `name`.
pub fn updated(name: &Ident) -> Ident {
    Ident::new(&format!("{}_out", name.unraw()), name.span())
}

/// Return `name` in camel case, such as `SqrtX` for `sqrt_x`.
pub fn camel_case(name: &Ident) -> Ident {
    let mut camel = String::new();
    for word in name.unraw().to_string().split('_') {
        let mut letters = word.chars();
        camel.extend(letters.next().map(|letter| letter.to_ascii_uppercase()));
        camel.push_str(letters.as_str());
    }
    Ident::new(&camel, name.span())
}
