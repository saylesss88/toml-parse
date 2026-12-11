#![warn(missing_debug_implementations, rust_2018_idioms, missing_docs)]
mod error;
mod parser;
mod ser;
mod tokens;
mod value;

pub use error::{Error, ErrorKind};
pub use parser::parse;
pub use tokens::{Span, TokenErrorKind};
pub use value::{Table, Value};
