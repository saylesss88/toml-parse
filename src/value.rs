//! The shape of TOML data.
//!
//! Before writing any parsing code, ask: "what do I want to HAVE when I'm done?"
//! The answer is this enum. A TOML document is just a Table at the root.

use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};

/// A table maps keys to values. `BTreeMap` (not `HashMap`) so iteration order is
/// sorted and test output / Debug prints are stable.
pub type Table = BTreeMap<String, Value>;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    String(String),
    Integer(i64),
    Float(f64),
    Boolean(bool),
    Array(Vec<Self>),
    Table(Table),
    // TOML also has dates/times. Skipped on purpose: add them last, if ever.
}

impl Display for Value {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Integer(i) => write!(f, "{i}"),
            Self::Boolean(b) => write!(f, "{b}"),
            Self::Float(x) => {
                if x.is_nan() {
                    return f.write_str("nan");
                }
                let s = x.to_string();
                f.write_str(&s)?;
                if !s.contains('.') && !s.contains("inf") {
                    f.write_str(".0")?;
                }
                Ok(())
            }
            Self::String(s) => write_quoted(f, s),
            Self::Array(items) => {
                f.write_str("[")?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{item}")?; // recursion: calls Display on the item
                }
                f.write_str("]")
            }
            Self::Table(t) => {
                f.write_str("{")?;
                for (i, (k, v)) in t.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write_key(f, k)?;
                    write!(f, " = {v}")?;
                }
                f.write_str("}")
            }
        }
    }
}

impl Value {
    /// Human-readable name of the variant, used in error messages.
    ///
    /// # Examples
    /// ```rust,no_run
    /// let v = Value::Integer(5);  // tag: Integer, data: 5
    /// v.type_name()               // self is that v
    /// ```
    #[must_use]
    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::String(_) => "string",
            Self::Integer(_) => "integer",
            Self::Float(_) => "float",
            Self::Boolean(_) => "boolean",
            Self::Array(_) => "array",
            Self::Table(_) => "table",
        }
    }

    // ---- Accessors -------------------------------------------------------
    // Pattern: "give me the inner thing IF it's that variant, else None".
    // Note the return types: we hand out borrows (&str, &Table), not clones.

    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_integer(&self) -> Option<i64> {
        match self {
            Self::Integer(i) => Some(*i),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Boolean(b) => Some(*b),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_table(&self) -> Option<&Table> {
        match self {
            Self::Table(t) => Some(t),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_float(&self) -> Option<f64> {
        match self {
            Self::Float(x) => Some(*x),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_array(&self) -> Option<&[Self]> {
        match self {
            Self::Array(a) => Some(a),
            _ => None,
        }
    }

    /// Look up a key if this value is a table.
    /// The `?` on an Option returns None early. Read this one slowly.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Self> {
        self.as_table()?.get(key)
    }
}

fn write_quoted(f: &mut Formatter<'_>, s: &str) -> std::fmt::Result {
    f.write_str("\"")?;
    for c in s.chars() {
        match c {
            '"' => f.write_str("\\\"")?, // write backslash + quote
            '\n' => f.write_str("\\n")?,
            '\\' => f.write_str("\\\\")?,
            '\t' => f.write_str("\\t")?,
            '\r' => f.write_str("\\r")?,
            c if c.is_ascii_control() => write!(f, "\\u{:04X}", c as u32)?,
            c => write!(f, "{c}")?, // ordinary char: write as-is
        }
    }
    f.write_str("\"")
}

fn write_key(f: &mut Formatter<'_>, k: &str) -> std::fmt::Result {
    let bare = !k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if bare {
        f.write_str(k)
    } else {
        write_quoted(f, k)
    }
}
