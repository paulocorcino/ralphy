//! The `IOKit` registry, read by a normal user: the services of a class, their
//! parents and children, and their properties.

use std::ffi::{CStr, CString};

use objc2_core_foundation::{
    CFDictionary, CFMutableDictionary, CFRetained, CFString, CFType, ConcreteType,
};
use objc2_io_kit::{
    io_iterator_t, io_object_t, kIOServicePlane, IOBSDNameMatching, IOIteratorNext,
    IOObjectConformsTo, IOObjectRelease, IORegistryEntryCreateCFProperty,
    IORegistryEntryGetChildEntry, IORegistryEntryGetParentEntry, IOServiceGetMatchingServices,
    IOServiceMatching,
};

use crate::{Known, Unknown};

/// `kIOMainPortDefault`, which `IOKit` defines as `MACH_PORT_NULL`: the
/// default main port, with no link to a symbol older systems lack.
const MAIN_PORT_DEFAULT: libc::mach_port_t = 0;

/// One `IOKit` object, released when dropped.
#[derive(Debug)]
pub(crate) struct Object(io_object_t);

impl Object {
    /// The next object of an iterator.
    pub(crate) fn next(&self) -> Option<Self> {
        Some(IOIteratorNext(self.0))
            .filter(|next| *next != 0)
            .map(Self)
    }

    /// Whether the object is of `class` or of a class under it.
    #[expect(unsafe_code, reason = "FFI: IOObjectConformsTo")]
    pub(crate) fn is(&self, class: &CStr) -> bool {
        // SAFETY: the object is live and `class` is NUL-terminated; the call only reads it.
        unsafe { IOObjectConformsTo(self.0, class.as_ptr().cast_mut().cast()) }
    }

    #[expect(unsafe_code, reason = "FFI: IORegistryEntryGetChildEntry")]
    pub(crate) fn child(&self) -> Option<Self> {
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
    pub(crate) fn parent(&self) -> Option<Self> {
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
#[expect(unsafe_code, reason = "FFI: IOServiceMatching")]
pub(crate) fn matching(class: &CStr) -> Known<Object> {
    // SAFETY: `class` is a NUL-terminated C string.
    let wanted: CFRetained<CFMutableDictionary> =
        unsafe { IOServiceMatching(class.as_ptr()) }.ok_or(Unknown::Failed)?;
    services(&wanted)
}

/// The media of this BSD name, such as `disk1s1`.
#[expect(unsafe_code, reason = "FFI: IOBSDNameMatching")]
pub(crate) fn named(bsd_name: &str) -> Option<Object> {
    let name = CString::new(bsd_name).ok()?;
    // SAFETY: `name` is a NUL-terminated C string and no option is set.
    let wanted = unsafe { IOBSDNameMatching(MAIN_PORT_DEFAULT, 0, name.as_ptr()) }?;
    services(&wanted).ok()?.next()
}

/// An iterator over the services a matching dictionary describes.
#[expect(unsafe_code, reason = "FFI: IOServiceGetMatchingServices")]
fn services(wanted: &CFMutableDictionary) -> Known<Object> {
    let wanted: CFRetained<CFDictionary> = CFRetained::from(wanted);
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
pub(crate) fn property(entry: &Object, key: &str) -> Option<CFRetained<CFType>> {
    let key = CFString::from_str(key);
    // SAFETY: the entry is live and `key` is a valid CFString; the default
    // allocator is used and no option is set.
    unsafe { IORegistryEntryCreateCFProperty(entry.0, Some(&key), None, 0) }
}

pub(crate) fn dictionary(entry: &Object, key: &str) -> Option<CFRetained<CFDictionary>> {
    property(entry, key)?.downcast::<CFDictionary>().ok()
}

/// The text of the property `key` of `entry`.
pub(crate) fn text(entry: &Object, key: &str) -> Option<String> {
    let found = property(entry, key)?.downcast::<CFString>().ok()?;
    Some(found.to_string())
}

/// The value of `key` in a registry dictionary, when it has the type `T`.
#[expect(
    unsafe_code,
    reason = "a CFDictionary of the registry, read by its keys"
)]
pub(crate) fn value<T: ConcreteType + 'static>(
    dictionary: &CFDictionary,
    key: &str,
) -> Option<CFRetained<T>> {
    let key = CFString::from_str(key);
    // SAFETY: the keys of a registry property are CFStrings and its values
    // CF objects; the dictionary is a snapshot that nothing mutates.
    let typed = unsafe { dictionary.cast_unchecked::<CFString, CFType>() };
    typed.get(&key)?.downcast::<T>().ok()
}
