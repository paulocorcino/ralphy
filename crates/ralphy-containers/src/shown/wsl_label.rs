//! The label where `wslc` writes what it knows of a container and its engine does not.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;

const LABEL: &str = "com.microsoft.wsl.container.metadata";
/// A port takes about 120 bytes of the label (`wslc` 3.0.5).
const LONGEST: usize = 64 * 1024;

#[derive(Deserialize)]
struct Metadata {
    #[serde(rename = "V1")]
    first_version: FirstVersion,
}

#[derive(Deserialize)]
pub(super) struct FirstVersion {
    #[serde(rename = "Flags")]
    pub(super) flags: Option<u64>,
    /// Each one is read alone: a wrong one takes only itself away.
    #[serde(rename = "Ports")]
    pub(super) ports: Vec<Value>,
}

/// None for a label that is not there, is too long, or has a form that is not known.
pub(super) fn first_version(labels: &HashMap<String, String>) -> Option<FirstVersion> {
    let label = labels.get(LABEL).filter(|label| label.len() <= LONGEST)?;
    let metadata: Metadata = serde_json::from_str(label).ok()?;
    Some(metadata.first_version)
}
