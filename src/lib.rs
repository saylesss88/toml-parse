//! A small, hand-written TOML parser with no dependencies.
//!
//! [`parse`] turns TOML text into a [`Table`] of [`Value`]s:
//!
//! ```
//! use toml_parse::{parse, Value};
//!
//! let table = parse("name = \"toml-parse\"\nfast = true\n")?;
//! assert_eq!(table["name"], Value::String("toml-parse".to_string()));
//! assert_eq!(table["fast"], Value::Boolean(true));
//! # Ok::<(), toml_parse::Error>(())
//! ```
//!
//! On failure you get an [`Error`] holding a byte [`Span`];
//! [`Error::line_col`] turns that into a line and column.
#![warn(missing_debug_implementations, rust_2018_idioms, missing_docs)]
mod error;
mod manifest;
mod parser;
mod ser;
mod tokens;
mod value;

pub use error::{Error, ErrorKind};
pub use manifest::{Dependency, Manifest, ManifestError, Package};
pub use parser::parse;
pub use tokens::{Span, TokenErrorKind};
pub use value::{Table, Value};
