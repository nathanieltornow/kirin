use kirin_ir::walk::{PreOrder, WalkOrder};
use kirin_ir::{
    Block, BlockParent, Dialect, GetInfo, PortParent, SSAKind, SSAValue, StageInfo, Statement,
    StatementParent, Use,
};

use crate::{Named, Site};

/// Answer the questions that the rules ask about one stage.
pub struct View<'a, L: Dialect> {
    stage: &'a StageInfo<L>,
}

// A derive would ask `L: Copy`, and the view only copies a reference.
impl<L: Dialect> Clone for View<'_, L> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<L: Dialect> Copy for View<'_, L> {}

impl<'a, L: Dialect> View<'a, L> {
    pub fn new(stage: &'a StageInfo<L>) -> Self {
        Self { stage }
    }

    /// Return the definition statement of each live function specialization.
    pub fn functions(self) -> Vec<Statement> {
        let functions = self.stage.staged_function_arena().iter();
        functions
            .flat_map(|function| function.specializations())
            .filter(|specialization| !specialization.is_invalidated())
            .map(|specialization| *specialization.definition())
            .collect()
    }

    /// Return `owner` and every statement below it, each statement before the statements in its bodies.
    pub fn statements_below(self, owner: Statement) -> Vec<Statement> {
        PreOrder::schedule(self.stage, owner)
    }

    pub fn definition(self, statement: Statement) -> &'a L {
        statement.definition(self.stage)
    }

    pub fn operands(self, statement: Statement) -> impl Iterator<Item = SSAValue> + 'a {
        statement.arguments(self.stage).copied()
    }

    pub fn results(self, statement: Statement) -> impl Iterator<Item = SSAValue> + 'a {
        statement.results(self.stage).map(|result| (*result).into())
    }

    /// Return the statements of `block` in program order, with the terminator last.
    pub fn statements(self, block: Block) -> Vec<Statement> {
        let statements = block.statements(self.stage);
        statements.chain(block.terminator(self.stage)).collect()
    }

    pub fn terminator(self, block: Block) -> Option<Statement> {
        block.terminator(self.stage)
    }

    pub fn arguments(self, block: Block) -> Vec<SSAValue> {
        let arguments = block.expect_info(self.stage).arguments().iter();
        arguments.map(|argument| (*argument).into()).collect()
    }

    /// Return the operands of the terminator of `block`, in order. A block without a terminator gives an empty list.
    pub fn block_yields(self, block: Block) -> Vec<SSAValue> {
        let terminator = self.terminator(block).into_iter();
        terminator
            .flat_map(|statement| self.operands(statement))
            .collect()
    }

    /// Return the blocks that `statement` owns, with the blocks of its CFGs.
    pub fn blocks(self, statement: Statement) -> Vec<Block> {
        let definition = self.definition(statement);
        let nested = definition.cfgs().flat_map(|cfg| cfg.blocks(self.stage));
        definition.blocks().copied().chain(nested).collect()
    }

    /// Return the results of `statement`, and the arguments and the ports of the bodies that it owns.
    pub fn definitions(self, statement: Statement) -> Vec<SSAValue> {
        let definition = self.definition(statement);
        let mut values: Vec<SSAValue> = self.results(statement).collect();
        for block in self.blocks(statement) {
            values.extend(self.arguments(block));
        }
        for graph in definition.digraphs() {
            let ports = graph.expect_info(self.stage).ports().iter();
            values.extend(ports.map(|port| SSAValue::from(*port)));
        }
        for graph in definition.ungraphs() {
            let ports = graph.expect_info(self.stage).ports().iter();
            values.extend(ports.map(|port| SSAValue::from(*port)));
        }
        values
    }

    /// Return the statement that has `value` as a result.
    pub fn defining_statement(self, value: SSAValue) -> Option<Statement> {
        match *value.expect_info(self.stage).kind() {
            SSAKind::Result(statement, _) => Some(statement),
            _ => None,
        }
    }

    /// Return the statement that owns the block of the argument `value`, with the position of the argument.
    pub fn argument_owner(self, value: SSAValue) -> Option<(Statement, usize)> {
        let SSAKind::BlockArgument(block, index) = *value.expect_info(self.stage).kind() else {
            return None;
        };
        match block.expect_info(self.stage).parent() {
            Some(BlockParent::Statement(statement)) => Some((statement, index)),
            _ => None,
        }
    }

    /// Return the block or the graph that defines `value`.
    pub fn home(self, value: SSAValue) -> Option<StatementParent> {
        match *value.expect_info(self.stage).kind() {
            SSAKind::Result(statement, _) => *statement.parent(self.stage),
            SSAKind::BlockArgument(block, _) => Some(StatementParent::Block(block)),
            SSAKind::Port(PortParent::DiGraph(graph), _) => Some(StatementParent::DiGraph(graph)),
            SSAKind::Port(PortParent::UnGraph(graph), _) => Some(StatementParent::UnGraph(graph)),
        }
    }

    pub fn uses(self, value: SSAValue) -> &'a [Use] {
        value.expect_info(self.stage).uses()
    }

    pub fn ty(self, value: impl Into<SSAValue>) -> &'a L::Type {
        value.into().expect_info(self.stage).ty()
    }

    /// Return `value` with its name in the program text.
    pub fn named(self, value: impl Into<SSAValue>) -> Named {
        let value = value.into();
        let symbol = value.expect_info(self.stage).name();
        let name = symbol.and_then(|symbol| self.stage.symbol_table().resolve(symbol));
        let name = name.map_or_else(|| value.to_string(), |name| format!("%{name}"));
        Named { value, name }
    }

    /// Return the name of `block` in the program text, such as `^main`.
    pub fn block_name(self, block: Block) -> String {
        let symbol = block.expect_info(self.stage).name();
        let name = symbol.and_then(|symbol| self.stage.symbol_table().resolve(symbol));
        name.map_or_else(|| block.to_string(), |name| format!("^{name}"))
    }

    /// Return `statement` with a description that names it by its first result, else by its first block, else by its first operand, else by the block that holds it.
    pub fn site(self, statement: Statement) -> Site {
        let name = if let Some(result) = self.results(statement).next() {
            format!("the statement that defines {}", self.named(result))
        } else if let Some(block) = self.blocks(statement).first() {
            format!("the statement that owns {}", self.block_name(*block))
        } else if let Some(operand) = self.operands(statement).next() {
            format!("the statement that reads {}", self.named(operand))
        } else if let Some(StatementParent::Block(block)) = *statement.parent(self.stage) {
            format!("a statement of {}", self.block_name(block))
        } else {
            "a statement without operands or results".to_string()
        };
        Site { statement, name }
    }

    pub(crate) fn stage(self) -> &'a StageInfo<L> {
        self.stage
    }
}
