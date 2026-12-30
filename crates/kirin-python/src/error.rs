use kirin_ir::FinalizeError;
use ruff_text_size::TextRange;

/// Report a Python construct that the lowering cannot translate.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct LowerError {
    pub message: String,
    /// Hold the source range of the construct, if the error has one.
    pub range: Option<TextRange>,
}

impl LowerError {
    /// Return an error without a source range.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            range: None,
        }
    }

    /// Set the source range, unless the error already has one.
    pub fn at(mut self, range: TextRange) -> Self {
        self.range.get_or_insert(range);
        self
    }

    /// Return the line of the error in `source`, counted from 1.
    pub fn line(&self, source: &str) -> usize {
        let start = self.range.map_or(0, |range| range.start().to_usize());
        1 + source[..start].matches('\n').count()
    }
}

impl From<FinalizeError> for LowerError {
    fn from(error: FinalizeError) -> Self {
        Self::new(format!("The lowering built invalid IR: {error}"))
    }
}
