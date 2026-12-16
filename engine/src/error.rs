use serde::{Deserialize, Serialize};
use std::fmt;

/// A range of **character** (not byte) positions in the source text, `start..end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    /// Smallest span covering both `self` and `other`.
    pub fn to(self, other: Span) -> Span {
        Span::new(self.start.min(other.start), self.end.max(other.end))
    }
}

/// Any error from lexing, parsing or evaluating, with an optional source position.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MathError {
    pub message: String,
    pub span: Option<Span>,
}

impl MathError {
    pub fn new(message: impl Into<String>, span: Span) -> Self {
        Self {
            message: message.into(),
            span: Some(span),
        }
    }

    pub fn without_span(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            span: None,
        }
    }
}

impl fmt::Display for MathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.span {
            Some(s) => write!(f, "{} (at column {})", self.message, s.start + 1),
            None => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for MathError {}

pub type Result<T> = std::result::Result<T, MathError>;
