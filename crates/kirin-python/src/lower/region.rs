use kirin_ir::{Block, SSAValue, Statement};

use super::context::{Names, Object};
use super::stmt::Flow;
use super::{Lowering, PyValue};
use crate::{LowerError, PyLanguage};

/// Hold the index and the type of each linear object that enters a block.
pub(super) type Inputs<T> = Vec<(usize, T)>;

/// Hold a block and the state of the lowering at its end.
pub(super) struct Region {
    pub(super) block: Block,
    pub(super) names: Names,
    pub(super) objects: Vec<Object>,
    statements: Vec<Statement>,
}

impl<L: PyLanguage> Lowering<'_, '_, L> {
    /// Fill a new block with `body`, and return the block without a terminator.
    ///
    /// The block has one argument for each of `inputs` after the arguments of the types `leading`. Inside the block, each input object has the value of its argument, and every other outer object is out of reach. `body` receives the leading arguments.
    pub(super) fn region(
        &mut self,
        leading: &[L::Type],
        inputs: &[(usize, L::Type)],
        body: impl FnOnce(&mut Self, &[SSAValue]) -> Result<Flow, LowerError>,
    ) -> Result<Region, LowerError> {
        let input_types = inputs.iter().map(|(_, ty)| ty);
        let types: Vec<L::Type> = leading.iter().chain(input_types).cloned().collect();
        let block = self.builder().block();
        let block = types
            .into_iter()
            .fold(block, |block, ty| block.argument(ty))
            .new();
        let info = &self.builder().block_arena()[block];
        let arguments: Vec<SSAValue> = info
            .arguments()
            .iter()
            .map(|&argument| argument.into())
            .collect();
        let (leading, linear) = arguments.split_at(leading.len());

        let mut objects = vec![Object::Outside; self.objects.len()];
        for ((object, _), argument) in inputs.iter().zip(linear) {
            objects[*object] = Object::Live(*argument);
        }
        let mut region = Region {
            block,
            names: self.names.clone(),
            objects,
            statements: Vec::new(),
        };
        let outer = self.objects.len();
        self.inside(&mut region, |cx| {
            body(cx, leading)?;
            cx.discard_objects(outer)
        })?;
        Ok(region)
    }

    /// Run `f` with the state of `region`, so new statements go to the end of its block.
    pub(super) fn inside<T>(&mut self, region: &mut Region, f: impl FnOnce(&mut Self) -> T) -> T {
        self.swap(region);
        self.depth += 1;
        let result = f(self);
        self.depth -= 1;
        self.swap(region);
        result
    }

    fn swap(&mut self, region: &mut Region) {
        std::mem::swap(&mut self.names, &mut region.names);
        std::mem::swap(&mut self.objects, &mut region.objects);
        std::mem::swap(&mut self.statements, &mut region.statements);
    }

    /// Put the statements of `region` into its block, with a `yield` of `values` at the end.
    pub(super) fn close(
        &mut self,
        region: Region,
        values: Vec<SSAValue>,
    ) -> Result<Block, LowerError> {
        let terminator = self.end("yield", values)?;
        let builder = self.builder();
        let terminator = builder.statement().definition(terminator).new();
        builder.attach_statements_to_block(region.block, &region.statements, Some(terminator));
        Ok(region.block)
    }

    /// Take the value of each object of `objects`, and return the values with their types.
    pub(super) fn take_objects(
        &mut self,
        objects: &[usize],
    ) -> Result<(Vec<SSAValue>, Inputs<L::Type>), LowerError> {
        let mut values = Vec::new();
        let mut inputs = Vec::new();
        for object in objects {
            let value = self.take(&PyValue::Object(*object))?;
            values.push(value);
            inputs.push((*object, self.known_ty(value)?));
        }
        Ok((values, inputs))
    }
}
