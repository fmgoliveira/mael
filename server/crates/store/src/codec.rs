//! Helpers for JSON and enum columns.

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::{Result, StoreError};

/// Encodes a value as a JSON string for a TEXT column.
pub(crate) fn to_json<T: Serialize>(v: &T) -> String {
    // Serialising plain data types cannot fail.
    serde_json::to_string(v).unwrap_or_else(|_| "null".into())
}

/// Decodes a JSON TEXT column.
pub(crate) fn from_json<T: DeserializeOwned>(s: &str) -> Result<T> {
    serde_json::from_str(s).map_err(|e| StoreError::Codec(e.to_string()))
}

/// Encodes a unit-variant enum as its serde string (e.g. `auth_error`).
pub(crate) fn enum_to_str<T: Serialize>(v: &T) -> String {
    match serde_json::to_value(v) {
        Ok(serde_json::Value::String(s)) => s,
        _ => String::new(),
    }
}

/// Decodes a unit-variant enum from its serde string.
pub(crate) fn enum_from_str<T: DeserializeOwned>(s: &str) -> Result<T> {
    serde_json::from_value(serde_json::Value::String(s.to_owned()))
        .map_err(|e| StoreError::Codec(format!("`{s}`: {e}")))
}
