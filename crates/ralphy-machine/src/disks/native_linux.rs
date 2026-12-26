//! `/proc/diskstats`, and the model of each disk and the disks of a volume
//! from `/sys`.

use std::io::Read;
use std::path::Path;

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

/// How many layers (LVM over RAID over a partition) the search goes down.
const LAYERS: u32 = 8;

pub(super) fn of_volume(device: &str) -> Vec<String> {
    let mut names = Vec::new();
    whole_disks(
        &Path::new("/sys/dev/block").join(device),
        LAYERS,
        &mut names,
    );
    names
}

/// Adds the disks under one block device of `/sys`: those of each device a
/// virtual one is made of (`slaves`), the parent of a partition, or itself.
fn whole_disks(device: &Path, layers: u32, names: &mut Vec<String>) {
    let Ok(device) = device.canonicalize() else {
        return;
    };
    let slaves: Vec<_> = std::fs::read_dir(device.join("slaves"))
        .map_or_default(|entries| entries.flatten().collect());
    if !slaves.is_empty() {
        for slave in slaves.iter().filter(|_| layers > 0) {
            whole_disks(&slave.path(), layers - 1, names);
        }
        return;
    }
    let whole = if device.join("partition").exists() {
        device.parent()
    } else {
        Some(device.as_path())
    };
    let name = whole
        .and_then(Path::file_name)
        .and_then(|name| name.to_str());
    if let Some(name) = name.filter(|name| !names.iter().any(|seen| seen == name)) {
        names.push(name.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{create_dir_all, write};
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn a_volume_is_on_the_whole_disks_under_its_layers() {
        let sys = tempfile::tempdir().expect("a temp dir");
        let at = |path: &str| sys.path().join(path);
        for (disk, partition) in [("sda", "sda2"), ("nvme0n1", "nvme0n1p1")] {
            create_dir_all(at(&format!("{disk}/{partition}"))).expect("a partition");
            write(at(&format!("{disk}/{partition}/partition")), "1").expect("its number");
        }
        create_dir_all(at("dm-0/slaves")).expect("a mapped device");
        symlink(at("sda/sda2"), at("dm-0/slaves/sda2")).expect("its first part");
        symlink(at("nvme0n1/nvme0n1p1"), at("dm-0/slaves/nvme0n1p1")).expect("its second part");
        let disks = |device: &str| {
            let mut names = Vec::new();
            whole_disks(&at(device), LAYERS, &mut names);
            names.sort();
            names
        };
        assert_eq!(disks("sda/sda2"), ["sda"], "a partition");
        assert_eq!(disks("sda"), ["sda"], "a disk with no partition");
        assert_eq!(disks("dm-0"), ["nvme0n1", "sda"], "a volume over two disks");
        assert!(disks("0:52").is_empty(), "a device with no entry");
    }
}
