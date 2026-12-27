//! The `IOKit` registry: each `IOBlockStorageDriver`, the BSD name of its
//! media below it and the product name of its device above it. A normal
//! user may read the registry.

use std::ffi::CStr;

use objc2_core_foundation::{CFNumber, CFString};

use super::{macos, DiskCounters};
use crate::sys::iokit::{dictionary, matching, named, property, text, value, Object};
use crate::Known;

const DRIVER: &CStr = c"IOBlockStorageDriver";

/// The model of each disk seen, read once.
#[derive(Debug, Default)]
pub(super) struct State {
    models: Vec<(String, Option<String>)>,
}

pub(super) fn read(state: &mut State) -> Known<Vec<DiskCounters>> {
    let drivers = matching(DRIVER)?;
    let mut disks = Vec::new();
    while let Some(driver) = drivers.next() {
        if is_image(&driver) {
            continue;
        }
        if let Some(mut counters) = counters(&driver) {
            counters.model = state.model(&driver, &counters.name);
            counters.size = driver.child().and_then(|media| size(&media));
            disks.push(counters);
        }
    }
    Ok(disks)
}

/// Whether the disk is an open `.dmg` file, which is on another disk.
fn is_image(driver: &Object) -> bool {
    driver
        .parent()
        .and_then(|device| dictionary(&device, "Protocol Characteristics"))
        .and_then(|found| value::<CFString>(&found, "Physical Interconnect Location"))
        .is_some_and(|location| location.to_string() == "File")
}

/// The bytes of a media.
fn size(media: &Object) -> Option<u64> {
    let size = property(media, "Size")?.downcast::<CFNumber>().ok()?;
    u64::try_from(size.as_i64()?).ok()
}

/// How many entries of the registry are between an APFS volume and its disk,
/// at most: the container, its scheme and the partitions.
const ANCESTORS: usize = 32;

/// The disk under the media of `device`: the search goes up to its driver,
/// whose child is the media of the whole disk. The class decides, because the
/// scheme of an APFS container has `Statistics` too (macOS 12.7).
pub(super) fn of_volume(device: &str) -> Vec<String> {
    let media = device.strip_prefix("/dev/").and_then(named);
    std::iter::successors(media, Object::parent)
        .take(ANCESTORS)
        .find(|entry| entry.is(DRIVER))
        .and_then(|driver| text(&driver.child()?, "BSD Name"))
        .into_iter()
        .collect()
}

impl State {
    fn model(&mut self, driver: &Object, name: &str) -> Option<String> {
        if let Some((_, model)) = self.models.iter().find(|(seen, _)| seen == name) {
            return model.clone();
        }
        let characteristics = driver
            .parent()
            .and_then(|device| dictionary(&device, "Device Characteristics"));
        let model = characteristics
            .and_then(|found| value::<CFString>(&found, "Product Name"))
            .map(|product| product.to_string().trim().to_owned())
            .filter(|product| !product.is_empty());
        self.models.push((name.to_owned(), model.clone()));
        model
    }
}

fn counters(driver: &Object) -> Option<DiskCounters> {
    let statistics = dictionary(driver, "Statistics")?;
    let name = text(&driver.child()?, "BSD Name")?;
    macos::counters(&name, |key| {
        let number = value::<CFNumber>(&statistics, key)?;
        u64::try_from(number.as_i64()?).ok()
    })
}
