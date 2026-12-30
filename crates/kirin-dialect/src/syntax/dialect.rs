use syn::{Attribute, Expr, Generics, Ident, Pat, Path, Type, Visibility};

use super::RewriteBlock;

pub struct Dialect {
    pub attrs: Attrs,
    pub vis: Visibility,
    pub traits: Traits,
    pub name: Ident,
    pub generics: Generics,
    /// Hold the Rust type of the types in the language, such as `Ty`.
    pub ty: Path,
    /// Hold the lines of the `types` block, or `None` if the dialect has no such block.
    pub types: Option<Vec<TypeLine>>,
    pub aliases: Vec<Alias>,
    pub statements: Vec<Statement>,
    pub wrapped: Vec<Wrapped>,
    pub rewrites: Vec<RewriteBlock>,
}

/// Hold one line of the `types` block.
pub enum TypeLine {
    /// Put types in a class, such as `integer Int, Uint;`.
    Class(Class, Vec<TypePattern>),
    /// Let one type go where another type is needed, such as `subtype Even: Int;`.
    Subtype(Ident, Ident),
}

/// Name a method of `VerifyType` that tests a type.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Linear,
    Bool,
    Integer,
    Float,
    Number,
    Index,
    Bits,
}

/// Match the types of one variant, such as `Array(element) if element.is_linear()`.
pub struct TypePattern {
    pub name: Ident,
    pub fields: Vec<Pat>,
    pub guard: Option<Expr>,
}

/// Give a name to a type, such as `type Element(typ) = typ.element.ty()`.
pub struct Alias {
    pub name: Ident,
    pub params: Vec<Ident>,
    pub value: Expr,
}

/// Name a variant for a statement that another dialect defines.
pub struct Wrapped {
    pub attrs: Attrs,
    pub variant: Ident,
    pub ty: Type,
}

/// Hold the attributes of a dialect or a statement, sorted by their use.
#[derive(Default)]
pub struct Attrs {
    /// Hold the attributes that go to the generated item, such as doc comments.
    pub item: Vec<Attribute>,
    /// Hold the content of each `#[each(...)]`.
    pub each: Vec<proc_macro2::TokenStream>,
    pub format: Option<syn::LitStr>,
    /// Hold each `#[python(...)]`, one for each Python form.
    pub python: Vec<Python>,
    pub verify: Option<Verify>,
    pub forward: Option<Forward>,
}

/// Tell whether the macro writes the forward rule of each statement, or leaves out the statement.
#[derive(Clone, Copy)]
pub enum Forward {
    Derive,
    Skip,
}

/// Hold `#[verify]`, with the path of the extra rule in `#[verify(rule)]`.
pub struct Verify {
    pub rule: Option<Path>,
}

pub enum Python {
    Include,
    Skip,
    /// Hold the source of Python functions, as in `library = include_str!("tokens.py")`.
    Library(proc_macro2::TokenStream),
    /// Hold a Python syntax that builds the statement, such as `operator = "+"`.
    Syntax(proc_macro2::TokenStream),
}

#[derive(Clone, Copy, Default)]
pub struct Traits {
    pub pure: bool,
    /// Make the statement a constant, which is also pure.
    pub constant: bool,
    pub terminator: bool,
}

pub struct Statement {
    pub attrs: Attrs,
    pub traits: Traits,
    pub keyword: Keyword,
    /// Hold the type variables, such as `T` in `add<T>(left: T, right: T) -> T`.
    pub vars: Vec<Ident>,
    /// Hold the class of a type variable, as in `add<T: number>(left: T, right: T) -> T`.
    pub bounds: Vec<(Ident, Class)>,
    pub params: Vec<Param>,
    pub bodies: Vec<Body>,
    pub results: Vec<(Ident, ValueType)>,
    /// Hold the name of each result with `= unknown`.
    pub unknown: Vec<Ident>,
    pub conditions: Vec<Condition>,
    /// Hold true for `-> !`, which marks a terminator that stops the program.
    pub never_returns: bool,
}

/// Hold a body that the statement owns, such as `loop body(inputs) -> (Bool, results)`.
pub struct Body {
    pub name: Ident,
    pub kind: BodyKind,
    pub callable: bool,
    pub signature: Option<BlockSignature>,
}

pub enum BodyKind {
    Block,
    Cfg,
    DiGraph,
    UnGraph,
}

/// Name what the arguments of a block receive and what its terminator gives. Each entry is a type, or an operand or a result of the statement.
pub struct BlockSignature {
    pub repeats: bool,
    pub takes: Vec<ValueType>,
    pub gives: Vec<ValueType>,
}

/// Hold one condition of a `where` clause, with the message after `else`.
pub struct Condition {
    pub test: Expr,
    pub message: Option<syn::LitStr>,
}

pub enum Keyword {
    /// Hold the keyword of one statement, such as `sqrt_x`.
    One(Ident),
    /// Hold the struct name of a family and its keywords.
    Family(Ident, Vec<Member>),
}

pub struct Member {
    pub docs: Vec<Attribute>,
    pub python: Vec<Python>,
    pub keyword: Ident,
    pub variant: Ident,
}

pub enum Param {
    Const {
        name: Ident,
        ty: Box<Type>,
        default: Option<Box<Expr>>,
    },
    Operand {
        name: Ident,
        ty: ValueType,
        update: bool,
        convert: Option<Path>,
    },
    /// Hold a target block and the list of values that go to its arguments.
    Jump {
        target: Ident,
        args: Option<(Ident, ValueType)>,
    },
}

/// Describe the type of one operand or result, or of each value in a list.
#[derive(Clone)]
pub struct ValueType {
    /// Hold the name of the type, or `None` for `_`.
    pub name: Option<Ident>,
    /// Hold the arguments of the type, such as `typ` in `Array(typ)`.
    pub args: Vec<Expr>,
    pub list: bool,
}
