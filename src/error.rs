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
//! Every [`Error`] has a [`Span`] saying where in the source the problem is.use crate::tokens::{Span, TokenError, TokenErrorKind};

use crate::tokens::{Span, TokenError, TokenErrorKind};

#[derive(Debug, PartialEq, Eq)]
pub struct Error {
    pub span: Span,
    pub kind: ErrorKind,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ErrorKind {
    Token(TokenErrorKind),
    Wanted {
        expected: &'static str,
        found: &'static str,
    },
    DuplicateKey(String),
    NotATable(String),
    InvalidNumber,
    MultilineKey,
}

impl From<TokenError> for Error {
    fn from(error: TokenError) -> Self {
        Self {
            span: error.span,
            kind: ErrorKind::Token(error.kind),
        }
    }
}
