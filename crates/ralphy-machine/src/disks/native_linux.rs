//! `/proc/diskstats`, and the model of each disk from `/sys/block`.

use std::io::Read;

use super::{linux, DiskCounters};
use crate::{Known, Unknown};

/// The text of the last read, kept so a reading does not allocate it again,
/// and the model of each disk seen, read once.
#[derive(Debug, Default)]
pub(super) struct State {
    text: String,
    models: Vec<(String, Option<String>)>,
}

pub(super) fn read(state: &mut State) -> Known<Vec<DiskCounters>> {
    state.text.clear();
    std::fs::File::open("/proc/diskstats")
        .and_then(|mut file| file.read_to_string(&mut state.text))
        .or(Err(Unknown::Failed))?;
    let mut disks = linux::diskstats(&state.text);
    for disk in &mut disks {
        disk.model = model(&mut state.models, &disk.name);
    }
    Ok(disks)
}

fn model(models: &mut Vec<(String, Option<String>)>, name: &str) -> Option<String> {
    if let Some((_, model)) = models.iter().find(|(seen, _)| seen == name) {
        return model.clone();
    }
    let model = std::fs::read_to_string(format!("/sys/block/{name}/device/model"))
        .ok()
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
    models.push((name.to_owned(), model.clone()));
    model
}
