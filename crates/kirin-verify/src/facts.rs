//! Hide the language of a stage from the rules, which know only its types.

use kirin_ir::{Block, Dialect, SSAValue, Statement};

use crate::{Named, Site, Verify, VerifyType, View};

/// Give a rule the facts of a stage without the language of the stage.
pub(crate) trait Facts<T> {
    fn ty(&self, value: SSAValue) -> &T;
    fn arguments(&self, block: Block) -> Vec<SSAValue>;
    fn block_yields(&self, block: Block) -> Vec<SSAValue>;
    fn has_terminator(&self, block: Block) -> bool;
    fn block_name(&self, block: Block) -> String;
    fn integer_constant(&self, value: SSAValue) -> Option<i64>;
    fn named(&self, value: SSAValue) -> Named;
    fn site(&self, statement: Statement) -> Site;
}

impl<L> Facts<L::Type> for View<'_, L>
where
    L: Dialect + Verify<L::Type>,
    L::Type: VerifyType,
{
    fn ty(&self, value: SSAValue) -> &L::Type {
        View::ty(*self, value)
    }

    fn arguments(&self, block: Block) -> Vec<SSAValue> {
        View::arguments(*self, block)
    }

    fn block_yields(&self, block: Block) -> Vec<SSAValue> {
        View::block_yields(*self, block)
    }

    fn has_terminator(&self, block: Block) -> bool {
        View::terminator(*self, block).is_some()
    }

    fn block_name(&self, block: Block) -> String {
        View::block_name(*self, block)
    }

    fn integer_constant(&self, value: SSAValue) -> Option<i64> {
        View::integer_constant(*self, value)
    }

    fn named(&self, value: SSAValue) -> Named {
        View::named(*self, value)
    }

    fn site(&self, statement: Statement) -> Site {
        View::site(*self, statement)
    }
}
