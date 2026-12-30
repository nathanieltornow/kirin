use std::any::Any;

use kirin_ir::{CompileTimeValue, Typeof};

use crate::Checker;

/// Describe the types of a language to the checker.
///
/// The methods with the names of type classes, such as [`is_number`](Self::is_number), let one rule work for many languages. The rules of Kirin's own dialects use them, and so do conditions such as `where T.is_number()` in `dialect!`. The block `types { integer Int; bool Bool; }` of `dialect!` writes them.
pub trait VerifyType: CompileTimeValue {
    /// Return true if a program must use each value of this type exactly once.
    fn is_linear(&self) -> bool {
        false
    }

    /// Return true if a value of this type is a truth value, such as the condition of an `if`.
    fn is_bool(&self) -> bool {
        false
    }

    fn is_integer(&self) -> bool {
        false
    }

    fn is_float(&self) -> bool {
        false
    }

    /// Return true if arithmetic works on this type.
    fn is_number(&self) -> bool {
        self.is_integer() || self.is_float()
    }

    /// Return true if a value of this type can index an array or count a loop.
    fn is_index(&self) -> bool {
        self.is_integer()
    }

    /// Return true if `and`, `or`, `xor` and `not` work on this type.
    fn is_bits(&self) -> bool {
        self.is_integer() || self.is_bool()
    }

    /// Return the type that a comparison gives, or `None` if the language has no type for truth values.
    fn bool_type() -> Option<Self> {
        None
    }

    /// Return true if a value of this type can go where a value of type `target` is needed.
    ///
    /// The default accepts only an equal type. A language with subtypes overrides it. A linear type must fit only a linear type.
    fn fits(&self, target: &Self) -> bool {
        self == target
    }
}

/// Describe the values that the constants of a language with the type `T` hold.
pub trait VerifyConstant<T: VerifyType>: Typeof<T> {
    /// Return true if a constant of type `ty` can hold the value, such as `0` for an unsigned integer.
    fn has_type(&self, ty: &T) -> bool {
        self.type_of() == *ty
    }

    /// Return the value if it is an integer that an `i64` can hold.
    fn integer(&self) -> Option<i64> {
        None
    }
}

/// State the types that a statement needs, for a language with the type `T`.
pub trait Verify<T: VerifyType> {
    /// Check the operands and the results of the statement, and record each mismatch in `checker`.
    fn verify(&self, checker: &mut Checker<'_, T>);

    /// Return true if the statement stops the program, so its function returns no values there.
    ///
    /// Every other terminator without a target block returns its operands to the caller.
    fn never_returns(&self) -> bool {
        false
    }

    /// Return the integer that the statement gives, if the statement is an integer constant.
    ///
    /// Another statement reads it with [`Checker::integer_constant`], for example to check a constant index.
    fn integer_constant(&self) -> Option<i64> {
        None
    }
}

/// Return `value` if it has an integer type of Rust and an `i64` can hold it.
pub fn integer_value(value: &dyn Any) -> Option<i64> {
    macro_rules! find {
        ($($ty:ty),*) => {
            $(if let Some(value) = value.downcast_ref::<$ty>() {
                return i64::try_from(*value).ok();
            })*
        };
    }
    find!(
        i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize
    );
    None
}
