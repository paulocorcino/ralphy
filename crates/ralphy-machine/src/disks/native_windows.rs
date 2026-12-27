//! `IOCTL_DISK_PERFORMANCE` and `IOCTL_STORAGE_QUERY_PROPERTY` on each
//! `\\.\PhysicalDriveN`, opened with no access right: both controls ask for
//! none, so a normal user may send them.

use std::ffi::c_void;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Ioctl::{
    PropertyStandardQuery, StorageDeviceProperty, DISK_GEOMETRY_EX, DISK_PERFORMANCE,
    IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, IOCTL_DISK_PERFORMANCE, IOCTL_STORAGE_QUERY_PROPERTY,
    STORAGE_PROPERTY_QUERY,
};
use windows_sys::Win32::System::IO::DeviceIoControl;

use super::{windows, DiskCounters};
use crate::{Known, Unknown};

/// The disk numbers are tried in order; this many missing numbers in a row
/// end the list.
const MISSES_IN_A_ROW: u32 = 4;
const MAX_DISKS: u32 = 64;
/// Room for a `STORAGE_DEVICE_DESCRIPTOR` and its texts.
const DESCRIPTOR_BYTES: usize = 1_024;
/// ntddvol.h; `windows-sys` does not have it. It asks for no access right.
const IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS: u32 = 0x0056_0000;
/// Room for the extents of a volume on many disks: 42 of them.
const EXTENTS_BYTES: usize = 1_024;

/// The model of each disk number seen, read once.
#[derive(Debug, Default)]
pub(super) struct State {
    models: Vec<(u32, Option<String>)>,
}

pub(super) fn read(state: &mut State) -> Known<Vec<DiskCounters>> {
    let mut disks = Vec::new();
    let (mut misses, mut opened) = (0, 0);
    for number in 0..MAX_DISKS {
        let Some(device) = Device::open(&format!(r"\\.\PhysicalDrive{number}")) else {
            misses += 1;
            if misses == MISSES_IN_A_ROW {
                break;
            }
            continue;
        };
        (misses, opened) = (0, opened + 1);
        if let Some(record) = device.performance() {
            let mut counters = windows::counters(number, record);
            counters.model = state.model(number, &device);
            counters.size = device.size();
            disks.push(counters);
        }
    }
    // A disk that opens but gives no counters: the system refuses them.
    if disks.is_empty() && opened > 0 {
        return Err(Unknown::NotAllowed);
    }
    Ok(disks)
}

/// `IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS` on the volume of a drive.
pub(super) fn of_volume(drive: &str) -> Vec<String> {
    let mut extents = vec![0u8; EXTENTS_BYTES];
    Device::open(&format!(r"\\.\{drive}"))
        .and_then(|volume| {
            let output = extents.as_mut_ptr().cast::<c_void>();
            let code = IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS;
            volume.control(code, None, output, EXTENTS_BYTES)
        })
        .and_then(|written| windows::extent_disks(extents.get(..written)?))
        .unwrap_or_default()
}

impl State {
    fn model(&mut self, number: u32, device: &Device) -> Option<String> {
        if let Some((_, model)) = self.models.iter().find(|(seen, _)| *seen == number) {
            return model.clone();
        }
        let model = device.product_id();
        self.models.push((number, model.clone()));
        model
    }
}

/// An open handle to one physical disk or volume, closed when dropped.
#[derive(Debug)]
struct Device(HANDLE);

impl Device {
    #[expect(unsafe_code, reason = "FFI: CreateFileW")]
    fn open(path: &str) -> Option<Self> {
        let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
        // SAFETY: `path` is a NUL-terminated wide string; no security
        // attributes and no template are passed.
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        (handle != INVALID_HANDLE_VALUE).then_some(Self(handle))
    }

    fn performance(&self) -> Option<windows::Performance> {
        let mut record = DISK_PERFORMANCE::default();
        let size = size_of::<DISK_PERFORMANCE>();
        let written = self.control(IOCTL_DISK_PERFORMANCE, None, (&raw mut record).cast(), size)?;
        let number = |value: i64| u64::try_from(value).ok();
        (written >= size).then_some(())?;
        Some(windows::Performance {
            bytes_read: number(record.BytesRead)?,
            bytes_written: number(record.BytesWritten)?,
            idle_time: number(record.IdleTime)?,
            query_time: number(record.QueryTime)?,
        })
    }

    /// The bytes of the disk. `IOCTL_DISK_GET_LENGTH_INFO` needs an
    /// administrator; the geometry has the same number and asks for no right.
    fn size(&self) -> Option<u64> {
        let mut geometry = DISK_GEOMETRY_EX::default();
        let size = size_of::<DISK_GEOMETRY_EX>();
        let code = IOCTL_DISK_GET_DRIVE_GEOMETRY_EX;
        self.control(code, None, (&raw mut geometry).cast(), size)?;
        u64::try_from(geometry.DiskSize).ok()
    }

    fn product_id(&self) -> Option<String> {
        let query = STORAGE_PROPERTY_QUERY {
            PropertyId: StorageDeviceProperty,
            QueryType: PropertyStandardQuery,
            AdditionalParameters: [0],
        };
        let mut descriptor = vec![0u8; DESCRIPTOR_BYTES];
        let input = (&raw const query).cast::<c_void>();
        let output = descriptor.as_mut_ptr().cast::<c_void>();
        let written = self.control(
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some((input, size_of::<STORAGE_PROPERTY_QUERY>())),
            output,
            DESCRIPTOR_BYTES,
        )?;
        windows::product_id(descriptor.get(..written)?)
    }

    /// Sends one control code and returns the bytes it wrote.
    #[expect(unsafe_code, reason = "FFI: DeviceIoControl")]
    fn control(
        &self,
        code: u32,
        input: Option<(*const c_void, usize)>,
        output: *mut c_void,
        output_size: usize,
    ) -> Option<usize> {
        let (input, input_size) = input.unwrap_or((std::ptr::null(), 0));
        let mut written = 0u32;
        // SAFETY: the handle is open; `input` holds `input_size` readable
        // bytes and `output` `output_size` writable bytes, the sizes passed;
        // the call is synchronous, so no OVERLAPPED is passed.
        let ok = unsafe {
            DeviceIoControl(
                self.0,
                code,
                input,
                u32::try_from(input_size).ok()?,
                output,
                u32::try_from(output_size).ok()?,
                &raw mut written,
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(usize::try_from(written).ok()?)
    }
}

impl Drop for Device {
    #[expect(unsafe_code, reason = "FFI: CloseHandle")]
    fn drop(&mut self) {
        // SAFETY: the handle came from `CreateFileW` and is closed once, here.
        // A failed close of a handle that is open is not an error a caller can act on.
        let closed = unsafe { CloseHandle(self.0) };
        debug_assert!(closed != 0, "an open disk handle closes");
    }
}
