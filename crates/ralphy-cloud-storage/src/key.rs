//! The names of the port: a cloud space, an object key and its metadata.

use std::collections::BTreeMap;
use std::fmt;

use crate::StorageError;

const META_PAIRS: usize = 8;
/// A key and its value together; Drive's appProperties limit is 124 bytes.
const META_PAIR_BYTES: usize = 100;
const HOST_CHARS: usize = 32;
const KEY_SUFFIXES: [&str; 2] = [".vault", ".json"];

/// A cloud space: one folder under the provider's `Ralphy` folder.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Space(String);

impl Space {
    pub fn new(name: &str) -> Result<Self, StorageError> {
        if is_segment(name) {
            Ok(Self(name.to_owned()))
        } else {
            Err(StorageError::Refused(format!(
                "{name:?} is not a cloud space name"
            )))
        }
    }

    /// The `Ralphy` folder itself, where `layout.json` lives.
    pub fn root() -> Self {
        Self(String::new())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The path of an object inside a cloud space, segments joined by `/`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Key(String);

impl Key {
    pub fn new(path: &str) -> Result<Self, StorageError> {
        if is_key(path) {
            Ok(Self(path.to_owned()))
        } else {
            Err(StorageError::Refused(format!(
                "{path:?} is not an object key"
            )))
        }
    }

    /// The key of `layout.json` in [`Space::root`].
    pub fn layout() -> Self {
        Self("layout.json".to_owned())
    }

    /// `<copy>/versions/<utc>-<host>-<random>.vault`, the key of one version of a cloud copy.
    pub fn version(
        copy: &str,
        utc: jiff::Timestamp,
        host: &str,
        random: u32,
    ) -> Result<Self, StorageError> {
        let time = utc.strftime("%Y%m%dT%H%M%SZ");
        let host = host_segment(host);
        Self::new(&format!("{copy}/versions/{time}-{host}-{random:08x}.vault"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Text pairs stored with an object: at most 8, each pair at most 100 bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Meta(BTreeMap<String, String>);

impl Meta {
    pub fn new(pairs: BTreeMap<String, String>) -> Result<Self, StorageError> {
        if pairs.len() > META_PAIRS {
            return Err(StorageError::Refused(format!(
                "{} metadata pairs, the limit is {META_PAIRS}",
                pairs.len()
            )));
        }
        if let Some((k, _)) = pairs
            .iter()
            .find(|(k, v)| k.len() + v.len() > META_PAIR_BYTES)
        {
            return Err(StorageError::Refused(format!(
                "the metadata pair {k:?} is over {META_PAIR_BYTES} bytes"
            )));
        }
        Ok(Self(pairs))
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str)
    }

    pub fn pairs(&self) -> &BTreeMap<String, String> {
        &self.0
    }
}

fn is_segment(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_key(path: &str) -> bool {
    let mut segments: Vec<&str> = path.split('/').collect();
    let Some(last) = segments.pop() else {
        return false;
    };
    let stem = KEY_SUFFIXES
        .iter()
        .find_map(|suffix| last.strip_suffix(suffix))
        .unwrap_or(last);
    is_file_name(stem) && segments.iter().all(|s| is_segment(s))
}

/// A file name may hold capitals too: a version's `<utc>` part is `YYYYMMDDTHHMMSSZ`.
fn is_file_name(stem: &str) -> bool {
    is_segment(&stem.to_ascii_lowercase())
}

/// The host name lowercased to `[a-z0-9-]`, at most 32 characters.
fn host_segment(host: &str) -> String {
    let mapped: String = host
        .chars()
        .map(|c| c.to_ascii_lowercase())
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() {
                c
            } else {
                '-'
            }
        })
        .take(HOST_CHARS)
        .collect();
    if mapped.is_empty() {
        "host".to_owned()
    } else {
        mapped
    }
}
