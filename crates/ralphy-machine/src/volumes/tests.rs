use serde_json::Value;

use super::*;

fn records(json: &str) -> Vec<Value> {
    serde_json::from_str::<Vec<Value>>(json).expect("the fixture is a JSON list")
}

fn text<'a>(record: &'a Value, key: &str) -> &'a str {
    record[key]
        .as_str()
        .expect("the fixture has each text the test reads")
}

fn number(record: &Value, key: &str) -> u32 {
    record[key]
        .as_u64()
        .and_then(|value| u32::try_from(value).ok())
        .expect("the fixture has each flag word the test reads")
}

#[test]
fn the_linux_volume_filter_keeps_local_fixed_volumes() {
    let kept = |mountinfo| -> Vec<(String, String)> {
        linux::local_mounts(mountinfo)
            .into_iter()
            .map(|entry| (entry.device.to_owned(), entry.mount))
            .collect()
    };
    let pair = |device: &str, mount: &str| (device.to_owned(), mount.to_owned());
    let mountinfo = include_str!("../../tests/fixtures/volumes/linux-mountinfo.txt");
    assert_eq!(kept(mountinfo), [pair("8:2", "/"), pair("8:3", "/home")]);
    let escaped = "1 1 8:5 / /data\\040disk rw,relatime - ext4 /dev/sda5 rw";
    assert_eq!(kept(escaped), [pair("8:5", "/data disk")]);
    let btrfs = "1 1 0:26 /root / rw - btrfs /dev/nvme0n1p3 rw,ssd\n\
                 2 1 0:26 /home /home rw - btrfs /dev/nvme0n1p3 rw,ssd";
    assert_eq!(
        kept(btrfs),
        [pair("/dev/nvme0n1p3", "/")],
        "one volume, by its device"
    );
}

#[test]
fn the_windows_volume_filter_keeps_local_fixed_volumes() {
    let drives = records(include_str!(
        "../../tests/fixtures/volumes/windows-drives.json"
    ));
    let kept: Vec<String> = drives
        .iter()
        .filter(|drive| {
            windows::keeps(
                text(drive, "root"),
                number(drive, "type"),
                number(drive, "flags"),
            )
        })
        .map(|drive| windows::mount(text(drive, "root")))
        .collect();
    assert_eq!(kept, ["C:", "D:"]);
}

#[test]
fn the_macos_volume_filter_keeps_local_fixed_volumes() {
    let mounts = records(include_str!(
        "../../tests/fixtures/volumes/macos-mntinfo.json"
    ));
    let kept: Vec<&str> = mounts
        .iter()
        .filter(|mount| {
            macos::keeps(
                text(mount, "mount"),
                text(mount, "fstype"),
                number(mount, "flags"),
            )
        })
        .map(|mount| text(mount, "mount"))
        .collect();
    assert_eq!(kept, ["/System/Volumes/Data"]);
}

#[test]
fn a_folder_has_free_space_and_a_missing_one_is_not_known() {
    let folder = tempfile::tempdir().expect("a folder");
    assert!(free_at(folder.path()).is_some_and(|free| free > 0));
    assert_eq!(free_at(&folder.path().join("absent")), None);
}
