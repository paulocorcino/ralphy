//! The body of a vault, version 1: the JSON document inside the body age file.
//!
//! The shape is persisted for as long as a repo keeps its vault file (ADR-0092, amendment
//! 2026-12-10). Every field has a default, so a body of an older Ralphy still reads. In every
//! list of versions or values, the last item is the current one.

use serde::{Deserialize, Serialize};

/// The body version this code writes and the newest it reads.
pub(crate) const BODY_VERSION: u32 = 1;

/// The whole body: the vault entries and the vault secrets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Body {
    pub(crate) version: u32,
    pub(crate) entries: Vec<Entry>,
    pub(crate) secrets: Vec<Secret>,
}

impl Default for Body {
    fn default() -> Self {
        Self {
            version: BODY_VERSION,
            entries: Vec::new(),
            secrets: Vec::new(),
        }
    }
}

/// A vault entry: one file the vault keeps, with its versions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Entry {
    pub(crate) path: String,
    pub(crate) anchor: Anchor,
    pub(crate) executable: bool,
    pub(crate) state: EntryState,
    pub(crate) versions: Vec<Version>,
}

/// What the path of an entry is relative to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Anchor {
    #[default]
    Checkout,
    Absolute,
}

/// Whether the vault holds the current content of an entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum EntryState {
    #[default]
    Current,
    OverLimit,
    Missing,
}

/// One kept version of an entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Version {
    /// SHA-256 of the content, lowercase hex.
    pub(crate) hash: String,
    /// RFC 3339.
    pub(crate) time: String,
    pub(crate) size: u64,
    #[serde(with = "base64_bytes")]
    pub(crate) content: Vec<u8>,
}

/// A vault secret: named fields with their values.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Secret {
    pub(crate) name: String,
    pub(crate) fields: Vec<Field>,
    /// The vault profiles the secret is in (ADR-0092 D17); a secret in none writes no key.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) profiles: Vec<String>,
}

/// One field of a secret.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Field {
    pub(crate) name: String,
    pub(crate) kind: FieldKind,
    /// The environment variable the value is given as, if any.
    pub(crate) env: Option<String>,
    pub(crate) values: Vec<Value>,
}

/// Whether the ADE shows a field's value or hides it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum FieldKind {
    #[default]
    Text,
    Hidden,
}

/// One value of a field, with the time it was set (RFC 3339).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Value {
    pub(crate) value: String,
    pub(crate) time: String,
}

/// The content of a version as standard base64 in the JSON.
mod base64_bytes {
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&data_encoding::BASE64.encode(bytes))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(d)?;
        data_encoding::BASE64
            .decode(text.as_bytes())
            .map_err(serde::de::Error::custom)
    }
}
