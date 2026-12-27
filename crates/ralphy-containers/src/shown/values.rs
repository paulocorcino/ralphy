//! The values of one container, for the operator who asks for them (ADR-0105 D17).

use std::fmt;

use bollard::models::{ContainerInspectResponse, Health, HealthConfig};
use serde::Serialize;

use super::first_program;
use super::size::Room;

/// A text that may hold a secret. It goes in one reply: its `Debug` does not show it.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct SecretText(String);

impl fmt::Debug for SecretText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretText")
    }
}

/// The values that the detail of a container has a mark for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContainerValues {
    pub environment: Vec<RevealedVariable>,
    /// The words after the program.
    pub arguments: Vec<SecretText>,
    /// The words of the health check, and what its last run wrote.
    pub check: Vec<SecretText>,
    pub check_output: Option<SecretText>,
    pub labels: Vec<RevealedLabel>,
    pub mounts: Vec<RevealedMount>,
    /// Items of the lists are left out, to stay under the size limit.
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RevealedVariable {
    pub name: String,
    pub value: Option<SecretText>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RevealedLabel {
    pub key: String,
    pub value: SecretText,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RevealedMount {
    pub destination: Option<String>,
    pub source: SecretText,
}

/// The values in `inspected`, in at most `most` bytes of JSON.
pub(crate) fn container_values(
    inspected: ContainerInspectResponse,
    most: usize,
) -> ContainerValues {
    let config = inspected.config.unwrap_or_default();
    let health = inspected.state.and_then(|state| state.health);
    let empty = ContainerValues {
        environment: Vec::new(),
        arguments: Vec::new(),
        check: Vec::new(),
        check_output: health.as_ref().and_then(output),
        labels: Vec::new(),
        mounts: Vec::new(),
        truncated: false,
    };
    let mounts = inspected.mounts.unwrap_or_default().into_iter();
    let mounts = mounts.filter_map(|mount| {
        let source = mount.source.filter(|source| !source.is_empty())?;
        let destination = mount.destination;
        let source = SecretText(source);
        Some(RevealedMount {
            destination,
            source,
        })
    });
    let labels = config.labels.unwrap_or_default().into_iter();
    let labels = labels.map(|(key, value)| (key, SecretText(value)));
    let labels = labels.map(|(key, value)| RevealedLabel { key, value });
    let mut labels: Vec<RevealedLabel> = labels.collect();
    labels.sort_by(|a, b| a.key.cmp(&b.key));
    let environment = config.env.unwrap_or_default().into_iter().map(variable);
    let mut room = Room::around(&empty, most);
    let values = ContainerValues {
        arguments: room.keep(arguments(inspected.path.as_deref(), inspected.args)),
        check: room.keep(check(config.healthcheck)),
        mounts: room.keep(mounts.collect()),
        environment: room.keep(environment.collect()),
        labels: room.keep(labels),
        ..empty
    };
    ContainerValues {
        truncated: room.is_cut(),
        ..values
    }
}

fn variable(entry: String) -> RevealedVariable {
    match entry.split_once('=') {
        Some((name, value)) => RevealedVariable {
            name: name.to_owned(),
            value: Some(SecretText(value.to_owned())),
        },
        None => RevealedVariable {
            name: entry,
            value: None,
        },
    }
}

/// The path can be a whole command line, whose first word is the program.
fn arguments(path: Option<&str>, given: Option<Vec<String>>) -> Vec<SecretText> {
    let rest = path
        .and_then(first_program)
        .map(|(_, rest)| rest.to_owned());
    let rest = rest.filter(|rest| !rest.is_empty());
    let given = given.unwrap_or_default();
    rest.into_iter().chain(given).map(SecretText).collect()
}

/// The first word says how the command runs, so it is no value.
fn check(set: Option<HealthConfig>) -> Vec<SecretText> {
    let words = set.and_then(|set| set.test).unwrap_or_default();
    words.into_iter().skip(1).map(SecretText).collect()
}

fn output(health: &Health) -> Option<SecretText> {
    let last = health.log.as_deref()?.last()?;
    let output = last.output.clone().filter(|text| !text.is_empty());
    output.map(SecretText)
}
