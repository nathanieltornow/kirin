//! Define a dialect from the signatures of its statements.

mod branch;
mod classes;
mod condition;
mod expand;
mod family;
mod generics;
mod methods;
mod parse;
mod python;
mod python_types;
mod rule;
mod statement;
mod syntax;
mod types;
mod verify;

use proc_macro::TokenStream;
use syn::parse_macro_input;

/// Define a dialect: one struct for each statement, and an enum that wraps them.
///
/// The generated code needs `use kirin::prelude::*` in the module that calls the macro.
///
/// ```
/// use kirin::prelude::*;
/// use kirin_dialect::dialect;
/// use kirin_python::{Arithmetic, Literal, LowerError, PyValue};
///
/// #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, HasParser, PrettyPrint)]
/// pub enum Ty {
///     #[chumsky(format = "Qubit")]
///     Qubit,
///     #[chumsky(format = "Bool")]
///     Bool,
///     #[chumsky(format = "Float")]
///     Float,
/// }
///
/// impl Placeholder for Ty {
///     fn placeholder() -> Self {
///         Ty::Float
///     }
/// }
///
/// /// Turn radians into turns.
/// fn turns(cx: &mut dyn Arithmetic, angle: PyValue) -> Result<PyValue, LowerError> {
///     cx.divide(angle, PyValue::Literal(Literal::Float(std::f64::consts::TAU)))
/// }
///
/// dialect! {
///     /// Hold the statements on single qubits.
///     #[python]
///     #[verify]
///     pub dialect QubitOp: Ty {
///         types { linear Qubit; bool Bool; float Float; }
///
///         /// Allocate one qubit.
///         alloc() -> (qubit: Qubit);
///         /// Measure the qubit `times` times and return the last outcome.
///         measure(const times: usize = 1, qubit: Qubit) -> Bool;
///         /// Rotate the qubit by `angle`.
///         #[format = "{name}({angle}) {qubit}"]
///         pure family Rotation [rx, ry, rz](angle: Float as turns, update qubit: Qubit);
///     }
/// }
/// ```
///
/// A statement `sqrt_x` becomes the struct `SqrtX` with the derives `Dialect`, `HasParser` and `PrettyPrint`. The parts of a statement mean:
///
/// - `qubit: Qubit` is an operand of type `Ty::Qubit`. A `type` line gives a name to any other type. `_` accepts every type, and `[Qubit]` is a list of operands.
/// - `vector: Array(typ)` is an operand of type `Ty::Array(typ)`, where `typ` is a `const` value of the statement. The arguments are Rust expressions that can use each `const` value and each list, as in `Register(qubits.len())`. A line `type Element(typ) = typ.element.ty();` defines such a type.
/// - `types { ... }` at the start of the dialect implements `VerifyType` for `Ty`. The next section describes it.
/// - `update qubit: Qubit` is an operand that the statement returns as the result `qubit_out` of the same type.
/// - `const times: usize` is a value that the program text holds, of a Rust type with a parser and a printer.
/// - `{ then_body, else_body }` after the operands names the blocks that the statement owns. `{ body: CFG }`, `{ body: DiGraph }` and `{ body: UnGraph }` own other bodies. `callable` before a body makes the statement a function definition.
/// - `jump target(args)` is a target block and the list of values that go to its arguments. The statement then ends its block, and the macro implements `BranchStatement`.
/// - `-> Bool` is a result with the name `result`. `-> (qubit: Qubit)` names each result.
/// - `family Rotation [rx, ry]` defines one struct for several keywords. Its field `name` has the type `RotationName`. The entry `cx = CX` sets the variant name for a keyword.
/// - `wrap For(scf::For<Ty>)` adds a variant for a statement that another dialect defines. If its type has no Python operations, put `#[python(skip)]` on it.
/// - `pure` and `terminator` before a statement or before `dialect` set the Kirin attributes of the same names.
/// - `terminator stop() -> !;` stops the program, so its function returns no values there. Every other terminator without a target block returns its operands.
/// - `constant int(const value: i64) -> Int;` is a pure statement that defines a constant. Python literals and `where` conditions read its value.
///
/// The default text format is the keyword, then the `const` values, then the operands with commas between them. `#[format = "..."]` sets another format, in the syntax of the `HasParser` derive. A statement with a body, a target block, a list or an open result type needs a format.
///
/// # Types
///
/// ```ignore
/// types {
///     linear Qubit, Array(element) if element.is_linear();
///     bool Bool;
///     integer Int, Even;
///     float Float;
///     subtype Even: Int;
/// }
/// ```
///
/// A line puts variants of `Ty` in a class. The parentheses and the `if` are Rust, as in a `match` arm. The classes need the crate `kirin-verify`, and each one writes the method of `VerifyType` with its name:
///
/// - A program must use each value of a `linear` type exactly once.
/// - `bool` is the type of conditions and of the results of comparisons.
/// - `integer` and `float` types are also `number` types. An `integer` type is also an `index` type and a `bits` type. A line for `number`, `index` or `bits` replaces that default.
/// - `subtype Even: Int;` lets a value of the first type go where the second type is needed. Write one line for each pair.
///
/// If the dialect has `#[python]`, the block also implements `PyAnnotation` of the crate `kirin-python`. A Python annotation then names a type by its variant, such as `Token`. The words `bool`, `int` and `float` stand for the first type of `bool`, `integer` and `float`.
///
/// If several dialects share `Ty`, put the block in one of them. If one of them has `#[python]`, put the block there.
///
/// # Type rules
///
/// `#[verify]` on the dialect gives every statement a type rule for the crate `kirin-verify`, which requires the types in the definition. `#[verify(check_take)]` on a statement or on a `wrap` line adds the rule `fn check_take(statement: &Take, checker: &mut Checker<'_, Ty>)`, which runs after the first rule. A wrapped statement needs its own `Verify` impl.
///
/// With `#[verify]`, a definition can also state how types depend on each other:
///
/// - `add<T: number>(left: T, right: T) -> T` has the type variable `T`, which stands for one type in each use of the statement. The class after the colon is optional. The first result with the type `T` decides the type, and else the first operand does. If a result type has a variable, the program text must hold it.
/// - `{ then_body(inputs) -> results }` says that the arguments of the block receive the operands `inputs`, and that its yields go to `results`. An entry can also be a type, such as `Bool`.
/// - `{ loop body(Int, inputs) -> (Bool, results) }` is a block that repeats. Its yields also go to its arguments in the next run. The types come first, and no run passes these values on.
/// - `where index >= 0, index < len else "the index must be below the length"` gives conditions in Rust. A condition can name `const` values, lists, type variables and operands. An operand stands for its integer constant, so write it on the left of a comparison. If the program computes the operand, nothing checks the condition.
///
/// `dialect Math<T: VerifyType>: T` defines a dialect for the type of any language. A `type` line can call the methods of the trait. Each struct then has a field `marker`. The Kirin derives repeat the bounds of `T`, so put `#![allow(clippy::multiple_bound_locations)]` in the file.
///
/// # Python
///
/// `#[python]` on the dialect gives every statement a Python form, and `#[python(skip)]` leaves out one statement. This part needs the crate `kirin-python`. Python code calls the statement by its keyword:
///
/// - A list such as `[Qubit]` takes a Python list or tuple.
/// - A `const` value with a default is no parameter. The default can name an operand, which then stands for its type, as in `const len: usize = row.len()?`. If the `?` finds `None`, the lowering gives an error.
/// - `as turns` converts the argument with the function `turns(cx: &mut dyn Arithmetic, angle: PyValue) -> Result<PyValue, LowerError>`. The argument is a constant or a run-time value, and the methods of `cx` compute with both.
/// - A type variable gets its type from the first operand that has it.
/// - Each argument must have the type in the definition. An integer constant becomes a float if the definition needs a float. If a type depends on a `const` value or on a list, only the type rule checks it.
///
/// Another attribute gives the statement a Python syntax in place of the call. To keep the call too, write `#[python]` as well. In a family, it can stand before a single keyword.
///
/// - `#[python(operator = "+")]`, `#[python(unary = "-")]` and `#[python(not)]` build the statement from an operator, and `#[python(index)]` builds it from `value[index]`.
/// - `#[python(borrow)]` and `#[python(restore)]` mark the statements that move an element out of a linear array and back. An operation on `array[index]` then writes both around its own statement.
/// - `#[python(return)]` and `#[python(yield)]` mark the statements that end a function and a block. `#[python(discard)]` marks the statement that ends a linear value which the Python code no longer uses.
/// - `#[python(if)]`, `#[python(for)]` and `#[python(while)]` mark the statements with blocks. The trait `PyLower` of `kirin-python` lists the fields that each one needs.
///
/// If several statements have the same operator, `index`, `borrow`, `restore` or `discard`, the lowering takes the first one whose operand types fit. Kirin's own dialects have these forms behind their feature `python`, so `wrap Arith(Arith<Ty>);` is enough for `+`.
///
/// `#[python(library = include_str!("tokens.py"))]` on the dialect adds operations that are made of others. The file holds Python functions such as this one:
///
/// ```python
/// def tokens(size):
///     """Create `size` tokens."""
///     return [new() for _ in range(size)]
/// ```
///
/// The lowering copies the body to each call. The body can call every operation of the language.
///
/// # Other attributes
///
/// Every other attribute goes to the item that it precedes. `#[each(...)]` on the dialect puts the attribute inside the parentheses on every generated type.
///
/// Each struct has three methods, and the enum has them too if it wraps no statement of another dialect. `keyword` returns the keyword, such as `sqrt_x`. `value_types` returns each operand and result with the type that the definition gives it, and a type checker can compare these with the types in a program. `updates` returns each `update` operand with its result.
#[proc_macro]
pub fn dialect(input: TokenStream) -> TokenStream {
    let dialect = parse_macro_input!(input as syntax::Dialect);
    match expand::expand(&dialect) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.into_compile_error().into(),
    }
}
