//! The `IOKit` registry: each `IOBlockStorageDriver`, the BSD name of its
//! media below it and the product name of its device above it. A normal
//! user may read the registry.

use std::ffi::CStr;

use objc2_core_foundation::{
    CFDictionary, CFMutableDictionary, CFNumber, CFRetained, CFString, CFType, ConcreteType,
};
use objc2_io_kit::{
    io_iterator_t, io_object_t, kIOServicePlane, IOIteratorNext, IOObjectRelease,
    IORegistryEntryCreateCFProperty, IORegistryEntryGetChildEntry, IORegistryEntryGetParentEntry,
    IOServiceGetMatchingServices, IOServiceMatching,
};

use super::{macos, DiskCounters};
use crate::{Known, Unknown};

/// `kIOMainPortDefault`, which `IOKit` defines as `MACH_PORT_NULL`: the
/// default main port, with no link to a symbol older systems lack.
const MAIN_PORT_DEFAULT: libc::mach_port_t = 0;

/// The model of each disk seen, read once.
#[derive(Debug, Default)]
pub(super) struct State {
    models: Vec<(String, Option<String>)>,
}

pub(super) fn read(state: &mut State) -> Known<Vec<DiskCounters>> {
    let drivers = matching(c"IOBlockStorageDriver")?;
    let mut disks = Vec::new();
    while let Some(driver) = drivers.next() {
        if let Some(mut counters) = counters(&driver) {
            counters.model = state.model(&driver, &counters.name);
            disks.push(counters);
        }
    }
    Ok(disks)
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
            .map(|text| text.to_string().trim().to_owned())
            .filter(|text| !text.is_empty());
        self.models.push((name.to_owned(), model.clone()));
        model
    }
}

fn counters(driver: &Object) -> Option<DiskCounters> {
    let statistics = dictionary(driver, "Statistics")?;
    let media = driver.child()?;
    let name = property(&media, "BSD Name")?.downcast::<CFString>().ok()?;
    macos::counters(&name.to_string(), |key| {
        let number = value::<CFNumber>(&statistics, key)?;
        u64::try_from(number.as_i64()?).ok()
    })
}

/// One `IOKit` object, released when dropped.
#[derive(Debug)]
struct Object(io_object_t);

impl Object {
    /// The next object of an iterator.
    fn next(&self) -> Option<Self> {
        Some(IOIteratorNext(self.0))
            .filter(|next| *next != 0)
            .map(Self)
    }

    #[expect(unsafe_code, reason = "FFI: IORegistryEntryGetChildEntry")]
    fn child(&self) -> Option<Self> {
        let mut child: io_object_t = 0;
        // SAFETY: the entry is live, the plane name is NUL-terminated and
        // `child` is a valid out pointer.
        let status = unsafe {
            IORegistryEntryGetChildEntry(
                self.0,
                kIOServicePlane.as_ptr().cast_mut().cast(),
                &raw mut child,
            )
        };
        (status == 0 && child != 0).then_some(Self(child))
    }

    #[expect(unsafe_code, reason = "FFI: IORegistryEntryGetParentEntry")]
    fn parent(&self) -> Option<Self> {
        let mut parent: io_object_t = 0;
        // SAFETY: the entry is live, the plane name is NUL-terminated and
        // `parent` is a valid out pointer.
        let status = unsafe {
            IORegistryEntryGetParentEntry(
                self.0,
                kIOServicePlane.as_ptr().cast_mut().cast(),
                &raw mut parent,
            )
        };
        (status == 0 && parent != 0).then_some(Self(parent))
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        // A failed release of an object Ralphy holds is not an error a caller can act on.
        let status = IOObjectRelease(self.0);
        debug_assert!(status == 0, "a held IOKit object is released");
    }
}

/// An iterator over the registered services of an `IOKit` class.
#[expect(
    unsafe_code,
    reason = "FFI: IOServiceMatching and IOServiceGetMatchingServices"
)]
fn matching(class: &CStr) -> Known<Object> {
    // SAFETY: `class` is a NUL-terminated C string.
    let wanted: CFRetained<CFMutableDictionary> =
        unsafe { IOServiceMatching(class.as_ptr()) }.ok_or(Unknown::Failed)?;
    let wanted: CFRetained<CFDictionary> = CFRetained::from(&*wanted);
    let mut iterator: io_iterator_t = 0;
    // SAFETY: the call consumes the matching dictionary and `iterator` is a
    // valid out pointer.
    let status =
        unsafe { IOServiceGetMatchingServices(MAIN_PORT_DEFAULT, Some(wanted), &raw mut iterator) };
    if status != 0 || iterator == 0 {
        return Err(Unknown::Failed);
    }
    Ok(Object(iterator))
}

#[expect(unsafe_code, reason = "FFI: IORegistryEntryCreateCFProperty")]
fn property(entry: &Object, key: &str) -> Option<CFRetained<CFType>> {
    let key = CFString::from_str(key);
    // SAFETY: the entry is live and `key` is a valid CFString; the default
    // allocator is used and no option is set.
    unsafe { IORegistryEntryCreateCFProperty(entry.0, Some(&key), None, 0) }
}

fn dictionary(entry: &Object, key: &str) -> Option<CFRetained<CFDictionary>> {
    property(entry, key)?.downcast::<CFDictionary>().ok()
}

/// The value of `key` in a registry dictionary, when it has the type `T`.
#[expect(
    unsafe_code,
    reason = "a CFDictionary of the registry, read by its keys"
)]
fn value<T: ConcreteType + 'static>(dictionary: &CFDictionary, key: &str) -> Option<CFRetained<T>> {
    let key = CFString::from_str(key);
    // SAFETY: the keys of a registry property are CFStrings and its values
    // CF objects; the dictionary is a snapshot that nothing mutates.
    let typed = unsafe { dictionary.cast_unchecked::<CFString, CFType>() };
    typed.get(&key)?.downcast::<T>().ok()
}
