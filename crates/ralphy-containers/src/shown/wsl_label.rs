//! The label where `wslc` writes what it knows of a container and its engine does not.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;

const LABEL: &str = "com.microsoft.wsl.container.metadata";
const VOLUME_LABEL: &str = "com.microsoft.wsl.volume.metadata";
/// What `wslc` calls the driver of a volume that has no such label (`wslc` 3.0.5).
const USUAL_DRIVER: &str = "guest";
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

/// The driver of a volume as `wslc` names it. The engine says `local` for each one
/// (measured, `wslc` 3.0.5).
pub(super) fn volume_driver(labels: &HashMap<String, String>) -> String {
    #[derive(Deserialize)]
    struct Volume {
        #[serde(rename = "Driver")]
        driver: String,
    }
    let label = labels.get(VOLUME_LABEL);
    let label = label.filter(|label| label.len() <= LONGEST);
    let volume = label.and_then(|label| serde_json::from_str::<Volume>(label).ok());
    volume.map_or_else(|| USUAL_DRIVER.to_owned(), |volume| volume.driver)
}
