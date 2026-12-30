//! Check that a `#[python(...)]` attribute fits the fields of its statement.

use kirin_derive_toolkit::ir::fields::{Collection, FieldCategory};
use kirin_derive_toolkit::ir::{StandardLayout, Statement};
use kirin_derive_toolkit::prelude::darling;
use syn::Ident;

use crate::attrs::PythonAttr;
use crate::operation::{Field, Operation};

/// Check that each entry names a field of the right kind, and that Python can give every field.
pub fn check_attr(stmt: &Statement<StandardLayout>, attr: &PythonAttr) -> darling::Result<()> {
    let has_blocks = matches!(
        attr.syntax.as_ref().map(syn::LitStr::value).as_deref(),
        Some("if" | "for" | "while")
    );
    for field in &stmt.fields {
        let is_updated = attr
            .update
            .iter()
            .any(|(_, result)| Some(result) == field.ident.as_ref());
        let supported = field.ident.is_some()
            && match field.category() {
                FieldCategory::Value => true,
                FieldCategory::Argument => field.collection != Collection::Option,
                FieldCategory::Result => match field.collection {
                    Collection::Single => true,
                    Collection::Vec => has_blocks || is_updated,
                    Collection::Option => false,
                },
                FieldCategory::Block => has_blocks && field.collection == Collection::Single,
                _ => false,
            };
        if !supported {
            let message = format!(
                "Python code cannot give a value to the field `{field}`. Implement `PyLower` by hand, or give the statement a syntax such as `#[python(if)]`."
            );
            return Err(darling::Error::custom(message).with_span(&stmt.name));
        }
    }
    let find = |field: &Ident, category: FieldCategory, expected: &str| {
        let found = stmt.fields.iter().any(|candidate| {
            candidate.ident.as_ref() == Some(field) && candidate.category() == category
        });
        match found {
            true => Ok(()),
            false => Err(darling::Error::custom(format!(
                "`{field}` is no {expected} field of `{}`",
                stmt.name
            ))
            .with_span(field)),
        }
    };
    for (field, _) in attr.set.iter().chain(&attr.infer) {
        find(field, FieldCategory::Value, "plain value")?;
    }
    for (operand, result) in &attr.update {
        find(operand, FieldCategory::Argument, "`SSAValue`")?;
        find(result, FieldCategory::Result, "`ResultValue`")?;
    }
    let operands = attr.convert.iter().map(|(field, _)| field);
    let operands = operands.chain(attr.accepts.iter().map(|(field, _)| field));
    let operands = operands.chain(attr.needs.iter().map(|(field, _)| field));
    for operand in operands.chain(attr.bind.iter().map(|(_, operand)| operand)) {
        find(operand, FieldCategory::Argument, "`SSAValue`")?;
    }
    for (result, _) in &attr.types {
        find(result, FieldCategory::Result, "`ResultValue`")?;
    }
    Ok(())
}

/// Check that a statement with a Python syntax has the fields that the lowering gives to that syntax.
pub fn check_syntax(operation: &Operation<'_>) -> darling::Result<()> {
    let Some(name) = operation.syntax() else {
        return Ok(());
    };
    let is_list = |field: &&Field| field.collection == Collection::Vec;
    let count = |category: FieldCategory, list: bool| {
        let fields = operation.stmt.fields.iter();
        fields
            .filter(|field| field.category() == category && is_list(field) == list)
            .count()
    };
    let constants = operation
        .params
        .iter()
        .filter(|param| param.category() == FieldCategory::Value)
        .count();
    let found = [
        constants,
        count(FieldCategory::Argument, false),
        count(FieldCategory::Argument, true),
        count(FieldCategory::Block, false),
    ];
    let results = [
        count(FieldCategory::Result, false),
        count(FieldCategory::Result, true),
    ];
    // The numbers count the constants, the single operands, the lists of operands and the blocks. The words describe the statement for the error.
    let (expected, expected_results, words) = match name {
        "return" | "yield" => ([0, 0, 1, 0], [0, 0], "one list of operands and no result"),
        "constant" => ([1, 0, 0, 0], [1, 0], "one constant and one result"),
        "del" => ([0, 1, 0, 0], [0, 0], "one operand and no result"),
        "[] borrow" => (
            [0, 2, 0, 0],
            [2, 0],
            "an array, an index, and the array and the element as results",
        ),
        "[] restore" => (
            [0, 3, 0, 0],
            [1, 0],
            "an array, an index, an element and the array as the result",
        ),
        "if" => (
            [0, 1, 1, 2],
            [0, 1],
            "a condition, a list of inputs, two blocks and a list of results",
        ),
        "for" => (
            [0, 3, 1, 1],
            [0, 1],
            "a start, an end, a step, a list of operands, one block and a list of results",
        ),
        "while" => (
            [0, 0, 1, 1],
            [0, 1],
            "a list of operands, one block and a list of results",
        ),
        name if name == "not" || name.starts_with("unary ") => {
            ([0, 1, 0, 0], [1, 0], "one operand and one result")
        }
        _ => ([0, 2, 0, 0], [1, 0], "two operands and one result"),
    };
    // Without a list of inputs, the lowering rejects an arm that uses a linear value from outside.
    let short_if = name == "if" && found == [0, 1, 0, 2];
    if (found == expected || short_if) && results == expected_results {
        return Ok(());
    }
    let message = format!("A statement for the Python syntax `{name}` needs {words}.");
    Err(darling::Error::custom(message).with_span(&operation.stmt.name))
}
