//! Derive the Python call form of a dialect statement.

mod attrs;
mod fields;
mod generate;
mod operation;
mod shape;

use proc_macro::TokenStream;
use syn::parse_macro_input;

/// Derive `PyLower`, so a Python function body can call the statement.
///
/// Each `#[python(...)]` attribute on a statement declares one Python operation. An `SSAValue` field, a `Vec<SSAValue>` field and a plain value field become parameters, in declaration order. A `ResultValue` field becomes a return value. A `#[wraps]` variant or struct delegates to the type that it wraps. A statement without the attribute has no Python form.
///
/// The attribute takes these entries:
///
/// - `name = "s_dag"` names the operation. The default is the statement name in snake case.
/// - `set(basis = Basis::Z)` fixes a plain value field, which then is no parameter.
/// - `update(qubit = qubit_out)` makes the call replace the value of the argument `qubit` with the result `qubit_out`. The call then does not return `qubit_out`.
/// - `convert(angle = to_turns)` applies a function to the value that the caller passes for the operand `angle`. The function takes a `&mut dyn Arithmetic` and a `PyValue`, which is a constant or a run-time value.
/// - `bind(T = left)` gives the name `T` to the type of the operand `left`, or to the type of the first element of a list. The expressions in the next two entries and in `needs` can use that name.
/// - `types(result = T)` computes the type of a result.
/// - `infer(shape = array.shape()?)` computes a plain value field, which then is no parameter. The expression can use `?` on an `Option`.
/// - `accepts(qubit = Ty::Qubit)` uses the statement only if the type of the operand fits. Without a match, the lowering tries the next statement with the same name.
/// - `needs(angle = Ty::Float)` gives an error if the type of the operand, or of an element of a list, does not fit. An integer constant becomes a float if the type is a float. An `accepts` entry includes this check. Without either entry, only a type checker finds a wrong operand.
///
/// These entries give the statement a Python syntax, and Python code then cannot call it by a name:
///
/// - `operator = "+"` for a binary operator or a comparison, `unary = "-"`, and `index` for `value[index]`.
/// - `borrow` and `restore` for `value[index]` on a linear array. The first statement moves the element out of the array, and the second one moves it back. Both need an `update` entry for the array.
/// - `not` for the negation of a condition, and `constant` for a constant.
/// - `return`, `yield` and `discard` for the statements that end a function, a block and a linear value.
/// - `if`, `for` and `while` for a statement with blocks. The trait `PyLower` lists the fields that each one needs.
///
/// On an enum, `library = include_str!("tokens.py")` adds Python functions that call the operations. The lowering copies the body of such a function to each call.
///
/// A `#[wraps]` variant takes only `#[python(skip)]`, which leaves out the operations of the wrapped type. Use it if that type has no `PyLower` impl.
///
/// ```ignore
/// #[derive(Dialect, PyLower)]
/// #[kirin(builders, type = Ty)]
/// #[python(name = "x", set(gate = Pauli::X), update(qubit = qubit_out))]
/// #[python(name = "y", set(gate = Pauli::Y), update(qubit = qubit_out))]
/// struct PauliGate {
///     gate: Pauli,
///     qubit: SSAValue,
///     #[kirin(type = Ty::Qubit)]
///     qubit_out: ResultValue,
/// }
/// ```
#[proc_macro_derive(PyLower, attributes(kirin, wraps, python))]
pub fn derive_py_lower(input: TokenStream) -> TokenStream {
    let ast = parse_macro_input!(input as syn::DeriveInput);
    match generate::generate(&ast) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.write_errors().into(),
    }
}
