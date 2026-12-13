//! The error type returned when parsing TOML fails.
//!
//! Parsing happens in two stages, and each can fail in its own way:
//!
//! - The tokenizer fails on bad *characters*, such as an unclosed string.
//!   It reports a [`TokenError`].
//! - The parser fails on bad *structure*: every token is fine, but they are
//!   in the wrong order or break a rule, such as a duplicate key.
//!
//! Callers shouldn't have to care which stage failed, so both end up as one
//! [`Error`]. Tokenizer errors are wrapped in [`ErrorKind::Token`] by the
//! `From<TokenError>` impl, which lets the parser use `?` on tokenizer calls.
//!
//! Every [`Error`] has a [`Span`] saying where in the source the problem is.

use std::fmt;

use crate::tokens::{Span, TokenError, TokenErrorKind, line_col};

/// A parsing failure: what went wrong ([`ErrorKind`]) and where ([`Span`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// The part of the source the error is about, as byte offsets.
    pub span: Span,
    /// What kind of error it is.
    pub kind: ErrorKind,
}

impl Error {
    /// Returns the 1-indexed `(line, column)` where this error starts.
    ///
    /// The error only stores byte offsets, so pass the same `src` that was
    /// given to [`parse`](crate::parse).
    ///
    /// # Panics
    ///
    /// Panics if `src` is not the text this error came from.
    #[must_use]
    pub fn line_col(&self, src: &str) -> (usize, usize) {
        line_col(src, self.span.start)
    }
}

/// The ways parsing can fail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorKind {
    /// The tokenizer rejected the text, e.g. an unclosed string.
    Token(TokenErrorKind),
    /// A different token was needed here.
    Wanted {
        /// What the parser was looking for, e.g. "`=`".
        expected: &'static str,
        /// What it found instead, e.g. "a newline".
        found: &'static str,
    },
    /// A key was defined twice in the same table.
    DuplicateKey(String),
    /// A key was used as a table, but it already holds a plain value.
    NotATable(String),
    /// A bare word looked like a number but isn't a valid one, e.g. `01`.
    InvalidNumber,
    /// A multiline string (`"""` or `'''`) was used as a key.
    MultilineKey,
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Token(kind) => write!(f, "{kind}"),
            Self::Wanted { expected, found } => write!(f, "expected {expected}, found {found}"),
            Self::DuplicateKey(key) => write!(f, "duplicate key `{key}`"),
            Self::NotATable(key) => write!(f, "`{key}` is not a table"),
            Self::InvalidNumber => f.write_str("invalid number"),
            Self::MultilineKey => f.write_str("multiline strings can't be used as keys"),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.kind, self.span.start)
    }
}

impl std::error::Error for Error {}

impl From<TokenError> for Error {
    fn from(error: TokenError) -> Self {
        Self {
            span: error.span,
            kind: ErrorKind::Token(error.kind),
        }
    }
}
