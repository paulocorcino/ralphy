//! The sizes of the volumes of an engine. It takes seconds, so only a verb asks
//! for them (ADR-0105 D21).

use serde::Deserialize;

use crate::{Engine, EngineCause, EngineError, Limits, VolumeSize};

/// The bytes that are read of the answer. Podman 3.4.4 sends every object it has.
const MOST_BYTES: usize = 16 * 1024 * 1024;

/// `bollard` (0.22) reads only the form of API 1.52, so this reads both.
#[derive(Deserialize)]
struct Usage {
    #[serde(rename = "Volumes")]
    volumes: Option<Vec<Measured>>,
    #[serde(rename = "VolumeUsage")]
    newer: Option<Newer>,
}

#[derive(Deserialize)]
struct Newer {
    #[serde(rename = "Items")]
    items: Option<Vec<Measured>>,
}

#[derive(Deserialize)]
struct Measured {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "UsageData")]
    usage: Option<Data>,
}

#[derive(Deserialize)]
struct Data {
    /// -1 for a volume that was not measured.
    #[serde(rename = "Size")]
    size: i64,
}

impl Engine {
    /// The size of each volume that the engine can measure.
    pub async fn volume_sizes(&self) -> Result<Vec<VolumeSize>, EngineError> {
        let limit = self.limits().volume_sizes;
        // A client of its own: the limit of a client is set when it is made.
        let limits = Limits {
            call: limit,
            ..*self.limits()
        };
        let patient = Self::connect(self.transport().clone(), limits).await?;
        let body = patient.raw_body("volumes", of_usage, MOST_BYTES);
        let (body, is_cut) = patient.call(body).await?;
        let usage: Usage = serde_json::from_slice(&body)
            .ok()
            .filter(|_| !is_cut)
            .ok_or(EngineCause::BadAnswer)?;
        let newer = usage.newer.and_then(|newer| newer.items);
        let volumes = usage.volumes.or(newer).ok_or(EngineCause::BadAnswer)?;
        let measured = volumes.into_iter().filter_map(|volume| {
            let size = u64::try_from(volume.usage?.size).ok()?;
            Some(VolumeSize {
                name: volume.name,
                size,
            })
        });
        Ok(measured.take(self.limits().objects).collect())
    }
}

fn of_usage(export: &str) -> Option<String> {
    let (version, _) = export.split_once("/containers/")?;
    Some(format!("{version}/system/df?type=volume&verbose=true"))
}
