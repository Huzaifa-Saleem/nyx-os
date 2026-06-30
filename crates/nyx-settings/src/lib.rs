//! `nyx-settings`: a deterministic, dependency-free typed settings registry.
//!
//! This crate provides a small in-memory configuration store for use in an operating-system
//! context. Each setting is identified by a namespaced dotted key (for example
//! `"appearance.theme"`) and is described by a [`Schema`] that supplies a default [`Value`],
//! optional numeric ranges, and (for enumerations) an allow-list of permitted variants.
//!
//! The store is pure: it performs no I/O, never reads the wall clock, and uses no randomness, so
//! every operation is a deterministic function of the inputs it has been given. Setting a value is
//! fully validated — the value's type must match the schema's default, numeric values must fall
//! inside any configured range, and enumeration values must be a known variant. Invalid input is
//! reported through [`SettingsError`] rather than panicking.
//!
//! # Examples
//!
//! ```
//! use nyx_settings::{Schema, Settings, Value};
//!
//! let mut s = Settings::new();
//! s.define("appearance.theme", Schema::enumeration("dark", ["dark", "light"]).unwrap()).unwrap();
//! s.define("editor.tab_width", Schema::int(4).with_int_range(1, 8)).unwrap();
//!
//! // Falls back to the schema default until something is set.
//! assert_eq!(s.get("appearance.theme"), Some(&Value::Enum("dark".into())));
//! assert_eq!(s.is_default("appearance.theme"), Some(true));
//!
//! // Valid updates succeed; invalid ones are rejected without panicking.
//! s.set("editor.tab_width", Value::Int(2)).unwrap();
//! assert!(s.set("editor.tab_width", Value::Int(99)).is_err());
//! assert!(s.set("appearance.theme", Value::Enum("solarized".into())).is_err());
//!
//! assert_eq!(s.changed(), vec!["editor.tab_width".to_string()]);
//! ```

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;

/// A typed configuration value.
///
/// `Float` values are compared structurally (via `f64::to_bits`) so that [`Value`] can implement
/// [`Eq`] and be used as a dictionary value; this means `NaN` compares equal to itself here.
#[derive(Debug, Clone)]
pub enum Value {
    /// A boolean flag.
    Bool(bool),
    /// A signed integer.
    Int(i64),
    /// A floating-point number.
    Float(f64),
    /// An arbitrary free-form string.
    Str(String),
    /// A string constrained to a fixed set of allowed variants by its [`Schema`].
    Enum(String),
}

impl Value {
    /// Returns the [`ValueKind`] (the variant tag) of this value, ignoring its payload.
    pub fn kind(&self) -> ValueKind {
        match self {
            Value::Bool(_) => ValueKind::Bool,
            Value::Int(_) => ValueKind::Int,
            Value::Float(_) => ValueKind::Float,
            Value::Str(_) => ValueKind::Str,
            Value::Enum(_) => ValueKind::Enum,
        }
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            // Compare bit patterns so equality is total and reflexive even for NaN.
            (Value::Float(a), Value::Float(b)) => a.to_bits() == b.to_bits(),
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Enum(a), Value::Enum(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for Value {}

/// The variant tag of a [`Value`], used for type checking against a [`Schema`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    /// Tag for [`Value::Bool`].
    Bool,
    /// Tag for [`Value::Int`].
    Int,
    /// Tag for [`Value::Float`].
    Float,
    /// Tag for [`Value::Str`].
    Str,
    /// Tag for [`Value::Enum`].
    Enum,
}

impl fmt::Display for ValueKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            ValueKind::Bool => "Bool",
            ValueKind::Int => "Int",
            ValueKind::Float => "Float",
            ValueKind::Str => "Str",
            ValueKind::Enum => "Enum",
        };
        f.write_str(name)
    }
}

/// The schema describing a single setting: its default value, optional numeric range, and (for
/// enumerations) the list of permitted variants.
///
/// Construct schemas with the type-specific helpers ([`Schema::bool`], [`Schema::int`],
/// [`Schema::float`], [`Schema::string`], [`Schema::enumeration`]) and refine numeric schemas with
/// [`Schema::with_int_range`] / [`Schema::with_float_range`].
#[derive(Debug, Clone, PartialEq)]
pub struct Schema {
    default: Value,
    int_range: Option<(i64, i64)>,
    float_range: Option<(f64, f64)>,
    allowed: Option<Vec<String>>,
}

impl Schema {
    /// Creates a `Bool` schema with the given default.
    pub fn bool(default: bool) -> Self {
        Schema {
            default: Value::Bool(default),
            int_range: None,
            float_range: None,
            allowed: None,
        }
    }

    /// Creates an `Int` schema with the given default and no range.
    pub fn int(default: i64) -> Self {
        Schema {
            default: Value::Int(default),
            int_range: None,
            float_range: None,
            allowed: None,
        }
    }

    /// Creates a `Float` schema with the given default and no range.
    pub fn float(default: f64) -> Self {
        Schema {
            default: Value::Float(default),
            int_range: None,
            float_range: None,
            allowed: None,
        }
    }

    /// Creates a free-form `Str` schema with the given default.
    pub fn string(default: impl Into<String>) -> Self {
        Schema {
            default: Value::Str(default.into()),
            int_range: None,
            float_range: None,
            allowed: None,
        }
    }

    /// Creates an `Enum` schema whose default is `default` and whose permitted variants are
    /// `variants`.
    ///
    /// Returns [`SettingsError::EnumDefaultNotAllowed`] if `default` is not among `variants`, and
    /// [`SettingsError::EmptyEnum`] if `variants` is empty.
    pub fn enumeration<I, S>(default: impl Into<String>, variants: I) -> Result<Self, SettingsError>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let default = default.into();
        let allowed: Vec<String> = variants.into_iter().map(Into::into).collect();
        if allowed.is_empty() {
            return Err(SettingsError::EmptyEnum);
        }
        if !allowed.iter().any(|v| v == &default) {
            return Err(SettingsError::EnumDefaultNotAllowed {
                value: default,
                allowed,
            });
        }
        Ok(Schema {
            default: Value::Enum(default),
            int_range: None,
            float_range: None,
            allowed: Some(allowed),
        })
    }

    /// Constrains an `Int` schema to the inclusive range `[min, max]`.
    ///
    /// The range bounds are normalized so that the smaller value is always treated as the minimum.
    /// On a non-`Int` schema this is a no-op (validation only applies the range to integer values).
    pub fn with_int_range(mut self, min: i64, max: i64) -> Self {
        let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
        self.int_range = Some((lo, hi));
        self
    }

    /// Constrains a `Float` schema to the inclusive range `[min, max]`.
    ///
    /// The range bounds are normalized so that the smaller value is always treated as the minimum.
    /// On a non-`Float` schema this is a no-op (validation only applies the range to float values).
    pub fn with_float_range(mut self, min: f64, max: f64) -> Self {
        let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
        self.float_range = Some((lo, hi));
        self
    }

    /// Returns the default value declared by this schema.
    pub fn default_value(&self) -> &Value {
        &self.default
    }

    /// Returns the [`ValueKind`] this schema accepts.
    pub fn kind(&self) -> ValueKind {
        self.default.kind()
    }

    /// Validates `value` against this schema, returning it unchanged on success.
    fn validate(&self, value: &Value) -> Result<(), SettingsError> {
        let expected = self.default.kind();
        let actual = value.kind();
        if expected != actual {
            return Err(SettingsError::TypeMismatch { expected, actual });
        }
        match value {
            Value::Int(n) => {
                if let Some((lo, hi)) = self.int_range {
                    if *n < lo || *n > hi {
                        return Err(SettingsError::IntOutOfRange {
                            value: *n,
                            min: lo,
                            max: hi,
                        });
                    }
                }
            }
            Value::Float(x) => {
                if let Some((lo, hi)) = self.float_range {
                    // Reject NaN explicitly: a value outside a configured range must fail, and
                    // NaN compares false to both bounds.
                    if x.is_nan() || *x < lo || *x > hi {
                        return Err(SettingsError::FloatOutOfRange {
                            value: *x,
                            min: lo,
                            max: hi,
                        });
                    }
                }
            }
            Value::Enum(v) => {
                if let Some(allowed) = &self.allowed {
                    if !allowed.iter().any(|a| a == v) {
                        return Err(SettingsError::EnumNotAllowed {
                            value: v.clone(),
                            allowed: allowed.clone(),
                        });
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// Errors produced by the settings store and schema constructors.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsError {
    /// The requested key has no schema defined.
    UnknownKey {
        /// The key that was requested.
        key: String,
    },
    /// A key was defined more than once.
    DuplicateKey {
        /// The key that already existed.
        key: String,
    },
    /// The supplied value's type does not match the schema's declared type.
    TypeMismatch {
        /// The kind the schema expects.
        expected: ValueKind,
        /// The kind that was supplied.
        actual: ValueKind,
    },
    /// An integer value fell outside the schema's configured `[min, max]` range.
    IntOutOfRange {
        /// The offending value.
        value: i64,
        /// The inclusive lower bound.
        min: i64,
        /// The inclusive upper bound.
        max: i64,
    },
    /// A float value fell outside the schema's configured `[min, max]` range (or was `NaN`).
    FloatOutOfRange {
        /// The offending value.
        value: f64,
        /// The inclusive lower bound.
        min: f64,
        /// The inclusive upper bound.
        max: f64,
    },
    /// An enum value was not among the schema's permitted variants.
    EnumNotAllowed {
        /// The offending value.
        value: String,
        /// The permitted variants.
        allowed: Vec<String>,
    },
    /// An enum schema's default was not among its permitted variants.
    EnumDefaultNotAllowed {
        /// The default value.
        value: String,
        /// The permitted variants.
        allowed: Vec<String>,
    },
    /// An enum schema was constructed with no permitted variants.
    EmptyEnum,
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SettingsError::UnknownKey { key } => write!(f, "unknown setting key: {key}"),
            SettingsError::DuplicateKey { key } => write!(f, "setting key already defined: {key}"),
            SettingsError::TypeMismatch { expected, actual } => {
                write!(f, "type mismatch: expected {expected}, got {actual}")
            }
            SettingsError::IntOutOfRange { value, min, max } => {
                write!(f, "integer {value} out of range [{min}, {max}]")
            }
            SettingsError::FloatOutOfRange { value, min, max } => {
                write!(f, "float {value} out of range [{min}, {max}]")
            }
            SettingsError::EnumNotAllowed { value, allowed } => {
                write!(f, "enum value {value:?} not in allowed set {allowed:?}")
            }
            SettingsError::EnumDefaultNotAllowed { value, allowed } => {
                write!(
                    f,
                    "enum default {value:?} not in allowed set {allowed:?}"
                )
            }
            SettingsError::EmptyEnum => write!(f, "enum schema must have at least one variant"),
        }
    }
}

impl std::error::Error for SettingsError {}

/// A typed settings registry.
///
/// Keys are defined with [`Settings::define`] and then read with [`Settings::get`] (which falls
/// back to the schema default) or written with [`Settings::set`] (which validates type, range, and
/// enum membership). The store keeps schemas and overrides separate so that [`Settings::reset`],
/// [`Settings::is_default`], and [`Settings::changed`] can all reason about what differs from the
/// declared defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    schemas: BTreeMap<String, Schema>,
    overrides: BTreeMap<String, Value>,
}

impl Settings {
    /// Creates an empty settings store with no keys defined.
    pub fn new() -> Self {
        Settings {
            schemas: BTreeMap::new(),
            overrides: BTreeMap::new(),
        }
    }

    /// Defines a new setting `key` with the given `schema`.
    ///
    /// Returns [`SettingsError::DuplicateKey`] if `key` has already been defined; the existing
    /// schema is left untouched in that case.
    pub fn define(&mut self, key: impl Into<String>, schema: Schema) -> Result<(), SettingsError> {
        let key = key.into();
        if self.schemas.contains_key(&key) {
            return Err(SettingsError::DuplicateKey { key });
        }
        self.schemas.insert(key, schema);
        Ok(())
    }

    /// Returns `true` if `key` has a schema defined.
    pub fn is_defined(&self, key: &str) -> bool {
        self.schemas.contains_key(key)
    }

    /// Returns the schema for `key`, if defined.
    pub fn schema(&self, key: &str) -> Option<&Schema> {
        self.schemas.get(key)
    }

    /// Returns the effective value for `key`: the override if one has been set, otherwise the
    /// schema default. Returns `None` only if `key` is not defined.
    pub fn get(&self, key: &str) -> Option<&Value> {
        if let Some(v) = self.overrides.get(key) {
            return Some(v);
        }
        self.schemas.get(key).map(|s| &s.default)
    }

    /// Sets `key` to `value` after validating its type, numeric range, and enum membership.
    ///
    /// Returns [`SettingsError::UnknownKey`] if `key` is not defined, or a validation error if
    /// `value` does not satisfy the schema. On error the stored value is left unchanged.
    pub fn set(&mut self, key: &str, value: Value) -> Result<(), SettingsError> {
        let schema = self
            .schemas
            .get(key)
            .ok_or_else(|| SettingsError::UnknownKey { key: key.to_string() })?;
        schema.validate(&value)?;
        self.overrides.insert(key.to_string(), value);
        Ok(())
    }

    /// Clears any override on `key`, restoring it to the schema default.
    ///
    /// Returns [`SettingsError::UnknownKey`] if `key` is not defined. Resetting a key that was
    /// already at its default succeeds and is a no-op.
    pub fn reset(&mut self, key: &str) -> Result<(), SettingsError> {
        if !self.schemas.contains_key(key) {
            return Err(SettingsError::UnknownKey { key: key.to_string() });
        }
        self.overrides.remove(key);
        Ok(())
    }

    /// Clears every override, restoring all settings to their schema defaults.
    pub fn reset_all(&mut self) {
        self.overrides.clear();
    }

    /// Returns `Some(true)` if `key`'s effective value equals its schema default, `Some(false)` if
    /// it has been changed, or `None` if `key` is not defined.
    pub fn is_default(&self, key: &str) -> Option<bool> {
        let schema = self.schemas.get(key)?;
        match self.overrides.get(key) {
            Some(v) => Some(v == &schema.default),
            None => Some(true),
        }
    }

    /// Returns the sorted list of defined keys whose effective value differs from their schema
    /// default.
    pub fn changed(&self) -> Vec<String> {
        self.schemas
            .iter()
            .filter(|(key, schema)| {
                self.overrides
                    .get(*key)
                    .is_some_and(|v| v != &schema.default)
            })
            .map(|(key, _)| key.clone())
            .collect()
    }

    /// Returns the sorted list of all defined keys.
    pub fn keys(&self) -> Vec<String> {
        self.schemas.keys().cloned().collect()
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Settings {
        let mut s = Settings::new();
        s.define("appearance.theme", Schema::enumeration("dark", ["dark", "light"]).unwrap())
            .unwrap();
        s.define("editor.tab_width", Schema::int(4).with_int_range(1, 8))
            .unwrap();
        s.define("audio.volume", Schema::float(0.5).with_float_range(0.0, 1.0))
            .unwrap();
        s.define("editor.word_wrap", Schema::bool(false)).unwrap();
        s.define("user.name", Schema::string("guest")).unwrap();
        s
    }

    #[test]
    fn get_falls_back_to_default() {
        let s = store();
        assert_eq!(s.get("appearance.theme"), Some(&Value::Enum("dark".into())));
        assert_eq!(s.get("editor.tab_width"), Some(&Value::Int(4)));
        assert_eq!(s.get("audio.volume"), Some(&Value::Float(0.5)));
        assert_eq!(s.get("editor.word_wrap"), Some(&Value::Bool(false)));
        assert_eq!(s.get("user.name"), Some(&Value::Str("guest".into())));
        assert_eq!(s.get("nope.missing"), None);
    }

    #[test]
    fn set_valid_value_then_get_reflects_it() {
        let mut s = store();
        s.set("editor.tab_width", Value::Int(2)).unwrap();
        assert_eq!(s.get("editor.tab_width"), Some(&Value::Int(2)));
        assert_eq!(s.is_default("editor.tab_width"), Some(false));
    }

    #[test]
    fn set_unknown_key_errors() {
        let mut s = store();
        let err = s.set("does.not.exist", Value::Bool(true)).unwrap_err();
        assert_eq!(
            err,
            SettingsError::UnknownKey {
                key: "does.not.exist".to_string()
            }
        );
    }

    #[test]
    fn set_type_mismatch_errors() {
        let mut s = store();
        let err = s.set("editor.tab_width", Value::Bool(true)).unwrap_err();
        assert_eq!(
            err,
            SettingsError::TypeMismatch {
                expected: ValueKind::Int,
                actual: ValueKind::Bool,
            }
        );
        // The bad write left the value untouched.
        assert_eq!(s.get("editor.tab_width"), Some(&Value::Int(4)));
    }

    #[test]
    fn int_out_of_range_errors_at_both_bounds() {
        let mut s = store();
        assert_eq!(
            s.set("editor.tab_width", Value::Int(0)).unwrap_err(),
            SettingsError::IntOutOfRange {
                value: 0,
                min: 1,
                max: 8
            }
        );
        assert_eq!(
            s.set("editor.tab_width", Value::Int(9)).unwrap_err(),
            SettingsError::IntOutOfRange {
                value: 9,
                min: 1,
                max: 8
            }
        );
        // Inclusive bounds are accepted.
        assert!(s.set("editor.tab_width", Value::Int(1)).is_ok());
        assert!(s.set("editor.tab_width", Value::Int(8)).is_ok());
    }

    #[test]
    fn float_out_of_range_and_nan_error() {
        let mut s = store();
        assert!(matches!(
            s.set("audio.volume", Value::Float(1.5)).unwrap_err(),
            SettingsError::FloatOutOfRange { .. }
        ));
        assert!(matches!(
            s.set("audio.volume", Value::Float(f64::NAN)).unwrap_err(),
            SettingsError::FloatOutOfRange { .. }
        ));
        assert!(s.set("audio.volume", Value::Float(0.0)).is_ok());
        assert!(s.set("audio.volume", Value::Float(1.0)).is_ok());
    }

    #[test]
    fn enum_membership_is_enforced() {
        let mut s = store();
        assert!(s.set("appearance.theme", Value::Enum("light".into())).is_ok());
        let err = s
            .set("appearance.theme", Value::Enum("solarized".into()))
            .unwrap_err();
        assert_eq!(
            err,
            SettingsError::EnumNotAllowed {
                value: "solarized".to_string(),
                allowed: vec!["dark".to_string(), "light".to_string()],
            }
        );
    }

    #[test]
    fn enum_constructor_rejects_bad_default_and_empty() {
        assert_eq!(
            Schema::enumeration("green", ["red", "blue"]).unwrap_err(),
            SettingsError::EnumDefaultNotAllowed {
                value: "green".to_string(),
                allowed: vec!["red".to_string(), "blue".to_string()],
            }
        );
        let empty: [&str; 0] = [];
        assert_eq!(
            Schema::enumeration("x", empty).unwrap_err(),
            SettingsError::EmptyEnum
        );
    }

    #[test]
    fn reset_restores_default_and_clears_changed() {
        let mut s = store();
        s.set("editor.tab_width", Value::Int(2)).unwrap();
        assert_eq!(s.changed(), vec!["editor.tab_width".to_string()]);
        s.reset("editor.tab_width").unwrap();
        assert_eq!(s.get("editor.tab_width"), Some(&Value::Int(4)));
        assert_eq!(s.is_default("editor.tab_width"), Some(true));
        assert!(s.changed().is_empty());
        // Reset on a default key is a no-op success.
        assert!(s.reset("editor.tab_width").is_ok());
        // Reset on unknown key errors.
        assert_eq!(
            s.reset("nope").unwrap_err(),
            SettingsError::UnknownKey { key: "nope".to_string() }
        );
    }

    #[test]
    fn changed_is_sorted_and_reflects_only_real_diffs() {
        let mut s = store();
        // Setting a key to its own default does not count as changed.
        s.set("editor.word_wrap", Value::Bool(false)).unwrap();
        assert!(s.changed().is_empty());
        assert_eq!(s.is_default("editor.word_wrap"), Some(true));

        s.set("user.name", Value::Str("ada".into())).unwrap();
        s.set("appearance.theme", Value::Enum("light".into())).unwrap();
        // BTreeMap ordering => sorted keys.
        assert_eq!(
            s.changed(),
            vec!["appearance.theme".to_string(), "user.name".to_string()]
        );
    }

    #[test]
    fn define_rejects_duplicate_key() {
        let mut s = Settings::new();
        s.define("k", Schema::int(1)).unwrap();
        assert_eq!(
            s.define("k", Schema::int(2)).unwrap_err(),
            SettingsError::DuplicateKey { key: "k".to_string() }
        );
        // Original schema is preserved.
        assert_eq!(s.get("k"), Some(&Value::Int(1)));
    }

    #[test]
    fn reset_all_clears_every_override() {
        let mut s = store();
        s.set("editor.tab_width", Value::Int(2)).unwrap();
        s.set("user.name", Value::Str("ada".into())).unwrap();
        assert_eq!(s.changed().len(), 2);
        s.reset_all();
        assert!(s.changed().is_empty());
        assert_eq!(s.get("user.name"), Some(&Value::Str("guest".into())));
    }

    #[test]
    fn range_bounds_are_normalized_when_swapped() {
        let mut s = Settings::new();
        s.define("n", Schema::int(5).with_int_range(8, 1)).unwrap();
        assert!(s.set("n", Value::Int(1)).is_ok());
        assert!(s.set("n", Value::Int(8)).is_ok());
        assert!(s.set("n", Value::Int(9)).is_err());
    }

    #[test]
    fn value_kind_and_float_bit_equality() {
        assert_eq!(Value::Bool(true).kind(), ValueKind::Bool);
        assert_eq!(Value::Float(1.0).kind(), ValueKind::Float);
        // Structural float equality: NaN equals itself via to_bits.
        assert_eq!(Value::Float(f64::NAN), Value::Float(f64::NAN));
        assert_ne!(Value::Float(0.0), Value::Float(1.0));
    }
}
