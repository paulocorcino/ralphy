//! The program file of any Windows process, a protected one too. `OpenProcess`
//! refuses a service to a normal user (error 5, Windows 11 26300), and
//! `NtQuerySystemInformation(SystemProcessIdInformation)` opens no process.

use std::path::PathBuf;

use windows_sys::Wdk::System::SystemInformation::NtQuerySystemInformation;
use windows_sys::Win32::Foundation::{STATUS_SUCCESS, UNICODE_STRING};
use windows_sys::Win32::Storage::FileSystem::{GetLogicalDrives, QueryDosDeviceW};

/// `SystemProcessIdInformation`, which windows-sys does not name.
const PROCESS_ID_INFORMATION: i32 = 88;
/// Room for a path, in UTF-16 units: the most a `UNICODE_STRING` holds.
const UNITS: usize = 32_767;

/// `SYSTEM_PROCESS_ID_INFORMATION`: the PID, and the room for its path.
#[repr(C)]
struct Query {
    pid: usize,
    image: UNICODE_STRING,
}

/// The program file of `pid`; `None` when it has none (the kernel), when it is
/// gone, or when its disk has no drive letter.
pub(super) fn path(pid: u32) -> Option<PathBuf> {
    let device_path = device_path(pid)?;
    drives().find_map(|(drive, device)| with_drive(&device_path, &device, &drive))
}

/// `path` of the device `device` (`\Device\HarddiskVolume3`), on `drive` (`C:`).
fn with_drive(path: &str, device: &str, drive: &str) -> Option<PathBuf> {
    path.strip_prefix(device)
        .filter(|rest| rest.starts_with('\\'))
        .map(|rest| PathBuf::from(format!("{drive}{rest}")))
}

/// The path of the program file of `pid`, from the device of its disk.
#[expect(unsafe_code, reason = "FFI: NtQuerySystemInformation")]
fn device_path(pid: u32) -> Option<String> {
    let mut units = vec![0u16; UNITS];
    let mut query = Query {
        pid: usize::try_from(pid).ok()?,
        image: UNICODE_STRING {
            Length: 0,
            MaximumLength: u16::try_from(size_of_val(units.as_slice())).ok()?,
            Buffer: units.as_mut_ptr(),
        },
    };
    // SAFETY: `query` is the struct this class reads and writes, and its buffer
    // holds `MaximumLength` writable bytes that live past the call.
    let status = unsafe {
        NtQuerySystemInformation(
            PROCESS_ID_INFORMATION,
            (&raw mut query).cast(),
            u32::try_from(size_of::<Query>()).ok()?,
            std::ptr::null_mut(),
        )
    };
    let path = units.get(..usize::from(query.image.Length) / 2)?;
    (status == STATUS_SUCCESS && !path.is_empty()).then(|| String::from_utf16_lossy(path))
}

/// Each drive letter with the device it names.
#[expect(unsafe_code, reason = "FFI: GetLogicalDrives")]
fn drives() -> impl Iterator<Item = (String, String)> {
    // SAFETY: GetLogicalDrives takes nothing.
    let letters = unsafe { GetLogicalDrives() };
    ('A'..='Z')
        .enumerate()
        .filter(move |(at, _)| letters >> at & 1 == 1)
        .filter_map(|(_, letter)| {
            let drive = format!("{letter}:");
            device_of(&drive).map(|device| (drive, device))
        })
}

/// The device of `drive`: the first of the names `QueryDosDeviceW` lists.
#[expect(unsafe_code, reason = "FFI: QueryDosDeviceW")]
fn device_of(drive: &str) -> Option<String> {
    let name: Vec<u16> = drive.encode_utf16().chain([0]).collect();
    let mut units = [0u16; 512];
    let room = u32::try_from(units.len()).ok()?;
    // SAFETY: `name` ends with a nul, and `units` holds `room` writable units.
    let written = unsafe { QueryDosDeviceW(name.as_ptr(), units.as_mut_ptr(), room) };
    let first = units.split(|unit| *unit == 0).next()?;
    (written != 0).then(|| String::from_utf16_lossy(first))
}

#[cfg(test)]
mod tests {
    use super::{path, with_drive};
    use std::path::PathBuf;

    #[test]
    fn the_image_of_this_process_is_its_program_file() {
        let own = std::env::current_exe().expect("this test has a program file");
        let read = path(std::process::id()).expect("the path of this process");
        assert!(read.is_absolute(), "{read:?}");
        assert_eq!(read.file_name(), own.file_name());
        assert_eq!(path(4), None, "the kernel has no program file");
    }

    /// `OpenProcess` refuses `services.exe` to a normal user.
    #[test]
    fn a_protected_process_has_its_program_file() {
        let table = crate::process::table().expect("the process table");
        let services = table
            .iter()
            .find(|entry| entry.name.as_deref() == Some("services.exe"))
            .expect("Windows runs services.exe");
        let read = path(services.pid)
            .expect("its path")
            .to_string_lossy()
            .to_lowercase();
        assert!(read.ends_with(r"\system32\services.exe"), "{read}");
    }

    #[test]
    fn a_drive_takes_the_place_of_its_own_device_only() {
        let service = r"\Device\HarddiskVolume3\Windows\svchost.exe";
        assert_eq!(
            with_drive(service, r"\Device\HarddiskVolume3", "C:"),
            Some(PathBuf::from(r"C:\Windows\svchost.exe"))
        );
        let other = r"\Device\HarddiskVolume31\x.exe";
        assert_eq!(with_drive(other, r"\Device\HarddiskVolume3", "C:"), None);
    }
}
