//! Define a language with `language!`, and check the analysis rules and the rewrite rules that `dialect!` writes for it.

use kirin::prelude::*;
use kirin_dialect::{dialect, language};
use kirin_function::{Function, Return};
use kirin_interpreter::dialect::{
    ForwardEval, Interp, Interpretable, SparseForwardEffect, SparseForwardInterp,
};
use kirin_interpreter::{
    InterpreterError, JoinThenWiden, LinkTarget, SparseForwardAnalysis, SparseForwardInterpreter,
    WideningStrategy,
};
use kirin_rewrite::{RewriteDriver, RuleSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, HasParser, PrettyPrint)]
pub enum Ty {
    #[default]
    #[chumsky(format = "Int")]
    Int,
    #[chumsky(format = "Token")]
    Token,
}

impl Placeholder for Ty {
    fn placeholder() -> Self {
        Ty::Int
    }
}

dialect! {
    #[forward]
    pub dialect TokenOp: Ty {
        #[forward(skip)]
        new() -> (token: Token);
        count(update token: Token) -> Int = unknown;
        pure add(left: Int, right: Int) -> Int = unknown;
        pure swap(update left: Token, update right: Token);
        pure family Turn [left, right](update token: Token);
        #[format = "$roll({steps}) {token}"]
        pure roll(steps: Int, update token: Token);

        rewrite cancel {
            left(right(t)) => t;
            swap(swap(a, b)) => (a, b);
        }
        /// Build new statements in place of old ones.
        rewrite merge<L: Clone> {
            roll(m, roll(n, t)) => roll(first(add(n, m), n), t);
            swap(left(root), left(at)) => swap(right(root), right(at));
        }
    }
}

/// Return the first value, to show that a rule can call a function.
fn first<L: Dialect>(
    _: &mut Rewriter<'_, L>,
    _: InsertionPoint,
    first: SSAValue,
    _: SSAValue,
) -> Result<SSAValue, RewriteError> {
    Ok(first)
}

language! {
    #[derive(Interpretable)]
    pub language Toy: Ty = Function<Ty> + Return<Ty> + Tokens(TokenOp) in stage "main";
}

/// Name the token that a value holds, by the value that `new` gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fact {
    Bottom,
    Token(SSAValue),
    Top,
}

impl Lattice for Fact {
    fn join(&self, other: &Self) -> Self {
        match (self, other) {
            (Fact::Bottom, fact) | (fact, Fact::Bottom) => *fact,
            (left, right) if left == right => *left,
            _ => Fact::Top,
        }
    }

    fn meet(&self, other: &Self) -> Self {
        match (self, other) {
            (Fact::Top, fact) | (fact, Fact::Top) => *fact,
            (left, right) if left == right => *left,
            _ => Fact::Bottom,
        }
    }

    fn is_subseteq(&self, other: &Self) -> bool {
        self.join(other) == *other
    }
}

impl Widen for Fact {
    fn widen(&self, next: &Self) -> Self {
        self.join(next)
    }
}

impl HasBottom for Fact {
    fn bottom() -> Self {
        Fact::Bottom
    }
}

impl HasTop for Fact {
    fn top() -> Self {
        Fact::Top
    }
}

impl<I: SparseForwardInterp + Interp<Value = Fact>> Interpretable<I, ForwardEval> for New {
    fn interpret(&self, interp: &mut I) -> Result<I::Effect, I::Error> {
        interp.write(self.token, Fact::Token(self.token.into()))?;
        Ok(SparseForwardEffect::Next)
    }
}

#[derive(Default)]
struct OneSummary;

impl SparseForwardAnalysis<Fact> for OneSummary {
    type SummaryKey = LinkTarget;

    fn summary_key(&mut self, target: LinkTarget, _: &Product<Fact>) -> LinkTarget {
        target
    }
}

impl WideningStrategy<Fact> for OneSummary {
    fn merge(
        &self,
        current: &Product<Fact>,
        incoming: &Product<Fact>,
        visits: usize,
    ) -> Result<Product<Fact>, InterpreterError> {
        JoinThenWiden { widen_after: 2 }.merge(current, incoming, visits)
    }
}

/// Parse the function `main`, which has the statements `body` and returns the types `results`.
fn parsed(body: &str, results: &str) -> ToyProgram {
    let mut program = ToyProgram::new();
    let text = format!(
        "stage @main fn @main() -> {results}; specialize @main fn @main() -> {results} {{ ^main() {{ {body} }} }}"
    );
    program.parse(&text).expect("the program parses");
    program
}

#[test]
fn an_update_keeps_its_fact_and_an_unknown_result_has_none() {
    let program = parsed(
        "%a = new; %b = new; %a1, %n = count %a; %a2, %b1 = swap %a1, %b; %b2 = left %b1; ret %b2, %a2, %n;",
        "Token, Token, Int",
    );
    let engine: SparseForwardInterpreter<'_, _, Fact, InterpreterError, OneSummary> =
        SparseForwardInterpreter::new(&program);
    let analyzed = engine
        .analyze_by_name("main", "main", Vec::new())
        .expect("the analysis converges");
    let facts = analyzed.response(analyzed.root()).expect("main returns");
    let [Fact::Token(b), Fact::Token(a), Fact::Top] = facts.as_slice() else {
        panic!("{facts:?}");
    };
    assert_ne!(a, b);
}

/// Rewrite `body` with every rule, and return each statement that is left.
fn rewritten(body: &str, results: &str) -> Vec<String> {
    let mut program = parsed(body, results);
    let stage = program.stage_by_name("main").expect("the stage exists");
    let rules = RuleSet::build(|stage| {
        let mut rules = TokenOp::cancel(stage);
        rules.extend(TokenOp::merge(stage));
        rules
    })
    .expect("the rules are valid patterns");
    program
        .run_pass::<Toy, _, _, _>(stage, |rewriter| RewriteDriver::new(&rules).run(rewriter))
        .expect("the rules apply");
    let text = program.sprint();
    let mut again = ToyProgram::new();
    again.parse(&text).expect("the printed text parses");
    let lines = text
        .lines()
        .filter_map(|line| line.trim().strip_suffix(';'));
    let words = lines.filter_map(|line| line.split(" = ").nth(1));
    words
        .map(|line| line.split([' ', '(']).next().unwrap_or(line).to_string())
        .collect()
}

#[test]
fn a_rule_replaces_statements_by_values() {
    let body = "%a = new; %b = new; %b1 = right %b; %b2 = left %b1; %a1, %b3 = swap %a, %b2; %a2, %b4 = swap %a1, %b3; ret %a2, %b4;";
    assert_eq!(rewritten(body, "Token, Token"), ["new", "new"]);
}

#[test]
fn a_rule_builds_statements_and_calls_a_function() {
    let body = "%c = new; %d, %n = count %c; %e, %m = count %d; %f = roll(%n) %e; %g = roll(%m) %f; ret %g;";
    assert_eq!(
        rewritten(body, "Token"),
        ["new", "count", "count", "add", "roll"]
    );
    let body =
        "%a = new; %b = new; %a1 = left %a; %b1 = left %b; %a2, %b2 = swap %a1, %b1; ret %a2, %b2;";
    assert_eq!(
        rewritten(body, "Token, Token"),
        ["new", "new", "right", "right", "swap"]
    );
}

#[test]
fn a_statement_knows_its_keyword() {
    let program = parsed("%a = new; %b = right %a; ret %b;", "Token");
    let stage = program
        .stages()
        .next()
        .and_then(HasStageInfo::<Toy>::try_stage_info);
    let statements = stage.expect("the stage exists").statement_arena().iter();
    let keywords: Vec<_> = statements
        .filter_map(|statement| match statement.definition() {
            Toy::Tokens(token) => Some(token.keyword()),
            _ => None,
        })
        .collect();
    assert_eq!(keywords, ["new", "right"]);
}
