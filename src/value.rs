use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};

/// A TOML table mapping string keys to [`Value`]s.
///
/// Backed by [`BTreeMap`] rather than `HashMap` so key iteration order is
/// sorted and `Display` / `Debug` output is deterministic.
///
/// # Examples
///
/// ```
/// use toml_parse::{Table, Value};
///
/// let mut table = Table::new();
/// table.insert("port".to_string(), Value::Integer(8080));
/// table.insert("host".to_string(), Value::String("localhost".to_string()));
///
/// // Keys are iterated in alphabetical order.
/// let keys: Vec<&str> = table.keys().map(String::as_str).collect();
/// assert_eq!(keys, vec!["host", "port"]);
/// ```
pub type Table = BTreeMap<String, Value>;

/// A dynamically typed TOML value.
///
/// A parsed TOML document is represented as a [`Value::Table`] at the root.
/// Formatting a `Value` with [`Display`] produces valid inline TOML syntax.
///
/// # Examples
///
/// ```
/// use toml_parse::{Table, Value};
///
/// let mut table = Table::new();
/// table.insert("name".to_string(), Value::String("toml_parse".to_string()));
/// table.insert("version".to_string(), Value::Integer(1));
///
/// let doc = Value::Table(table);
/// assert_eq!(doc.to_string(), r#"{name = "toml_parse", version = 1}"#);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// A string, with quotes removed and escapes already decoded.
    String(String),
    /// A 64-bit signed integer, e.g. `42`, `-7`, `0xff`, `1_000`.
    Integer(i64),
    /// A 64-bit float, including `inf` and `nan`.
    Float(f64),
    /// `true` or `false`.
    Boolean(bool),
    /// An ordered sequence of TOML values.
    Array(Vec<Self>),
    /// A key-value mapping of strings to TOML values.
    Table(Table),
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
    /// Returns the human-readable name of this value's variant, useful for
    /// error messages.
    ///
    /// # Examples
    ///
    /// ```
    /// use toml_parse::Value;
    ///
    /// assert_eq!(Value::Integer(5).type_name(), "integer");
    /// assert_eq!(Value::Boolean(true).type_name(), "boolean");
    /// assert_eq!(Value::Array(vec![]).type_name(), "array");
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

    /// Returns the inner string slice if this value is [`Value::String`],
    /// otherwise returns `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use toml_parse::Value;
    ///
    /// let s = Value::String("hello".to_string());
    /// assert_eq!(s.as_str(), Some("hello"));
    /// assert_eq!(Value::Integer(42).as_str(), None);
    /// ```
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }

    /// Returns the inner `i64` if this value is [`Value::Integer`],
    /// otherwise returns `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use toml_parse::Value;
    ///
    /// assert_eq!(Value::Integer(42).as_integer(), Some(42));
    /// assert_eq!(Value::Float(42.0).as_integer(), None);
    /// ```
    #[must_use]
    pub const fn as_integer(&self) -> Option<i64> {
        match self {
            Self::Integer(i) => Some(*i),
            _ => None,
        }
    }

    /// Returns the inner `bool` if this value is [`Value::Boolean`],
    /// otherwise returns `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use toml_parse::Value;
    ///
    /// assert_eq!(Value::Boolean(true).as_bool(), Some(true));
    /// assert_eq!(Value::Integer(1).as_bool(), None);
    /// ```
    #[must_use]
    pub const fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Boolean(b) => Some(*b),
            _ => None,
        }
    }

    /// Returns a reference to the inner [`Table`] if this value is
    /// [`Value::Table`], otherwise returns `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use toml_parse::{Table, Value};
    ///
    /// let mut table = Table::new();
    /// table.insert("enabled".to_string(), Value::Boolean(true));
    ///
    /// let v = Value::Table(table);
    /// assert_eq!(v.as_table().map(Table::len), Some(1));
    /// assert_eq!(Value::Boolean(true).as_table(), None);
    /// ```
    #[must_use]
    pub const fn as_table(&self) -> Option<&Table> {
        match self {
            Self::Table(t) => Some(t),
            _ => None,
        }
    }

    /// Returns the inner `f64` if this value is [`Value::Float`],
    /// otherwise returns `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use toml_parse::Value;
    ///
    /// assert_eq!(Value::Float(3.14).as_float(), Some(3.14));
    /// assert_eq!(Value::Integer(3).as_float(), None);
    /// ```
    #[must_use]
    pub const fn as_float(&self) -> Option<f64> {
        match self {
            Self::Float(x) => Some(*x),
            _ => None,
        }
    }

    /// Returns a slice of the inner elements if this value is [`Value::Array`],
    /// otherwise returns `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use toml_parse::Value;
    ///
    /// let arr = Value::Array(vec![Value::Integer(1), Value::Integer(2)]);
    /// assert_eq!(
    ///     arr.as_array(),
    ///     Some([Value::Integer(1), Value::Integer(2)].as_slice())
    /// );
    /// assert_eq!(Value::Integer(1).as_array(), None);
    /// ```
    #[must_use]
    pub fn as_array(&self) -> Option<&[Self]> {
        match self {
            Self::Array(a) => Some(a),
            _ => None,
        }
    }

    /// Looks up `key` if this value is a [`Value::Table`].
    ///
    /// Returns `None` if this value is not a table or if `key` is not present.
    ///
    /// # Examples
    ///
    /// ```
    /// use toml_parse::{Table, Value};
    ///
    /// let mut table = Table::new();
    /// table.insert("name".to_string(), Value::String("jr".to_string()));
    /// table.insert("age".to_string(), Value::Integer(39));
    ///
    /// let doc = Value::Table(table);
    /// assert_eq!(doc.get("age"), Some(&Value::Integer(39)));
    /// assert_eq!(doc.get("missing"), None);
    /// assert_eq!(Value::Integer(1).get("age"), None);
    /// ```
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Self> {
        self.as_table()?.get(key)
    }
}

/// Writes `s` to `f` as a TOML basic string: wrapped in double quotes, with
/// special characters escaped.
///
/// Escapes `"`, `\`, newline, tab, and carriage return with their short forms
/// (`\"`, `\\`, `\n`, `\t`, `\r`). Every other ASCII control character,
/// including DEL (`U+007F`), is written as a `\uXXXX` escape, as the TOML
/// spec requires. All other characters, including non-ASCII ones, are written
/// unchanged.
///
/// This is meant to be called from inside a [`Display`](std::fmt::Display)
/// implementation, passing along the formatter it was given.
///
/// # Errors
///
/// Returns an error if writing to the underlying formatter fails.
///
/// # Examples
///
/// ```text
/// input:  hello
/// output: "hello"
///
/// input:  say "hi"
/// output: "say \"hi\""
///
/// input:  C:\path
/// output: "C:\\path"
///
/// input:  line1<newline>line2
/// output: "line1\nline2"
///
/// input:  <ESC>[0m
/// output: "\u001B[0m"
/// ```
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

/// Writes a single TOML key to `f`, adding quotes only when they are needed.
///
/// A key is written bare if it is non-empty and contains only ASCII letters,
/// digits, `_`, and `-`, which is what TOML allows for bare keys. Anything else
/// is written as a quoted, escaped string with [`write_quoted`].
///
/// `k` is treated as **one** key segment: a `.` inside it is part of the key,
/// so `a.b` is written as `"a.b"`, not as the dotted key `a.b`.
///
/// # Errors
///
/// Returns an error if writing to the underlying formatter fails.
///
/// # Examples
///
/// ```text
/// input:  name            output: name
/// input:  dev-dependencies output: dev-dependencies
/// input:  my key          output: "my key"
/// input:  a.b             output: "a.b"
/// input:  (empty string)  output: ""
/// input:  café            output: "café"
/// ```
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::{self, Display};

    struct Key<'a>(&'a str);
    impl Display for Key<'_> {
        fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
            write_key(f, self.0)
        }
    }

    struct Quoted<'a>(&'a str);
    impl Display for Quoted<'_> {
        fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
            write_quoted(f, self.0)
        }
    }

    #[test]
    fn bare_keys_stay_bare() {
        assert_eq!(Key("name").to_string(), "name");
        assert_eq!(Key("dev-dependencies").to_string(), "dev-dependencies");
        assert_eq!(Key("snake_case_1").to_string(), "snake_case_1");
    }

    #[test]
    fn other_keys_get_quoted() {
        assert_eq!(Key("my key").to_string(), r#""my key""#);
        assert_eq!(Key("a.b").to_string(), r#""a.b""#);
        assert_eq!(Key("").to_string(), r#""""#);
        assert_eq!(Key("café").to_string(), r#""café""#);
    }

    #[test]
    fn escapes() {
        assert_eq!(Quoted(r#"say "hi""#).to_string(), r#""say \"hi\"""#);
        assert_eq!(Quoted(r"C:\path").to_string(), r#""C:\\path""#);
        assert_eq!(Quoted("a\nb\tc\r").to_string(), r#""a\nb\tc\r""#);
        assert_eq!(Quoted("\x1b[0m").to_string(), r#""\u001B[0m""#);
        assert_eq!(Quoted("\x7f").to_string(), r#""\u007F""#);
    }

    #[test]
    fn display_float() {
        assert_eq!(Value::Float(1.5).to_string(), "1.5");
        assert_eq!(Value::Float(1.0).to_string(), "1.0");
        assert_eq!(Value::Float(f64::NAN).to_string(), "nan");
        assert_eq!(Value::Float(f64::NEG_INFINITY).to_string(), "-inf");
    }

    #[test]
    fn get_on_non_table_is_none() {
        assert_eq!(Value::Integer(1).get("a"), None);
    }

    #[test]
    fn get_finds_key() {
        let mut t = Table::new();
        t.insert("name".to_string(), Value::String("jr".to_string()));
        t.insert("age".to_string(), Value::Integer(39));
        assert_eq!(t.get("age"), Some(&Value::Integer(39)));
    }

    #[test]
    fn get_missing_key_is_none() {
        let v = Value::Table(Table::new());
        assert_eq!(v.get("age"), None);
    }

    #[test]
    fn as_integer_on_integer() {
        let v = Value::Integer(42);
        assert_eq!(v.as_integer(), Some(42));
    }

    #[test]
    fn as_integer_on_other_variant_is_none() {
        let v = Value::String("42".to_string());
        assert_eq!(v.as_integer(), None);
    }

    #[test]
    fn as_str_on_string() {
        let v = Value::String("jr".to_string());
        assert_eq!(v.as_str(), Some("jr"));
    }

    #[test]
    fn as_bool() {
        assert_eq!(Value::Boolean(true).as_bool(), Some(true));
        assert_eq!(Value::Integer(1).as_bool(), None);
    }
}
