use kirin_ir::{
    Builder, CompileStage, HasStageInfo, Program, SSAValue, Signature, StageMeta, Statement,
};
use ruff_python_ast::name::UnqualifiedName;
use ruff_python_ast::visitor::{Visitor, walk_expr};
use ruff_python_ast::{Expr, Stmt, StmtFunctionDef};
use ruff_python_parser::parse_module;
use ruff_text_size::Ranged;

use super::build::Parts;
use super::context::Object;
use super::library::Library;
use super::locals::locals;
use super::parameter::{Callable, Returned, parameters};
use super::stmt::Flow;
use super::{Arguments, Functions, Lowering, PyValue};
use crate::{Literal, LowerError, PyLanguage, Resolver};

/// Lower the one Python function in `source` into `stage` of `program`, and return the name of the function.
///
/// `resolver` gives the meaning of the global names. The body can call each function in `functions`, and the lowering adds the new function to them. If the lowering fails, the program keeps no part of the function.
pub fn lower<L, S>(
    program: &mut Program<S>,
    stage: CompileStage,
    source: &str,
    resolver: &dyn Resolver,
    functions: &mut Functions<L::Type>,
) -> Result<String, LowerError>
where
    L: PyLanguage,
    S: StageMeta + HasStageInfo<L>,
{
    let module = parse_module(source)
        .map_err(|error| LowerError::new(error.error.to_string()).at(error.location))?;
    let [Stmt::FunctionDef(function)] = &module.syntax().body[..] else {
        return Err(LowerError::new("The source must hold one function."));
    };
    let name = function.name.to_string();
    if program.lookup_function_by_name(&name).is_some() {
        let message = format!("The program already has a function `{name}`.");
        return Err(LowerError::new(message).at(function.name.range()));
    }
    let info = program
        .stage_mut(stage)
        .and_then(|stage| stage.try_stage_info_mut())
        .ok_or_else(|| LowerError::new("The program has no such stage for this language."))?;
    let library = Library::of::<L>();
    let (definition, callable) = info.try_with_builder(|builder| {
        define::<L>(builder, function, resolver, functions, &library)
    })?;
    program
        .define_function::<L>()
        .name(name.as_str())
        .stage(stage)
        .definition(definition)
        .new()
        .map_err(|error| LowerError::new(format!("The program rejects `{name}`: {error}")))?;
    functions.0.insert(name.clone(), callable);
    Ok(name)
}

/// Return the dotted path of each function that the Python functions in `source` call, such as `["kernels", "prepare"]`.
///
/// A caller of [`lower`] can use these paths to lower the called functions first.
pub fn called_names(source: &str) -> Vec<Vec<String>> {
    let mut calls = Calls::default();
    if let Ok(module) = parse_module(source) {
        calls.visit_body(&module.syntax().body);
    }
    calls.0
}

#[derive(Default)]
struct Calls(Vec<Vec<String>>);

impl<'a> Visitor<'a> for Calls {
    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Call(call) = expr {
            let name = UnqualifiedName::from_expr(&call.func);
            let segments = name.iter().flat_map(UnqualifiedName::segments);
            let path: Vec<String> = segments.map(ToString::to_string).collect();
            if !path.is_empty() && !self.0.contains(&path) {
                self.0.push(path);
            }
        }
        walk_expr(self, expr);
    }
}

/// Build the definition statement of `function`, with one block that holds its body.
fn define<L: PyLanguage>(
    builder: &mut Builder<'_, L>,
    function: &StmtFunctionDef,
    resolver: &dyn Resolver,
    functions: &Functions<L::Type>,
    library: &Library,
) -> Result<(Statement, Callable<L::Type>), LowerError> {
    let params = parameters::<L::Type>(function, resolver)?;
    let mut types = Vec::new();
    for (_, param) in &params {
        param.collect_types(&mut types);
    }
    let mut cx = Lowering::<L>::new(builder, resolver, functions, library);
    let named = cx.builder().block().name(function.name.as_str());
    let block = types.iter().cloned();
    let block = block.fold(named, |block, ty| block.argument(ty)).new();
    let info = &cx.builder().block_arena()[block];
    let arguments: Vec<SSAValue> = info.arguments().iter().map(|&arg| arg.into()).collect();
    cx.locals = locals(&function.body);
    cx.bind_parameters(&params, &arguments);
    let linear = cx.objects.len();

    let (value, range) = match cx.body(&function.body)? {
        Flow::Return(value, range) => (value, range),
        Flow::Next => (PyValue::Literal(Literal::None), function.name.range()),
    };
    let value = match &function.returns {
        Some(annotation) => cx.annotated(value, annotation),
        None => Ok(value),
    };
    let value = value.map_err(|error| error.at(range))?;
    let mut values = Vec::new();
    let returned = match value {
        PyValue::Literal(Literal::None) => Returned::None,
        value => cx
            .give_back(&value, linear, &mut values)
            .map_err(|error| error.at(range))?,
    };
    cx.discard_objects(linear)?;
    let is_live = |object: &usize| matches!(cx.objects[*object], Object::Live(_));
    let updated: Vec<usize> = (0..linear).filter(is_live).collect();
    if let (Returned::None, []) = (&returned, &updated[..]) {
        values = L::return_none(&mut cx)?;
    }
    for object in &updated {
        values.push(cx.take(&PyValue::Object(*object))?);
    }
    let results = values.iter().map(|value| cx.known_ty(*value));
    let results = results.collect::<Result<Vec<_>, _>>()?;

    let ret = cx.end("return", values)?;
    let ret = cx.builder().statement().definition(ret).new();
    let statements = std::mem::take(&mut cx.statements);
    cx.builder()
        .attach_statements_to_block(block, &statements, Some(ret));
    let body = cx.builder().cfg().add_block(block).new();
    let signature = Signature::new().takes(types).returns_each(results.clone());
    let parts = Parts {
        function: Some((body, signature)),
        ..Parts::default()
    };
    let Some((definition, _)) = cx.build("def", &Arguments::from([]), parts)? else {
        return Err(LowerError::new("The language has no statement for `def`."));
    };
    let callable = Callable {
        params,
        results,
        returned,
        updated,
    };
    Ok((
        cx.builder().statement().definition(definition).new(),
        callable,
    ))
}

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Add the SSA values of a returned value to `values`. The objects before the index `linear` are parameters, and the caller already holds them.
    fn give_back(
        &mut self,
        value: &PyValue,
        linear: usize,
        values: &mut Vec<SSAValue>,
    ) -> Result<Returned, LowerError> {
        match value {
            PyValue::Object(object) if *object < linear => {
                self.peek(value)?;
                Ok(Returned::Param(*object))
            }
            PyValue::Sequence(elements) => {
                let elements = elements.iter();
                let elements = elements.map(|element| self.give_back(element, linear, values));
                elements.collect::<Result<_, _>>().map(Returned::Tuple)
            }
            value => {
                values.push(self.take(value)?);
                Ok(Returned::Result)
            }
        }
    }
}
