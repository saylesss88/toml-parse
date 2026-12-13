//! Table -> Manifest (typed Cargo.toml).
//!
//! This layer never looks at text. It takes the generic `Table` the parser
//! produced and checks it has the shape Cargo expects. That's the same job
//! serde does for you in real code; doing it by hand shows you why serde exists.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use crate::error::Error;
use crate::parser;
use crate::value::{Table, Value};

/// A typed representation of a `Cargo.toml` manifest.
///
/// Construct one from TOML text via [`FromStr`] (e.g., `text.parse::<Manifest>()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// Required `[package]` metadata.
    pub package: Package,
    /// Normal `[dependencies]` keyed by crate name.
    pub dependencies: BTreeMap<String, Dependency>,
    /// Development `[dev-dependencies]` keyed by crate name.
    pub dev_dependencies: BTreeMap<String, Dependency>,
    /// `[features]` table mapping feature names to the features/deps they enable.
    pub features: BTreeMap<String, Vec<String>>,
}

/// Metadata from the `[package]` section of a `Cargo.toml` manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// Crate name (`package.name`, required).
    pub name: String,
    /// SemVer package version (`package.version`, required).
    pub version: String,
    /// Rust edition such as `"2021"` or `"2024"` (`package.edition`).
    pub edition: Option<String>,
    /// List of package authors (`package.authors`, defaults to empty).
    pub authors: Vec<String>,
    /// Short human-readable package summary (`package.description`).
    pub description: Option<String>,
}

/// A single entry under `dependencies` or `[dev-dependencies]`
///
/// Cargo allows two spellings:
///   serde = "1.0"                                   -> Simple
///   serde = { version = "1.0", features = [...] }   -> Detailed
///
/// An enum is the natural "one of these shapes" type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dependency {
    /// Shorthand version requirement string (e.g., `serde = "1.0"`).
    Simple(String),
    /// Inline or standard table specifying dependency options.
    Detailed {
        /// Version requirement string, if specified.
        version: Option<String>,
        /// Local filesystem path for path dependencies.
        path: Option<String>,
        /// Cargo features to enable on this dependency (defaults to empty).
        features: Vec<String>,
        /// Whether this dependency is optional (defaults to `false`)
        optional: bool,
    },
}

// ---- Errors ---------------------------------------------------------------
// An enum this time (compare with Error's struct). Callers can match on it.

/// Errors produced while parsing or validating a [`Manifest`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestError {
    /// The TOML itself was bad.
    Parse(Error),
    /// A required key is absent. Holds a dotted path like "package.name".
    Missing(String),
    /// Key exists but has the wrong type.
    WrongType {
        /// Dotted path to the offending key (e.g., `"package.authors"`).
        key: String,
        /// Human-readable name of the expected type.
        expected: &'static str,
        /// Human-readable name of the type actually found.
        found: &'static str,
    },
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(e) => write!(f, "invalid TOML: {e}"),
            Self::Missing(key) => write!(f, "missing required key `{key}`"),
            Self::WrongType {
                key,
                expected,
                found,
            } => {
                write!(f, "`{key}` should be a {expected}, found {found}")
            }
        }
    }
}

impl std::error::Error for ManifestError {}

// This impl is what lets `parser::parse(input)?` work inside a fn returning
// Result<_, ManifestError>. `?` calls From::from on the error for you.
impl From<Error> for ManifestError {
    fn from(e: Error) -> Self {
        Self::Parse(e)
    }
}

impl TryFrom<&Table> for Package {
    type Error = ManifestError;

    /// Converts the raw `BTreeMap<String, Value>` from a `[package]` section
    /// into a strongly typed [`Package`].
    ///
    /// # Errors
    ///
    /// - [`ManifestError::Missing`] if `package.name` or `package.version` is absent.
    /// - [`ManifestError::WrongType`] if any recognized `[package]` field has the wrong type.
    fn try_from(value: &Table) -> Result<Self, Self::Error> {
        Ok(Self {
            name: required(value, "package", "name")?,
            version: required(value, "package", "version")?,
            edition: optional(value, "package", "edition")?,
            authors: optional(value, "package", "authors")?.unwrap_or_default(),
            description: optional(value, "package", "description")?,
        })
    }
}

// ---- Parsing --------------------------------------------------------------

/// Now callers can write either of these:
///
/// - `let m: Manifest = text.parse()?;`
/// - `let m = text.parse::<Manifest>()?;`
impl FromStr for Manifest {
    type Err = ManifestError;

    /// Parses raw `Cargo.toml` text into a typed [`Manifest`].
    ///
    /// Callers can invoke this via [`str::parse`]:
    ///
    /// ```no_run
    /// # use toml_learn::manifest::Manifest;
    /// # let text = "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n";
    /// let m: Manifest = text.parse()?;
    /// let m = text.parse::<Manifest>()?;
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// - [`ManifestError::Parse`] if `s` is not valid TOML.
    /// - [`ManifestError::Missing`] if `[package]` or a required package field is absent.
    /// - [`ManifestError::WrongType`] if any manifest section or field has the wrong type.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let root = parser::parse(s)?;

        let package_table: &Table = required(&root, "", "package")?;
        let package = Package::try_from(package_table)?;

        let dependencies = read_deps(&root, "dependencies")?;
        let dev_dependencies = read_deps(&root, "dev-dependencies")?;
        let features = read_features(&root)?;

        Ok(Self {
            package,
            dependencies,
            dev_dependencies,
            features,
        })
    }
}

fn read_features(root: &Table) -> Result<BTreeMap<String, Vec<String>>, ManifestError> {
    let mut feat = BTreeMap::new();
    if let Some(f) = optional::<&Table>(root, "", "features")? {
        for (name, value) in f {
            let list = FromValue::from_value(value, &format!("features.{name}"))?;
            feat.insert(name.clone(), list);
        }
    }
    Ok(feat)
}

fn read_deps(root: &Table, key: &str) -> Result<BTreeMap<String, Dependency>, ManifestError> {
    let mut map = BTreeMap::new();
    if let Some(deps) = optional::<&Table>(root, "", key)? {
        for (name, value) in deps {
            let dep = Dependency::from_value(name, value)?;
            map.insert(name.clone(), dep);
        }
    }
    Ok(map)
}

impl Dependency {
    fn from_value(name: &str, value: &Value) -> Result<Self, ManifestError> {
        let section = format!("dependencies.{name}");
        match value {
            Value::String(v) => Ok(Self::Simple(v.clone())),
            Value::Table(t) => Ok(Self::Detailed {
                version: optional(t, &section, "version")?,
                path: optional(t, &section, "path")?,
                features: optional(t, &section, "features")?.unwrap_or_default(),
                optional: optional(t, &section, "optional")?.unwrap_or(false),
            }),
            other => Err(ManifestError::WrongType {
                key: section,
                expected: "string or table",
                found: other.type_name(),
            }),
        }
    }
}

trait FromValue<'a>: Sized {
    fn from_value(val: &'a Value, key: &str) -> Result<Self, ManifestError>;
}

impl FromValue<'_> for String {
    fn from_value(val: &Value, key: &str) -> Result<Self, ManifestError> {
        val.as_str()
            .map(str::to_owned)
            .ok_or_else(|| ManifestError::WrongType {
                key: key.to_string(),
                expected: "string",
                found: val.type_name(),
            })
    }
}

impl FromValue<'_> for bool {
    fn from_value(val: &Value, key: &str) -> Result<Self, ManifestError> {
        val.as_bool().ok_or_else(|| ManifestError::WrongType {
            key: key.to_string(),
            expected: "boolean",
            found: val.type_name(),
        })
    }
}

impl<'a> FromValue<'a> for &'a Table {
    fn from_value(val: &'a Value, key: &str) -> Result<Self, ManifestError> {
        val.as_table().ok_or_else(|| ManifestError::WrongType {
            key: key.to_string(),
            expected: "table",
            found: val.type_name(),
        })
    }
}

impl FromValue<'_> for Vec<String> {
    fn from_value(val: &Value, key: &str) -> Result<Self, ManifestError> {
        let Value::Array(items) = val else {
            return Err(ManifestError::WrongType {
                key: key.to_string(),
                expected: "array of strings",
                found: val.type_name(),
            });
        };

        items
            .iter()
            .map(|item| String::from_value(item, key))
            .collect()
    }
}

// ---- Small helpers ---------------------------------------------------------

/// Formats a dotted key path for error messages (never used for lookups).
///
/// Pass `""` for `section` when reading from the root table so errors print
/// `"package"` instead of `".package"`. For nested tables, passing
/// `("package", "name")` produces `"package.name"`.
fn full_key(section: &str, key: &str) -> String {
    if section.is_empty() {
        key.to_string()
    } else {
        format!("{section}.{key}")
    }
}

/// Looks up `key` in `t` and converts its value to `T` via [`FromValue`].
///
/// `section` is only used to build the key path in error messages; the actual
/// lookup is always `t.get(key)`. Rust usually infers `T` from the destination
/// field or variable, or you can specify it explicitly with turbofish
/// (e.g., `optional::<&Table>(root, "", "features")`).
///
/// # Outcomes
/// - Key is absent -> `Ok(None)`
/// - Key is present and matches `T` -> `Ok(Some(value))`
/// - Key is present with the wrong type -> `Err(ManifestError::WrongType)`
///
/// # How it works
/// `t.get(key)` yields `Option<&Value>`, `.map(...)` turns it into
/// `Option<Result<T, ManifestError>>`, and `.transpose()` flips the wrappers
/// inside-out to `Result<Option<T>, ManifestError>` so `?` can propagate
/// type errors while leaving a missing key as `Ok(None)`.
fn optional<'a, T: FromValue<'a>>(
    t: &'a Table,
    section: &str,
    key: &str,
) -> Result<Option<T>, ManifestError> {
    t.get(key)
        .map(|v| T::from_value(v, &full_key(section, key)))
        .transpose()
}

/// Looks up a mandatory `key` in `t` and converts its value to `T` via [`FromValue`].
///
/// Delegates to [`optional`] and turns `Ok(None)` into
/// `Err(ManifestError::Missing)` using `full_key(section, key)`.
///
/// # Errors
/// - `ManifestError::Missing` if `key` is not in `t`.
/// - `ManifestError::WrongType` if `key` exists but cannot be converted to `T`.
fn required<'a, T: FromValue<'a>>(
    t: &'a Table,
    section: &str,
    key: &str,
) -> Result<T, ManifestError> {
    optional(t, section, key)?.ok_or_else(|| ManifestError::Missing(full_key(section, key)))
}
